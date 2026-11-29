//! A GGUF file's chat template (`tokenizer.chat_template`), the Jinja text
//! a model was trained to read a conversation in. A prompt is given to the
//! model as one user message inside it, ready for the answer.

use super::vocab::Vocab;
use minijinja::{context, Environment, Error, ErrorKind};

#[derive(Debug)]
pub(super) struct ChatTemplate {
    environment: Environment<'static>,
    bos_token: String,
    eos_token: String,
}

const NAME: &str = "chat_template";

impl ChatTemplate {
    /// Compile `source`, and render it once, so a template that cannot be
    /// used is refused when the model is imported, not on its first prompt.
    pub(super) fn new(source: &str, vocab: &Vocab) -> Result<Self, String> {
        let mut environment = Environment::new();
        environment.set_unknown_method_callback(minijinja_contrib::pycompat::unknown_method_callback);
        // Templates call `raise_exception` to refuse a conversation they
        // cannot read; it fails the render with the template's message.
        environment.add_function("raise_exception", |message: String| -> Result<String, Error> {
            Err(Error::new(ErrorKind::InvalidOperation, message))
        });
        environment
            .add_template_owned(NAME, source.to_string())
            .map_err(|error| format!("its chat template cannot be read: {error}"))?;
        let template = ChatTemplate {
            environment,
            bos_token: vocab.named_bos_text().unwrap_or_default().to_string(),
            eos_token: vocab.named_eos_text().unwrap_or_default().to_string(),
        };
        template.render_user("ping").map_err(|error| format!("its chat template cannot be used: {error}"))?;
        Ok(template)
    }

    pub(super) fn render_user(&self, prompt: &str) -> Result<String, String> {
        self.render(&[("user", prompt)])
    }

    /// A conversation, each message `(role, content)`, ready for the
    /// assistant's answer.
    pub(super) fn render(&self, messages: &[(&str, &str)]) -> Result<String, String> {
        let template = self.environment.get_template(NAME).map_err(|error| error.to_string())?;
        let messages: Vec<_> = messages.iter().map(|&(role, content)| context! { role => role, content => content }).collect();
        template
            .render(context! {
                messages => messages,
                add_generation_prompt => true,
                bos_token => self.bos_token.as_str(),
                eos_token => self.eos_token.as_str(),
            })
            .map_err(|error| error.to_string())
    }
}
