//! This module contains [`Wallet`] contract interface definition and its
//! [reference implementation](WalletImpl).
//!
//! [`ext_wallet`] provides a typed API for third-party contracts
//! (e.g. extensions) to construct cross-contract calls (i.e. promises)
//! to wallet contracts.
//!
//! See [`wallet!`](macro@crate::wallet) macro to define and implement wallet
//! contract variants.

use std::{collections::BTreeSet, marker::PhantomData};

use borsh::{BorshDeserialize, BorshSerialize};
use defuse_near_promise::{NearPromise, actions::NearAction};
use defuse_nep641::{AuthResolver, AuthorizationResolution};
use defuse_time::Timestamp;
use near_account_id::{AccountId, AccountIdRef};
use near_sdk::{FunctionError, Promise, env, ext_contract, json_types::Base64VecU8};

pub use crate::ContractError as Error;
pub use defuse_near_promise::contract::{Proxy, ext_proxy};

use crate::{
    Commitment, OnchainMessage, Request, SignatureScheme, State, WalletAuthorization, WalletOp,
    events::{Actor, WalletEvent},
};

pub type Result<T, E = Error> = ::core::result::Result<T, E>;

// TODO: docs, rename?
// #[ext_contract(ext_relayed_wallet)]
// pub trait RelayedWallet {
//     fn w_execute_signed(&mut self, #[serializer(borsh)] payload: Vec<u8>);
// }

/// Common interface for all wallet variants.
///
/// See:
/// * [`wallet!`](macro@crate::wallet) macro to define and implement wallet
///   contract variants
/// * [`ext_wallet`] to construct typed cross-contract calls (i.e. promises)
///   to wallet contracts from third-party contracts (e.g. extensions)
/// * [crate documentation](crate) for an overview of Wallet Contracts
#[ext_contract(ext_wallet)]
pub trait Wallet: Proxy {
    /// Execute a signed on-chain message.
    ///
    /// SHOULD be `#[payable]` and accept ANY attached deposit.
    ///
    /// MUST panic in following cases:
    /// * [`msg.chain_id`](OnchainMessage::chain_id) is from another network
    /// * [`msg.signer_id`](OnchainMessage::signer_id) doesn't match
    ///   [`env::current_account_id()`](near_sdk::env::current_account_id)
    /// * [`msg.nonce`](OnchainMessage::nonce) is already used, expired or
    ///   from the future
    /// * `proof` does not authenticate the [wallet commitment](Self::w_commitment)
    ///   or signatures are [currently disabled](WalletOp::SetSignatureMode)
    fn w_execute_signed(&mut self, msg: OnchainMessage, proof: Base64VecU8);

    /// Enable or disable authentication by signature.
    ///
    /// This method is allowed only for [enabled extensions](Self::w_is_extension_enabled) and
    /// requires to have exactly 1yN attached deposit.
    /// // TODO: check EXACTLY 1yN, not >=1yN
    ///
    /// If signature is already in specified state, the contract MUST panic.
    /// // TODO: is panicking necessary here?
    fn w_set_signature_mode(&mut self, enable: bool); // TODO: return whether was enabled?

    /// Add given account ID as an extension, i.e. grant it a full permission over this wallet,
    /// TODO: so that it can call w_proxy and other extensions-gated methods
    ///
    /// This method is allowed only for already [enabled extensions](Self::w_is_extension_enabled)
    /// and requires to have exactly 1yN attached deposit.
    ///
    /// If extension is already added, the contract MUST panic.
    /// // TODO: is panicking necessary here?
    /// // TODO: return whether an extension was added?
    fn w_add_extension(&mut self, account_id: AccountId); // TODO: return whether was added?
    fn w_remove_extension(&mut self, account_id: AccountId); // TODO: return whether was removed?

    /// Returns [`subwallet_id`](field@State::subwallet_id).
    fn w_subwallet_id(&self) -> u32;

    /// Returns whether authentication by signature is currently allowed.
    fn w_is_signature_allowed(&self) -> bool;

    /// Returns the [signer commitment](State::commitment).
    fn w_commitment(&self) -> Commitment;

    /// Returns whether an extension with given `account_id` is currently
    /// enabled. If true, this `account_id` SHOULD be allowed to call
    /// [`w_proxy()`](Proxy::w_proxy).
    // TODO: and op-related methods
    fn w_is_extension_enabled(&self, account_id: AccountId) -> bool;

    /// Returns a set of currently enabled extensions. Each returned account
    /// id SHOULD be allowed to call [`w_proxy()`](Proxy::w_proxy).
    // TODO: and op-related methods
    fn w_extensions(&self) -> BTreeSet<AccountId>;

