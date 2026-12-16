//! This module contains [`Wallet`] contract interface definition and its
//! [reference implementation](WalletImpl).
//!
//! [`ext_wallet`] module provies a typed API for third-party contracts
//! (e.g. extensions) to construct cross-contract calls (i.e. promises)
//! to wallet contracts.
//!
//! See [`wallet!`](macro@crate::wallet) macro to define and implement wallet
//! contract variants.

use std::{collections::BTreeSet, fmt::Display};

use borsh::{BorshDeserialize, BorshSerialize};
use defuse_near_promise::{NearPromise, actions::NearAction};
use defuse_nep641::{AuthResolver, AuthorizationResolution};
use defuse_time::Timestamp;
use impl_tools::autoimpl;
use near_account_id::{AccountId, AccountIdRef};
use near_sdk::{FunctionError, Promise, env, ext_contract, json_types::Base64VecU8};

pub use crate::ContractError as Error;
use crate::{
    Request, RequestMessage, SignatureSchema, State, WalletAuthorization, WalletOp,
    events::{Actor, WalletEvent},
};

pub type Result<T, E = Error> = ::core::result::Result<T, E>;

/// Wallet contract interface.
///
/// See:
/// * [`wallet!`](macro@crate::wallet) macro to define and implement wallet
///   contract variants
/// * [`ext_wallet`] to construct typed cross-contract calls (i.e. promises)
///   to wallet contracts from third-party contracts (e.g. extensions)
/// * [crate documentation](crate) for an overview of Wallet Contracts
// TODO: split in separate simple traits?
#[ext_contract(ext_wallet)]
pub trait Wallet {
    /// Execute a signed request message.
    ///
    /// SHOULD be `#[payable]` and accept ANY attached deposit.
    ///
    /// MUST panic in following cases:
    /// * [`msg.chain_id`](RequestMessage::chain_id) is from another network
    /// * [`msg.signer_id`](RequestMessage::signer_id) doesn't match
    ///   [`env::current_account_id()`](near_sdk::env::current_account_id)
    /// * [`msg.nonce`](RequestMessage::nonce) is already used, expired or
    ///   from the future
    /// * `proof` is [invalid](SignatureSchema::verify_request_msg) or signature is
    ///   [currently disabled](WalletOp::SetSignatureMode)
    fn w_execute_signed(&mut self, msg: RequestMessage, proof: Base64VecU8);

    /// Execute a request from an [enabled extension](WalletOp::AddExtension).
    ///
    /// SHOULD be `#[payable]` and accept ANY **non-zero** attached deposit.
    ///
    /// MUST panic in following cases:
    /// * zero deposit was attached
    /// * [`env::predecessor_account_id()`](near_sdk::env::predecessor_account_id)
    ///   extension is not enabled
    fn w_execute_extension(&mut self, request: Request);

    /// Returns [`subwallet_id`](field@State::subwallet_id).
    fn w_subwallet_id(&self) -> u32;

    /// Returns whether authentication by signature is currently allowed.
    fn w_is_signature_allowed(&self) -> bool;

    /// Returns a string representation of the wallet's public key
    /// (or other authentication identity).
    fn w_public_key(&self) -> String;

    /// Returns whether an extension with given `account_id` is currently
    /// enabled. If true, this `account_id` SHOULD be allowed to call
    /// [`w_execute_extension()`](Self::w_execute_extension).
    fn w_is_extension_enabled(&self, account_id: AccountId) -> bool;

    /// Returns a set of currently enabled extensions. Each returned account
    /// id SHOULD be allowed to call [`w_execute_extension()`](Self::w_execute_extension).
    fn w_extensions(&self) -> BTreeSet<AccountId>;

    /// Returns a timeout (in seconds), i.e. maximum validity timespan for
    /// each nonce.
    fn w_timeout_secs(&self) -> u32;

    /// Returns a timestamp when nonces were last cleaned up.
    fn w_last_cleaned_at(&self) -> Timestamp;
}

/// Reference implementation of [`Wallet`] standard, generic over the underlying
/// [signature schema](SignatureSchema) being used.
///
/// See [`wallet!`](macro@crate::wallet) macro to define and implement your
/// own wallet contract variant.
#[derive(BorshSerialize, BorshDeserialize)]
#[cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))]
#[autoimpl(Debug where S::PublicKey: trait)]
#[repr(transparent)]
pub struct WalletImpl<S: SignatureSchema>(
    #[borsh(bound(
        serialize = "S::PublicKey: BorshSerialize",
        deserialize = "S::PublicKey: BorshDeserialize",
    ))]
    #[cfg_attr(feature = "borsh-schema", borsh(schema(params = "S => S::PublicKey")))]
    State<S::PublicKey>,
);

