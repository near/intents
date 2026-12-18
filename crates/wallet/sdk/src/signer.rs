use std::{
    error::Error as StdError,
    fmt::{Debug, Display},
    marker::PhantomData,
    sync::Arc,
};

use async_trait::async_trait;
use defuse_wallet::{Commitment, OnchainMessage, SignatureScheme, offchain::OffchainMessage};
use impl_tools::autoimpl;

/// A [`SignatureScheme`]-specific proof for a signed [on-chain](OnchainMessage) or
/// [off-chain](OffchainMessage) message.
pub type Proof = Vec<u8>;

/// Signs [`OnchainMessage`] and [`OffchainMessage`] according to a [`SignatureScheme`].
///
/// For usage, see [`Wallet`](crate::Wallet).
#[trait_variant::make(Send)]
#[autoimpl(for<T: ?Sized + trait> &T, &mut T, Box<T>, Arc<T>)]
pub trait WalletSigner<S: SignatureScheme>: Sync {
    /// Signature error
    type Error: Debug + Display;

    /// Return the commitment used to derive the wallet address.
    ///
    /// Both verification methods of [`SignatureScheme`] must return `Some` of this value for proofs
    /// produced by this signer.
    fn commitment(&self) -> Commitment;

    /// Sign [`OnchainMessage`] according to [`SignatureScheme`] and return a proof ready to be
    /// submitted to [`w_execute_signed(msg, proof)`](defuse_wallet::contract::Wallet::w_execute_signed)
    /// contract method or as an [External Contract Call](https://github.com/near/NEPs/blob/master/neps/nep-0667.md).
    async fn sign_onchain_msg(&self, msg: &OnchainMessage) -> Result<Proof, Self::Error>;

    /// Sign [`OffchainMessage`] according to [`SignatureScheme`] and return a
    /// [proof](field@defuse_wallet::WalletAuthorization::Signature::proof).
    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> Result<Proof, Self::Error>;
}

#[allow(clippy::redundant_pub_crate)]
#[async_trait]
pub(crate) trait DynWalletSigner: Send + Sync {
    async fn sign_onchain_msg(&self, msg: &OnchainMessage) -> anyhow::Result<Proof>;
    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> anyhow::Result<Proof>;
}

#[allow(clippy::redundant_pub_crate)]
pub(crate) struct SchemaWalletSigner<SS: SignatureScheme, S: WalletSigner<SS>> {
    signer: S,
    _schema: PhantomData<fn() -> SS>,
}

impl<SS, S> SchemaWalletSigner<SS, S>
where
    SS: SignatureScheme,
    S: WalletSigner<SS>,
{
    #[inline]
    pub const fn new(signer: S) -> Self {
        Self {
            signer,
            _schema: PhantomData,
        }
    }
}

#[async_trait]
impl<SS, S> DynWalletSigner for SchemaWalletSigner<SS, S>
where
    SS: SignatureScheme,
    S: WalletSigner<SS>,
    S::Error: StdError + Send + Sync + 'static,
{
    async fn sign_onchain_msg(&self, msg: &OnchainMessage) -> anyhow::Result<Proof> {
        self.signer.sign_onchain_msg(msg).await.map_err(Into::into)
    }

    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> anyhow::Result<Proof> {
        self.signer.sign_offchain_msg(msg).await.map_err(Into::into)
    }
}
