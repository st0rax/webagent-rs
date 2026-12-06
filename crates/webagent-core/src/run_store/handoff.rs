//! Cross-Brain-Handoff-Vertrag.

use serde::{Deserialize, Serialize};

pub const CROSS_BRAIN_HANDOFF_KIND: &str = "cross_brain_session_handoff";
pub const CROSS_BRAIN_HANDOFF_VERSION: u32 = 1;
pub const CROSS_BRAIN_HANDOFF_MAX_CONTEXT_CHARS: usize = 4_000;
const CROSS_BRAIN_HANDOFF_MAX_ID_CHARS: usize = 160;
const CROSS_BRAIN_HANDOFF_MAX_BRAIN_CHARS: usize = 80;
const CROSS_BRAIN_HANDOFF_MAX_ATTEMPT: u32 = 64;

/// Bounded, textual metadata passed between two different brains.
///
/// Deliberately has no `conversation_ref`: a cross-brain target gets a new run
/// and a new provider conversation. Unknown serialized fields are rejected so
/// a caller cannot smuggle a foreign session reference through this contract.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CrossBrainHandoffEnvelope {
    pub(crate) kind: String,
    pub(crate) version: u32,
    pub(crate) source_run_id: String,
    pub(crate) source_brain_id: String,
    pub(crate) target_brain_id: String,
    pub(crate) attempt: u32,
    pub(crate) context: String,
}

impl CrossBrainHandoffEnvelope {
    pub fn new(
        source_run_id: &str,
        source_brain_id: &str,
        target_brain_id: &str,
        attempt: u32,
        context: &str,
    ) -> Result<Self, String> {
        let envelope = Self {
            kind: CROSS_BRAIN_HANDOFF_KIND.to_string(),
            version: CROSS_BRAIN_HANDOFF_VERSION,
            source_run_id: source_run_id.trim().to_string(),
            source_brain_id: source_brain_id.trim().to_string(),
            target_brain_id: target_brain_id.trim().to_string(),
            attempt,
            context: context.trim().to_string(),
        };
        envelope.validate()?;
        Ok(envelope)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.kind != CROSS_BRAIN_HANDOFF_KIND {
            return Err(format!("Unbekannte Handoff-Art {:?}", self.kind));
        }
        if self.version != CROSS_BRAIN_HANDOFF_VERSION {
            return Err(format!(
                "Nicht unterstuetzte Handoff-Version {}",
                self.version
            ));
        }
        validate_bounded_field(
            "source_run_id",
            &self.source_run_id,
            CROSS_BRAIN_HANDOFF_MAX_ID_CHARS,
        )?;
        validate_bounded_field(
            "source_brain_id",
            &self.source_brain_id,
            CROSS_BRAIN_HANDOFF_MAX_BRAIN_CHARS,
        )?;
        validate_bounded_field(
            "target_brain_id",
            &self.target_brain_id,
            CROSS_BRAIN_HANDOFF_MAX_BRAIN_CHARS,
        )?;
        if self.source_brain_id == self.target_brain_id {
            return Err("Cross-Brain-Handoff erfordert verschiedene Brains".to_string());
        }
        if !(1..=CROSS_BRAIN_HANDOFF_MAX_ATTEMPT).contains(&self.attempt) {
            return Err(format!(
                "Handoff-attempt muss zwischen 1 und {CROSS_BRAIN_HANDOFF_MAX_ATTEMPT} liegen"
            ));
        }
        validate_bounded_field(
            "context",
            &self.context,
            CROSS_BRAIN_HANDOFF_MAX_CONTEXT_CHARS,
        )
    }

    pub fn source_run_id(&self) -> &str {
        &self.source_run_id
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn source_brain_id(&self) -> &str {
        &self.source_brain_id
    }

    pub fn target_brain_id(&self) -> &str {
        &self.target_brain_id
    }

    pub fn attempt(&self) -> u32 {
        self.attempt
    }

    pub fn context(&self) -> &str {
        &self.context
    }
}

fn validate_bounded_field(name: &str, value: &str, max_chars: usize) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("Handoff-Feld {name} darf nicht leer sein"));
    }
    let chars = value.chars().count();
    if chars > max_chars {
        return Err(format!(
            "Handoff-Feld {name} ist mit {chars} Zeichen groesser als das Limit {max_chars}"
        ));
    }
    Ok(())
}