    /// Returns a timeout (in seconds), i.e. maximum validity timespan for
    /// each nonce.
    fn w_timeout_secs(&self) -> u32;

    /// Returns a timestamp when nonces were last cleaned up.
    fn w_last_cleaned_at(&self) -> Timestamp;
}

/// Reference implementation of [`Wallet`] standard, generic over the underlying
/// [signature scheme](SignatureScheme) being used.
///
/// See [`wallet!`](macro@crate::wallet) macro to define and implement your
/// own wallet contract variant.
#[derive(BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))]
#[derive(Debug)]
#[repr(transparent)]
pub struct WalletImpl<S: SignatureScheme> {
    state: State,
    #[borsh(skip)]
    _schema: PhantomData<fn() -> S>,
}

impl<S> Wallet for WalletImpl<S>
where
    S: SignatureScheme,
{
    #[inline]
    fn w_execute_signed(&mut self, msg: OnchainMessage, proof: Base64VecU8) {
        self.execute_signed(msg, &proof.0, false)
            .unwrap_or_else(|err| err.panic());
    }

    #[inline]
    fn w_set_signature_mode(&mut self, enable: bool) {
        self.execute_extension(Request::new().internal([WalletOp::set_signature_mode(enable)])) // TODO
            .unwrap_or_else(|err| err.panic());
    }

    #[inline]
    fn w_add_extension(&mut self, account_id: AccountId) {
        self.execute_extension(Request::new().internal([WalletOp::add_extension(account_id)])) // TODO
            .unwrap_or_else(|err| err.panic());
    }

    #[inline]
    fn w_remove_extension(&mut self, account_id: AccountId) {
        self.execute_extension(Request::new().internal([WalletOp::remove_extension(account_id)])) // TODO
            .unwrap_or_else(|err| err.panic());
    }

    #[inline]
    fn w_subwallet_id(&self) -> u32 {
        self.state.subwallet_id
    }

    #[inline]
    fn w_is_signature_allowed(&self) -> bool {
        self.state.is_signature_allowed()
    }

    #[inline]
    fn w_commitment(&self) -> Commitment {
        self.state.commitment
    }

    #[inline]
    fn w_is_extension_enabled(&self, account_id: AccountId) -> bool {
        self.state.has_extension(account_id)
    }

    #[inline]
    fn w_extensions(&self) -> BTreeSet<AccountId> {
        self.state.extensions.clone()
    }

    #[inline]
    fn w_timeout_secs(&self) -> u32 {
        self.state
            .nonces
            .timeout()
            .as_secs()
            .try_into() // it's serialized as u32 in state
            .unwrap_or_else(|_| unreachable!())
    }

    #[inline]
    fn w_last_cleaned_at(&self) -> Timestamp {
        self.state.nonces.last_cleaned_at()
    }
}

impl<S: SignatureScheme> Proxy for WalletImpl<S> {
    #[inline]
    fn w_proxy(&mut self, promises: Vec<NearPromise>) -> Promise {
        self.proxy(promises).unwrap_or_else(|err| err.panic())
    }
}

impl<S: SignatureScheme> WalletImpl<S> {}

