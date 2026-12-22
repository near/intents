#[cfg(feature = "serde")]
use defuse_near_promise::actions::FunctionCall;
use near_account_id::AccountId;

/// An internal operation to perform on wallet-contract's [state](crate::State).
#[cfg_attr(feature = "arbitrary", derive(::arbitrary::Arbitrary))]
#[cfg_attr(
    feature = "serde",
    derive(::serde::Serialize, ::serde::Deserialize),
    cfg_attr(feature = "schemars-v0_8", derive(::schemars::JsonSchema)),
    serde(rename_all = "snake_case")
)]
#[cfg_attr(
    feature = "borsh",
    derive(::borsh::BorshSerialize, ::borsh::BorshDeserialize),
    cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema)),
    borsh(use_discriminant = true)
)]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
// TODO: #[non_exhaustive]?
#[repr(u8)]
pub enum WalletOp {
    /// Enable or disable authentication by signature.
    ///
    /// If signature mode is already in specified state, the contract MUST panic.
    SetSignatureMode { enable: bool } = 0,

    /// Add an extension with given `AccountId`.
    ///
    /// If this extension is already enabled, the contract MUST panic.
    AddExtension { account_id: AccountId } = 1,

    /// Remove an extension with given `AccountId`.
    ///
    /// If this extension is not currently enabled, the contract MUST panic.
    RemoveExtension { account_id: AccountId } = 2,
}

impl WalletOp {
    #[inline]
    pub const fn set_signature_mode(enable: bool) -> Self {
        Self::SetSignatureMode { enable }
    }

    #[inline]
    pub const fn enable_signature() -> Self {
        Self::set_signature_mode(true)
    }

    #[inline]
    pub const fn disable_signature() -> Self {
        Self::set_signature_mode(false)
    }

    #[inline]
    pub fn add_extension(account_id: impl Into<AccountId>) -> Self {
        Self::AddExtension {
            account_id: account_id.into(),
        }
    }

    #[inline]
    pub fn remove_extension(account_id: impl Into<AccountId>) -> Self {
        Self::RemoveExtension {
            account_id: account_id.into(),
        }
    }

    // TODO: docs, rename?
    #[cfg(feature = "serde")]
    pub fn as_extension_call(&self) -> FunctionCall {
        use defuse_near_promise::{Gas, NearToken};
        use serde_json::json;

        match self {
            Self::SetSignatureMode { enable } => FunctionCall::name("w_set_signature_mode")
                .attach_deposit(NearToken::from_yoctonear(1))
                .gas_exact(Gas::from_tgas(5)) // TODO: is it enough gas
                .args_json(json!({"enable": enable})),
            Self::AddExtension { account_id } => FunctionCall::name("w_add_extension")
                .attach_deposit(NearToken::from_yoctonear(1))
                .gas_exact(Gas::from_tgas(5))
                .args_json(json!({"account_id": account_id})),
            Self::RemoveExtension { account_id } => FunctionCall::name("w_remove_extension")
                .attach_deposit(NearToken::from_yoctonear(1))
                .gas_exact(Gas::from_tgas(5))
                .args_json(json!({"account_id": account_id})),
        }
    }
}
