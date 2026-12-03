//! Which compiled agent a traced step ran in (native agent nesting NN-1).
//!
//! A compiled agent calls [`corvid_agent_enter`] when it begins and
//! [`corvid_agent_leave`] on every way out, so a native run nests its steps
//! under the agents that took them, as an interpreted run does
//! (`crate::agent_frames`). Both do nothing when the run records no trace,
//! and inside a parallel arm, whose agents keep no frames yet (NN-2).

use super::state::{bridge_if_initialized, in_arm};

/// The tracer of the run recording now, if it records one outside an arm.
fn recording_tracer() -> Option<crate::tracing::Tracer> {
    let bridge = bridge_if_initialized()?;
    if in_arm() {
        return None;
    }
    let tracer = bridge.corvid_runtime().tracer().clone();
    tracer.is_enabled().then_some(tracer)
}

/// A compiled agent named `agent` begins.
///
/// # Safety
/// `agent` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_agent_enter(agent: crate::abi::CorvidString) {
    if recording_tracer().is_some() {
        crate::agent_frames::native_enter(unsafe { agent.as_str() });
    }
}

/// The compiled agent that began last ends: with an error when an outage
/// is unwinding out of it, as an interpreted agent's error is.
#[no_mangle]
pub extern "C" fn corvid_agent_leave() {
    if let Some(tracer) = recording_tracer() {
        let ok = super::outage::corvid_outage_pending() == 0;
        crate::agent_frames::native_leave(&tracer, ok);
    }
}
