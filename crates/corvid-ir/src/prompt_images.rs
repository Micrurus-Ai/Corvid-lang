//! Which of a prompt's arguments are sent to the model as pictures. The
//! interpreter and native code ask here, so both send the same ones.

use crate::types::IrType;
use corvid_types::Type;

/// How an argument of some type is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentAs {
    /// As data, in the prompt's text.
    Text,
    /// It is one picture, always.
    OneImage,
    /// It holds pictures, as many as its value has: an image that may be
    /// left out, or a list of images.
    Images,
}

/// How an argument of type `ty` is sent, `types` being the program's
/// declarations. An image is std:io's `PromptImage`, known by its name.
pub fn sent_as<'a>(ty: &Type, types: impl IntoIterator<Item = &'a IrType> + Clone) -> SentAs {
    let is_image = |name: &str| name.rsplit('.').next() == Some("PromptImage");
    match ty {
        Type::Struct(id) if types.clone().into_iter().any(|declared| declared.id == *id && is_image(&declared.name)) => SentAs::OneImage,
        Type::ImportedStruct(imported) if is_image(&imported.name) => SentAs::OneImage,
        Type::Grounded(inner) | Type::Tainted(inner) | Type::Uncertain(inner) => sent_as(inner, types),
        Type::Option(inner) | Type::List(inner) if sent_as(inner, types.clone()) != SentAs::Text => SentAs::Images,
        _ => SentAs::Text,
    }
}
