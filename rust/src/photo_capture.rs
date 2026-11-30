//! Native hooks forward verified shutter, render and save events to the safe
//! state machine in `capture::lifecycle`.
mod native;
mod readback;

pub(crate) use native::{exit, install, prepare, preview_tick};