impl<S> WalletImpl<S>
where
    S: SignatureScheme,
{
    /// Execute a signed on-chain message as an [External Contract Call](https://github.com/near/NEPs/blob/master/neps/nep-0667.md).
    ///
    /// As opposed to requests relayed via [`w_execute_signed()`](Wallet::w_execute_signed) as a
    /// part of another transaction, this method requires [`msg.pay_for_gas`](field@OnchainMessage::pay_for_gas)
    /// field to be set and allows the contract itself to authorize paying for gas costs of the
    /// whole transaction from its own balance.
    pub fn __external_call(&mut self, msg: OnchainMessage, proof: &[u8]) {
        self.execute_signed(msg, proof, true)
            .unwrap_or_else(|err| err.panic());
    }

    fn execute_signed(
        &mut self,
        msg: OnchainMessage,
        proof: &[u8],
        is_external: bool,
    ) -> Result<()> {
        if !self.state.is_signature_allowed() {
            return Err(Error::SignatureDisabled);
        }

        // allow external calls only if signer has authorized paying for gas
        if is_external && !msg.pay_for_gas {
            return Err(Error::UnauthorizedGasPayment);
        }

        // check chain_id
        if msg.chain_id != env::chain_id() {
            return Err(Error::InvalidChainId);
        }

        // check signer_id
        if msg.signer_id != env::current_account_id() {
            return Err(Error::InvalidSignerId(msg.signer_id));
        }

        // calculate canonical hash in advance
        let hash = msg.try_hash().map_err(|_| Error::InvalidMessage)?;

        // commit the nonce
        self.state
            .nonces
            .commit(msg.nonce, msg.created_at, msg.timeout)?;

        // verify proof and check authenticated commitment
        if S::verify_onchain_msg(&msg, proof) != Some(self.state.commitment) {
            return Err(Error::InvalidProof);
        }

        WalletEvent::SignedMessage { hash }.emit();

        // execute the inner request
        self.execute_request(msg.request, &Actor::SignedMessage(hash))
    }

    fn execute_extension(&mut self, request: Request) -> Result<()> {
        if env::attached_deposit().is_zero() {
            return Err(Error::InsufficientDeposit);
        }

        // check whether extension is enabled
        let extension_id = env::predecessor_account_id();
        self.check_extension_enabled(&extension_id)?;

        // maybe cleanup nonces from the storage as best-effort to make it
        // available for further applying wallet-ops below
        self.state.nonces.check_cleanup();

        self.execute_request(request, &Actor::Extension(extension_id.into()))
    }

    fn execute_request(&mut self, request: Request, actor: &Actor<'_>) -> Result<()> {
        for op in request.internal {
            self.execute_op(op, actor.as_ref())?;
        }

        for promise in request.external {
            Self::build_promise(promise)?.detach();
        }

        Ok(())
    }

    fn proxy(&mut self, mut promises: Vec<NearPromise>) -> Result<Promise> {
        // TODO: unify in a separate method
        // prevent extensions FunctionCall access keys
        if env::attached_deposit().is_zero() {
            return Err(Error::InsufficientDeposit);
        }

        self.check_extension_enabled(&env::predecessor_account_id())?;

        // maybe cleanup nonces from the storage as best-effort to make it
        // available for further applying wallet-ops below
        self.state.nonces.check_cleanup();

        let last = promises.pop().ok_or(Error::EmptyPromises)?;
        for promise in promises {
            Self::build_promise(promise)?.detach();
        }

        Self::build_promise(last)
    }

    fn execute_op(&mut self, op: WalletOp, actor: Actor<'_>) -> Result<()> {
        match op {
            WalletOp::SetSignatureMode { enable } => self.set_signature_mode(enable, actor),
            WalletOp::AddExtension { account_id } => self.add_extension(account_id, actor),
            WalletOp::RemoveExtension { account_id } => self.remove_extension(&account_id, actor),
        }
    }

    fn set_signature_mode(&mut self, enable: bool, actor: Actor<'_>) -> Result<()> {
        if self.state.signature_enabled == enable {
            return Err(Error::ThisSignatureModeAlreadySet);
        }
        self.state.signature_enabled = enable;
        self.check_lockout()?;

        WalletEvent::SignatureModeSet {
            enabled: enable,
            by: actor,
        }
        .emit();

        Ok(())
    }

    fn add_extension(&mut self, account_id: AccountId, actor: Actor<'_>) -> Result<()> {
        if !self.state.extensions.insert(account_id.clone()) {
            return Err(Error::ExtensionEnabled(account_id));
        }

        WalletEvent::ExtensionAdded {
            account_id: account_id.into(),
            by: actor,
        }
        .emit();

        Ok(())
    }

    fn remove_extension(&mut self, account_id: &AccountIdRef, actor: Actor<'_>) -> Result<()> {
        if !self.state.extensions.remove(account_id) {
            return Err(Error::ExtensionNotEnabled(account_id.to_owned()));
        }
        self.check_lockout()?;

        WalletEvent::ExtensionRemoved {
            account_id: account_id.into(),
            by: actor,
        }
        .emit();

        Ok(())
    }

    #[inline]
    fn check_extension_enabled(&self, account_id: &AccountIdRef) -> Result<()> {
        if !self.state.has_extension(account_id) {
            return Err(Error::ExtensionNotEnabled(account_id.to_owned()));
        }
        Ok(())
    }

    #[inline]
    fn check_lockout(&self) -> Result<()> {
        if !self.state.signature_enabled && self.state.extensions.is_empty() {
            return Err(Error::Lockout);
        }
        Ok(())
    }

    fn build_promise(p: NearPromise) -> Result<Promise> {
        // check for no self-calls
        if p.receiver_id == env::current_account_id() {
            return Err(Error::SelfCallsNotAllowed);
        }

        // check for no unsupported actions
        if !p.actions.iter().all(|a| {
            matches!(
                a,
                NearAction::FunctionCall(_)
                    | NearAction::Transfer(_)
                    | NearAction::UniversalStateInit(_)
            )
        }) {
            // There is no support for other actions, since they operate on
            // the account itself (e.g. `DeployContract`, `AddKey` and
            // etc...) or on its subaccounts (e.g. `CreateAccount`).
            // Wallet-contracts are not self-upgradable and do not allow
            // creating subaccounts.
            return Err(Error::UnsupportedPromiseAction);
        }

        Ok(p.build())
    }
}

