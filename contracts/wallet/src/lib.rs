#![doc = include_str!("../README.md")]

#[cfg(feature = "near-contract")]
pub mod contract;
mod error;
pub mod events;
mod message;
mod nonces;
mod request;
pub mod schema;
#[cfg(feature = "signer")]
pub mod signer;
mod state;
pub use self::{error::*, message::*, nonces::*, request::*, schema::SignatureSchema, state::*};

#[doc(inline)]
pub use defuse_nep641 as offchain;
pub use defuse_time::Timestamp;
pub use near_account_id::{AccountId, AccountIdRef};

// re-export for `wallet!` macro
#[cfg(feature = "near-contract")]
#[doc(hidden)]
pub use near_sdk;
