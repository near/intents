/// Commitment to the public key
// TODO: docs
// TODO: #[must_use]?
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
        // TODO: docs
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
            // TODO: docs
            #[inline]
            pub fn digest_borsh<D>(value: impl BorshSerialize) -> io::Result<Self>
            where
                D: FixedOutput<OutputSize = U32> + Default + HashMarker,
            {
                let mut hasher = IoWrapper(D::new());
                // serialize directly to hasher
                borsh::to_writer(&mut hasher, &value)?;
                Ok(Self(hasher.0.finalize().into()))
            }
        }
    };
};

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
            f.write_str(&bs58::encode(&self.0).into_string())
        }
    }

    impl TryFrom<&str> for Commitment {
        type Error = bs58::decode::Error;

        #[inline]
        fn try_from(s: &str) -> Result<Self, Self::Error> {
            checked_base58_decode_array(s).map(Self)
        }
    }

    impl FromStr for Commitment {
        type Err = bs58::decode::Error;

        #[inline]
        fn from_str(s: &str) -> Result<Self, Self::Err> {
            s.try_into()
        }
    }

    impl TryFrom<&String> for Commitment {
        type Error = bs58::decode::Error;

        #[inline]
        fn try_from(s: &String) -> Result<Self, Self::Error> {
            s.as_str().try_into()
        }
    }

    impl TryFrom<String> for Commitment {
        type Error = bs58::decode::Error;

        #[inline]
        fn try_from(s: String) -> Result<Self, Self::Error> {
            (&s).try_into()
        }
    }

    #[inline]
    pub fn checked_base58_decode_array<const N: usize>(
        input: impl AsRef<[u8]>,
    ) -> Result<[u8; N], bs58::decode::Error> {
        let mut output = [0u8; N];
        let n = bs58::decode(input.as_ref())
            // NOTE: `.into_array_const()` doesn't return an error on insufficient
            // input length and pads the array with zeros
            .onto(&mut output)?;
        if n != N {
            return Err(bs58::decode::Error::BufferTooSmall);
        }
        Ok(output)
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