impl<S> AuthResolver for WalletImpl<S>
where
    S: SignatureScheme,
{
    #[inline]
    fn w_resolve_auth(
        &self,
        path: Vec<AccountId>,
        authorization: String,
    ) -> AuthorizationResolution {
        self.resolve_auth(&path, &authorization)
            .unwrap_or_else(|err| err.panic())
    }
}

impl<S> WalletImpl<S>
where
    S: SignatureScheme,
{
    fn resolve_auth(
        &self,
        path: &[AccountId],
        authorization: &str,
    ) -> Result<AuthorizationResolution> {
        let input: WalletAuthorization = serde_json::from_str(authorization)?;

        Ok(match input {
            WalletAuthorization::Signature { msg, proof } => {
                if !self.state.is_signature_allowed() {
                    return Err(Error::SignatureDisabled);
                }

                // check chain_id
                if msg.chain_id != env::chain_id() {
                    return Err(Error::InvalidChainId);
                }

                // check signer_id
                if msg.signer_id != env::current_account_id() {
                    return Err(Error::InvalidSignerId(msg.signer_id));
                }

                // check path
                if msg.path != path {
                    return Err(Error::InvalidPath);
                }

                // check timestamp
                if Timestamp::now() < msg.timestamp {
                    return Err(Error::FromTheFuture);
                }

                // verify proof and check authenticated commitment
                if S::verify_offchain_msg(&msg, &proof) != Some(self.state.commitment) {
                    return Err(Error::InvalidProof);
                }

                // authorize the payload
                AuthorizationResolution::new(msg.payload)
            }
            WalletAuthorization::Extension {
                account_id,
                authorization,
                payload,
            } => {
                // check whether extension is enabled
                self.check_extension_enabled(&account_id)?;

                // authorize the payload if and only if the extension authorizes the same one
                AuthorizationResolution::new(payload.clone()).add_pending(
                    account_id,
                    authorization,
                    payload,
                )
            }
        })
    }
}

impl<S: SignatureScheme> From<State> for WalletImpl<S> {
    #[inline]
    fn from(state: State) -> Self {
        Self {
            state,
            _schema: PhantomData,
        }
    }
}

