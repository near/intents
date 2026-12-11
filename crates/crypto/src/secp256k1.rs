//! Secp256k1 (a.k.a. k256) Elliptic Curve Digital Signature Algorithm

use core::array::TryFromSliceError;

pub use k256;

use k256::{
    Sec1Point,
    ecdsa::{RecoveryId, Signature, VerifyingKey},
};

use crate::{Curve, RecoverableCurve};

/// Secp256k1 (a.k.a. k256) Elliptic Curve Digital Signature Algorithm
pub struct Secp256k1;

impl Curve for Secp256k1 {
    type PublicKey = VerifyingKey;
    type Signature = Signature;

    /// Verify secp256k1 signature over **32-byte prehash** (i.e. output of
    /// cryptographic hash function) for given public key.
    #[inline]
    fn verify(public_key: &VerifyingKey, prehash: &[u8], signature: &Self::Signature) -> bool {
        // accept only 32 byte prehash
        let Ok(prehash) = <&[u8; 32]>::try_from(prehash) else {
            return false;
        };

        cfg_select! {
            near => {
                // `near_sdk::env::ecrecover` requires recovery_id, so
                // we need to find one by trial recovery
                for id in 0..=RecoveryId::MAX {
                    let recovery_id = RecoveryId::from_byte(id).unwrap_or_else(|| unreachable!());

                    if let Some(recovered) = Self::recover(prehash, signature, recovery_id)
                        && recovered == *public_key
                    {
                        return true;
                    }
                }
                // no recovery id was found
                false
            }
            _ => {{
                use k256::{
                    ecdsa::signature::hazmat::PrehashVerifier,
                    elliptic_curve::scalar::IsHigh,
                };

                if signature.s().is_high().into() {
                    // guard against signature malleability
                    return false;
                }

                public_key.verify_prehash(prehash, signature).is_ok()
            }}
        }
    }
}

impl RecoverableCurve for Secp256k1 {
    type RecoveryId = RecoveryId;

    #[inline]
    fn recover(
        prehash: &[u8],
        signature: &Self::Signature,
        recovery_id: Self::RecoveryId,
    ) -> Option<Self::PublicKey> {
        // accept only 32 byte prehash
        let prehash: &[u8; 32] = prehash.try_into().ok()?;

        let public_key = {
            cfg_select! {
                near => {
                    let pk: [u8; 64] = ::near_sdk::env::ecrecover(
                        prehash,
                        &signature.to_bytes(),
                        recovery_id.to_byte(),
                        // Do not accept malleable signatures:
                        // https://github.com/near/nearcore/blob/d73041cc1d1a70af4456fceefaceb1bf7f684fde/core/crypto/src/signature.rs#L448-L455
                        true,
                    )?;

                    Secp256k1UncompressedPublicKey(pk).try_into().ok()
                }
                _ => {
                    use k256::elliptic_curve::scalar::IsHigh;

                    if signature.s().is_high().into() {
                        // guard against signature malleability
                        return None;
                    }

                    VerifyingKey::recover_from_prehash(prehash, signature, recovery_id).ok()
                }
            }
        }?;

        Some(public_key)
    }
}

#[cfg(feature = "signing")]
const _: () = {
    use futures_util::{TryFutureExt, future};
    use k256::ecdsa::{Error, SigningKey};

    use crate::{RecoverableSigner, Signer};

    impl Signer<Secp256k1> for SigningKey {
        type Error = Error;

        #[inline]
        fn public_key(&self) -> <Secp256k1 as Curve>::PublicKey {
            *self.verifying_key()
        }

        /// Sign **32-byte prehash** (i.e. output of cryptographic hash
        /// function).
        ///
        /// If given prehash is of different length, an error will be returned.
        #[inline]
        fn sign(
            &self,
            prehash: &[u8],
        ) -> impl Future<Output = Result<<Secp256k1 as Curve>::Signature, Self::Error>> + Send
        {
            RecoverableSigner::sign_recoverable(self, prehash).map_ok(|s| s.0)
        }
    }

    impl RecoverableSigner<Secp256k1> for SigningKey {
        /// Sign **32-byte prehash** (i.e. output of cryptographic hash
        /// function) and return a signature along with recovery id.
        ///
        /// If given prehash is of different length, an error will be returned.
        #[inline]
        fn sign_recoverable(
            &self,
            prehash: &[u8],
        ) -> impl Future<
            Output = Result<
                (
                    <Secp256k1 as Curve>::Signature,
                    <Secp256k1 as RecoverableCurve>::RecoveryId,
                ),
                Self::Error,
            >,
        > + Send {
            let Ok(prehash) = <&[u8; 32]>::try_from(prehash) else {
                return future::err(Error::from_source("prehash must be 32 bytes long"));
            };

            // Signature is automatically normalized to be low-S form, since
            // `<k256::Secp256k1 as EcdsaCurve>::NORMALIZE_S` is set.
            future::ok(self.sign_prehash_recoverable(prehash))
        }
    }
};

