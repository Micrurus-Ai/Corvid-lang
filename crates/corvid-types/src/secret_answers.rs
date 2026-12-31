//! Which tools answer with a `Secret`, and what a program writes instead of
//! declaring one of its own that does.

use crate::types::Type;

/// What to write instead of a tool that answers with a secret.
pub(crate) const WRITE_INSTEAD: &str =
    "read the secret with `secret(name)` from std/secrets, or take it as a `Secret` parameter; a tool can use a secret and answer what it proves, such as a `Bool`";

/// Whether the runtime itself makes the answer of the tool `name`:
/// `secret(name)` of std/secrets reads the environment, and
/// `random_token(bytes)` of std/crypto draws one. Every other tool's answer
/// arrives as JSON, which has no secret. The runtime decides by this too, so
/// the checker allows exactly the tools the runtime can answer for.
pub fn runtime_answers_a_secret(name: &str) -> bool {
    answer_of(name).is_some()
}

/// Whether the runtime can answer the tool `name` with a `return_ty`. A
/// program that declares `tool secret(name: String) -> Login` gets no
/// `Login`: the runtime answers only the type std declares.
pub(crate) fn runtime_answers_with(name: &str, return_ty: &Type) -> bool {
    answer_of(name).is_some_and(|answer| answer == *return_ty)
}

fn answer_of(name: &str) -> Option<Type> {
    match name {
        "secret" => Some(Type::Result(Box::new(Type::Secret), Box::new(Type::String))),
        "random_token" => Some(Type::Secret),
        _ => None,
    }
}
