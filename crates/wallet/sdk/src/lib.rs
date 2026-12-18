//! # Wallet Contracts SDK

#[cfg(feature = "near-kit")]
pub mod client;
mod nonces;
#[cfg(feature = "near-kit")]
pub mod relayer;
mod signer;

use std::{collections::BTreeSet, error::Error as StdError, iter, mem, sync::Arc, time::Duration};

use anyhow::{Context, Result};
use borsh::{BorshDeserialize, BorshSerialize};
#[cfg(feature = "mpc")]
pub use defuse_mpc_signer as mpc;
use defuse_wallet::offchain::OffchainMessage;
pub use defuse_wallet::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use serde_with::serde_as;
#[cfg(feature = "tracing")]
use tracing::{Span, instrument, record_all};

use crate::{actions::FunctionCall, nonces::ConcurrentNonces};

pub use self::signer::*;

/// `mainnet` chain id
pub const MAINNET: &str = "mainnet";

/// Signers are recommended to set `created_at` a bit in the past,
/// so that transaction doesn't fail on-chain due to possible lag
/// in block timestamps.
const BLOCKCHAIN_LAG: Duration = Duration::from_mins(1);

/// Builder for [`Wallet`]
#[must_use = "`.build()` the wallet"]
#[derive(Debug)]
pub struct WalletBuilder {
    subwallet_id: u32,
    timeout: Duration,
    extensions: BTreeSet<AccountId>,
}

impl Default for WalletBuilder {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl WalletBuilder {
    /// Create a builder with default parameters.
    #[inline]
    pub const fn new() -> Self {
        Self {
            subwallet_id: DEFAULT_SUBWALLET_ID,
            timeout: DEFAULT_TIMEOUT,
            extensions: BTreeSet::new(),
        }
    }

    /// Override [`DEFAULT_SUBWALLET_ID`] to derive a different wallet address
    /// from the same signer commitment.
    #[inline]
    pub const fn subwallet_id(mut self, subwallet_id: u32) -> Self {
        self.subwallet_id = subwallet_id;
        self
    }

    /// Set a custom [`timeout`](State::with_timeout) (i.e. maximum validity for each nonce) instead
    /// of the [default](`DEFAULT_TIMEOUT`) one.
    ///
    /// NOTE: the longer the timeout, the more storage usage in highload environments.
    /// Setting a long timeout might result in locking large amounts of NEAR tokens for
    /// storage staking for `2 * timeout` time window.
    #[inline]
    pub const fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Pre-enable extension with given account ID.
    #[inline]
    pub fn extension(mut self, account_id: impl Into<AccountId>) -> Self {
        self.extensions.insert(account_id.into());
        self
    }

    /// Pre-enable extensions with given account ids.
    #[inline]
    pub fn extensions(mut self, account_ids: impl IntoIterator<Item = AccountId>) -> Self {
        self.extensions.extend(account_ids);
        self
    }

    /// Derive a [`Wallet`] from the [signer commitment](WalletSigner::commitment) and the
    /// global contract ID for its [`SignatureScheme`].
    ///
    /// NOTE: this itself does **not** create an account on NEAR. See
    /// [`.state_init()`](Wallet::state_init).
    pub fn build<S>(
        self,
        code: impl Into<GlobalContractId>,
        signer: impl WalletSigner<S, Error: StdError + Send + Sync + 'static> + 'static,
    ) -> Wallet
    where
        S: SignatureScheme + 'static,
    {
        let state_init = UniversalStateInit::V1(
            UniversalStateInitV1::default().with_code(code).with_data(
                State::new(signer.commitment())
                    .with_subwallet_id(self.subwallet_id)
                    .with_timeout(self.timeout)
                    .with_extensions(self.extensions)
                    .as_storage(),
            ),
        )
        .to_raw();

        let mut w = Wallet::from_account(state_init.derive_account_id_unchecked(), signer)
            .with_timeout(self.timeout);
        // provide a known state_init
        w.state_init = Some(Arc::new(state_init));
        w
    }
}

/// Handle to a wallet contract.
///
/// # Examples
///
/// ```rust
/// use defuse_wallet_sdk::Wallet;
/// # use defuse_wallet_sdk::GlobalContractId;
/// use defuse_wallet_ed25519::{WalletEd25519, crypto::ed25519::ed25519_dalek};
/// use rand::{rngs::SysRng, rand_core::UnwrapErr};
/// # const WALLET_ED25519_GLOBAL_CONTRACT_ID: GlobalContractId =
/// #     GlobalContractId::CodeHash([0u8; 32]);
///
/// // 1. Generate keypair
/// let signer = ed25519_dalek::SigningKey::generate(&mut UnwrapErr(SysRng));
///
/// // 2. Build wallet for a specific signature scheme
/// let wallet = Wallet::new::<WalletEd25519>(WALLET_ED25519_GLOBAL_CONTRACT_ID, signer);
///
/// // 3. Derive account ID
/// println!("wallet: {}", wallet.account_id());
/// ```
#[derive(Clone)]
pub struct Wallet {
    /// Real account ID
    account_id: AccountId,
    /// Initialization state for real account ID
    state_init: Option<Arc<RawStateInit>>,
    /// Currently configured extension chain
    as_extension_chain: Vec<AccountId>,

