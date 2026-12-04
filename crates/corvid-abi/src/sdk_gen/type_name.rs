//! Contract type names parsed into a tree.
//!
//! The Application Contract writes a field's type as text such as
//! `Map<String, Result<Int, Line>>`. Splitting that text on the first
//! comma reads it wrongly, so every SDK emitter parses it once here.

/// A type name: a head such as `List` or `Line`, and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypeName {
    pub head: String,
    pub args: Vec<TypeName>,
}

impl TypeName {
    pub fn parse(text: &str) -> TypeName {
        let (name, rest) = parse_at(text.trim());
        debug_assert!(rest.trim().is_empty(), "trailing text after type `{text}`: `{rest}`");
        name
    }

    /// A tensor shape's sizes, read from its text (`[batch, 8]`): a fixed
    /// size, or `None` for a named one, which any size meets. Every SDK
    /// reads a shape through this.
    pub fn shape_dims(&self) -> Vec<Option<u64>> {
        self.head
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .map(str::trim)
            .filter(|dim| !dim.is_empty())
            .map(|dim| dim.parse::<u64>().ok())
            .collect()
    }

    /// A tensor shape's canonical text, its sizes as written joined by
    /// `, ` (`[batch, 8]`), however the contract spaced them.
    pub fn shape_text(&self) -> String {
        let sizes: Vec<&str> = self
            .head
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .map(str::trim)
            .filter(|dim| !dim.is_empty())
            .collect();
        format!("[{}]", sizes.join(", "))
    }

    /// The first argument, for one-argument heads such as `List<T>`.
    pub fn arg(&self, index: usize) -> &TypeName {
        &self.args[index]
    }
}

impl std::fmt::Display for TypeName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.head)?;
        if !self.args.is_empty() {
            f.write_str("<")?;
            for (index, argument) in self.args.iter().enumerate() {
                if index > 0 { f.write_str(", ")?; }
                write!(f, "{argument}")?;
            }
            f.write_str(">")?;
        }
        Ok(())
    }
}

/// Parse one type name from the start of `text`; return it and the rest.
/// A tensor's shape, `[batch, 8]`, is one argument whose head is the
/// whole bracketed text, so the comma inside it does not split the type.
fn parse_at(text: &str) -> (TypeName, &str) {
    let text = text.trim_start();
    if text.starts_with('[') {
        let end = text.find(']').map_or(text.len(), |close| close + 1);
        return (TypeName { head: text[..end].to_string(), args: Vec::new() }, &text[end..]);
    }
    let end = text.find(['<', ',', '>']).unwrap_or(text.len());
    let head = text[..end].trim().to_string();
    let mut rest = &text[end..];
    let mut args = Vec::new();
    if let Some(after_open) = rest.strip_prefix('<') {
        rest = after_open;
        loop {
            let (arg, after) = parse_at(rest);
            args.push(arg);
            let after = after.trim_start();
            if let Some(next) = after.strip_prefix(',') {
                rest = next;
            } else {
                rest = after.strip_prefix('>').unwrap_or(after);
                break;
            }
        }
    }
    (TypeName { head, args }, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(head: &str) -> TypeName {
        TypeName { head: head.into(), args: vec![] }
    }

    #[test]
    fn nested_arguments_with_commas_parse_as_a_tree() {
        let parsed = TypeName::parse("Map<String, Result<Int, List<Line>>>");
        assert_eq!(
            parsed,
            TypeName {
                head: "Map".into(),
                args: vec![
                    named("String"),
                    TypeName {
                        head: "Result".into(),
                        args: vec![named("Int"), TypeName { head: "List".into(), args: vec![named("Line")] }],
                    },
                ],
            }
        );
        assert_eq!(TypeName::parse("Answer"), named("Answer"));
    }

    /// A tensor's shape is one argument, and the name prints back as the
    /// contract wrote it.
    #[test]
    fn a_tensor_shape_is_one_argument() {
        let parsed = TypeName::parse("List<Tensor<Float32, [batch, 8]>>");
        assert_eq!(
            parsed,
            TypeName {
                head: "List".into(),
                args: vec![TypeName { head: "Tensor".into(), args: vec![named("Float32"), named("[batch, 8]")] }],
            }
        );
        assert_eq!(parsed.to_string(), "List<Tensor<Float32, [batch, 8]>>");
        assert_eq!(TypeName::parse("Map<String, Tensor<Int64, [n]>>").arg(1).arg(1), &named("[n]"));
    }
}
