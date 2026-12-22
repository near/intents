pub mod actions;
#[cfg(feature = "near-contract")]
pub mod contract;

pub use near_account_id::{AccountId, AccountIdRef};
pub use near_gas::NearGas as Gas;
pub use near_global_contracts::{
    GlobalContractId, PublicKeyHandle, RawStateInit, UniversalStateInit, UniversalStateInitV1,
};
pub use near_token::NearToken;

use self::actions::{FunctionCall, NearAction, Transfer, UniversalStateInitAction};

#[must_use = "promises do nothing unless you `.build()` them"]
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
/// A single outgoing promise
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NearPromise {
    /// Receiver of the receipt to be created.
    pub receiver_id: AccountId,

    /// Receiver for refunds of failed or unused NEAR deposits.
    /// By default, it's the caller's account itself.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub refund_to: Option<AccountId>,

    /// Actions to execute within this promise.
    pub actions: Vec<NearAction>,
}

impl NearPromise {
    /// Create a new promise to given `receiver_id`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_near_promise::{AccountIdRef, NearPromise};
    /// # let account_id = AccountIdRef::new_or_panic("ft.near");
    /// let p = NearPromise::new(account_id);
    ///
    /// assert_eq!(p.receiver_id, account_id);
    /// ```
    #[inline]
    pub fn new(receiver_id: impl Into<AccountId>) -> Self {
        Self {
            receiver_id: receiver_id.into(),
            refund_to: None,
            actions: Vec::new(),
        }
    }

    /// Create a new promise to the receiver derived from given initialization state and
    /// add an action to [initialize](Self::state_init) it.
    #[inline]
    pub fn init(state_init: impl Into<RawStateInit>, deposit: NearToken) -> Self {
        let state_init = state_init.into();
        Self::new(state_init.derive_account_id_unchecked()).state_init(state_init, deposit)
    }

    /// Set an account where all failed/unused deposits should be refunded
    /// instead of the caller contract itself.
    #[inline]
    pub fn refund_to(mut self, account_id: impl Into<AccountId>) -> Self {
        self.refund_to = Some(account_id.into());
        self
    }

    /// Initialize the receiver with given initialization state and deposit given amount
    /// for storage staking.
    ///
    /// The attached amount will only be used for storage staking in case when the receiver
    /// account gets initialized by this action. Unused amount, if any, will be refunded to
    /// [`refund_to`](field@Self::refund_to) or predecessor, otherwise.
    #[inline]
    pub fn state_init(self, state_init: impl Into<RawStateInit>, deposit: NearToken) -> Self {
        self.add_action(UniversalStateInitAction::new(state_init).deposit(deposit))
    }

    /// Add an action to transfer a given amount of NEAR tokens to the receiver.
    #[inline]
    pub fn transfer(self, amount: NearToken) -> Self {
        self.add_action(Transfer { amount })
    }

    /// Add `FunctionCall` action to this promise
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use serde_json::json;
    /// # use defuse_near_promise::{
    /// #    AccountIdRef, Gas, NearPromise, NearToken,
    /// #    actions::FunctionCall,
    /// # };
    /// # let contract_id = AccountIdRef::new_or_panic("ft.near");
    /// let _ = NearPromise::new(contract_id)
    ///     .function_call(
    ///         FunctionCall::name("ft_transfer_call")
    ///             .args_json(&json!({
    ///                 "receiver_id": "receiver.near",
    ///                 "amount": "1000",
    ///                 "msg": "...",
    ///             }))
    ///             .attach_deposit(NearToken::from_yoctonear(1))
    ///             .gas(Gas::from_tgas(100)),
    ///     );
    /// ```
    #[inline]
    pub fn function_call(self, action: impl Into<FunctionCall>) -> Self {
        self.add_action(action.into())
    }

    /// Add given action to this promise.
    #[inline]
    pub fn add_action(mut self, action: impl Into<NearAction>) -> Self {
        self.actions.push(action.into());
        self
    }

    /// Add given actions to this promise.
    #[inline]
    pub fn add_actions(mut self, actions: impl IntoIterator<Item = NearAction>) -> Self {
        self.actions.extend(actions);
        self
    }