impl<S> Wallet for WalletImpl<S>
where
    S: SignatureSchema<PublicKey: Display>,
{
    #[inline]
    fn w_execute_signed(&mut self, msg: RequestMessage, proof: Base64VecU8) {
        self.execute_signed(msg, &proof.0, false)
            .unwrap_or_else(|err| err.panic());
    }

    #[inline]
    fn w_execute_extension(&mut self, request: Request) {
        self.execute_extension(request)
            .unwrap_or_else(|err| err.panic());
    }

    #[inline]
    fn w_subwallet_id(&self) -> u32 {
        self.0.subwallet_id
    }

    #[inline]
    fn w_is_signature_allowed(&self) -> bool {
        self.0.is_signature_allowed()
    }

    #[inline]
    fn w_public_key(&self) -> String {
        self.0.public_key.to_string()
    }

    #[inline]
    fn w_is_extension_enabled(&self, account_id: AccountId) -> bool {
        self.0.has_extension(account_id)
    }

    #[inline]
    fn w_extensions(&self) -> BTreeSet<AccountId> {
        self.0.extensions.clone()
    }

    #[inline]
    fn w_timeout_secs(&self) -> u32 {
        self.0
            .nonces
            .timeout()
            .as_secs()
            .try_into() // it's serialized as u32 in state
            .unwrap_or_else(|_| unreachable!())
    }

    #[inline]
    fn w_last_cleaned_at(&self) -> Timestamp {
        self.0.nonces.last_cleaned_at()
    }
}