/// Uncompressed Secp256k1 public key **without** leading SEC-1 tag byte.
#[cfg_attr(
    feature = "serde",
    derive(::serde_with::SerializeDisplay, ::serde_with::DeserializeFromStr),
    cfg_attr(
        feature = "schemars-v0_8",
        derive(::schemars::JsonSchema),
        schemars(example = "Self::example"),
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
#[as_ref([u8], [u8; 64])]
#[into(owned, owned(Vec<u8>), ref)]
#[repr(transparent)]
pub struct Secp256k1UncompressedPublicKey(
    // schemars@0.8 ignores `with` at struct level for newtypes; must be on the field
    #[cfg_attr(feature = "schemars-v0_8", schemars(with = "String"))] pub [u8; 64],
);

impl Secp256k1UncompressedPublicKey {
    /// Compress public key
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_crypto::secp256k1::{
    /// #     Secp256k1CompressedPublicKey,
    /// #     Secp256k1UncompressedPublicKey,
    /// # };
    /// # use hex_literal::hex;
    /// assert_eq!(
    ///     Secp256k1UncompressedPublicKey(hex!("85a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b801f41e9438155eb53a5e20f748640093bb42ae3aeca035f7b7fd7a1a21f22f68"))
    ///         .compress()
    ///         .unwrap()
    ///         .0,
    ///     hex!("0285a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b8"),
    /// );
    /// ```
    #[inline]
    pub fn compress(&self) -> Result<Secp256k1CompressedPublicKey, k256::ecdsa::Error> {
        VerifyingKey::try_from(self).map(Into::into)
    }

    #[cfg(feature = "schemars-v0_8")]
    const fn example() -> Self {
        Self(hex_literal::hex!(
            "85a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b801f41e9438155eb53a5e20f748640093bb42ae3aeca035f7b7fd7a1a21f22f68"
        ))
    }
}

impl TryFrom<Vec<u8>> for Secp256k1UncompressedPublicKey {
    type Error = Vec<u8>;

    #[inline]
    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        value.try_into().map(Self)
    }
}

impl TryFrom<&[u8]> for Secp256k1UncompressedPublicKey {
    type Error = TryFromSliceError;

    #[inline]
    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        value.try_into().map(Self)
    }
}

impl From<VerifyingKey> for Secp256k1UncompressedPublicKey {
    #[inline]
    fn from(value: VerifyingKey) -> Self {
        (&value).into()
    }
}

impl From<&VerifyingKey> for Secp256k1UncompressedPublicKey {
    #[inline]
    fn from(value: &VerifyingKey) -> Self {
        Self(
            value
                .to_sec1_point(false) // do not compress
                .as_bytes()[1..] // skip SEC-1 leading tag byte
                .try_into()
                .unwrap_or_else(|_| unreachable!()),
        )
    }
}

impl TryFrom<Secp256k1UncompressedPublicKey> for VerifyingKey {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: Secp256k1UncompressedPublicKey) -> Result<Self, Self::Error> {
        (&value).try_into()
    }
}

impl TryFrom<&Secp256k1UncompressedPublicKey> for VerifyingKey {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: &Secp256k1UncompressedPublicKey) -> Result<Self, Self::Error> {
        Self::from_sec1_point(&Sec1Point::from_untagged_bytes((&value.0).into()))
    }
}

