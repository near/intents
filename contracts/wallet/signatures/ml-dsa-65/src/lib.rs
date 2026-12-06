#[cfg(feature = "contract")]
mod contract;
#[cfg(feature = "signer")]
mod signer;
#[cfg(feature = "signer")]
pub use self::signer::*;

pub use defuse_crypto as crypto;
use defuse_crypto::{
    Curve,
    ml_dsa::{MlDsa65, MlDsa65PublicKey, MlDsa65PublicKeyHash, PUBLIC_KEY_LEN, SIGNATURE_LEN},
};
use defuse_wallet::{RequestMessage, SignatureSchema, offchain::OffchainMessage};
use serde::{Deserialize, Serialize};
use serde_with::{base64::Base64, serde_as};

/// Post-quantum [`MlDsa65`] wallet [signature schema](SignatureSchema)
/// over [canonical request hash](RequestMessage::hash).
///
/// The contract stores only the [hash](MlDsa65PublicKey::hash) of the
/// 1952-byte public key, same as Near does for ML-DSA-65 access keys, while
/// the key itself is carried in the [proof](WalletMlDsa65Proof).
pub struct WalletMlDsa65;

impl WalletMlDsa65 {
    fn verify_hash(public_key: &MlDsa65PublicKeyHash, hash: &[u8; 32], proof: &str) -> bool {
        let Ok(proof) = serde_json::from_str::<WalletMlDsa65Proof>(proof) else {
            return false;
        };

        let proof_public_key = MlDsa65PublicKey(proof.public_key);
        if proof_public_key.hash() != *public_key {
            return false;
        }

        MlDsa65::verify(&proof_public_key, hash, &proof.signature.into())
    }
}

impl SignatureSchema for WalletMlDsa65 {
    type PublicKey = MlDsa65PublicKeyHash;

    #[inline]
    fn verify_request_msg(public_key: &Self::PublicKey, msg: &RequestMessage, proof: &str) -> bool {
        Self::verify_hash(public_key, &msg.hash(), proof)
    }

    #[inline]
    fn verify_offchain_msg(
        public_key: &Self::PublicKey,
        msg: &OffchainMessage,
        proof: &str,
    ) -> bool {
        Self::verify_hash(public_key, &msg.hash(), proof)
    }
}

/// JSON proof used by [`WalletMlDsa65`]
#[serde_as]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WalletMlDsa65Proof {
    /// Public key
    #[serde_as(as = "Base64")]
    pub public_key: [u8; PUBLIC_KEY_LEN],
    /// Signature
    #[serde_as(as = "Base64")]
    pub signature: [u8; SIGNATURE_LEN],
}
