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

/// Webauthn wallet [signature schema](SignatureSchema).
///
/// See [`Webauthn`] for more.
pub struct WalletWebauthn<A: Algorithm, UV: UserVerification>(PhantomData<Webauthn<A, UV>>);

impl<A, UV> WalletWebauthn<A, UV>
where
    A: WalletWebauthnAlgorithm,
    UV: UserVerification,
{
    fn verify_hash(commitment: &Commitment, hash: &[u8; 32], proof: &[u8]) -> bool {
        // try to deserialize proof
        let Ok(proof) = borsh::from_slice::<WalletWebauthnProof<A>>(proof) else {
            return false;
        };
        if !Commitment::digest_borsh::<Sha3_256>(&proof.public_key).is_ok_and(|c| c == *commitment)
        {
            return false;
        }

        // try to convert public key
        let Ok(public_key) = proof.public_key.try_into() else {
            return false;
        };

        // try to convert signature
        let Ok(signature) = proof.signature.try_into() else {
            return false;
        };

        // Verify `msg.hash()` according to webauthn spec.
        //
        // We use `msg.hash()` as the challenge, since:
        // * Authenticators are general-purpose signers and they usually
        //   implement blind singing.
        // * This reduces length of the `proof` submitted on-chain.
        Webauthn::<A, UV>::verify(&public_key, hash, &proof.assertion, &signature)
    }
}

impl<A, UV> SignatureSchema for WalletWebauthn<A, UV>
where
    A: WalletWebauthnAlgorithm,
    UV: UserVerification,
{
    #[inline]
    fn verify_request_msg(commitment: &Commitment, msg: &RequestMessage, proof: &[u8]) -> bool {
        Self::verify_hash(commitment, &msg.hash(), proof)
    }

    #[inline]
    fn verify_offchain_msg(commitment: &Commitment, msg: &OffchainMessage, proof: &[u8]) -> bool {
        Self::verify_hash(commitment, &msg.hash(), proof)
    }
}

/// Adaptor for [`Algorithm`] used by [`WalletWebauthn`] to implement
/// [`SignatureSchema`]
pub trait WalletWebauthnAlgorithm: Algorithm {
    /// Used as [`WalletWebauthnProof::public_key`]
    type PublicKey: TryInto<<Self::Curve as Curve>::PublicKey> + BorshSerialize + BorshDeserialize;

    /// Used as [`WalletWebauthnProof::signature`]
    type Signature: TryInto<<Self::Curve as Curve>::Signature> + BorshSerialize + BorshDeserialize;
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
