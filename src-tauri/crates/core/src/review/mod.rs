//! Review engine: parses untrusted AI output, validates it against the diff, deduplicates and
//! aggregates findings (including multi-agent runs). Platform-independent.

pub mod aggregate;
pub mod effort;
pub mod engine;
pub mod output;
pub mod validate;
