//! ML-DSA-65 (FIPS 204) Digital Signature Algorithm

pub use ml_dsa;

use crate::Curve;

/// Length of an encoded ML-DSA-65 public key
pub const PUBLIC_KEY_LEN: usize = 1952;

/// Length of an encoded ML-DSA-65 signature
pub const SIGNATURE_LEN: usize = 3309;

/// ML-DSA-65 (FIPS 204) Digital Signature Algorithm
pub struct MlDsa65;

impl Curve for MlDsa65 {
    type PublicKey = MlDsa65PublicKey;

    type Signature = MlDsa65Signature;

    /// Verify ML-DSA-65 signature with an empty context over given message
    /// (of arbitrary length) for given public key.
    #[inline]
    fn verify(public_key: &Self::PublicKey, msg: &[u8], signature: &Self::Signature) -> bool {
        cfg_select! {
            near => {
                ::near_sdk::env::ml_dsa_verify(&signature.0, msg, &public_key.0)
            }
            _ => {{
                use ml_dsa::{Signature, VerifyingKey, signature::Verifier};

                let Some(signature) = Signature::<ml_dsa::MlDsa65>::decode((&signature.0).into())
                else {
                    return false;
                };

                VerifyingKey::<ml_dsa::MlDsa65>::decode((&public_key.0).into())
                    .verify(msg, &signature)
                    .is_ok()
            }}
        }
    }
}

#[cfg(feature = "signing")]
const _: () = {
    use core::convert::Infallible;

    use futures_util::future;
    use ml_dsa::{SigningKey, signature::Keypair};

    use crate::Signer;

    impl Signer<MlDsa65> for SigningKey<ml_dsa::MlDsa65> {
        type Error = Infallible;

        #[inline]
        fn public_key(&self) -> <MlDsa65 as Curve>::PublicKey {
            MlDsa65PublicKey(self.verifying_key().encode().into())
        }

        /// Sign deterministically, with an empty context.
        #[inline]
        fn sign(
            &self,
            msg: &[u8],
        ) -> impl Future<Output = Result<<MlDsa65 as Curve>::Signature, Self::Error>> + Send
        {
            let signature = ml_dsa::signature::Signer::sign(self, msg);
            future::ok(MlDsa65Signature(signature.encode().into()))
        }
    }
};

/// Encoded ML-DSA-65 public key
#[cfg_attr(feature = "arbitrary", derive(::arbitrary::Arbitrary))]
#[cfg_attr(
    feature = "borsh",
    derive(::borsh::BorshSerialize, ::borsh::BorshDeserialize),
    cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))
)]
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    derive_more::AsRef,
    derive_more::From,
    derive_more::Into,
)]
#[as_ref([u8], [u8; PUBLIC_KEY_LEN])]
#[into(owned, ref)]
#[repr(transparent)]
pub struct MlDsa65PublicKey(pub [u8; PUBLIC_KEY_LEN]);

impl MlDsa65PublicKey {
    /// Domain separation tag of the [hash](Self::hash)
    pub const HASH_DOMAIN: &[u8] = b"near:ml-dsa-65-pubkey-hash:v1";

    /// Hash of the public key: the handle under which NEAR stores an
    /// ML-DSA-65 access key, see
    /// [NEP-645](https://github.com/near/NEPs/blob/master/neps/nep-0645.md#on-trie-storage-publickeyhandle-and-hashing).
    #[inline]
    pub fn hash(&self) -> MlDsa65PublicKeyHash {
        use defuse_digest::{Digest, sha3::Sha3_256};

        MlDsa65PublicKeyHash(
            Sha3_256::new_with_prefix(Self::HASH_DOMAIN)
                .chain_update(self.0)
                .finalize()
                .into(),
        )
    }
}

/// Encoded ML-DSA-65 signature
#[cfg_attr(feature = "arbitrary", derive(::arbitrary::Arbitrary))]
#[cfg_attr(
    feature = "borsh",
    derive(::borsh::BorshSerialize, ::borsh::BorshDeserialize),
    cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))
)]
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    derive_more::AsRef,
    derive_more::From,
    derive_more::Into,
)]
#[as_ref([u8], [u8; SIGNATURE_LEN])]
#[into(owned, ref)]
#[repr(transparent)]
pub struct MlDsa65Signature(pub [u8; SIGNATURE_LEN]);

