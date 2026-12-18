#[cfg(feature = "ed25519")]
pub mod ed25519;
#[cfg(feature = "mock")]
pub mod mock;
#[cfg(feature = "p256")]
pub mod p256;

pub use defuse_crypto as crypto;
pub use defuse_webauthn as webauthn;

use core::marker::PhantomData;

use borsh::{BorshDeserialize, BorshSerialize};
use defuse_crypto::Curve;
use defuse_wallet::{Commitment, RequestMessage, SignatureSchema, offchain::OffchainMessage};
use defuse_webauthn::{Algorithm, UserVerification, Webauthn, WebauthnAssertion};
use near_digest::sha3::Sha3_256;

/// Verifies a [`Webauthn`] assertion using the canonical hash of an
/// [on-chain](RequestMessage::hash) or [off-chain](OffchainMessage::hash) message
/// as the challenge. The borsh-encoded [`WalletWebauthnProof`] supplies the credential's
/// public key; the wallet stores only its SHA3-256 hash.
pub struct WalletWebauthn<A: Algorithm, UV: UserVerification>(PhantomData<Webauthn<A, UV>>);

impl<A, UV> WalletWebauthn<A, UV>
where
    A: WalletWebauthnAlgorithm,
    UV: UserVerification,
{
    /// Compute the SHA3-256 commitment to the Borsh encoding of the credential's public key.
    #[inline]
    pub(crate) fn commit_to(public_key: &A::PublicKey) -> borsh::io::Result<Commitment> {
        Commitment::digest_borsh::<Sha3_256>(public_key)
    }

    fn verify_hash(hash: &[u8; 32], proof: &[u8]) -> Option<Commitment> {
        let WalletWebauthnProof::<A> {
            assertion,
            public_key,
            signature,
        } = borsh::from_slice(proof).ok()?;

        let commitment = Self::commit_to(&public_key).ok()?;

        Webauthn::<A, UV>::verify(
            &public_key.try_into().ok()?,
            hash,
            &assertion,
            &signature.try_into().ok()?,
        )
        .then_some(commitment)
    }
}

// A fixed-size challenge keeps the proof small even for large requests.
impl<A, UV> SignatureSchema for WalletWebauthn<A, UV>
where
    A: WalletWebauthnAlgorithm,
    UV: UserVerification,
{
    #[inline]
    fn verify_request_msg(msg: &RequestMessage, proof: &[u8]) -> Option<Commitment> {
        Self::verify_hash(&msg.try_hash().ok()?, proof)
    }

    #[inline]
    fn verify_offchain_msg(msg: &OffchainMessage, proof: &[u8]) -> Option<Commitment> {
        Self::verify_hash(&msg.try_hash().ok()?, proof)
    }
}

/// Adaptor for [`Algorithm`] used by [`WalletWebauthn`] to implement
/// [`SignatureSchema`]
pub trait WalletWebauthnAlgorithm: Algorithm {
    /// Used as [`WalletWebauthnProof::public_key`]
    type PublicKey: From<<Self::Curve as Curve>::PublicKey>
        + TryInto<<Self::Curve as Curve>::PublicKey>
        + BorshSerialize
        + BorshDeserialize;

    /// Used as [`WalletWebauthnProof::signature`]
    type Signature: From<<Self::Curve as Curve>::Signature>
        + TryInto<<Self::Curve as Curve>::Signature>
        + BorshSerialize
        + BorshDeserialize;
}

/// Borsh-encoded proof used by [`WalletWebauthn`]
#[cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))]
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct WalletWebauthnProof<A: WalletWebauthnAlgorithm> {
    /// Signed assertion
    pub assertion: WebauthnAssertion,

    /// [`Algorithm`]-specific public key
    pub public_key: A::PublicKey,

    /// [`Algorithm`]-specific signature
    pub signature: A::Signature,
}
