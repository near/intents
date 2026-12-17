#[cfg(all(feature = "borsh", feature = "digest"))]
pub mod hash_pk;

use std::{
    fmt::{Debug, Display},
    sync::Arc,
};

use defuse_nep641::OffchainMessage;
use impl_tools::autoimpl;

use crate::{RequestMessage, SignatureSchema};

/// A proof for [`w_execute_signed(msg, proof)`](defuse_wallet::contract::Wallet::w_execute_signed)
pub type Proof = Vec<u8>;

/// A signer that can sign [`RequestMessage`] according to specific
/// [`SignatureSchema`].
///
/// For usage, see [`Wallet`](crate::Wallet).
#[trait_variant::make(Send)]
#[autoimpl(for<T: ?Sized + trait> &T, &mut T, Box<T>, Arc<T>)]
pub trait WalletSigner<S: SignatureSchema>: Sync {
    /// Signature error
    type Error: Debug + Display;

    /// Returns public key of the signer.
    fn public_key(&self) -> S::PublicKey;

    /// Sign [`RequestMessage`] according to [`SignatureSchema`] and return a proof ready to be
    /// submitted to [`w_execute_signed(msg, proof)`](defuse_wallet::contract::Wallet::w_execute_signed)
    /// contract method.
    async fn sign_request_msg(&self, msg: &RequestMessage) -> Result<Proof, Self::Error>;

    /// Sign [`OffchainMessage`] according to [`SignatureSchema`] and return a
    /// [proof](field@defuse_wallet::WalletAuthorization::Signature::proof).
    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> Result<Proof, Self::Error>;
}
