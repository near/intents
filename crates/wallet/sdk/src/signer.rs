use std::{
    error::Error as StdError,
    fmt::{Debug, Display},
    marker::PhantomData,
    sync::Arc,
};

use async_trait::async_trait;
use defuse_wallet::{RequestMessage, SignatureSchema, offchain::OffchainMessage};
use impl_tools::autoimpl;

/// A proof for [`w_execute_signed(msg, proof)`](defuse_wallet::contract::Wallet::w_execute_signed)
pub type Proof = String;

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

    // TODO: proof is bytes
    /// Sign [`RequestMessage`] according to [`SignatureSchema`]
    /// and return a proof serialized to string ready to be submitted to
    /// [`w_execute_signed(msg, proof)`](defuse_wallet::contract::Wallet::w_execute_signed) contract method
    async fn sign_request_msg(&self, msg: &RequestMessage) -> Result<Vec<u8>, Self::Error>;

    /// Sign [`OffchainMessage`] according to [`SignatureSchema`] and return a [proof](field@defuse_wallet::WalletAuthorization::Signature::proof).
    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> Result<Proof, Self::Error>;
}

#[allow(clippy::redundant_pub_crate)]
#[async_trait]
pub(crate) trait DynWalletSigner: Send + Sync {
    async fn sign_request_msg(&self, msg: &RequestMessage) -> anyhow::Result<Vec<u8>>;
    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> anyhow::Result<Proof>;
}

#[allow(clippy::redundant_pub_crate)]
pub(crate) struct SchemaWalletSigner<SS: SignatureSchema, S: WalletSigner<SS>> {
    signer: S,
    _schema: PhantomData<fn() -> SS>,
}

impl<SS, S> SchemaWalletSigner<SS, S>
where
    SS: SignatureSchema,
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
    SS: SignatureSchema,
    S: WalletSigner<SS>,
    S::Error: StdError + Send + Sync + 'static,
{
    async fn sign_request_msg(&self, msg: &RequestMessage) -> anyhow::Result<Vec<u8>> {
        self.signer.sign_request_msg(msg).await.map_err(Into::into)
    }

    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> anyhow::Result<Proof> {
        self.signer.sign_offchain_msg(msg).await.map_err(Into::into)
    }
}