impl<S> WalletImpl<S>
where
    S: SignatureSchema,
{
    /// Execute a signed request as an [External Contract Call](https://github.com/near/NEPs/blob/master/neps/nep-0667.md).
    ///
    /// As opposed to requests relayed via [`w_execute_signed()`](Wallet::w_execute_signed) as a
    /// part of another transaction, this method requires [`msg.pay_for_gas`](field@RequestMessage::pay_for_gas)
    /// field to be set and allows the contract itself to authorize paying for gas costs of the
    /// whole transaction from its own balance.
    pub fn __external_call(&mut self, msg: RequestMessage, proof: &[u8]) {
        self.execute_signed(msg, proof, true)
            .unwrap_or_else(|err| err.panic());
    }

    fn execute_signed(
        &mut self,
        msg: RequestMessage,
        proof: &[u8],
        is_external: bool,
    ) -> Result<()> {
        if !self.0.is_signature_allowed() {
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

        // commit the nonce
        self.0
            .nonces
            .commit(msg.nonce, msg.created_at, msg.timeout)?;

        // verify signature
        if !S::verify_request_msg(&self.0.public_key, &msg, proof) {
            return Err(Error::InvalidSignature);
        }

        let hash = msg.hash();
        WalletEvent::SignedRequest { hash }.emit();

        self.execute_request(msg.request, &Actor::SignedRequest(hash))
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
        self.0.nonces.check_cleanup();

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

    fn execute_op(&mut self, op: WalletOp, actor: Actor<'_>) -> Result<()> {
        match op {
            WalletOp::SetSignatureMode { enable } => self.set_signature_mode(enable, actor),
            WalletOp::AddExtension { account_id } => self.add_extension(account_id, actor),
            WalletOp::RemoveExtension { account_id } => self.remove_extension(&account_id, actor),
        }
    }

    fn set_signature_mode(&mut self, enable: bool, actor: Actor<'_>) -> Result<()> {
        if self.0.signature_enabled == enable {
            return Err(Error::ThisSignatureModeAlreadySet);
        }
        self.0.signature_enabled = enable;
        self.check_lockout()?;

        WalletEvent::SignatureModeSet {
            enabled: enable,
            by: actor,
        }
        .emit();

        Ok(())
    }

    fn add_extension(&mut self, account_id: AccountId, actor: Actor<'_>) -> Result<()> {
        if !self.0.extensions.insert(account_id.clone()) {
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
        if !self.0.extensions.remove(account_id) {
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
        if !self.0.has_extension(account_id) {
            return Err(Error::ExtensionNotEnabled(account_id.to_owned()));
        }
        Ok(())
    }

    #[inline]
    fn check_lockout(&self) -> Result<()> {
        if !self.0.signature_enabled && self.0.extensions.is_empty() {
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
    S: SignatureSchema,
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
    S: SignatureSchema,
{
    fn resolve_auth(
        &self,
        path: &[AccountId],
        authorization: &str,
    ) -> Result<AuthorizationResolution> {
        let input: WalletAuthorization = serde_json::from_str(authorization)?;

        Ok(match input {
            WalletAuthorization::Signature { msg, proof } => {
                if !self.0.is_signature_allowed() {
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

                // verify signature
                if !S::verify_offchain_msg(&self.0.public_key, &msg, &proof) {
                    return Err(Error::InvalidSignature);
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

impl<S: SignatureSchema> From<State<S::PublicKey>> for WalletImpl<S> {
    #[inline]
    fn from(state: State<S::PublicKey>) -> Self {
        Self(state)
    }
}

/// Define a contract variant and implement [`Wallet`] for it by delegating to
/// [reference implementation](WalletImpl).
///
/// # Example
///
/// ```rust
/// # use core::fmt::{self, Display};
/// use defuse_wallet::{RequestMessage, SignatureSchema, wallet, offchain::OffchainMessage};
/// use near_sdk::near;
///
/// // Define the contract struct and impl
/// wallet! {
///     #[wallet(
///         // will be used to verify the signature
///         schema = MySchema,
///         // will be propagated to `#[near(contract_metadata(...))]`
///         metadata(
///             standard(standard = "wallet-<SCHEMA>", version = "0.1.0"),
///         ),
///     )]
///     // `_` will be replaced by `WalletImpl<MySchema>`
///     struct MyContract(_);
/// }
///
/// /// Signature schema used by the wallet contract variant.
/// pub struct MySchema;
/// impl SignatureSchema for MySchema {
///     /// Public key stored in the contract's state.
///     type PublicKey = MyPublicKey;
///
///    /// Verify given proof over the request message in respect to the public
///    /// key and return whether verification passed.
///    ///
///    /// Used by the `w_execute_signed(msg, proof)` contract method.
///     fn verify_request_msg(public_key: &Self::PublicKey, msg: &RequestMessage, proof: &[u8]) -> bool {
///         todo!("verify signature over `msg` against the public key")
///     }
///
///    /// Verify given proof over the NEP-641 offchain message in respect to the public key
///    /// and return whether verification passed.
///    ///
///    /// Used by the `w_resolve_auth(path, authorization)` contract method.
///     fn verify_offchain_msg(public_key: &Self::PublicKey, msg: &OffchainMessage, proof: &[u8]) -> bool {
///         todo!("verify signature over `msg` against the public key")
///     }
/// }
///
/// // Public key is stored in the contract's state.
/// #[near(serializers = [borsh])]
/// pub struct MyPublicKey([u8; 64]);
///
/// // `Display` is needed for `w_public_key()` contract method.
/// impl Display for MyPublicKey {
///     fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
///         write!(f, "<CURVE>:{}", bs58::encode(&self.0).into_string())
///     }
/// }
/// ```
#[macro_export]
macro_rules! wallet {
    (
        #[wallet(
            schema = $schema:ty,
            metadata($($metadata:meta),+ $(,)?) $(,)?
        )]
        $(#[$attrs:meta])*
        $vis:vis struct $contract:ident(_);
    ) => {
        #[$crate::near_sdk::near(
            contract_state(key = $crate::STATE_KEY),
            contract_metadata(
                standard(standard = "wallet", version = "1.0.0"),
                standard(standard = "nep641", version = "1.0.0"),
                $($metadata),+
            )
        )]
        $(#[$attrs])*
        #[derive($crate::near_sdk::PanicOnDefault)]
        #[repr(transparent)]
        $vis struct $contract($crate::contract::WalletImpl<$schema>);

        #[$crate::near_sdk::near]
        impl $crate::contract::Wallet for $contract {
            /// Execute a signed request message.
            ///
            /// SHOULD be `#[payable]` and accept ANY attached deposit.
            #[payable]
            fn w_execute_signed(
                &mut self,
                msg: $crate::RequestMessage,
                proof: $crate::near_sdk::json_types::Base64VecU8,
            ) {
                self.0.w_execute_signed(msg, proof);
            }

            /// Execute a request from an enabled extension.
            ///
            /// Requires at least 1yN attached.
            #[payable]
            fn w_execute_extension(&mut self, request: $crate::Request) {
                self.0.w_execute_extension(request);
            }

            /// Returns `subwallet_id.
            fn w_subwallet_id(&self) -> ::core::primitive::u32 {
                self.0.w_subwallet_id()
            }

            /// Returns whether authentication by signature is currently allowed.
            fn w_is_signature_allowed(&self) -> ::core::primitive::bool {
                self.0.w_is_signature_allowed()
            }

            /// Returns a string representation of the wallet's public key
            /// (or other authentication identity).
            fn w_public_key(&self) -> ::std::string::String {
                self.0.w_public_key()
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
        impl $contract {
            /// Execute a signed request as an [External Contract Call](https://github.com/near/NEPs/blob/master/neps/nep-0667.md).
            pub fn __external_call(
                &mut self,
                #[serializer(borsh)] msg: $crate::RequestMessage,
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
