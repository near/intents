#![doc = include_str!("../README.md")]

mod commitment;
#[cfg(feature = "near-contract")]
pub mod contract;
mod error;
pub mod events;
mod message;
mod nonces;
mod request;
mod schema;
mod state;
// TODO: pub modules?
pub use self::{commitment::*, error::*, message::*, nonces::*, request::*, schema::*, state::*};

#[doc(inline)]
pub use defuse_nep641 as offchain;
pub use defuse_time::Timestamp;
pub use near_account_id::{AccountId, AccountIdRef};

// re-export for `wallet!` macro
#[cfg(feature = "near-contract")]
#[doc(hidden)]
pub use near_sdk;