    /// Current configured chain ID
    chain_id: ChainId,
    /// Whether to allow real account ID to pay for gas costs of executing signed on-chain messages
    pays_for_gas: bool,
    /// Fixed _maximum_ timeout for [`OnchainMessage`]s.
    timeout: Duration,
    /// Semi-sequential nonces shared by clones on the same chain.
    nonces: Arc<ConcurrentNonces>,

    /// Signer
    signer: Arc<dyn DynWalletSigner>,

    /// Near client
    #[cfg(feature = "near-kit")]
    client: Option<near_kit::Near>,

    /// Relayer
    #[cfg(feature = "near-kit")]
    relayer: Option<Arc<dyn self::relayer::DynWalletRelayer>>,

    /// Account ID of MPC contract
    #[cfg(feature = "mpc")]
    mpc_contract_id: Option<AccountId>,
}

impl Wallet {
    #[allow(clippy::doc_link_code)]
    /// Derive a wallet from the [signer commitment](WalletSigner::commitment)
    /// and the global contract ID for its [`SignatureScheme`].
    ///
    /// It is a shorthand for [`WalletBuilder::new()`](WalletBuilder::new)[`.build()`](WalletBuilder::build).
    #[inline]
    pub fn new<S>(
        code: impl Into<GlobalContractId>,
        signer: impl WalletSigner<S, Error: StdError + Send + Sync + 'static> + 'static,
    ) -> Self
    where
        S: SignatureScheme + 'static,
    {
        WalletBuilder::new().build(code, signer)
    }

    /// Create a new wallet handle from an existing account.
    #[inline]
    pub fn from_account<S>(
        account_id: impl Into<AccountId>,
        signer: impl WalletSigner<S, Error: StdError + Send + Sync + 'static> + 'static,
    ) -> Self
    where
        S: SignatureScheme + 'static,
    {
        Self {
            account_id: account_id.into(),
            state_init: None,               // state_init is unknown
            as_extension_chain: Vec::new(), // no extension chain is configured, by default
            pays_for_gas: false,            // disable gas payments, by default
            chain_id: MAINNET.to_string(),  // use mainnet, by default
            timeout: DEFAULT_TIMEOUT,
            nonces: Arc::new(ConcurrentNonces::new()),
            signer: Arc::new(SchemaWalletSigner::new(signer)),
            #[cfg(feature = "near-kit")]
            client: None,
            #[cfg(feature = "near-kit")]
            relayer: None,
            #[cfg(feature = "mpc")]
            mpc_contract_id: Some(mpc::MAINNET_MPC_CONTRACT_ID.to_owned()),
        }
    }

    /// Set whether to allow [real account ID](Self::real_account_id) to pay for gas costs of
    /// [signed on-chain messages](Self::sign_onchain_msg) from his own balance.
    ///
    /// By default, gas payment is **disabled**, meaning that wallet will never pay for gas costs:
    /// signed [on-chain messages](OnchainMessage) can only be [relayed](Self::with_relayer) to the
    /// wallet contract and **cannot** be submitted as
    /// [External Contract Calls](https://github.com/near/NEPs/blob/master/neps/nep-0667.md).
    ///
    /// Setting it to `true` means that, even if a relayer is used, signed messages can still be
    /// **also** executed as external calls. This allows to chose the delivery option _after_
    /// signing the request, but keep in mind that it allows a malicious relayer to pay for gas
    /// costs from the NEAR balance of [real account ID](Self::real_account_id) instead of relaying
    /// a request properly. Moreover, even if a relayer can be trusted, any other observer of
    /// on-chain activity can still front-run the relayer's receipt and submit a request with the
    /// same signature as an external call, which incurs gas costs for the whole transaction on the
    /// wallet.
    #[must_use]
    #[inline]
    pub const fn pay_for_gas(mut self, allow: bool) -> Self {
        self.pays_for_gas = allow;
        self
    }

