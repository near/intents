//! Cryptographic primitives

mod curve;
pub use self::curve::*;

#[cfg(feature = "ed25519")]
pub mod ed25519;
#[cfg(feature = "ml-dsa")]
pub mod ml_dsa;
#[cfg(feature = "p256")]
pub mod p256;
#[cfg(feature = "secp256k1")]
pub mod secp256k1;

#[cfg(feature = "fmt")]
pub mod fmt;

#[cfg(feature = "signing")]
mod signer;
#[cfg(feature = "signing")]
pub use self::signer::*;
