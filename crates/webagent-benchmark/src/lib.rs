//! WebAgent benchmark / measurement library (T-1048).
//!
//! Workspace member skeleton. Module moves land in follow-up commits on this
//! branch; the root crate will re-export them so `crate::<module>` paths keep
//! working.

/// Sentinel so the empty member links in CI before modules move.
pub fn workspace_member_present() -> bool {
    true
}