/// Define a contract variant and implement [`Wallet`] for it by delegating to
/// [reference implementation](WalletImpl).
///
/// # Example
///
/// ```rust
/// # use core::fmt::{self, Display};
/// use defuse_wallet::{Commitment, OnchainMessage, SignatureScheme, wallet, offchain::OffchainMessage};
///
/// // Define the contract struct and impl
/// wallet! {
///     #[wallet(
///         // will be used to verify the signature
///         scheme = MyScheme,
///         // will be propagated to `#[near(contract_metadata(...))]`
///         metadata(
///             standard(standard = "wallet-<SCHEME>", version = "0.1.0"),
///         ),
///     )]
///     // `_` will be replaced by `WalletImpl<MyScheme>`
///     struct MyContract(_);
/// }
///
/// /// Signature scheme used by the wallet contract variant.
/// pub struct MyScheme;
/// impl SignatureScheme for MyScheme {
///     /// Verify the proof over the given on-chain message and return the commitment
///     /// authenticated by it.
///     fn verify_onchain_msg(msg: &OnchainMessage, proof: &[u8]) -> Option<Commitment> {
///         todo!("verify `proof` over `msg`")
///     }
///
///     /// Verify the proof over the given off-chain message and return the commitment
///     /// authenticated by it.
///     fn verify_offchain_msg(msg: &OffchainMessage, proof: &[u8]) -> Option<Commitment> {
///         todo!("verify `proof` over `msg`")
///     }
/// }
/// ```
#[macro_export]
macro_rules! wallet {
    (
        #[wallet(
            scheme = $schema:ty,
            metadata($($metadata:meta),+ $(,)?) $(,)?
        )]
        $(#[$attrs:meta])*
        $vis:vis struct $contract:ident(_);
    ) => {
        #[$crate::near_sdk::near(
            contract_state(key = $crate::STATE_KEY),
            contract_metadata(
                standard(standard = "wallet", version = "1.0.0"),
                standard(standard = "proxy",  version = "1.0.0"),
                standard(standard = "nep641", version = "1.0.0"),
                standard(standard = "nep667", version = "1.0.0"),
                $($metadata),+
            )
        )]
        $(#[$attrs])*
        #[derive($crate::near_sdk::PanicOnDefault)]
        #[repr(transparent)]
        $vis struct $contract($crate::contract::WalletImpl<$schema>);

        #[$crate::near_sdk::near]
        impl $crate::contract::Wallet for $contract {
            /// Execute a signed on-chain message.
            ///
            /// SHOULD be `#[payable]` and accept ANY attached deposit.
            #[payable]
            fn w_execute_signed(
                &mut self,
                msg: $crate::OnchainMessage,
                proof: $crate::near_sdk::json_types::Base64VecU8,
            ) {
                self.0.w_execute_signed(msg, proof);
            }

            // TODO: docs
            #[payable]
            fn w_set_signature_mode(&mut self, enable: bool) {
                self.0.w_set_signature_mode(enable);
            }
            #[payable]
            fn w_add_extension(&mut self, account_id: $crate::AccountId) {
                self.0.w_add_extension(account_id);
            }
            #[payable]
            fn w_remove_extension(&mut self, account_id: $crate::AccountId) {
                self.0.w_remove_extension(account_id);
            }

            /// Returns `subwallet_id`.
            fn w_subwallet_id(&self) -> ::core::primitive::u32 {
                self.0.w_subwallet_id()
            }

            /// Returns whether authentication by signature is currently allowed.
            fn w_is_signature_allowed(&self) -> ::core::primitive::bool {
                self.0.w_is_signature_allowed()
            }

            /// Returns the wallet's signer commitment.
            fn w_commitment(&self) -> $crate::Commitment {
                self.0.w_commitment()
            }

            /// Returns whether an extension with given `account_id` is
            /// currently enabled. If true, this `account_id` SHOULD be
            /// allowed to call `w_execute_extension()`.
            fn w_is_extension_enabled(&self, account_id: $crate::AccountId) -> ::core::primitive::bool {
                self.0.w_is_extension_enabled(account_id)
            }

            /// Returns a set of currently enabled extensions. Each returned
            /// account id SHOULD be allowed to call `w_execute_extension()`.
            fn w_extensions(&self) -> ::std::collections::BTreeSet<$crate::AccountId> {
                self.0.w_extensions()
            }

            /// Returns a timeout (in seconds), i.e. maximum validity
            /// timespan for each nonce.
            fn w_timeout_secs(&self) -> ::core::primitive::u32 {
                self.0.w_timeout_secs()
            }

            /// Returns a timestamp when nonces were last cleaned up.
            fn w_last_cleaned_at(&self) -> $crate::Timestamp {
                self.0.w_last_cleaned_at()
            }
        }

        #[$crate::near_sdk::near]
        impl $crate::contract::Proxy for $contract {
            /// Dispatch promises on behalf of the this account, making it a predecessor of all outgoing
            /// calls. On success, returns the **last specified** promise, [detaching]($crate::near_sdk::Promise::detach)
            /// all preceding ones.
            ///
            /// Promises execute independenly and may complete in any order. In particular, the returned
            /// promise may resolve before any of detached promises.
            ///
            /// Implementations SHOULD whitelist allowed callers of this method and require a non-zero
            /// attched deposit. They MAY impose any additional restrictions, such as allowlists of
            /// receivers or supported actions.
            ///
            /// # Panics
            ///
            /// Panics if `promises` is empty.
            #[payable]
            fn w_proxy(&mut self, promises: ::std::vec::Vec<$crate::NearPromise>) -> $crate::near_sdk::Promise {
                self.0.w_proxy(promises)
            }
        }

        #[$crate::near_sdk::near]
        impl $contract {
            /// Execute a signed on-chain message as an [External Contract Call](https://github.com/near/NEPs/blob/master/neps/nep-0667.md).
            pub fn __external_call(
                &mut self,
                #[serializer(borsh)] msg: $crate::OnchainMessage,
                #[serializer(borsh)] proof: ::std::vec::Vec<::core::primitive::u8>,
            ) {
                self.0.__external_call(msg, &proof);
            }
        }

        #[$crate::near_sdk::near]
        impl $crate::offchain::AuthResolver for $contract {
            /// Resolve offchain authorization.
            fn w_resolve_auth(
                &self,
                path: ::std::vec::Vec<$crate::AccountId>,
                authorization: ::std::string::String,
            ) -> $crate::offchain::AuthorizationResolution {
                self.0.w_resolve_auth(path, authorization)
            }
        }
    };
}
