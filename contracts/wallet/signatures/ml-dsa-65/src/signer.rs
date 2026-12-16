use defuse_crypto::{
    Signer,
    ml_dsa::{MlDsa65, MlDsa65PublicKeyHash},
};
use defuse_wallet_sdk::{Proof, RequestMessage, WalletSigner};

use crate::{WalletMlDsa65, WalletMlDsa65Proof};

/// Signer wrapper for [`WalletMlDsa65`] signature schema.
///
/// # Examples
///
/// ```rust
/// # use defuse_wallet_ml_dsa_65::crypto::ml_dsa::ml_dsa;
/// use defuse_wallet_ml_dsa_65::{WalletMlDsa65, WalletMlDsa65Signer};
/// use defuse_wallet_sdk::{Request, SignatureSchema, Wallet};
/// # use defuse_wallet_sdk::GlobalContractId;
/// # use hex_literal::hex;
/// # const GLOBAL_CONTRACT_ID: GlobalContractId = GlobalContractId::CodeHash(
/// #     hex!("0000000000000000000000000000000000000000000000000000000000000000"),
/// # );
///
/// # tokio_test::block_on(async {
/// let signer = ml_dsa::SigningKey::<ml_dsa::MlDsa65>::from_seed(&[0; 32].into());
/// let wallet = Wallet::<WalletMlDsa65>::new(
///     GLOBAL_CONTRACT_ID,
///     WalletMlDsa65Signer(signer),
/// );
///
/// let (msg, proof) = wallet.sign(Request::new()).await?;
///
/// assert!(
///     WalletMlDsa65::verify_request_msg(&wallet.public_key(), &msg, &proof),
///     "signer produced invalid signature",
/// );
/// # Ok::<_, Box<dyn core::error::Error>>(()) }).unwrap();
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, derive_more::From, derive_more::AsRef)]
pub struct WalletMlDsa65Signer<S>(pub S);

impl<S> WalletMlDsa65Signer<S>
where
    S: Signer<MlDsa65>,
{
    async fn sign_hash(&self, hash: &[u8; 32]) -> Result<Proof, S::Error> {
        let proof = WalletMlDsa65Proof {
            public_key: self.0.public_key().into(),
            signature: self.0.sign(hash).await?.into(),
        };
        Ok(serde_json::to_string(&proof).unwrap_or_else(|_| unreachable!()))
    }
}

impl<S> WalletSigner<WalletMlDsa65> for WalletMlDsa65Signer<S>
where
    S: Signer<MlDsa65>,
{
    type Error = S::Error;

    #[inline]
    fn public_key(&self) -> MlDsa65PublicKeyHash {
        self.0.public_key().hash()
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

#[cfg(test)]
mod tests {
    use defuse_crypto::ml_dsa::ml_dsa;
    use defuse_wallet::{DEFAULT_TIMEOUT, Request, SignatureSchema, Timestamp};
    use defuse_wallet_sdk::MAINNET;

    use super::*;

    fn msg() -> RequestMessage {
        RequestMessage {
            pay_for_gas: false,
            chain_id: MAINNET.to_string(),
            signer_id: "signer.near".parse().unwrap(),
            nonce: 0,
            created_at: Timestamp::now(),
            timeout: DEFAULT_TIMEOUT,
            request: Request::new(),
        }
    }

    fn signer(seed: u8) -> WalletMlDsa65Signer<ml_dsa::SigningKey<ml_dsa::MlDsa65>> {
        WalletMlDsa65Signer(ml_dsa::SigningKey::from_seed(&[seed; 32].into()))
    }

    #[tokio::test]
    async fn sign_verify_ok() {
        let (signer, msg) = (signer(1), msg());
        let proof = signer.sign_request_msg(&msg).await.unwrap();

        assert!(WalletMlDsa65::verify_request_msg(
            &signer.public_key(),
            &msg,
            &proof
        ));
    }

    #[tokio::test]
    async fn other_public_key_fail() {
        let msg = msg();
        let proof = signer(2).sign_request_msg(&msg).await.unwrap();

        assert!(!WalletMlDsa65::verify_request_msg(
            &signer(1).public_key(),
            &msg,
            &proof
        ));
    }
}
