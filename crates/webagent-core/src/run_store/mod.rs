//! Run-Persistenz.

mod handoff;
mod meta;
mod store;

#[cfg(test)]
mod tests;

pub use handoff::{
    CrossBrainHandoffEnvelope, CROSS_BRAIN_HANDOFF_KIND, CROSS_BRAIN_HANDOFF_MAX_CONTEXT_CHARS,
    CROSS_BRAIN_HANDOFF_VERSION,
};
pub use meta::{stale_status, stale_status_for, RecoveryReceipt, RunMeta};
pub use store::RunStore;
