use defuse_crypto::{
    Signer,
    ed25519::{Ed25519, ed25519_dalek},
};
use defuse_wallet::Commitment;
use defuse_wallet_sdk::{Proof, RequestMessage, WalletSigner};

use crate::{Ed25519Proof, WalletEd25519};

/// Signer wrapper for [`WalletEd25519`] signature schema.
///
/// # Examples
///
/// ```rust
/// # use defuse_wallet_ed25519::crypto::ed25519::ed25519_dalek;
/// use defuse_wallet_ed25519::{WalletEd25519, WalletEd25519Signer};
/// use defuse_wallet_sdk::{Request, SignatureSchema, Wallet, WalletSigner};
/// # use defuse_wallet_sdk::GlobalContractId;
/// # use hex_literal::hex;
/// use rand::{rand_core::UnwrapErr, rngs::SysRng};
/// # const GLOBAL_CONTRACT_ID: GlobalContractId = GlobalContractId::CodeHash(
/// #     hex!("0000000000000000000000000000000000000000000000000000000000000000"),
/// # );
///
/// # tokio_test::block_on(async {
/// let signer = WalletEd25519Signer(ed25519_dalek::SigningKey::generate(&mut UnwrapErr(SysRng)));
/// let wallet = Wallet::new(GLOBAL_CONTRACT_ID, signer.clone());
///
/// let signed = wallet.sign(Request::new()).await?;
///
/// assert_eq!(
///     WalletEd25519::verify_request_msg(&signed.msg, &signed.proof),
///     Some(signer.commitment()),
/// );
/// # Ok::<_, Box<dyn core::error::Error>>(()) }).unwrap();
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, derive_more::From, derive_more::AsRef)]
pub struct WalletEd25519Signer<S>(pub S);

impl<S> WalletEd25519Signer<S>
where
    S: Signer<Ed25519>,
{
    async fn sign_hash(&self, hash: &[u8; 32]) -> Result<Proof, S::Error> {
        Ok(borsh::to_vec(&Ed25519Proof {
            public_key: self.0.public_key().into(),
            signature: self.0.sign(hash).await?.into(),
        })
        .expect("borsh: failed to serialize"))
    }
}

impl<S> WalletSigner<WalletEd25519> for WalletEd25519Signer<S>
where
    S: Signer<Ed25519>,
{
    type Error = S::Error;

    #[inline]
    fn commitment(&self) -> Commitment {
        WalletEd25519::commit_to(&self.0.public_key().into())
    }

    async fn sign_request_msg(&self, msg: &RequestMessage) -> Result<Proof, Self::Error> {
        self.sign_hash(&msg.hash()).await
    }

    async fn sign_offchain_msg(
        &self,
        msg: &defuse_wallet::offchain::OffchainMessage,
    ) -> Result<Proof, Self::Error> {
        self.sign_hash(&msg.hash()).await
    }
}

impl WalletSigner<WalletEd25519> for ed25519_dalek::SigningKey {
    type Error = <Self as Signer<Ed25519>>::Error;

    #[inline]
    fn commitment(&self) -> Commitment {
        WalletEd25519Signer(self).commitment()
    }

    async fn sign_request_msg(&self, msg: &RequestMessage) -> Result<Proof, Self::Error> {
        WalletEd25519Signer(self).sign_request_msg(msg).await
    }

    async fn sign_offchain_msg(
        &self,
        msg: &defuse_wallet::offchain::OffchainMessage,
    ) -> Result<Proof, Self::Error> {
        WalletEd25519Signer(self).sign_offchain_msg(msg).await
    }
}

#[cfg(test)]
mod tests {
    use defuse_crypto::ed25519::ed25519_dalek;
    use defuse_wallet::{
        AccountId, DEFAULT_TIMEOUT, Request, SignatureSchema, Timestamp, offchain::OffchainMessage,
    };
    use defuse_wallet_sdk::MAINNET;
    use rand::{rand_core::UnwrapErr, rngs::SysRng};

    use super::*;

    #[tokio::test]
    async fn verify_request() {
        let signer =
            WalletEd25519Signer(ed25519_dalek::SigningKey::generate(&mut UnwrapErr(SysRng)));

        let msg = RequestMessage {
            pay_for_gas: false,
            chain_id: MAINNET.to_string(),
            signer_id: "signer.near".parse().unwrap(),
            nonce: 0,
            created_at: Timestamp::now(),
            timeout: DEFAULT_TIMEOUT,
            request: Request::new(),
        };

        let proof = signer.sign_request_msg(&msg).await.unwrap();
        assert_eq!(
            WalletEd25519::verify_request_msg(&msg, &proof),
            Some(signer.commitment()),
        );
    }

    #[tokio::test]
    async fn verify_offchain() {
        let signer = WalletEd25519Signer(ed25519_dalek::SigningKey::from_bytes(&[1; 32]));
        let msg = OffchainMessage::new("signer.near".parse::<AccountId>().unwrap(), "payload");
        let proof = signer.sign_offchain_msg(&msg).await.unwrap();
        assert_eq!(
            WalletEd25519::verify_offchain_msg(&msg, &proof),
            Some(signer.commitment()),
        );
    }
}
