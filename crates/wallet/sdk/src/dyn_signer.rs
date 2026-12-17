use std::{error::Error as StdError, marker::PhantomData};

use async_trait::async_trait;
use defuse_wallet::{
    RequestMessage, SignatureSchema,
    offchain::OffchainMessage,
    signer::{Proof, WalletSigner},
};

#[allow(clippy::redundant_pub_crate)]
#[async_trait]
pub(crate) trait DynWalletSigner: Send + Sync {
    async fn sign_request_msg(&self, msg: &RequestMessage) -> anyhow::Result<Proof>;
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
    async fn sign_request_msg(&self, msg: &RequestMessage) -> anyhow::Result<Proof> {
        self.signer.sign_request_msg(msg).await.map_err(Into::into)
    }

    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> anyhow::Result<Proof> {
        self.signer.sign_offchain_msg(msg).await.map_err(Into::into)
    }
}
