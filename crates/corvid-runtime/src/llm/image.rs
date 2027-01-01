use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::io::AsyncReadExt;
use corvid_ast::prompt_template::{IMAGE_IN_TEXT, IMAGE_SEPARATOR};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptImage {
    pub media_type: String,
    pub data_base64: String,
}

impl PromptImage {
    const MAX_BYTES: usize = 8 * 1024 * 1024;

    fn media_type(bytes: &[u8]) -> Result<&'static str, String> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Ok("image/png")
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            Ok("image/jpeg")
        } else {
            Err("expected a PNG or JPEG image signature".into())
        }
    }

    pub(crate) async fn read(path: &Path, root: &Path) -> Result<Self, String> {
        let root = tokio::fs::canonicalize(root)
            .await
            .map_err(|e| format!("cannot resolve image root: {e}"))?;
        let path = tokio::fs::canonicalize(path)
            .await
            .map_err(|e| format!("cannot resolve image path: {e}"))?;
        if !path.starts_with(root) {
            return Err("image is outside the configured I/O root".into());
        }
        let file = tokio::fs::File::open(path)
            .await
            .map_err(|e| format!("cannot open image: {e}"))?;
        let mut bytes = Vec::new();
        file.take(Self::MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|e| format!("cannot read image: {e}"))?;
        if bytes.len() > Self::MAX_BYTES {
            return Err("image exceeds 8 MiB".into());
        }
        Ok(Self {
            media_type: Self::media_type(&bytes)?.into(),
            data_base64: STANDARD.encode(bytes),
        })
    }

    /// The image a prompt's argument `param` holds, read from its JSON form
    /// and checked, or why it is not one, naming the parameter. The
    /// interpreter and native code both read a prompt's images here.
    pub fn from_argument(param: &str, value: serde_json::Value) -> Result<Self, String> {
        let invalid = |message: String| format!("invalid image for {param}: {message}");
        let image: Self = serde_json::from_value(value).map_err(|error| invalid(error.to_string()))?;
        image.validate().map_err(invalid)?;
        Ok(image)
    }

    /// The images a prompt's argument `param` holds, read from its JSON
    /// form: one, none for an image that was left out, or each of a list.
    /// One of a list that is not an image is named by its place.
    pub fn all_from_argument(param: &str, value: serde_json::Value) -> Result<Vec<Self>, String> {
        match value {
            serde_json::Value::Null => Ok(Vec::new()),
            serde_json::Value::Array(items) => {
                let mut images = Vec::with_capacity(items.len());
                for (index, item) in items.into_iter().enumerate() {
                    images.extend(Self::all_from_argument(&format!("{param}[{index}]"), item)?);
                }
                Ok(images)
            }
            one => Ok(vec![Self::from_argument(param, one)?]),
        }
    }

    /// How many images an argument holds, by the same reading.
    pub fn count_in_argument(value: &serde_json::Value) -> u64 {
        match value {
            serde_json::Value::Null => 0,
            serde_json::Value::Array(items) => items.iter().map(Self::count_in_argument).sum(),
            _ => 1,
        }
    }

    /// Every image the arguments of a call hold, in order. An argument is
    /// known for one by its shape, as a trace holds it.
    pub fn each_in_arguments(args: &[serde_json::Value]) -> Vec<Self> {
        args.iter()
            .flat_map(|argument| match argument {
                serde_json::Value::Array(items) => Self::each_in_arguments(items),
                serde_json::Value::Object(fields) if fields.len() == 2 => serde_json::from_value(argument.clone()).into_iter().collect(),
                _ => Vec::new(),
            })
            .collect()
    }

    /// The SHA-256 of the image's file, as `sha256sum` writes it.
    pub fn sha256_hex(&self) -> Option<String> {
        Some(corvid_models::sha256_hex(&STANDARD.decode(&self.data_base64).ok()?))
    }

    /// What stands in the prompt's text for an argument that holds images:
    /// `[image]` for each, `null` for one that was left out, as any
    /// absent value reads, and `[]` for an empty list.
    pub fn argument_in_text(value: &serde_json::Value) -> String {
        match value {
            serde_json::Value::Null => "null".into(),
            serde_json::Value::Array(items) if items.is_empty() => "[]".into(),
            serde_json::Value::Array(items) => items.iter().map(Self::argument_in_text).collect::<Vec<_>>().join(IMAGE_SEPARATOR),
            _ => IMAGE_IN_TEXT.into(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.data_base64.len() > Self::MAX_BYTES.div_ceil(3) * 4 {
            return Err("image exceeds 8 MiB".into());
        }
        let bytes = STANDARD
            .decode(&self.data_base64)
            .map_err(|_| "image data must be base64")?;
        if bytes.len() > Self::MAX_BYTES {
            return Err("image exceeds 8 MiB".into());
        }
        if self.media_type != Self::media_type(&bytes)? {
            return Err("image media type and signature differ".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Reading an argument, counting it and writing its place in the text
    /// agree, whatever holds the images.
    #[test]
    fn an_argument_s_images_are_read_counted_and_written_alike() {
        let png = json!({"media_type": "image/png", "data_base64": STANDARD.encode(b"\x89PNG\r\n\x1a\n")});
        for (argument, images, text) in [
            (png.clone(), 1, "[image]"),
            (json!(null), 0, "null"),
            (json!([]), 0, "[]"),
            (json!([png, png]), 2, "[image], [image]"),
            (json!([png, null]), 1, "[image], null"),
        ] {
            assert_eq!(PromptImage::all_from_argument("photo", argument.clone()).unwrap().len() as u64, images, "{text}");
            assert_eq!(PromptImage::count_in_argument(&argument), images, "{text}");
            assert_eq!(PromptImage::argument_in_text(&argument), text);
        }
        let refused = PromptImage::all_from_argument("photos", json!([png, {"media_type": "image/png", "data_base64": "bm90"}])).unwrap_err();
        assert!(refused.starts_with("invalid image for photos[1]: "), "{refused}");
    }
}