/// [Hash](MlDsa65PublicKey::hash) of an ML-DSA-65 public key
#[cfg_attr(
    feature = "serde",
    derive(::serde_with::SerializeDisplay, ::serde_with::DeserializeFromStr),
    cfg_attr(
        feature = "schemars-v0_8",
        derive(::schemars::JsonSchema),
        schemars(example = "Self::example")
    )
)]
#[cfg_attr(feature = "arbitrary", derive(::arbitrary::Arbitrary))]
#[cfg_attr(
    feature = "borsh",
    derive(::borsh::BorshSerialize, ::borsh::BorshDeserialize),
    cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))
)]
#[derive(
    Clone,
    Copy,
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
#[into(owned, ref)]
#[repr(transparent)]
pub struct MlDsa65PublicKeyHash(
    // schemars@0.8 ignores `with` at struct level for newtypes; must be on the field
    #[cfg_attr(feature = "schemars-v0_8", schemars(with = "String"))] pub [u8; 32],
);

impl MlDsa65PublicKeyHash {
    #[cfg(feature = "schemars-v0_8")]
    const fn example() -> Self {
        Self(hex_literal::hex!(
            "4b6a3539d28589e58277b1381e423c7e9c946f73c0a3ce3f2f77308a52faeb5d"
        ))
    }
}

#[cfg(feature = "fmt")]
const _: () = {
    use core::{
        fmt::{self, Debug, Display},
        str::FromStr,
    };

    use crate::fmt::{ParseCurveError, TypedCurve};

    /// `ml-dsa-65-hash:<base58>`, as NEAR shows an ML-DSA-65 access key
    impl TypedCurve for MlDsa65PublicKeyHash {
        const CURVE_TYPE: &str = "ml-dsa-65-hash";
    }

    impl Display for MlDsa65PublicKeyHash {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&Self::to_base58(self.0))
        }
    }

    impl Debug for MlDsa65PublicKeyHash {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            Display::fmt(self, f)
        }
    }

    impl FromStr for MlDsa65PublicKeyHash {
        type Err = ParseCurveError;

        #[inline]
        fn from_str(s: &str) -> Result<Self, Self::Err> {
            Self::parse_base58(s).map(Self)
        }
    }
};

#[cfg(test)]
mod tests {
    use hex_literal::hex;
    use ml_dsa::SigningKey;
    use rstest::rstest;

    use crate::{Signer, tests::test_sign_verify};

    use super::*;

    fn signer(seed: u8) -> SigningKey<ml_dsa::MlDsa65> {
        SigningKey::from_seed(&[seed; 32].into())
    }

    #[rstest]
    #[case(b"")]
    #[case(b"message")]
    #[tokio::test]
    async fn sign_verify(#[case] msg: &[u8]) {
        test_sign_verify(signer(1), msg).await;
    }

    #[tokio::test]
    async fn verify_fail() {
        let signature = signer(1).sign(b"message").await.unwrap();

        assert!(
            !MlDsa65::verify(&signer(1).public_key(), b"other message", &signature),
            "invalid signature passed verification",
        );
        assert!(
            !MlDsa65::verify(&signer(2).public_key(), b"message", &signature),
            "invalid signature passed verification",
        );
    }

    #[rstest]
    #[case(
        1,
        hex!("4b6a3539d28589e58277b1381e423c7e9c946f73c0a3ce3f2f77308a52faeb5d"),
        "ml-dsa-65-hash:65PWUR1tt73wNtGFYVwRp2oBxad9kszGBxFVRFif2exC",
    )]
    fn hash(#[case] seed: u8, #[case] expected: [u8; 32], #[case] s: &str) {
        let hash = signer(seed).public_key().hash();

        assert_eq!(hash.0, expected);
        assert_eq!(hash.to_string(), s);
        assert_eq!(s.parse(), Ok(hash));
    }
}