impl TryFrom<Secp256k1UncompressedPublicKey> for Secp256k1CompressedPublicKey {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(pk: Secp256k1UncompressedPublicKey) -> Result<Self, Self::Error> {
        (&pk).try_into()
    }
}

impl TryFrom<&Secp256k1UncompressedPublicKey> for Secp256k1CompressedPublicKey {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(pk: &Secp256k1UncompressedPublicKey) -> Result<Self, Self::Error> {
        pk.compress()
    }
}

/// Compressed Secp256k1 public key **with** leading SEC-1 tag byte.
#[cfg_attr(
    feature = "serde",
    derive(::serde_with::SerializeDisplay, ::serde_with::DeserializeFromStr),
    cfg_attr(
        feature = "schemars-v0_8",
        derive(::schemars::JsonSchema),
        schemars(example = "Self::example"),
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
#[as_ref([u8], [u8; 33])]
#[into(owned, owned(Vec<u8>), ref)]
#[repr(transparent)]
pub struct Secp256k1CompressedPublicKey(
    // schemars@0.8 ignores `with` at struct level for newtypes; must be on the field
    #[cfg_attr(feature = "schemars-v0_8", schemars(with = "String"))] pub [u8; 33],
);

impl Secp256k1CompressedPublicKey {
    #[cfg(feature = "schemars-v0_8")]
    const fn example() -> Self {
        Self(hex_literal::hex!(
            "0285a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b8"
        ))
    }
}

impl TryFrom<Vec<u8>> for Secp256k1CompressedPublicKey {
    type Error = Vec<u8>;

    #[inline]
    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        value.try_into().map(Self)
    }
}

impl TryFrom<&[u8]> for Secp256k1CompressedPublicKey {
    type Error = TryFromSliceError;

    #[inline]
    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        value.try_into().map(Self)
    }
}

impl From<VerifyingKey> for Secp256k1CompressedPublicKey {
    #[inline]
    fn from(value: VerifyingKey) -> Self {
        (&value).into()
    }
}

impl From<&VerifyingKey> for Secp256k1CompressedPublicKey {
    #[inline]
    fn from(value: &VerifyingKey) -> Self {
        Self(
            value
                .to_sec1_point(true) // compress
                .as_bytes()
                .try_into()
                // compressed key is exactly 33 bytes
                .unwrap_or_else(|_| unreachable!()),
        )
    }
}

impl TryFrom<Secp256k1CompressedPublicKey> for VerifyingKey {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: Secp256k1CompressedPublicKey) -> Result<Self, Self::Error> {
        (&value).try_into()
    }
}

impl TryFrom<&Secp256k1CompressedPublicKey> for VerifyingKey {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: &Secp256k1CompressedPublicKey) -> Result<Self, Self::Error> {
        Self::from_sec1_bytes(&value.0)
    }
}

impl TryFrom<Secp256k1CompressedPublicKey> for Secp256k1UncompressedPublicKey {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(pk: Secp256k1CompressedPublicKey) -> Result<Self, Self::Error> {
        (&pk).try_into()
    }
}

impl TryFrom<&Secp256k1CompressedPublicKey> for Secp256k1UncompressedPublicKey {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(pk: &Secp256k1CompressedPublicKey) -> Result<Self, Self::Error> {
        VerifyingKey::try_from(pk).map(Into::into)
    }
}

/// Secp256k1 signature **without** recovery byte
#[cfg_attr(
    feature = "serde",
    derive(::serde_with::SerializeDisplay, ::serde_with::DeserializeFromStr),
    cfg_attr(
        feature = "schemars-v0_8",
        derive(::schemars::JsonSchema),
        schemars(example = "Self::example"),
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
#[as_ref([u8], [u8; 64])]
#[into(owned, owned(Vec<u8>), ref)]
#[repr(transparent)]
pub struct Secp256k1Signature(
    // schemars@0.8 ignores `with` at struct level for newtypes; must be on the field
    #[cfg_attr(feature = "schemars-v0_8", schemars(with = "String"))] pub [u8; 64],
);

impl Secp256k1Signature {
    #[cfg(feature = "schemars-v0_8")]
    const fn example() -> Self {
        Self(hex_literal::hex!(
            "7800a70d05cde2c49ed546a6ce887ce6027c2c268c0285f6efef0cdfc4366b23643790f67a86468ee8301ed12cfffcb07c6530f90a9327ec057800fabd332e47"
        ))
    }
}

impl TryFrom<Vec<u8>> for Secp256k1Signature {
    type Error = Vec<u8>;

    #[inline]
    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        value.try_into().map(Self)
    }
}

