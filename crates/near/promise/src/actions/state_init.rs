#[cfg(feature = "borsh")]
use ::{
    near_gas::NearGas as Gas,
    near_global_contracts::{UniversalStateInit, UniversalStateInitV1},
};
use near_global_contracts::RawStateInit;
use near_token::NearToken;

/// `UniversalStateInit` [action](crate::actions::NearAction)
/// as per [NEP-655](https://github.com/near/NEPs/blob/master/neps/nep-0655.md)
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
pub struct UniversalStateInitAction {
    /// Initialization state for the receiver account
    pub state_init: RawStateInit,

    /// Amount to attach for storage staking in case when the receiver account gets initialized
    /// by this action. Unused amount, if any, will be refunded to
    /// [`refund_to`](field@crate::NearPromise::refund_to) or predecessor, otherwise.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "NearToken::is_zero")
    )]
    pub deposit: NearToken,
}

impl UniversalStateInitAction {
    /// Initialize an account with given state init.
    ///
    /// By default, no deposit is attached for storage staking. See [`.deposit()`](Self::deposit)
    /// to attach some.
    #[inline]
    pub fn new(state_init: impl Into<RawStateInit>) -> Self {
        Self {
            state_init: state_init.into(),
            deposit: NearToken::ZERO,
        }
    }

    /// Attach given amount for the storage staking in case when the receiver account gets
    /// initialized by this action. Unused amount, if any, will be refunded to
    /// [`refund_to`](field@crate::NearPromise::refund_to) or predecessor, otherwise.
    #[inline]
    pub const fn deposit(mut self, deposit: NearToken) -> Self {
        self.deposit = deposit;
        self
    }

    #[cfg(feature = "borsh")]
    pub(crate) fn estimate_gas(&self) -> Gas {
        const STATE_INIT_BASE: Gas = Gas::from_tgas(9);
        const STATE_INIT_PER_RAW_BYTE: Gas = Gas::from_gas(160_000_000);

        const STATE_INIT_PER_STOAGE_ENTRY: Gas = Gas::from_ggas(210);
        const STATE_INIT_PER_ACCESS_KEY: Gas = Gas::from_ggas(210);

        STATE_INIT_BASE
            .saturating_add(
                STATE_INIT_PER_RAW_BYTE
                    .saturating_mul(self.state_init.0.len().try_into().unwrap_or(u64::MAX)),
            )
            .saturating_add(
                // TODO: verify canonical?...
                match UniversalStateInit::try_from(&self.state_init) {
                    Ok(UniversalStateInit::V1(state_init)) => STATE_INIT_PER_STOAGE_ENTRY
                        .saturating_mul(state_init.data.len().try_into().unwrap_or(u64::MAX))
                        .saturating_add(STATE_INIT_PER_ACCESS_KEY.saturating_mul(
                            state_init.access_keys.len().try_into().unwrap_or(u64::MAX),
                        )),
                    Err(_) => {
                        // If borsh deserialization has failed, then it can mean one of two things:
                        // * either this state_init is invalid - it will fail on-chain anyway;
                        // * or it (or one of its access keys) is of a newer version that this crate
                        //   version doesn't yet support.
                        //
                        // In case of the latter, we assume that the newer state init version still
                        // has `data` field with key/value storage entries and that they're charged
                        // at the same price. If so, then here we assume the most common case when
                        // there was only a single entry or a single access key (they cost
                        // approximately the same).
                        STATE_INIT_PER_STOAGE_ENTRY // assume a single entry / access key
                    }
                },
            )
    }
}

#[cfg(feature = "borsh")]
impl From<&UniversalStateInit> for UniversalStateInitAction {
    #[inline]
    fn from(state_init: &UniversalStateInit) -> Self {
        Self::new(state_init)
    }
}

#[cfg(feature = "borsh")]
impl From<UniversalStateInit> for UniversalStateInitAction {
    #[inline]
    fn from(state_init: UniversalStateInit) -> Self {
        (&state_init).into()
    }
}

#[cfg(feature = "borsh")]
impl From<UniversalStateInitV1> for UniversalStateInitAction {
    #[inline]
    fn from(state_init: UniversalStateInitV1) -> Self {
        UniversalStateInit::from(state_init).into()
    }
}

impl From<RawStateInit> for UniversalStateInitAction {
    #[inline]
    fn from(state_init: RawStateInit) -> Self {
        Self::new(state_init)
    }
}

#[cfg(feature = "near-kit")]
const _: () = {
    use near_kit_primitives::protocol::UniversalStateInitAction as KitUniversalStateInitAction;

    impl From<KitUniversalStateInitAction> for UniversalStateInitAction {
        #[inline]
        fn from(value: KitUniversalStateInitAction) -> Self {
            Self {
                state_init: value.state_init,
                deposit: value.deposit,
            }
        }
    }

    impl From<UniversalStateInitAction> for KitUniversalStateInitAction {
        #[inline]
        fn from(value: UniversalStateInitAction) -> Self {
            Self {
                state_init: value.state_init,
                deposit: value.deposit,
            }
        }
    }
};

#[cfg(test)]
mod tests {

    use std::collections::BTreeSet;

    use near_global_contracts::GlobalContractId;

    use super::*;

    #[test]
    fn estimate_gas_zba() {
        let estimate = UniversalStateInitAction {
            // TODO: use constructor
            state_init: UniversalStateInit::V1(UniversalStateInitV1 {
                code: Some(GlobalContractId::AccountId(
                    "longlonglonglonglonglonglonglonglonglonglonglonglonglonglonglong"
                        .parse()
                        .unwrap(),
                )),
                data: (0..=16).map(|i| (vec![i], vec![])).collect(),
                access_keys: BTreeSet::new(),
            })
            .to_raw(),
            deposit: NearToken::from_near(1),
        }
        .estimate_gas();

        assert!(
            estimate <= Gas::from_tgas(15),
            "DeterministicStateInit for deterministic account within ZBA limits should be no greater than 15 TGas",
        );
    }
}
