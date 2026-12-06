//! WebAgent benchmark / measurement library (T-1048).
//!
//! Extracted from the root crate. Root re-exports these modules so existing
//! `crate::<module>` paths keep working.

pub mod benchmark;
pub mod design_vote;
pub mod git_ops;
pub mod knockout;
pub mod round_tally;
pub mod runs_report;
pub mod self_research;
pub mod target_check;