impl TryFrom<&[u8]> for Secp256k1Signature {
    type Error = TryFromSliceError;

    #[inline]
    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        value.try_into().map(Self)
    }
}

impl From<Signature> for Secp256k1Signature {
    #[inline]
    fn from(value: Signature) -> Self {
        (&value).into()
    }
}

impl From<&Signature> for Secp256k1Signature {
    #[inline]
    fn from(value: &Signature) -> Self {
        Self(value.to_bytes().into())
    }
}

impl TryFrom<Secp256k1Signature> for Signature {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: Secp256k1Signature) -> Result<Self, Self::Error> {
        (&value).try_into()
    }
}

impl TryFrom<&Secp256k1Signature> for Signature {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: &Secp256k1Signature) -> Result<Self, Self::Error> {
        Self::from_bytes((&value.0).into())
    }
}

/// Recoverable 65-byte secp256k1 signature, i.e. 64-byte signature with
/// additional recovery byte
#[cfg_attr(
    feature = "serde",
    derive(::serde_with::SerializeDisplay, ::serde_with::DeserializeFromStr),
    cfg_attr(
        feature = "schemars-v0_8",
        derive(::schemars::JsonSchema),
        schemars(example = "Self::example"),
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
#[as_ref([u8], [u8; 65])]
#[into(owned, owned(Vec<u8>), ref)]
#[repr(transparent)]
pub struct Secp256k1RecoverableSignature(
    // schemars@0.8 ignores `with` at struct level for newtypes; must be on the field
    #[cfg_attr(feature = "schemars-v0_8", schemars(with = "String"))] pub [u8; 65],
);

impl Secp256k1RecoverableSignature {
    #[cfg(feature = "schemars-v0_8")]
    const fn example() -> Self {
        Self(hex_literal::hex!(
            "7800a70d05cde2c49ed546a6ce887ce6027c2c268c0285f6efef0cdfc4366b23643790f67a86468ee8301ed12cfffcb07c6530f90a9327ec057800fabd332e4701"
        ))
    }
}

impl TryFrom<Vec<u8>> for Secp256k1RecoverableSignature {
    type Error = Vec<u8>;

    #[inline]
    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        value.try_into().map(Self)
    }
}

impl TryFrom<&[u8]> for Secp256k1RecoverableSignature {
    type Error = TryFromSliceError;

    #[inline]
    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        value.try_into().map(Self)
    }
}

impl From<Secp256k1RecoverableSignature> for Secp256k1Signature {
    #[inline]
    fn from(sig: Secp256k1RecoverableSignature) -> Self {
        let [sig @ .., _v] = sig.0;
        Self(sig)
    }
}

impl From<(Signature, RecoveryId)> for Secp256k1RecoverableSignature {
    #[inline]
    fn from((signature, recovery_id): (Signature, RecoveryId)) -> Self {
        (&signature, recovery_id).into()
    }
}

impl From<(&Signature, RecoveryId)> for Secp256k1RecoverableSignature {
    #[inline]
    fn from((signature, recovery_id): (&Signature, RecoveryId)) -> Self {
        let mut buf = [0u8; 65];
        buf[..64].copy_from_slice(&signature.to_bytes());
        buf[64] = recovery_id.to_byte();
        Self(buf)
    }
}

impl TryFrom<Secp256k1RecoverableSignature> for (Signature, RecoveryId) {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: Secp256k1RecoverableSignature) -> Result<Self, Self::Error> {
        (&value).try_into()
    }
}

impl TryFrom<Secp256k1RecoverableSignature> for Signature {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: Secp256k1RecoverableSignature) -> Result<Self, Self::Error> {
        (&value).try_into()
    }
}

