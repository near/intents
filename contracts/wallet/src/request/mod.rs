mod ops;

pub use self::ops::*;

pub use defuse_near_promise::*;

/// A request containing internal [operations](WalletOp) to apply and external
/// [promises](NearPromise) to create.
///
/// Used directly by [extensions](crate::contract::Wallet::w_execute_extension)
/// and wrapped in signed [on-chain messages](crate::OnchainMessage).
#[cfg_attr(feature = "arbitrary", derive(::arbitrary::Arbitrary))]
#[cfg_attr(
    feature = "serde",
    derive(::serde::Serialize, ::serde::Deserialize),
    cfg_attr(feature = "schemars-v0_8", derive(::schemars::JsonSchema))
)]
#[cfg_attr(
    feature = "borsh",
    derive(::borsh::BorshSerialize, ::borsh::BorshDeserialize),
    cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))
)]
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Request {
    /// (optional) Ordered list of internal operations to apply.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub internal: Vec<WalletOp>,

    /// (optional) External promises to execute (fan-out).
    ///
    /// NOTE: all created promises are executed concurrently in arbitrary order
    /// and independently of each other, without waiting on previous ones to
    /// complete.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub external: Vec<NearPromise>,
}

impl Request {
    #[inline]
    pub const fn new() -> Self {
        Self {
            internal: Vec::new(),
            external: Vec::new(),
        }
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.internal.is_empty() && self.external.is_empty()
    }

    #[must_use]
    #[inline]
    pub fn internal(mut self, ops: impl IntoIterator<Item = WalletOp>) -> Self {
        self.internal.extend(ops);
        self
    }

    #[must_use]
    #[inline]
    pub fn external(mut self, promises: impl IntoIterator<Item = NearPromise>) -> Self {
        self.external.extend(promises);
        self
    }

    /// Returns total NEAR deposit for all promises in this request
    pub fn total_deposit(&self) -> NearToken {
        self.external
            .iter()
            .map(NearPromise::total_deposit)
            .fold(NearToken::ZERO, NearToken::saturating_add)
    }

    /// Returns an esitmate of mininum gas required to execute all
    /// promises in this request
    #[cfg(feature = "borsh")]
    pub fn estimate_gas(&self) -> Gas {
        // TODO: estimate when converted via `self.as_extension_of(wallet_id)`?
        const BASE: Gas = Gas::from_tgas(5);
        const PER_INTERNAL_OP: Gas = Gas::from_ggas(100);

        let gas = BASE.saturating_add(
            PER_INTERNAL_OP.saturating_mul(self.internal.len().try_into().unwrap_or(u64::MAX)),
        );

        self.external
            .iter()
            .map(NearPromise::estimate_gas)
            .fold(gas, Gas::saturating_add)
    }

    // TODO: docs
    #[cfg(feature = "serde")]
    pub fn as_extension_of(&self, wallet_id: impl Into<AccountId>) -> NearPromise {
        use defuse_near_promise::actions::FunctionCall;

        let mut p = NearPromise::new(wallet_id).add_actions(
            self.internal
                .iter()
                .map(WalletOp::as_extension_call)
                .map(Into::into),
        );
        if !self.external.is_empty() {
            use serde_json::json;

            p = p.function_call(
                FunctionCall::name("w_proxy")
                    .attach_deposit(NearToken::from_yoctonear(1)) // TODO: custom attached deposit?
                    .gas(
                        self.external
                            .iter()
                            .map(NearPromise::estimate_gas)
                            .fold(Gas::from_gas(0), Gas::saturating_add),
                    ) // TODO: exact gas?
                    .args_json(json!({"promises": &self.external})),
            );
        }

        p
    }
}

impl Extend<WalletOp> for Request {
    #[inline]
    fn extend<T: IntoIterator<Item = WalletOp>>(&mut self, iter: T) {
        self.internal.extend(iter);
    }
}

impl FromIterator<WalletOp> for Request {
    #[inline]
    fn from_iter<T: IntoIterator<Item = WalletOp>>(iter: T) -> Self {
        let mut r = Self::new();
        r.extend(iter);
        r
    }
}

impl Extend<NearPromise> for Request {
    #[inline]
    fn extend<T: IntoIterator<Item = NearPromise>>(&mut self, iter: T) {
        self.external.extend(iter);
    }
}

impl FromIterator<NearPromise> for Request {
    #[inline]
    fn from_iter<T: IntoIterator<Item = NearPromise>>(iter: T) -> Self {
        let mut r = Self::new();
        r.extend(iter);
        r
    }
}

impl From<WalletOp> for Request {
    #[inline]
    fn from(op: WalletOp) -> Self {
        Self::from_iter([op])
    }
}

impl From<NearPromise> for Request {
    #[inline]
    fn from(p: NearPromise) -> Self {
        Self::from_iter([p])
    }
}
