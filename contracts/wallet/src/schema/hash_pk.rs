//! TODO: docs

use std::marker::PhantomData;

use borsh::{BorshDeserialize, BorshSerialize};
use digest_io::{HashReader, IoWrapper};
use near_digest::{
    Digest, FixedOutput, HashMarker, OutputSizeUser, Update,
    digest::{array::ArraySize, common::OutputSize},
    sha3::Sha3_256,
};

use crate::{RequestMessage, SignatureSchema, offchain::OffchainMessage};

pub struct HashPk<S, H = Sha3_256> {
    _schema: PhantomData<fn() -> S>,
    _hasher: PhantomData<fn() -> H>,
}

impl<S, H> HashPk<S, H>
where
    S: SignatureSchema<PublicKey: BorshDeserialize>,
    H: FixedOutput + Update + Default + HashMarker,
    <OutputSize<H> as ArraySize>::ArrayType<u8>: PartialEq,
{
    fn check_pk_hash(
        pk_hash: &<OutputSize<H> as ArraySize>::ArrayType<u8>,
        proof: &mut &[u8], // mutable reference advances the caller's slice
    ) -> Option<S::PublicKey> {
        let mut hasher = HashReader::<H, _>::new(proof);
        // deserialize and hash public key at the same time
        let pk = <S as SignatureSchema>::PublicKey::deserialize_reader(&mut hasher).ok()?;
        // check that public key hash matches
        if hasher.finalize().0 != *pk_hash {
            return None;
        }
        Some(pk)
    }
}

impl<S, H> SignatureSchema for HashPk<S, H>
where
    S: SignatureSchema<PublicKey: BorshDeserialize>,
    H: FixedOutput + Update + Default + HashMarker,
    <OutputSize<H> as ArraySize>::ArrayType<u8>: PartialEq,
{
    /// `[u8; N]`: hash of the public key
    type PublicKey = PublicKeyHash<H>; // TODO: Display?

    #[inline]
    fn verify_request_msg(
        public_key_hash: &Self::PublicKey,
        msg: &RequestMessage,
        mut proof: &[u8],
    ) -> bool {
        let Some(public_key) = Self::check_pk_hash(&public_key_hash.0, &mut proof) else {
            return false;
        };
        S::verify_request_msg(&public_key, msg, proof)
    }

    #[inline]
    fn verify_offchain_msg(
        public_key_hash: &Self::PublicKey,
        msg: &OffchainMessage,
        mut proof: &[u8],
    ) -> bool {
        let Some(public_key) = Self::check_pk_hash(&public_key_hash.0, &mut proof) else {
            return false;
        };
        S::verify_offchain_msg(&public_key, msg, proof)
    }
}

#[cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))]
#[derive(BorshSerialize, BorshDeserialize)]
#[repr(transparent)]
pub struct PublicKeyHash<H: OutputSizeUser>(
    // TODO: no pub?
    /// `[u8; N]`: hash of the public key
    #[borsh(bound(
        serialize = "<OutputSize<H> as ArraySize>::ArrayType<u8>: BorshSerialize",
        deserialize = "<OutputSize<H> as ArraySize>::ArrayType<u8>: BorshDeserialize",
    ))]
    #[cfg_attr(
        feature = "borsh-schema",
        borsh(schema(params = "H => <OutputSize<H> as ArraySize>::ArrayType<u8>"))
    )]
    pub <OutputSize<H> as ArraySize>::ArrayType<u8>,
);

impl<H: OutputSizeUser> PublicKeyHash<H> {
    #[must_use]
    #[inline]
    pub fn hash_borsh(public_key: impl BorshSerialize) -> Self
    where
        H: FixedOutput + Update + Default + HashMarker,
    {
        let mut hasher = IoWrapper(H::new());
        borsh::to_writer(&mut hasher, &public_key).expect("borsh: failed to serialize");
        Self(hasher.0.finalize().0)
    }
}

#[cfg(feature = "fmt")]
const _: () = {
    use core::fmt::{self, Display};

    impl<H: OutputSizeUser> Display for PublicKeyHash<H> {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "hash:{}", bs58::encode(self.0.as_ref()).into_string())
        }
    }
};