impl TryFrom<&Secp256k1RecoverableSignature> for (Signature, RecoveryId) {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: &Secp256k1RecoverableSignature) -> Result<Self, Self::Error> {
        let [ref signature @ .., recovery_id] = value.0;
        Ok((
            Signature::from_bytes(signature.into())?,
            RecoveryId::from_byte(recovery_id).ok_or_else(k256::ecdsa::Error::new)?,
        ))
    }
}

impl TryFrom<&Secp256k1RecoverableSignature> for Signature {
    type Error = k256::ecdsa::Error;

    #[inline]
    fn try_from(value: &Secp256k1RecoverableSignature) -> Result<Self, Self::Error> {
        <(Self, RecoveryId)>::try_from(value).map(|t| t.0)
    }
}

#[cfg(feature = "fmt")]
const _: () = {
    use core::{
        fmt::{self, Debug, Display},
        str::FromStr,
    };

    use crate::fmt::{ParseCurveError, TypedCurve};

    impl TypedCurve for Secp256k1 {
        const CURVE_TYPE: &str = "secp256k1";
    }

    impl Display for Secp256k1CompressedPublicKey {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&Secp256k1::to_base58(self.0))
        }
    }

    impl Debug for Secp256k1CompressedPublicKey {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            Display::fmt(self, f)
        }
    }

    impl FromStr for Secp256k1CompressedPublicKey {
        type Err = ParseCurveError;

        #[inline]
        fn from_str(s: &str) -> Result<Self, Self::Err> {
            Secp256k1::parse_base58(s).map(Self)
        }
    }

    impl Display for Secp256k1UncompressedPublicKey {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&Secp256k1::to_base58(self.0))
        }
    }

    impl Debug for Secp256k1UncompressedPublicKey {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            Display::fmt(self, f)
        }
    }

    impl FromStr for Secp256k1UncompressedPublicKey {
        type Err = ParseCurveError;

        #[inline]
        fn from_str(s: &str) -> Result<Self, Self::Err> {
            Secp256k1::parse_base58(s).map(Self)
        }
    }

    impl Display for Secp256k1Signature {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&Secp256k1::to_base58(self.0))
        }
    }

    impl Debug for Secp256k1Signature {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            Display::fmt(self, f)
        }
    }

    impl FromStr for Secp256k1Signature {
        type Err = ParseCurveError;

        #[inline]
        fn from_str(s: &str) -> Result<Self, Self::Err> {
            Secp256k1::parse_base58(s).map(Self)
        }
    }

    impl Display for Secp256k1RecoverableSignature {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&Secp256k1::to_base58(self.0))
        }
    }

    impl Debug for Secp256k1RecoverableSignature {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            Display::fmt(self, f)
        }
    }

    impl FromStr for Secp256k1RecoverableSignature {
        type Err = ParseCurveError;

        #[inline]
        fn from_str(s: &str) -> Result<Self, Self::Err> {
            Secp256k1::parse_base58(s).map(Self)
        }
    }
};

#[cfg(test)]
mod tests {
    use hex_literal::hex;
    use k256::{ecdsa::SigningKey, elliptic_curve::Generate};
    use rstest::rstest;

    use crate::tests::test_sign_recover;

    use super::*;