    /// Returns whether the promise is no-op, i.e. list of actions is empty.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_near_promise::{AccountIdRef, NearPromise};
    /// # let account_id = AccountIdRef::new_or_panic("account.near");
    /// let p = NearPromise::new(account_id);
    ///
    /// assert!(p.is_empty());
    /// ```
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }

    /// Returns total NEAR deposit for all actions in this promise.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_near_promise::{
    /// #    AccountIdRef, NearPromise, NearToken,
    /// #    actions::FunctionCall,
    /// # };
    /// # let contract_id = AccountIdRef::new_or_panic("ft.near");
    /// let p = NearPromise::new(contract_id)
    ///     .transfer(NearToken::from_near(1))
    ///     .function_call(
    ///         FunctionCall::name("foo")
    ///             .attach_deposit(NearToken::from_near(2)),
    ///     );
    ///
    /// assert_eq!(p.total_deposit(), NearToken::from_near(3));
    /// ```
    #[inline]
    pub fn total_deposit(&self) -> NearToken {
        self.actions
            .iter()
            .map(NearAction::deposit)
            .fold(NearToken::ZERO, NearToken::saturating_add)
    }

    /// Returns an esitmate of mininum gas required to execute all actions in this promise.
    /// Note that real execution costs may differ when executed on-chain.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_near_promise::{
    /// #    AccountIdRef, Gas, NearPromise,
    /// #    actions::FunctionCall,
    /// # };
    /// # let contract_id = AccountIdRef::new_or_panic("ft.near");
    /// let p = NearPromise::new(contract_id)
    ///     .function_call(FunctionCall::name("foo").gas(Gas::from_tgas(20)))
    ///     .function_call(FunctionCall::name("bar").gas(Gas::from_tgas(35)));
    ///
    /// assert!(p.estimate_gas() >= Gas::from_tgas(55));
    /// ```
    #[cfg(feature = "borsh")]
    #[inline]
    pub fn estimate_gas(&self) -> Gas {
        const PROMISE_CREATE_BASE: Gas = Gas::from_ggas(500);

        self.actions
            .iter()
            .map(NearAction::estimate_gas)
            .fold(PROMISE_CREATE_BASE, Gas::saturating_add)
    }

    /// Build [`near_sdk::Promise`] for execution
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_near_promise::{AccountIdRef, NearPromise, NearToken};
    /// # let account_id = AccountIdRef::new_or_panic("ft.near");
    /// let p = NearPromise::new(account_id)
    ///     .transfer(NearToken::from_near(1));
    ///
    /// // build and detach
    /// p.build().detach();
    /// ```
    #[cfg(feature = "near-contract")]
    pub fn build(self) -> ::near_sdk::Promise {
        let mut p = ::near_sdk::Promise::new(self.receiver_id);

        if let Some(refund_to) = self.refund_to {
            p = p.refund_to(refund_to);
        }

        self.actions
            .into_iter()
            .fold(p, |p, action| action.append(p))
    }
}

impl Extend<NearAction> for NearPromise {
    #[inline]
    fn extend<T: IntoIterator<Item = NearAction>>(&mut self, iter: T) {
        self.actions.extend(iter);
    }
}

#[cfg(feature = "borsh")]
impl From<&UniversalStateInit> for NearPromise {
    #[inline]
    fn from(state_init: &UniversalStateInit) -> Self {
        RawStateInit::from(state_init).into()
    }
}

#[cfg(feature = "borsh")]
impl From<UniversalStateInit> for NearPromise {
    #[inline]
    fn from(state_init: UniversalStateInit) -> Self {
        (&state_init).into()
    }
}

#[cfg(feature = "borsh")]
impl From<UniversalStateInitV1> for NearPromise {
    #[inline]
    fn from(state_init: UniversalStateInitV1) -> Self {
        RawStateInit::from(state_init).into()
    }
}

impl From<RawStateInit> for NearPromise {
    #[inline]
    fn from(state_init: RawStateInit) -> Self {
        Self::init(state_init, NearToken::ZERO)
    }
}

#[cfg(all(test, feature = "borsh"))]
mod tests {
    use hex_literal::hex;
    use rstest::rstest;

    use super::*;

    const RECEIVER_ID: &AccountIdRef = AccountIdRef::new_or_panic("receiver.near");
    const REFUND_TO: &AccountIdRef = AccountIdRef::new_or_panic("refund.near");
    const GLOBAL_ID: &AccountIdRef = AccountIdRef::new_or_panic("global.near");

    #[rstest]
    #[case::receiver_id(
        NearPromise::new(RECEIVER_ID)
            .refund_to(REFUND_TO)
            .function_call(
                FunctionCall::name("foo")
                    .args([0x12, 0x34, 0x56, 0x78])
                    .attach_deposit(NearToken::from_near(2))
                    .gas(Gas::from_tgas(42))
                    .unused_gas_weight(2)
            )
            .transfer(NearToken::from_near(3)),
        hex!("0d00000072656365697665722e6e656172010b000000726566756e642e6e656172020000000203000000666f6f040000001234567800000042db999d3784a701000000000000a014e332260000020000000000000003000000e3c8666c53467b020000000000"),
    )]
    #[case::state_init(
        NearPromise::init(
            UniversalStateInitV1::default().with_code(GLOBAL_ID.to_owned()),
            NearToken::from_near(1),
        )
            .refund_to(REFUND_TO)
            .function_call(
                FunctionCall::name("foo")
                    .args([0x12, 0x34, 0x56, 0x78])
                    .attach_deposit(NearToken::from_near(2))
                    .gas(Gas::from_tgas(42))
                    .unused_gas_weight(2)
            )
            .transfer(NearToken::from_near(3)),
        hex!("360000003075366e737132367a316a6a7a793471716b3234707971626d7a7933746d79686164737135376d726b77616532343563337232733030010b000000726566756e642e6e656172030000000f1a0000000001010b000000676c6f62616c2e6e6561720000000000000000000000a1edccce1bc2d30000000000000203000000666f6f040000001234567800000042db999d3784a701000000000000a014e332260000020000000000000003000000e3c8666c53467b020000000000"),
    )]
    fn borsh_has_not_changed(#[case] p: NearPromise, #[case] expected: impl Into<Vec<u8>>) {
        let serialized = borsh::to_vec(&p).unwrap();
        assert_eq!(serialized, expected.into());

        let deserialized: NearPromise = borsh::from_slice(&serialized).unwrap();
        assert_eq!(deserialized, p);
    }
}
