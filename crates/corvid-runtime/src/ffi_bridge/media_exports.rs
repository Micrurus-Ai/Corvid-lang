//! Hosted speech and images from native code (native local models NL-3c):
//! `voice.speak(text)` and `artist.draw(prompt)` on a model the program
//! declares. Each runs the runtime's own call, `Runtime::speak` or
//! `Runtime::draw`, as the interpreter does, so the provider request, the
//! trace, replay and the budget are one implementation. The answer is
//! `Bytes`, which native code holds as its canonical base64url text.

#![deny(clippy::undocumented_unsafe_blocks)]

use crate::abi::CorvidString;

/// Run `call` on the bridge's runtime within any `try ... timeout`
/// deadline; its bytes as a native `Bytes`, or the program stopped with
/// the interpreter's message.
fn bytes_from<F>(call: impl FnOnce(std::sync::Arc<crate::Runtime>) -> F) -> CorvidString
where
    F: std::future::Future<Output = Result<Vec<u8>, crate::RuntimeError>> + 'static,
{
    let state = super::state::bridge();
    let answered = super::outage::within_deadline(&state.tokio_handle(), call(state.corvid_runtime()));
    match answered {
        Ok(bytes) => super::bytes::text_of(&corvid_crypto::Bytes::new(&bytes)),
        // Inside a library a hoisted call's failure returns to the host
        // with empty bytes nobody reads.
        Err(error) => super::outage::held_or_trap(&error),
    }
}

/// `voice.speak(text)`: the recording as native `Bytes`.
///
/// # Safety
/// Both must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_speak(model: CorvidString, text: CorvidString) -> CorvidString {
    // SAFETY: the caller promises both are live Corvid strings.
    let model = unsafe { model.as_str() }.to_string();
    // SAFETY: as above.
    let text = unsafe { text.as_str() }.to_string();
    bytes_from(move |runtime| async move { runtime.speak(&model, &text).await })
}

/// `artist.draw(prompt)`: the image as native `Bytes`.
///
/// # Safety
/// Both must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_draw(model: CorvidString, prompt: CorvidString) -> CorvidString {
    // SAFETY: the caller promises both are live Corvid strings.
    let model = unsafe { model.as_str() }.to_string();
    // SAFETY: as above.
    let prompt = unsafe { prompt.as_str() }.to_string();
    bytes_from(move |runtime| async move { runtime.draw(&model, &prompt).await })
}
