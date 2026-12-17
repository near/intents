use defuse_crypto::{Curve, Signer};
use defuse_wallet::{Commitment, RequestMessage, offchain::OffchainMessage};
use defuse_wallet_sdk::{Proof, WalletSigner};
use defuse_webauthn::{UserVerification, mock::MockWebauthnSigner};
use impl_tools::autoimpl;
use near_digest::sha3::Sha3_256;

use crate::{WalletWebauthn, WalletWebauthnAlgorithm, WalletWebauthnProof};

/// Mock [`WalletSigner`] for [`WalletWebauthn`] signature schema
#[autoimpl(Debug, Clone where S: trait)]
pub struct MockWalletWebauthnSigner<
    A: WalletWebauthnAlgorithm,
    UV: UserVerification,
    S: Signer<A::Curve>,
>(MockWebauthnSigner<A, UV, S>);

impl<A, UV, S> MockWalletWebauthnSigner<A, UV, S>
where
    A: WalletWebauthnAlgorithm,
    UV: UserVerification,
    S: Signer<A::Curve>,
{
    #[inline]
    pub fn new(signer: S) -> Self {
        Self(MockWebauthnSigner::new(signer))
    }

    #[inline]
    pub const fn signer(&self) -> &S {
        self.0.signer()
    }

    async fn sign_hash(&self, hash: &[u8; 32]) -> Result<Proof, S::Error>
    where
        A::PublicKey: From<<A::Curve as Curve>::PublicKey>,
        A::Signature: From<<A::Curve as Curve>::Signature>,
    {
        let (assertion, signature) = self.0.sign(hash).await?;

        Ok(borsh::to_vec(&WalletWebauthnProof::<A> {
            assertion,
            public_key: self.0.signer().public_key().into(),
            signature: signature.into(),
        })
        .expect("JSON: failed to serialize"))
    }
}

impl<A, UV, S> WalletSigner<WalletWebauthn<A, UV>> for MockWalletWebauthnSigner<A, UV, S>
where
    A: WalletWebauthnAlgorithm,
    UV: UserVerification,
    A::PublicKey: From<<A::Curve as Curve>::PublicKey>,
    A::Signature: From<<A::Curve as Curve>::Signature>,
    S: Signer<A::Curve>,
{
    type Error = S::Error;

    #[inline]
    fn commitment(&self) -> Commitment {
        Commitment::digest_borsh::<Sha3_256>(A::PublicKey::from(self.signer().public_key()))
            .expect("borsh: failed to serialize")
    }

    async fn sign_request_msg(&self, msg: &RequestMessage) -> Result<Proof, Self::Error> {
        self.sign_hash(&msg.hash()).await
    }

    async fn sign_offchain_msg(&self, msg: &OffchainMessage) -> Result<Proof, Self::Error> {
        self.sign_hash(&msg.hash()).await
    }
}
