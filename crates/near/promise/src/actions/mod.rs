//! [`NearPromise`](crate::NearPromise) actions

mod function_call;
mod state_init;
mod transfer;

pub use self::{function_call::*, state_init::*, transfer::*};

#[cfg(feature = "borsh")]
use ::{
    near_gas::NearGas as Gas,
    near_global_contracts::{UniversalStateInit, UniversalStateInitV1},
};
use near_global_contracts::RawStateInit;
use near_token::NearToken;

use derive_more::From;

/// A single action of [`NearPromise`](crate::NearPromise).
#[must_use = "promises do nothing unless you `.build()` them"]
#[cfg_attr(
    feature = "serde",
    derive(::serde::Serialize, ::serde::Deserialize),
    cfg_attr(feature = "schemars-v0_8", derive(::schemars::JsonSchema)),
    serde(tag = "action", content = "payload", rename_all = "snake_case")
)]
#[cfg_attr(
    feature = "borsh",
    derive(::borsh::BorshSerialize, ::borsh::BorshDeserialize),
    cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema)),
    borsh(use_discriminant = true)
)]
#[cfg_attr(feature = "arbitrary", derive(::arbitrary::Arbitrary))]
#[derive(Debug, Clone, PartialEq, Eq, Hash, From)]
#[non_exhaustive]
#[repr(u8)] // matches nearcore `Action` just in case
pub enum NearAction {
    /// [`FunctionCall`]
    FunctionCall(FunctionCall) = 2,

    /// [`Transfer`]
    Transfer(Transfer) = 3,

    /// [`UniversalStateInitAction`]
    UniversalStateInit(UniversalStateInitAction) = 15,
}

impl NearAction {
    #[inline]
    pub(crate) const fn deposit(&self) -> NearToken {
        match self {
            Self::FunctionCall(FunctionCall { deposit, .. })
            | Self::Transfer(Transfer { amount: deposit })
            | Self::UniversalStateInit(UniversalStateInitAction { deposit, .. }) => *deposit,
        }
    }

    #[cfg(feature = "borsh")]
    #[inline]
    pub(crate) fn estimate_gas(&self) -> Gas {
        match self {
            Self::FunctionCall(a) => a.estimate_gas(),
            // estimated for Near Implicit AccountId of receiver
            // (most expensive one)
            Self::Transfer(_) => Gas::from_tgas(12),
            // estimated for state_init that fits in ZBA limits
            Self::UniversalStateInit(a) => a.estimate_gas(),
        }
    }
}

#[cfg(feature = "borsh")]
impl From<&UniversalStateInit> for NearAction {
    #[inline]
    fn from(state_init: &UniversalStateInit) -> Self {
        UniversalStateInitAction::from(state_init).into()
    }
}

#[cfg(feature = "borsh")]
impl From<UniversalStateInit> for NearAction {
    #[inline]
    fn from(state_init: UniversalStateInit) -> Self {
        (&state_init).into()
    }
}

#[cfg(feature = "borsh")]
impl From<UniversalStateInitV1> for NearAction {
    #[inline]
    fn from(state_init: UniversalStateInitV1) -> Self {
        UniversalStateInitAction::from(state_init).into()
    }
}

impl From<RawStateInit> for NearAction {
    #[inline]
    fn from(state_init: RawStateInit) -> Self {
        UniversalStateInitAction::from(state_init).into()
    }
}

#[cfg(feature = "near-contract")]
const _: () = {
    use near_sdk::{GasWeight, Promise};

    impl NearAction {
        pub(crate) fn append(self, p: Promise) -> Promise {
            match self {
                Self::FunctionCall(a) => p.function_call_weight(
                    a.function_name,
                    a.args,
                    a.deposit,
                    a.gas,
                    // do not distribute unused gas to outgoing promises
                    GasWeight(0),
                ),
                Self::Transfer(a) => p.transfer(a.amount),
                Self::UniversalStateInit(a) => p.universal_state_init(a.state_init, a.deposit),
            }
        }
    }
};

#[cfg(feature = "near-kit")]
const _: () = {
    use near_kit_primitives::protocol::Action;

    impl NearAction {
        #[inline]
        pub fn from_kit(action: Action) -> Option<Self> {
            Some(match action {
                Action::FunctionCall(a) => Self::FunctionCall(a.into()),
                Action::Transfer(a) => Self::Transfer(a.into()),
                Action::UniversalStateInit(a) => Self::UniversalStateInit(a.into()),
                _ => return None,
            })
        }
    }

    impl From<NearAction> for Action {
        #[inline]
        fn from(value: NearAction) -> Self {
            match value {
                NearAction::FunctionCall(a) => Self::FunctionCall(a.into()),
                NearAction::Transfer(a) => Self::Transfer(a.into()),
                NearAction::UniversalStateInit(a) => Self::UniversalStateInit(a.into()),
            }
        }
    }
};