    /// Set a custom [`timeout`](field@OnchainMessage::timeout), i.e. _maximum_ validity for each nonce in
    /// [signed on-chain messages](Self::sign_onchain_msg).
    ///
    /// It's recommended to set a timeout no greater than [configured on the contract](WalletBuilder::timeout):
    /// the actual timeout checked by the contract is `min(msg.timeout, contract.timeout)`, so
    /// setting a bigger timeout doesn't make requests live longer.
    #[must_use]
    #[inline]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Set a custom [`chain_id`](OnchainMessage::chain_id) for signing [on-chain](Self::sign_onchain_msg)
    /// and [offchain](Self::sign_offchain_msg) messages instead of a [default](MAINNET) one.
    ///
    /// This doesn't change the [account ID](Self::account_id) of the wallet:
    /// a single signer can control multiple wallet contract instances with
    /// the same account ID on different chains by setting
    /// [`chain_id`](field@OnchainMessage::chain_id) field in signed messages.
    ///
    /// Chaning the chain ID resets the wallet's local nonce generator, since wallet contracts
    /// on different chains track nonces independently. It also resets previously set
    /// [MPC contract ID](Self::with_mpc_contract_id) to its default for the new chain, if known.
    #[must_use]
    #[inline]
    pub fn with_chain_id(mut self, chain_id: impl Into<ChainId>) -> Self {
        let old_chain_id = mem::replace(&mut self.chain_id, chain_id.into());
        if self.chain_id != old_chain_id {
            self.nonces = Arc::new(ConcurrentNonces::new());

            #[cfg(feature = "mpc")]
            {
                // reset MPC contract ID
                self.mpc_contract_id =
                    (self.chain_id == MAINNET).then(|| mpc::MAINNET_MPC_CONTRACT_ID.to_owned());
            }
        }
        self
    }

    /// Configure MPC contract ID for this wallet.
    /// See [`.mpc_signer()`](Self::mpc_signer) method.
    #[cfg(feature = "mpc")]
    #[must_use]
    #[inline]
    pub fn with_mpc_contract_id(mut self, mpc_contract_id: impl Into<AccountId>) -> Self {
        self.mpc_contract_id = Some(mpc_contract_id.into());
        self
    }

    /// Add another wallet to the extension chain, making it an
    /// [effective account ID](Self::account_id), and act on behalf of it.
    ///
    /// This will automatically wrap all future signed [onchain](Self::sign_onchain_msg) and
    /// [offchain](Self::sign_offchain_msg) messages to funnel them through the extension, so that:
    ///
    /// * target on-chain [internal operations](field@Request::internal) are applied on the
    ///   extension wallet
    /// * target on-chain [external promises](field@Request::external) will have extension's
    ///   account ID as their predecessor ID
    /// * offchain payloads are [signed](Self::sign_offchain_msg) with the extension account ID
    ///   as top-level resolver
    ///
    /// The master wallet SHOULD have **current** [effective account id](Self::account_id)
    /// already [added as an extension](crate::WalletOp::AddExtension).
    /// Otherwise, transactions will fail on-chain and offchain authorizations fail to resolve.
    ///
    /// # Panics
    ///
    /// This method panics if given account ID is [real account ID](Self::real_account_id)
    /// of this wallet or already in the extension chain.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_wallet_sdk::{Wallet, AccountIdRef};
    /// # use defuse_wallet_ed25519::{
    /// #   WalletEd25519,
    /// #   crypto::ed25519::ed25519_dalek::SigningKey,
    /// # };
    /// # const SUBMASTER_WALLET_ID: &AccountIdRef = AccountIdRef::new_or_panic("sub.master");
    /// # const MASTER_WALLET_ID: &AccountIdRef = AccountIdRef::new_or_panic("master");
    /// # let wallet = Wallet::new::<WalletEd25519>(
    /// #     [0u8; 32],
    /// #     SigningKey::from_bytes(&[0u8; 32]),
    /// # );
    /// // wallet -> submaster
    /// let as_sub_master = wallet.as_extension_of(SUBMASTER_WALLET_ID);
    /// assert_eq!(as_sub_master.account_id(), SUBMASTER_WALLET_ID);
    ///
    /// // wallet -> submaster -> master
    /// let as_master = as_sub_master.as_extension_of(MASTER_WALLET_ID);
    /// assert_eq!(as_master.account_id(), MASTER_WALLET_ID);
    /// ```
    #[must_use]
    #[track_caller]
    #[inline]
    pub fn as_extension_of(mut self, account_id: impl Into<AccountId>) -> Self {
        let account_id = account_id.into();

        assert!(
            account_id != *self.real_account_id() && !self.as_extension_chain.contains(&account_id),
            "Extension cycle detected",
        );

        self.as_extension_chain.push(account_id);
        debug_assert_eq!(self.account_id(), self.as_extension_chain().last().unwrap());
        self
    }