    #[rstest]
    #[case(
        hex!("85a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b801f41e9438155eb53a5e20f748640093bb42ae3aeca035f7b7fd7a1a21f22f68"),
        hex!("aa05af77f274774b8bdc7b61d98bc40da523dc2821fdea555f4d6aa413199bcc"),
        hex!("7800a70d05cde2c49ed546a6ce887ce6027c2c268c0285f6efef0cdfc4366b23643790f67a86468ee8301ed12cfffcb07c6530f90a9327ec057800fabd332e4701"),
    )]
    #[case(
        hex!("85a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b801f41e9438155eb53a5e20f748640093bb42ae3aeca035f7b7fd7a1a21f22f68"),
        hex!("1632c0ebba467e157675403ba3ba280b836e1801b5678d878dfc90bfc403d6e1"),
        hex!("eea1651a60600ec4d9c45e8ae81da1a78377f789f0ac2019de66ad943459913015ef9256809ee0e6bb76e303a0b4802e475c1d26ade5d585292b80c9fe9cb10c01"),
    )]
    fn verify_ok(
        #[case] public_key: impl Into<Secp256k1UncompressedPublicKey>,
        #[case] prehash: [u8; 32],
        #[case] signature: impl Into<Secp256k1RecoverableSignature>,
    ) {
        assert!(
            Secp256k1::verify(
                &public_key.into().try_into().unwrap(),
                &prehash,
                &signature.into().try_into().unwrap(),
            ),
            "signature is invalid",
        );
    }

    #[rstest]
    #[case(
        hex!("85a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b801f41e9438155eb53a5e20f748640093bb42ae3aeca035f7b7fd7a1a21f22f68"),
        hex!("1632c0ebba467e157675403ba3ba280b836e1801b5678d878dfc90bfc403d6e1"),
        hex!("7800a70d05cde2c49ed546a6ce887ce6027c2c268c0285f6efef0cdfc4366b23643790f67a86468ee8301ed12cfffcb07c6530f90a9327ec057800fabd332e4701"),
    )]
    #[case(
        hex!("85a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b801f41e9438155eb53a5e20f748640093bb42ae3aeca035f7b7fd7a1a21f22f68"),
        hex!("aa05af77f274774b8bdc7b61d98bc40da523dc2821fdea555f4d6aa413199bcc"),
        hex!("eea1651a60600ec4d9c45e8ae81da1a78377f789f0ac2019de66ad943459913015ef9256809ee0e6bb76e303a0b4802e475c1d26ade5d585292b80c9fe9cb10c01"),
    )]
    fn verify_fail(
        #[case] public_key: impl Into<Secp256k1UncompressedPublicKey>,
        #[case] prehash: [u8; 32],
        #[case] signature: impl Into<Secp256k1RecoverableSignature>,
    ) {
        assert!(
            !Secp256k1::verify(
                &public_key.into().try_into().unwrap(),
                &prehash,
                &signature.into().try_into().unwrap(),
            ),
            "invalid signature passed verification",
        );
    }

    #[rstest]
    #[case(
        hex!("85a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b801f41e9438155eb53a5e20f748640093bb42ae3aeca035f7b7fd7a1a21f22f68"),
        hex!("aa05af77f274774b8bdc7b61d98bc40da523dc2821fdea555f4d6aa413199bcc"),
        hex!("7800a70d05cde2c49ed546a6ce887ce6027c2c268c0285f6efef0cdfc4366b23643790f67a86468ee8301ed12cfffcb07c6530f90a9327ec057800fabd332e4701"),
    )]
    #[case(
        hex!("85a66984273f338ce4ef7b85e5430b008307e8591bb7c1b980852cf6423770b801f41e9438155eb53a5e20f748640093bb42ae3aeca035f7b7fd7a1a21f22f68"),
        hex!("1632c0ebba467e157675403ba3ba280b836e1801b5678d878dfc90bfc403d6e1"),
        hex!("eea1651a60600ec4d9c45e8ae81da1a78377f789f0ac2019de66ad943459913015ef9256809ee0e6bb76e303a0b4802e475c1d26ade5d585292b80c9fe9cb10c01"),
    )]
    fn recover_ok(
        #[case] public_key: impl Into<Secp256k1UncompressedPublicKey>,
        #[case] prehash: [u8; 32],
        #[case] signature: impl Into<Secp256k1RecoverableSignature>,
    ) {
        let (signature, recovery_id) = signature.into().try_into().unwrap();

        assert_eq!(
            Secp256k1::recover(&prehash, &signature, recovery_id),
            Some(public_key.into().try_into().unwrap()),
            "invalid recovered public key",
        );
    }

    #[rstest]
    #[case(
        hex!("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
    )]
    #[case(
        hex!("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"),
    )]
    #[tokio::test]
    async fn sign_recover(#[case] prehash: [u8; 32]) {
        test_sign_recover(SigningKey::generate(), prehash).await;
    }
}
