//! Which compiled agent a traced step ran in (native agent nesting NN-1).
//!
//! A compiled agent calls [`corvid_agent_enter`] when it begins and
//! [`corvid_agent_leave`] on every way out, so a native run nests its steps
//! under the agents that took them, as an interpreted run does
//! (`crate::agent_frames`); the frames do nothing when the run records no
//! trace. Both also count how deep the program's calls nest, on every run
//! (`super::call_depth`).
//! A parallel arm keeps its own frames (NN-2), put in place by the arm
//! scheduler.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::state::bridge_if_initialized;

/// Whether the run going on now records a trace, asked without a lock or
/// a counted clone, since every agent call asks.
fn recording() -> bool {
    bridge_if_initialized()
        .is_some_and(|bridge| bridge.with_corvid_runtime(|runtime| runtime.tracer().is_enabled()))
}

/// The tracer of the run recording now, if it records one.
fn recording_tracer() -> Option<crate::tracing::Tracer> {
    if !recording() {
        return None;
    }
    let tracer = bridge_if_initialized()?.corvid_runtime().tracer().clone();
    tracer.is_enabled().then_some(tracer)
}

/// A compiled agent named `agent` begins.
///
/// # Safety
/// `agent` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_agent_enter(agent: crate::abi::CorvidString) {
    super::call_depth::enter();
    if recording() {
        // SAFETY: the caller promises `agent` is a live Corvid string.
        crate::agent_frames::native_enter(unsafe { agent.as_str() });
    }
}

/// The compiled agent that began last ends: with an error when an outage
/// is unwinding out of it, as an interpreted agent's error is.
#[no_mangle]
pub extern "C" fn corvid_agent_leave() {
    super::call_depth::leave();
    if let Some(tracer) = recording_tracer() {
        let ok = super::outage::corvid_outage_pending() == 0;
        crate::agent_frames::native_leave(&tracer, ok);
    }
}