    /// Reset the [extension chain](Self::as_extension_of) and act on behalf
    /// of the [real account ID](Self::real_account_id).
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_wallet_sdk::{Wallet, AccountIdRef};
    /// # use defuse_wallet_ed25519::{
    /// #   WalletEd25519,
    /// #   crypto::ed25519::ed25519_dalek::SigningKey,
    /// # };
    /// # const MASTER_WALLET_ID: &AccountIdRef = AccountIdRef::new_or_panic("master");
    /// # let wallet = Wallet::new::<WalletEd25519>(
    /// #     [0u8; 32],
    /// #     SigningKey::from_bytes(&[0u8; 32]),
    /// # );
    /// let as_master = wallet.as_extension_of(MASTER_WALLET_ID);
    /// assert_eq!(as_master.account_id(), MASTER_WALLET_ID);
    /// assert_ne!(as_master.account_id(), as_master.real_account_id());
    ///
    /// let as_self = as_master.as_self();
    /// assert_eq!(as_self.account_id(), as_self.real_account_id());
    /// ```
    #[must_use]
    #[inline]
    pub fn as_self(mut self) -> Self {
        self.as_extension_chain.clear();
        debug_assert_eq!(self.account_id(), self.real_account_id());
        self
    }

    /// Get an _effective_ account ID which this wallet acts on behalf of.
    ///
    /// This is the last account ID from the currently configured
    /// [extension chain](Self::as_extension_of) or
    /// [`.real_account_id()`](Self::real_account_id) otherwise.
    #[inline]
    pub const fn account_id(&self) -> &AccountId {
        if let Some(last_extension_id) = self.as_extension_chain().last() {
            return last_extension_id;
        }
        self.real_account_id()
    }

    /// Returns _real_ account ID of this wallet instance.
    ///
    /// **NOTE**: the account might **not** exist yet on-chain and needs to be
    /// [initialized](Self::initialize) first.
    #[inline]
    pub const fn real_account_id(&self) -> &AccountId {
        &self.account_id
    }

    /// Returns currenly configured [extension chain](Self::as_extension_of).
    ///
    /// If not empty, then the _last_ item is the [effective account ID](Self::account_id).
    #[inline]
    pub const fn as_extension_chain(&self) -> &[AccountId] {
        self.as_extension_chain.as_slice()
    }

    /// Get initialization state for [real account ID](Self::real_account_id) of this wallet,
    /// if known.
    ///
    /// > A first transaction to the wallet's [real account id](Self::real_account_id) needs to
    /// > include `UniversalStateInit` action in order to initialize the contract before
    /// > calling methods on it.
    ///
    /// This is handled automatically when [sending](Self::sign_and_send) signed on-chain messages.
    /// See [`.initialize()`](Self::initialize) for manual initialization.
    #[inline]
    pub fn state_init(&self) -> Option<&RawStateInit> {
        self.state_init.as_deref()
    }

    /// Returns currently [configured](Self::with_chain_id) chain ID for signing
    /// [on-chain](Self::sign_onchain_msg) and [offchain](Self::sign_offchain_msg)
    /// messages.
    #[inline]
    pub const fn chain_id(&self) -> &ChainId {
        &self.chain_id
    }

    /// Returns whether it's currently allowed for [real account ID](Self::real_account_id) to pay
    /// for gas costs from his own balance. See [`.pay_for_gas()`](Self::pay_for_gas) for details.
    #[must_use]
    #[inline]
    pub const fn pays_for_gas(&self) -> bool {
        self.pays_for_gas
    }

