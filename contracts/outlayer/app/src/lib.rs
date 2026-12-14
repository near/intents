#[cfg(feature = "near-kit")]
pub mod client;
#[cfg(feature = "near-contract")]
pub mod contract;
mod error;
mod events;
#[cfg(feature = "serde")]
mod metadata;
mod state;

#[cfg(feature = "serde")]
pub use self::metadata::CodeMetadata;
pub use self::{error::*, events::*, state::*};
