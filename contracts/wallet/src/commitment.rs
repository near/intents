/// A signer identity stored in [`State`](crate::State::commitment).
///
/// Each [`SignatureScheme`](crate::SignatureScheme) defines how to derive this value from an
/// authenticated proof.
///
/// For example, committing to a hash of the public key lets the wallet initialize and accept
/// [extension requests](crate::contract::Wallet::w_execute_extension) without publishing the key.
/// Anyone who sees a proof containing the key learns it.
#[must_use]
#[cfg_attr(feature = "arbitrary", derive(::arbitrary::Arbitrary))]
#[cfg_attr(
    feature = "serde",
    derive(::serde_with::SerializeDisplay, ::serde_with::DeserializeFromStr),
    cfg_attr(
        feature = "schemars-v0_8",
        derive(::schemars::JsonSchema),
        schemars(example = "Self::example")
    )
)]
#[cfg_attr(
    feature = "borsh",
    derive(::borsh::BorshSerialize, ::borsh::BorshDeserialize),
    cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))
)]
#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    derive_more::AsRef,
    derive_more::From,
    derive_more::Into,
)]
#[as_ref([u8], [u8; 32])]
#[into(owned, owned(Vec<u8>), ref)]
#[repr(transparent)]
pub struct Commitment(
    // schemars@0.8 ignores `with` at struct level for newtypes; must be on the field
    #[cfg_attr(feature = "schemars-v0_8", schemars(with = "String"))] pub [u8; 32],
);

#[cfg(feature = "digest")]
const _: () = {
    use near_digest::{Digest, digest::consts::U32};

    impl Commitment {
        /// Hash the exact bytes of `data` with the 32-byte digest `D`.
        /// No length prefix or domain separator is added.
        #[inline]
        pub fn digest<D>(data: impl AsRef<[u8]>) -> Self
        where
            D: Digest<OutputSize = U32>,
        {
            Self(D::digest(data).into())
        }
    }

    #[cfg(feature = "borsh")]
    const _: () = {
        use borsh::{BorshSerialize, io};
        use digest_io::IoWrapper;
        use near_digest::{FixedOutput, HashMarker};

        impl Commitment {
            /// Hash the Borsh encoding of `value` with `D` without allocating an
            /// intermediate buffer. Returns an error if serialization fails.
            #[inline]
            pub fn digest_borsh<D>(value: impl BorshSerialize) -> io::Result<Self>
            where
                D: FixedOutput<OutputSize = U32> + Default + HashMarker,
            {
                let mut hasher = IoWrapper(D::new());
                borsh::to_writer(&mut hasher, &value)?;
                Ok(Self(hasher.0.finalize().into()))
            }
        }
    };
};

/// Error parsing a base58-encoded [`Commitment`].
#[cfg(feature = "fmt")]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseCommitmentError {
    #[error("base58: {0}")]
    Base58(#[from] bs58::decode::Error),
    #[error("expected a 32-byte commitment")]
    InvalidLength,
}

#[cfg(feature = "fmt")]
const _: () = {
    use std::{
        fmt::{self, Debug, Display},
        str::FromStr,
    };

    impl Debug for Commitment {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            Display::fmt(self, f)
        }
    }

    impl Display for Commitment {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&bs58::encode(self.0).into_string())
        }
    }

    impl TryFrom<&str> for Commitment {
        type Error = ParseCommitmentError;

        #[inline]
        fn try_from(s: &str) -> Result<Self, Self::Error> {
            let mut bytes = [0; 32];
            // `into_array_const` silently zero-pads short inputs.
            match bs58::decode(s).onto(&mut bytes) {
                Ok(32) => Ok(Self(bytes)),
                Ok(_) | Err(bs58::decode::Error::BufferTooSmall) => Err(Self::Error::InvalidLength),
                Err(err) => Err(err.into()),
            }
        }
    }

    impl FromStr for Commitment {
        type Err = ParseCommitmentError;

        #[inline]
        fn from_str(s: &str) -> Result<Self, Self::Err> {
            s.try_into()
        }
    }

    impl TryFrom<&String> for Commitment {
        type Error = ParseCommitmentError;

        #[inline]
        fn try_from(s: &String) -> Result<Self, Self::Error> {
            s.as_str().try_into()
        }
    }

    impl TryFrom<String> for Commitment {
        type Error = ParseCommitmentError;

        #[inline]
        fn try_from(s: String) -> Result<Self, Self::Error> {
            (&s).try_into()
        }
    }

    impl Commitment {
        #[cfg(feature = "schemars-v0_8")]
        const fn example() -> Self {
            Self(hex_literal::hex!(
                "36f028580bb02cc8272a9a020f4200e346e276ae664e45ee80745574e2f5ab80"
            ))
        }
    }
};