    /// Get [`timeout`](field@OnchainMessage::timeout), i.e. fixed maximum validity for each nonce
    /// in signed on-chain messages.
    #[inline]
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Sign on-chain message to be executed on behalf of [effective account ID](Self::account_id).
    ///
    /// The returned [`OnchainMessage`] along with the proof (i.e. signature) should be relayed via
    /// [`w_execute_signed()`](crate::contract::Wallet::w_execute_signed) method or MAY be submitted
    /// as an [External Contract Call](https://github.com/near/NEPs/blob/master/neps/nep-0667.md) on
    /// [real account ID](Self::real_account_id) of this wallet if it [`pays_for_gas`](Self::pays_for_gas).
    ///
    /// Use [`.pay_for_gas()`](Self::pay_for_gas) to opt-in or opt-out from gas payment explicitly.
    ///
    /// This method allocates a fresh semi-sequential nonce. To supply your own nonce,
    /// construct a [`OnchainMessage`] and sign via [`WalletSigner::sign_onchain_msg`] directly.
    ///
    /// If the configured [extension chain](Self::as_extension_chain) is non-empty, the request
    /// is wrapped to go through it before signing. The wallet account itself might **not** be
    /// initialized yet. See [`.state_init()`](Wallet::state_init).
    #[cfg_attr(feature = "tracing", instrument(skip_all, fields(
        account_id = %self.account_id(),
        msg.chain_id = %self.chain_id(),
        msg.signer_id = %self.real_account_id(),
        msg.pay_for_gas,
        msg.nonce,
        msg.created_at,
        msg.timeout_secs,
        msg.hash,
    )))]
    pub async fn sign_onchain_msg(
        &self,
        request: impl Into<Request>,
    ) -> Result<SignedOnchainMessage> {
        let msg = self.wrap_onchain_msg(request.into());

        #[cfg(feature = "tracing")]
        record_all!(
            Span::current(),
            %msg.pay_for_gas,
            msg.nonce,
            %msg.created_at,
            msg.timeout_secs = msg.timeout.as_secs(),
            msg.hash = %bs58::encode(msg.hash()).into_string(),
        );

        let proof = self.signer.sign_onchain_msg(&msg).await.context("signer")?;

        #[cfg(feature = "tracing")]
        tracing::info!(
            msg.request.internal.count = msg.request.internal.len(),
            msg.request.external.count = msg.request.external.len(),
            "on-chain message signed",
        );

        Ok(SignedOnchainMessage::new(msg, proof))
    }

    /// Wraps [`Request`] in [`OnchainMessage`] for signing
    #[must_use = "`.sign()` the wrapped request"]
    #[inline]
    fn wrap_onchain_msg(&self, request: Request) -> OnchainMessage {
        OnchainMessage {
            pay_for_gas: self.pays_for_gas(),
            chain_id: self.chain_id().clone(),
            // signer is the real account ID
            signer_id: self.real_account_id().clone(),
            nonce: self.nonces.next(),
            // Set `created_at` slightly before the actual time of signing,
            // so it doesn't fail on-chain if arrives too fast.
            created_at: Timestamp::now() - BLOCKCHAIN_LAG.min(self.timeout() / 5),
            timeout: self.timeout(),
            // Recursively wrap request as `w_execute_extension()` FunctionCall
            // for each extension in the chain (starting from the last one)
            request: self
                .as_extension_chain()
                .iter()
                .rfold(request, |request, extension| {
                    NearPromise::new(extension)
                        .function_call(
                            FunctionCall::name("w_execute_extension")
                                .attach_deposit(NearToken::from_yoctonear(1))
                                .gas(request.estimate_gas())
                                .args_json(json!({ "request": request })),
                        )
                        .into()
                }),
        }
    }

    /// Sign offchain payload and return an authorization blob, as per [NEP-641](https://github.com/near/NEPs/blob/master/neps/nep-0641.md).
    ///
    /// Optional `path` argument allows to specify a path from [effective account ID](Self::account_id)
    /// to top-level resolver ID. Empty path means that the returned authorization is top-level itself.
    #[cfg_attr(feature = "tracing", instrument(skip_all, fields(
        account_id = %self.account_id(),
        msg.chain_id = %self.chain_id(),
        msg.signer_id = %self.real_account_id(),
        msg.top_level_id,
        msg.depth,
        msg.timestamp,
        msg.hash,
    )))]
    pub async fn sign_offchain_msg(
        &self,
        payload: impl Into<String>,
        path: impl IntoIterator<Item = AccountId>,
    ) -> Result<String> {
        let msg = OffchainMessage::new(self.real_account_id(), payload)
            .with_chain_id(self.chain_id())
            // path to the top-level resolver
            .via_resolvers(self.as_extension_chain().iter().cloned().chain(path))
            // set `timestamp` slightly before the actual time of signing,
            // so it doesn't fail if gets resolved too fast.
            .with_lag_behind(BLOCKCHAIN_LAG);
        #[cfg(feature = "tracing")]
        record_all!(
            Span::current(),
            msg.top_level_id = %msg.top_level_id(),
            msg.depth = msg.depth(),
            %msg.timestamp,
            msg.hash = %bs58::encode(msg.hash()).into_string(),
        );

        let proof = self
            .signer
            .sign_offchain_msg(&msg)
            .await
            .context("signer")?;

        #[cfg(feature = "tracing")]
        tracing::info!(msg.payload, "off-chain message signed");

        Ok(self.wrap_offchain_msg(msg, proof))
    }

    fn wrap_offchain_msg(&self, msg: OffchainMessage, proof: Proof) -> String {
        iter::once(self.real_account_id())
            .chain(self.as_extension_chain())
            // wrap only while there is a next extension in the chain
            .take(self.as_extension_chain().len())
            .cloned()
            .fold(
                // first authorization is via signature on real signer ID
                WalletAuthorization::Signature { msg, proof },
                // wrap as extension with ID of the previous account in the chain
                WalletAuthorization::as_extension_of,
            )
            .into()
    }

    /// Reseed the nonces. Use it in case of a collision.
    #[inline]
    pub fn reseed_nonces(&self) {
        self.nonces.reseed();
    }
}

