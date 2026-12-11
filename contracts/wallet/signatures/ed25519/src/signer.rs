use defuse_crypto::{
    Signer,
    ed25519::{Ed25519, Ed25519PublicKey, Ed25519Signature, ed25519_dalek},
};
use defuse_wallet_sdk::{Proof, RequestMessage, WalletSigner};

use crate::WalletEd25519;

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
/// let (msg, proof) = wallet.sign(Request::new()).await?;
///
/// assert!(
///     WalletEd25519::verify_request_msg(&signer.public_key(), &msg, &proof),
///     "signer produced invalid signature",
/// );
/// # Ok::<_, Box<dyn core::error::Error>>(()) }).unwrap();
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, derive_more::From, derive_more::AsRef)]
pub struct WalletEd25519Signer<S>(pub S);

impl<S> WalletEd25519Signer<S>
where
    S: Signer<Ed25519>,
{
    async fn sign_hash(&self, hash: &[u8; 32]) -> Result<Ed25519Signature, S::Error> {
        let sig = self.0.sign(hash).await?;

        Ok(Ed25519Signature::from(sig))
    }
}

impl<S> WalletSigner<WalletEd25519> for WalletEd25519Signer<S>
where
    S: Signer<Ed25519>,
{
    type Error = S::Error;

    #[inline]
    fn public_key(&self) -> Ed25519PublicKey {
        self.0.public_key().into()
    }

    async fn sign_request_msg(&self, msg: &RequestMessage) -> Result<Vec<u8>, Self::Error> {
        self.sign_hash(&msg.hash()).await.map(Into::into)
    }

    async fn sign_offchain_msg(
        &self,
        msg: &defuse_wallet::offchain::OffchainMessage,
    ) -> Result<Proof, Self::Error> {
        self.sign_hash(&msg.hash()).await.map(|p| p.to_string())
    }
}

impl WalletSigner<WalletEd25519> for ed25519_dalek::SigningKey {
    type Error = <Self as Signer<Ed25519>>::Error;

    #[inline]
    fn public_key(&self) -> Ed25519PublicKey {
        WalletEd25519Signer(self).public_key()
    }

    async fn sign_request_msg(&self, msg: &RequestMessage) -> Result<Vec<u8>, Self::Error> {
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
    use defuse_wallet::{DEFAULT_TIMEOUT, Request, SignatureSchema, Timestamp};
    use defuse_wallet_sdk::MAINNET;
    use rand::{rand_core::UnwrapErr, rngs::SysRng};

    use super::*;

    #[tokio::test]
    async fn sign_verify_ok() {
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

        let proof = WalletSigner::<WalletEd25519>::sign_request_msg(&signer, &msg)
            .await
            .unwrap();

        assert!(
            WalletEd25519::verify_request_msg(
                &WalletSigner::<WalletEd25519>::public_key(&signer),
                &msg,
                &proof
            ),
            "signer produced invalid signature"
        );
    }
}
