use crate::{DimensionValue, ModelDecl};

impl ModelDecl {
    /// Callable member names and their source signatures, in diagnostic order.
    pub fn declared_methods(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        [
            ("embeds", "embed", "embed(text)"),
            ("transcribes", "transcribe", "transcribe(audio)"),
            ("speaks", "speak", "speak(text)"),
            ("draws", "draw", "draw(prompt)"),
        ]
        .into_iter()
        .filter(|(field, _, _)| {
            self.fields.iter().any(|f| {
                f.name.name == *field
                    && (*field != "transcribes" || matches!(f.value, DimensionValue::Bool(true)))
            })
        })
        .map(|(_, method, signature)| (method, signature))
    }
}