impl AsRef<AccountIdRef> for Wallet {
    /// Returns [effective account ID](Self::account_id) of the wallet.
    #[inline]
    fn as_ref(&self) -> &AccountIdRef {
        self.account_id()
    }
}

impl From<&Wallet> for AccountId {
    /// Coverts to [effective account ID](Wallet::account_id) of the wallet.
    #[inline]
    fn from(wallet: &Wallet) -> Self {
        wallet.account_id().clone()
    }
}

impl From<Wallet> for AccountId {
    /// Coverts to [effective account ID](Wallet::account_id) of the wallet.
    #[inline]
    fn from(wallet: Wallet) -> Self {
        (&wallet).into()
    }
}

#[cfg(feature = "near-kit")]
const _: () = {
    use defuse_wallet::actions::NearAction;
    use near_kit::{
        Error as KitError, Near, TxSender,
        protocol::{Action, ExternalCall, InvalidTxError},
        rpc::{
            AccountState, BlockReference, ExecutionStatus, Finality, RpcError, SendTxResponse,
            TxExecutionStatus,
        },
        transaction::{Final, Included, WaitLevel},
    };

    use crate::relayer::{WalletRelayRequest, WalletRelayer};

    impl Wallet {
        /// Configure Near client for this wallet.
        ///
        /// This also [resets chain ID](Self::with_chain_id) with client's one.
        #[must_use]
        #[inline]
        pub fn with_client(mut self, client: impl AsRef<Near>) -> Self {
            let client = client.as_ref();

            self = self.with_chain_id(client.chain_id());
            self.client = Some(client.clone());

            self
        }

        /// Configure a [relayer](WalletRelayer) for this wallet to [send](Self::sign_and_send)
        /// on-chain messages without paying for gas costs.
        ///
        /// **NOTE**: this method does **NOT** automatically set [`.pay_for_gas(false)`](Self::pay_for_gas):
        /// previously enabled gas payments MAY still result into signed messages submitted as
        /// external calls and incur gas costs on [real account ID](Self::real_account_id).
        #[must_use]
        #[inline]
        pub fn with_relayer<R>(mut self, relayer: R) -> Self
        where
            R: WalletRelayer + 'static,
            R::Error: StdError + Send + Sync + 'static,
        {
            self.relayer = Some(Arc::new(relayer));
            self
        }

        /// Remove the [configured relayer](Self::with_relayer), if any.
        ///
        /// Without a relayer, [`.sign_and_send()`](Self::sign_and_send) requires
        /// [`.pay_for_gas(true)`](Self::pay_for_gas) and a [client](Self::with_client) to send
        /// signed messagess as External Contract Calls.
        #[must_use]
        #[inline]
        pub fn without_relayer(mut self) -> Self {
            self.relayer = None;
            self
        }

        #[inline]
        fn try_client(&self) -> Option<near_kit::Near> {
            self.client.clone()
        }

        #[track_caller]
        #[inline]
        fn client(&self) -> near_kit::Near {
            self.try_client()
                .expect("client is not configured, use `with_client()` to set one")
        }

        /// Check only the real account: [`Self::initialize`] rejects extension chains.
        async fn check_initialized(&self) -> Result<bool> {
            let initialized = match self
                .client()
                .rpc()
                .view_account(
                    self.real_account_id(),
                    // check at final block, so that we're sure about it and
                    // offchain authorizations can be resolved, as well.
                    BlockReference::Finality(Finality::Final),
                )
                .await
            {
                Ok(account) => matches!(account.state, AccountState::Initialized),
                Err(RpcError::AccountNotFound { .. } | RpcError::UninitializedAccount { .. }) => {
                    false
                }
                Err(err) => return Err(err.into()),
            };

            Ok(initialized)
        }

        /// Initialize the [real account ID](Self::real_account_id) by signing an empty [`Request`].
        ///
        /// # Panics
        ///
        /// This method panics if the client is not [set](Self::with_client) or when called
        /// on wallet with non-empty configured [extension chain](Self::as_extension_of).
        /// Use [`.as_self()`](Self::as_self) to ensure acting as real account ID.
        pub async fn initialize(&self) -> Result<()> {
            assert!(
                self.as_extension_chain().is_empty(),
                "Cannot initialize a wallet with non-empty extension chain. Use `.as_self()` and initialize the real account ID",
            );

            // sync before sending on-chain txs
            if self.check_initialized().await? {
                return Ok(());
            }

            // initialize real account ID by sending an empty request
            let sent = self.sign_and_send(Request::new()).await?;
            let outcome = self
                .client()
                .tx_status(&sent.transaction_hash, sent.sender_id)
                // wait for finalization
                .wait_until::<Final>()
                .await?;

            let initialized = outcome
                .receipts_outcome
                .iter()
                // look for a successfull receipt on real account ID with non-empty logs, as it
                // should contain `signed_request` event
                .any(|o| {
                    matches!(o.outcome.status, ExecutionStatus::SuccessValue(_))
                        && !o.outcome.logs.is_empty()
                        && o.outcome.executor_id == *self.real_account_id()
                });

            if !initialized {
                return Err(anyhow::anyhow!(
                    "transaction {} did not initialize the wallet {}",
                    outcome.transaction_hash(),
                    self.real_account_id(),
                ));
            }

            Ok(())
        }

        /// [Sign](Self::sign_onchain_msg) the given on-chain [request](Request) to be executed on behalf of
        /// [effective account ID](Self::account_id) and send it.
        ///
        /// If the configured [extension chain](Self::as_extension_chain) is non-empty, the request
        /// is first wrapped to go through it. Then the resulting request is signed and sent to the
        /// [real account ID](Self::real_account_id), optionally initializing it with
        /// [`state_init`](Self::state_init), if known. If a relayer is currently [set](Self::with_relayer)
        /// for this wallet, it will be used to relay signed message, so it's free of charge.
        /// Otherwise, the signed message is sent as an
        /// [External Contract Call](https://github.com/near/NEPs/blob/master/neps/nep-0667.md),
        /// which incurs gas costs for the whole transaction on [real account ID](Self::real_account_id)
        /// and requires it to have enough NEAR balance to pay for it.
        ///
        /// # External Contract Call in-flight limits
        ///
        /// As per [NEP-667](https://github.com/near/NEPs/blob/master/neps/nep-0667.md), Near
        /// blockchain currently has a limit of at most one _in-flight_ External Contract Call per
        /// account. In-flight calls are those already included in the chain but not yet executed.
        /// RPC nodes MAY keep a queue of "pending" external calls, but it's not guaranteed though.
        ///
        /// # Front-running
        ///
        /// In theory, signed message can be front-run by any other observer, even when using a
        /// relayer. This may result into this method returning an error, while still being
        /// executed on-chain.
        ///
        /// # Panics
        ///
        /// This method panics if no [relayer](Self::with_relayer) is configured and either:
        ///
        /// * No [client](Self::with_client) is configured
        /// * [Gas payment](Self::pay_for_gas) is explicitly disabled
        pub async fn sign_and_send(&self, request: impl Into<Request>) -> Result<SendTxResponse> {
            assert!(
                self.relayer.is_some() || self.pays_for_gas(),
                "A relayer is required when gas payment is disabled",
            );

            let signed = self.sign_onchain_msg(request).await?;

            if let Some(relayer) = &self.relayer {
                let mut req = WalletRelayRequest::new(signed);
                if let Some(state_init) = self.state_init() {
                    req = req.state_init(state_init.clone());
                }

                return relayer.relay_wallet_msg(req).await.context("relayer");
            }

            self.send_external_call(&signed)
                .await
                .context("external call")
        }

        async fn send_external_call(
            &self,
            signed: &SignedOnchainMessage,
        ) -> Result<SendTxResponse, KitError> {
            let mut call = ExternalCall::new(
                &signed.msg.signer_id, // real account ID
                borsh::to_vec(signed).expect("borsh serialization failed"),
            );
            if let Some(state_init) = self.state_init() {
                call = call.with_state_init(state_init.clone());
            }

            let resp = tokio::time::timeout(
                signed
                    .msg
                    .deadline()
                    .saturating_add_unsigned(BLOCKCHAIN_LAG)
                    .duration_since(Timestamp::now())
                    .map_err(|_elapsed| KitError::InvalidTx(InvalidTxError::Expired.into()))?,
                self.client()
                    .rpc()
                    .send_external_call(&call, TxExecutionStatus::Included),
            )
            .await
            .map_err(|_elapsed| RpcError::Timeout {
                message: "request timeout exceeded while waiting for RPC response".to_string(),
                transaction_hash: None,
                cause: None,
            })??;

            Included::convert(resp, call.contract_id()).map_err(Into::into)
        }

        /// Create a new MPC signer for curve with given domain that can sign
        /// arbitrary payloads on behalf of [effective account ID](Self::account_id).
        ///
        /// # Panics
        ///
        /// This method panics if [MPC contract ID](Self::with_mpc_contract_id),
        /// [relayer](Self::with_relayer) and [client](Self::with_client) are not
        /// configured for this wallet.
        ///
        /// # Examples
        ///
        /// On-chain MPC signer currently supports `ed25519` and `secp256k1` curves:
        ///
        /// ## EdDSA
        ///
        /// ```rust,no_run
        /// use defuse_wallet_sdk::mpc::kdf::{
        ///     DeriveExt, crypto::{Curve, ed25519::Ed25519},
        /// };
        /// # use defuse_wallet_sdk::{Wallet, AccountIdRef};
        /// # use defuse_wallet_ed25519::{
        /// #   WalletEd25519,
        /// #   crypto::ed25519::ed25519_dalek::SigningKey,
        /// # };
        /// # #[tokio::main(flavor = "local")]
        /// # async fn main() -> Result<(), Box<dyn core::error::Error>> {
        /// # let wallet = Wallet::new::<WalletEd25519>(
        /// #     [0u8; 32],
        /// #     SigningKey::from_bytes(&[0u8; 32]),
        /// # );
        ///
        /// // prepare signer for Ed25519 curve
        /// let signer = wallet.mpc_signer::<Ed25519>(1).await?;
        ///
        /// // derive public key
        /// let path = "derivation path";
        /// let public_key = signer.derive_public_key(path);
        ///
        /// // sign arbitrary message
        /// let msg = b"some message";
        /// let signature = signer.derive_sign(path, msg).await?;
        ///
        /// assert!(Ed25519::verify(&public_key, msg, &signature));
        /// # Ok(()) }
        /// ```
        ///
        /// ## ECDSA
        ///
        /// ```rust,no_run
        /// use defuse_wallet_sdk::mpc::kdf::{
        ///     DeriveExt,
        ///     crypto::{RecoverableCurve, secp256k1::Secp256k1},
        /// };
        /// # use defuse_wallet_sdk::{Wallet, AccountIdRef};
        /// # use defuse_wallet_ed25519::{
        /// #   WalletEd25519,
        /// #   crypto::ed25519::ed25519_dalek::SigningKey,
        /// # };
        /// # use hex_literal::hex;
        /// # #[tokio::main(flavor = "local")]
        /// # async fn main() -> Result<(), Box<dyn core::error::Error>> {
        /// # let wallet = Wallet::new::<WalletEd25519>(
        /// #     [0u8; 32],
        /// #     SigningKey::from_bytes(&[0u8; 32]),
        /// # );
        ///
        /// // prepare signer for secp256k1 curve
        /// let signer = wallet.mpc_signer::<Secp256k1>(0).await?;
        ///
        /// // derive public key
        /// let path = "derivation path";
        /// let public_key = signer.derive_public_key(path);
        ///
        /// // sign **32-byte prehash** (recoverable)
        /// let prehash = hex!("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08");
        /// let (signature, recovery_id) = signer.derive_sign_recoverable(path, &prehash).await?;
        ///
        /// assert_eq!(
        ///     Secp256k1::recover(&prehash, &signature, recovery_id),
        ///     Some(public_key),
        /// );
        /// # Ok(()) }
        /// ```
        #[cfg(feature = "mpc")]
        pub async fn mpc_signer<C>(
            &self,
            domain_id: u64,
        ) -> Result<mpc::MpcOnChainSigner<C, Self>, mpc::Error>
        where
            C: mpc::OnChainNearMpcCurve,
        {
            mpc::MpcOnChainSigner::from_domain_id(
                self.clone(),
                self.mpc_contract_id.clone().expect(
                    "mpc_contract_id is not configured, use `with_mpc_contract_id()` to set one",
                ),
                domain_id,
                self.client(),
            )
            .await
        }
    }

    impl TxSender for Wallet {
        type Output = SendTxResponse;

        type SendError = anyhow::Error;

        #[inline]
        fn account_id(&self) -> &AccountId {
            self.account_id()
        }

        #[inline]
        fn chain_id(&self) -> &str {
            self.chain_id()
        }

        async fn send(
            &self,
            receiver_id: AccountId,
            actions: Vec<Action>,
        ) -> Result<Self::Output, Self::SendError> {
            let actions = actions
                .into_iter()
                .map(|a| NearAction::from_kit(a).context("unsupported action"))
                .collect::<Result<Vec<_>, _>>()?;

            self.sign_and_send(NearPromise::new(receiver_id).add_actions(actions))
                .await
        }
    }
};

/// Signed [`OnchainMessage`]
#[serde_as]
#[cfg_attr(feature = "schemars-v0_8", derive(::schemars::JsonSchema))]
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
pub struct SignedOnchainMessage {
    /// On-chain message
    pub msg: OnchainMessage,

    /// Proof (i.e. signature)
    #[serde_as(as = "::serde_with::base64::Base64")]
    pub proof: Proof,
}

impl SignedOnchainMessage {
    #[inline]
    pub fn new(msg: OnchainMessage, proof: impl Into<Proof>) -> Self {
        Self {
            msg,
            proof: proof.into(),
        }
    }
}
