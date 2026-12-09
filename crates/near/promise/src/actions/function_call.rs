use std::borrow::Cow;

use near_gas::NearGas as Gas;
use near_token::NearToken;

/// Function call [action](crate::actions::NearAction).
#[must_use = "promises do nothing unless you `.build()` them"]
#[cfg_attr(
    feature = "serde",
    ::cfg_eval::cfg_eval,
    ::serde_with::serde_as,
    derive(::serde::Serialize, ::serde::Deserialize),
    cfg_attr(feature = "schemars-v0_8", derive(::schemars::JsonSchema))
)]
#[cfg_attr(
    feature = "borsh",
    derive(::borsh::BorshSerialize, ::borsh::BorshDeserialize),
    cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))
)]
#[cfg_attr(feature = "arbitrary", derive(::arbitrary::Arbitrary))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionCall {
    /// Name of the function to execute.
    pub function_name: String,

    /// Arguments passed to the function as an input.
    #[cfg_attr(
        feature = "serde",
        serde_as(as = "::serde_with::base64::Base64"),
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub args: Vec<u8>,

    /// Deposit to attach to the function call
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "NearToken::is_zero")
    )]
    pub deposit: NearToken,

    /// _Exact_ amount of gas to be allocated for this function call.
    /// Callers MUST calculate exact minimum gas needed, since unused gas is not distributed here.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Gas::is_zero")
    )]
    pub gas: Gas,
}

impl FunctionCall {
    /// Call a function with given name.
    ///
    /// NOTE: By default, `50 Tgas` will be allocated to this function call.
    /// Use [`.gas()`](method@Self::gas) to set a custom one.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_near_promise::{Gas, actions::FunctionCall};
    /// let f = FunctionCall::name("foo");
    ///
    /// assert_eq!(f.function_name, "foo");
    /// assert!(f.args.is_empty(), "empty args");
    /// assert!(f.deposit.is_zero(), "zero deposit");
    /// assert_eq!(f.gas, Gas::from_tgas(50));
    /// ```
    #[inline]
    pub fn name(function_name: impl Into<String>) -> Self {
        const DEFAULT_GAS: Gas = Gas::from_tgas(50);

        Self {
            function_name: function_name.into(),
            args: Vec::new(),
            deposit: NearToken::ZERO,
            gas: DEFAULT_GAS,
        }
    }

    /// Pass given args as an input to the function call.
    #[inline]
    pub fn args(mut self, args: impl Into<Vec<u8>>) -> Self {
        self.args = args.into();
        self
    }

    #[cfg(feature = "json")]
    /// Pass given args serialized as JSON as an input to the function call.
    ///
    /// # Panics
    ///
    /// Panics if JSON serialization fails.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use serde_json::json;
    /// # use defuse_near_promise::actions::FunctionCall;
    /// let f = FunctionCall::name("foo")
    ///     .args_json(json!({"key": "value"}));
    ///
    /// assert_eq!(f.args, br#"{"key":"value"}"#);
    /// ```
    #[track_caller]
    #[inline]
    pub fn args_json<T>(self, args: T) -> Self
    where
        T: ::serde::Serialize,
    {
        self.args(::serde_json::to_vec(&args).expect("JSON serialization failed"))
    }

    #[cfg(feature = "borsh")]
    /// Pass given args serialized as borsh as an input to the function call.
    ///
    /// # Panics
    ///
    /// Panics if borsh serialization fails.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_near_promise::actions::FunctionCall;
    /// let f = FunctionCall::name("foo")
    ///     .args_borsh(123u32);
    ///
    /// assert_eq!(f.args, [0x7b, 0x00, 0x00, 0x00]);
    /// ```
    #[track_caller]
    #[inline]
    pub fn args_borsh<T>(self, args: T) -> Self
    where
        T: ::borsh::BorshSerialize,
    {
        self.args(::borsh::to_vec(&args).expect("borsh serialization failed"))
    }

    /// Attach deposit to this function call
    #[inline]
    pub const fn attach_deposit(mut self, deposit: NearToken) -> Self {
        self.deposit = deposit;
        self
    }

    /// Set an _exact_ amount of [gas](field@Self::gas) to be allocated for this function call.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_near_promise::{Gas, actions::FunctionCall};
    /// let f = FunctionCall::name("foo")
    ///     .gas(Gas::from_tgas(15));
    ///
    /// assert_eq!(f.gas, Gas::from_tgas(15));
    /// ```
    #[inline]
    pub const fn gas(mut self, gas: Gas) -> Self {
        self.gas = gas;
        self
    }

    #[cfg(feature = "borsh")] // some actions require borsh, so this code would be dead without it
    #[inline]
    pub(crate) fn estimate_gas(&self) -> Gas {
        const FUNCTION_CALL_BASE: Gas = Gas::from_ggas(1500);
        const FUNCTION_CALL_PER_BYTE: Gas = Gas::from_gas(75_000_000);

        FUNCTION_CALL_BASE
            .saturating_add(
                FUNCTION_CALL_PER_BYTE.saturating_mul(
                    self.function_name
                        .len()
                        .saturating_add(self.args.len())
                        .try_into()
                        .unwrap_or(u64::MAX),
                ),
            )
            .saturating_add(self.gas)
    }
}

impl From<String> for FunctionCall {
    #[inline]
    fn from(function_name: String) -> Self {
        Self::name(function_name)
    }
}

impl From<&String> for FunctionCall {
    #[inline]
    fn from(function_name: &String) -> Self {
        Self::name(function_name)
    }
}

impl From<&str> for FunctionCall {
    #[inline]
    fn from(function_name: &str) -> Self {
        Self::name(function_name)
    }
}

impl From<Cow<'_, str>> for FunctionCall {
    #[inline]
    fn from(function_name: Cow<str>) -> Self {
        Self::name(function_name)
    }
}

#[cfg(feature = "near-kit")]
const _: () = {
    use near_kit_primitives::protocol::FunctionCallAction;

    impl From<FunctionCallAction> for FunctionCall {
        #[inline]
        fn from(value: FunctionCallAction) -> Self {
            Self {
                function_name: value.method_name,
                args: value.args,
                deposit: value.deposit,
                gas: value.gas,
            }
        }
    }

    impl From<FunctionCall> for FunctionCallAction {
        #[inline]
        fn from(value: FunctionCall) -> Self {
            Self {
                method_name: value.function_name,
                args: value.args,
                gas: value.gas,
                deposit: value.deposit,
            }
        }
    }
};
