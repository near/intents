#[cfg(feature = "near-kit")]
pub mod client;
#[cfg(feature = "near-contract")]
pub mod contract;
mod error;
mod events;
mod state;

pub use self::{error::*, events::*, state::*};

/// The approved code hash and download URL read from the same contract state.
#[cfg_attr(
    feature = "serde",
    ::cfg_eval::cfg_eval,
    ::serde_with::serde_as,
    derive(::serde::Serialize, ::serde::Deserialize),
    cfg_attr(feature = "schemars-v0_8", derive(::schemars::JsonSchema))
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeMetadata {
    /// The approved SHA-256 digest of the code binary.
    #[cfg_attr(feature = "serde", serde_as(as = "::serde_with::hex::Hex"))]
    pub code_hash: [u8; 32],
    pub code_url: String,
}
