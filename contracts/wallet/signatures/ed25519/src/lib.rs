#[cfg(feature = "contract")]
mod contract;
#[cfg(feature = "signer")]
mod signer;
#[cfg(feature = "signer")]
pub use self::signer::*;

use borsh::{BorshDeserialize, BorshSerialize};
pub use defuse_crypto as crypto;
use defuse_crypto::{
    Curve,
    ed25519::{Ed25519, Ed25519PublicKey, Ed25519Signature},
};
use defuse_wallet::{Commitment, OnchainMessage, SignatureScheme, offchain::OffchainMessage};
use near_digest::sha3::Sha3_256;

/// Verifies an [`Ed25519`] signature over the canonical hash of an
/// [on-chain message](OnchainMessage::hash) or [off-chain message](OffchainMessage::hash).
/// The borsh-encoded [`Ed25519Proof`] supplies the public key;
/// the wallet stores only its SHA3-256 hash.
pub struct WalletEd25519;

impl WalletEd25519 {
    /// Compute the SHA3-256 commitment to the raw 32-byte public key.
    #[inline]
    pub(crate) fn commit_to(public_key: &Ed25519PublicKey) -> Commitment {
        Commitment::digest::<Sha3_256>(public_key)
    }

    /// Verify a borsh-encoded [`Ed25519Proof`] over the raw hash
    #[inline]
    fn verify_hash(hash: &[u8; 32], proof: &[u8]) -> Option<Commitment> {
        let Ed25519Proof {
            public_key,
            signature,
        } = proof.try_into().ok()?;

        Ed25519::verify(&public_key.try_into().ok()?, hash, &signature.into())
            .then(|| Self::commit_to(&public_key))
    }
}

impl SignatureScheme for WalletEd25519 {
    #[inline]
    fn verify_onchain_msg(msg: &OnchainMessage, proof: &[u8]) -> Option<Commitment> {
        Self::verify_hash(&msg.try_hash().ok()?, proof)
    }

    #[inline]
    fn verify_offchain_msg(msg: &OffchainMessage, proof: &[u8]) -> Option<Commitment> {
        Self::verify_hash(&msg.try_hash().ok()?, proof)
    }
}

/// Borsh-encoded proof for [`WalletEd25519`]: the 32-byte public key followed by
/// the 64-byte signature over the canonical hash of an
/// [on-chain message](OnchainMessage::hash) or [off-chain message](OffchainMessage::hash).
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Ed25519Proof {
    /// Public key
    pub public_key: Ed25519PublicKey,
    /// Signature
    pub signature: Ed25519Signature,
}

impl From<&Ed25519Proof> for Vec<u8> {
    #[inline]
    fn from(proof: &Ed25519Proof) -> Self {
        borsh::to_vec(proof).expect("borsh: serialization failed")
    }
}

impl From<Ed25519Proof> for Vec<u8> {
    #[inline]
    fn from(proof: Ed25519Proof) -> Self {
        (&proof).into()
    }
}

impl TryFrom<&[u8]> for Ed25519Proof {
    type Error = borsh::io::Error;

    #[inline]
    fn try_from(proof: &[u8]) -> Result<Self, Self::Error> {
        borsh::from_slice(proof)
    }
}

impl TryFrom<&Vec<u8>> for Ed25519Proof {
    type Error = borsh::io::Error;

    #[inline]
    fn try_from(proof: &Vec<u8>) -> Result<Self, Self::Error> {
        proof.as_slice().try_into()
    }
}

impl TryFrom<Vec<u8>> for Ed25519Proof {
    type Error = borsh::io::Error;

    #[inline]
    fn try_from(proof: Vec<u8>) -> Result<Self, Self::Error> {
        (&proof).try_into()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use defuse_wallet::{
        AccountId, Gas, NearPromise, NearToken, Request, WalletOp, actions::FunctionCall,
    };
    use hex_literal::hex;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(
        hex!("9514c0697aaeac58d9dc5470575c1b4dac49ef2ec9855a0e31a82524a59e31bb"),
        OnchainMessage {
            pay_for_gas: false,
            chain_id: "mainnet".to_string(),
            signer_id: "0scdb6cfeed476fc878af9d3246768cbe803714c87".parse().unwrap(),
            nonce: 2169412064,
            created_at: "2026-07-02T14:17:35.756586Z".parse().unwrap(),
            timeout: Duration::from_hours(1),
            request: Request::new()
                .internal([
                    WalletOp::AddExtension {
                        account_id: "extension.near".parse().unwrap(),
                    },
                    WalletOp::RemoveExtension {
                        account_id: "extension.near".parse().unwrap()
                    },
                ])
                .external([
                    NearPromise::new("v1.signer".parse::<AccountId>().unwrap())
                        .function_call(
                            FunctionCall::name("sign")
                                .args(hex!("7b2272657175657374223a7b22646f6d61696e5f6964223a302c2270617468223a22222c227061796c6f61645f7632223a7b224563647361223a2230313238666462613032363931383433303639616261373063303532336239633433663462306465346533343936323436326230353235343930373830613533227d7d7d"))
                                .attach_deposit(NearToken::from_yoctonear(1))
                                .gas(Gas::from_tgas(30))
                        )
                ]),
        },
        hex!(
            // public key
            "42be545513aacf13e895cae91e4ecd04498d7e9556795855c8787dbdccf55e9c"
            // signature
            "3dedecfbde9e59cebdc7f9bcca1de1fd52bcc2fa0512ea41d7f12e430bbf2dc58b70c5fc8ceeadd21d70540172b977b1f631776102ea79f858cc039c6ef0870e"
        )
    )]
    fn verify_onchain_msg(
        #[case] commitment: impl Into<Commitment>,
        #[case] msg: OnchainMessage,
        #[case] proof: impl AsRef<[u8]>,
    ) {
        assert_eq!(
            WalletEd25519::verify_onchain_msg(&msg, proof.as_ref()),
            Some(commitment.into()),
            "signature is invalid"
        );
    }
}
