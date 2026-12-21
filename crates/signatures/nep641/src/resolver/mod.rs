//! Offchain RPC resolver

mod access_keys;
mod contract;
mod error;

use std::collections::HashMap;

use futures::{
    join,
    stream::{FuturesUnordered, TryStreamExt},
};
use near_account_id::AccountId;
use near_global_contracts::RawStateInit;
use near_kit::{
    CryptoHash,
    rpc::{BlockReference, Finality, RpcClient, RpcError},
};
#[cfg(feature = "tracing")]
use tracing::{Span, field, instrument, record_all};

use crate::AuthorizationResolution;

pub use self::{access_keys::*, contract::*, error::*};

/// RPC resolver for NEP-641 offchain authorizations.
#[derive(Debug, Clone)]
pub struct RpcResolver {
    client: RpcClient,
    chain_id: String,

    /// Block reference to resolve **all** authorizations against.
    at_block: BlockReference,

    /// Maximum allowed total number of sub-authorizations for a single top-level one.
    max_sub_auths: usize,
    /// Maximum allowed depth of sub-authorization branches.
    max_depth: usize,

    /// Initialization states for maybe-uninitialized accounts
    state_inits: HashMap<AccountId, RawStateInit>,
}

impl RpcResolver {
    /// Create new verifier with given Near RPC client.
    #[allow(clippy::result_large_err)]
    pub async fn new(client: RpcClient) -> Result<Self, RpcError> {
        let status = client.status().await?;

        Ok(Self {
            client,
            chain_id: status.chain_id,
            // resolve against final block by default
            at_block: BlockReference::Finality(Finality::Final),
            // allow only top-level authorizations by default
            max_sub_auths: 0,
            max_depth: 0,
            state_inits: HashMap::new(),
        })
    }

    /// Override block reference for [resolving](crate::AuthResolver::w_resolve_auth)
    /// **all** autorizations.
    ///
    /// **All** authorizations are resolved against the same block hash to enforce consistent
    /// state between async RPC view-calls. By default, [`.resolve_auth()`](Self::resolve_auth)
    /// fetches the `Final` block hash first and then resolves all authorizations against it.
    /// This setting overrides it and allows to resolve authorizations against the chain state
    /// from the past.
    #[must_use]
    #[inline]
    pub fn at_block(mut self, block: impl Into<BlockReference>) -> Self {
        self.at_block = block.into();
        self
    }

    /// Set an upper limit for total number of sub-authorizations for a single top-level one.
    ///
    /// By default, this value is set to zero, so that only top-level authorizations are allowed
    /// and any sub-authorizations will fail. This is too concervative for real world use-cases,
    /// but used as a sane default to prevent from DoS attacks.
    ///
    /// Note that this doesn't change the [maximum depth](Self::with_max_depth) and it should be
    /// configured separately.
    #[must_use]
    #[inline]
    pub const fn with_max_sub_authorizations(mut self, n: usize) -> Self {
        self.max_sub_auths = n;
        self
    }

    /// Set an upper limit for maximum depth of sub-authorization branches.
    ///
    /// By default, this value is set to zero, so that only top-level authorizations are allowed
    /// and any sub-authorizations will fail. This is too concervative for real world use-cases,
    /// but used as a sane default to prevent from DoS attacks.
    ///
    /// Despite the implementation itself is optimized and _does not_ create a new stack frame for
    /// each sub-authorization, it's still recommended to limit the maximum depth, as each pending
    /// sub-authorization implies additional allocations and may lead to long resolution timings.
    ///
    /// # Panics
    ///
    /// This method panics if `max_depth` is greater than currently configured
    /// [maximum sub-authorizations](Self::with_max_sub_authorizations).
    #[must_use]
    #[inline]
    pub const fn with_max_depth(mut self, max_depth: usize) -> Self {
        assert!(
            max_depth <= self.max_sub_auths,
            "max_depth can't be greater than max_sub_authorizations, \
            set `.with_max_sub_authorizations()` first.",
        );

        self.max_depth = max_depth;
        self
    }

    /// Provide a known state init for an accout which can be [derived](RawStateInit::derive_account_id_unchecked)
    /// from it.
    ///
    /// This allows to resolve authorizations against not-yet-initialized accounts and works for both:
    /// contract and access keys.
    #[must_use]
    #[inline]
    pub fn with_state_init(self, state_init: impl Into<RawStateInit>) -> Self {
        self.with_state_inits([state_init.into()])
    }

    /// Provide multiple known state inits. See [`.with_state_init()`](Self::with_state_init).
    #[must_use]
    #[inline]
    pub fn with_state_inits(mut self, state_inits: impl IntoIterator<Item = RawStateInit>) -> Self {
        self.state_inits.extend(
            state_inits
                .into_iter()
                .map(|state_init| (state_init.derive_account_id_unchecked(), state_init)),
        );
        self
    }

    /// Returns chain ID of underlying RPC client
    #[inline]
    pub const fn chain_id(&self) -> &str {
        self.chain_id.as_str()
    }

    /// Resolve a payload from top-level authorization according to NEP-641.
    ///
    /// This method recursively resolves given top-level authorization and all returned pending
    /// ones until no more authorizations are left, and returns a top-level authorized
    /// [payload](field@AuthorizationResolution::payload). If at least one authorization resolution
    /// fails or any [pending sub-authorization](crate::PendingAuthorization) resolves into a
    /// payload that doesn't match the [expected](field@crate::PendingAuthorization::expect) one,
    /// then the whole resolution procedure is immediately aborted and an error is returned.
    ///
    /// # Full-access keys
    ///
    /// For each authorization, the resolver attempts both
    /// [`AccessKeyAuthorization`](crate::access_keys::AccessKeyAuthorization) resolution and the
    /// [`w_resolve_auth()`](crate::AuthResolver::w_resolve_auth) view-method. A successfully
    /// resolved access-key authorization is verified according to
    /// [NEP-413](https://github.com/near/NEPs/blob/master/neps/nep-0413.md), authorizes the signed
    /// payload without pending sub-authorizations, and takes precedence over contract resolution.
    ///
    /// # Uninitialized Implicit AccountIds
    ///
    /// An authorization (on any level) can be resolved against an implicit account that doesn't
    /// exist on-chain or has not been initialized yet if its initialization state is
    /// [known](Self::with_state_init) or can be derived from a single [access-key](#full-access-keys).
    ///
    /// # Block reference
    ///
    /// **All** authorizations are resolved against the same block hash to enforce consistent
    /// state between async RPC view-calls. By default, this method will fetch the `Final` block
    /// hash during top-level authorization resolution and resolve all pending ones against it.
    /// Be aware that RPC endpoint MAY be _out-of-sync_ and lag behind the tip of the network.
    ///
    /// See [`.at_block()`](Self::at_block) to resolve authorizations against the chain state
    /// from the past.
    ///
    /// # Resource limits
    ///
    /// By default, only top-level authorizations are allowed and any sub-authorizations will fail.
    /// This is too concervative for real world use-cases, but used as a sane default to prevent
    /// from DoS attacks.
    ///
    /// See [`.with_max_sub_authorizations()`](Self::with_max_sub_authorizations) and
    /// [`.with_max_depth()`](Self::with_max_depth) to set your custom limits.
    pub async fn resolve_auth(
        &self,
        account_id: impl Into<AccountId>,
        authorization: impl Into<String>,
    ) -> Result<String, ResolveError> {
        // resolve top-level authorization first
        let ResolvedAuthorization {
            mut account_id,
            mut rev_path, // REVERSED path
            res:
                Resolved {
                    res:
                        AuthorizationResolution {
                            payload, // resolved top-level payload
                            mut pending,
                        },
                    block_hash, // resolved block hash
                    ..
                },
            #[cfg(feature = "tracing")]
            mut span,
        } = self
            .resolve_single(
                account_id.into(),
                vec![], // path is empty for top-level authorization
                authorization.into(),
                None, // no expected payload for top-level authorization
                self.at_block,
                #[cfg(feature = "tracing")]
                Span::current(),
            )
            .await?;

        // keep track of total number of pending sub-authorizations to be resolved
        let mut sub_count: usize = 0;
        // a pool of futures to resolve all pending sub-authorizations concurrently
        let mut in_flight = FuturesUnordered::new();

        loop {
            // check if max depth limit will be exceeded for pending sub-authorizations, if any
            if !pending.is_empty() && rev_path.len() >= self.max_depth {
                return Err(
                    ResolveErrorKind::MaxDepthExceeded(self.max_depth).at(account_id, rev_path)
                );
            }

            sub_count = sub_count.saturating_add(pending.len());
            // check if adding new pending sub-authorizations wouldn't exceed max pending limit
            if sub_count > self.max_sub_auths {
                return Err(
                    ResolveErrorKind::TooManySubAuthorizations(self.max_sub_auths)
                        .at(account_id, rev_path),
                );
            }

            // append parent resolver ID to the REVERSED path for pending sub-authorizations, if any
            rev_path.push(account_id);

            // add pending sub-authorizations to the in-flight pool
            in_flight.extend(pending.into_iter().map(|pending| {
                self.resolve_single(
                    pending.account_id,
                    rev_path.clone(), // propagate extended path to all sub-resolvers
                    pending.authorization,
                    Some(pending.expect), // check that returned payload matches the expected one
                    block_hash.into(), // resolve pending sub-authorizations at the same block hash
                    #[cfg(feature = "tracing")]
                    span.clone(),
                )
            }));

            // wait until a pending sub-authorization resolves, if any
            let Some(resolved) = in_flight.try_next().await? else {
                // no more sub-authorizations left, return the top-level resolved payload
                return Ok(payload);
            };

            // overwrite variables from the resolved sub-authorization
            ResolvedAuthorization {
                account_id,
                rev_path,
                res: Resolved {
                    res: AuthorizationResolution { pending, .. },
                    ..
                },
                #[cfg(feature = "tracing")]
                span,
            } = resolved;
        }
    }

    /// Resolve a single authorization and check that returned payload matches the expected one,
    /// if set
    #[cfg_attr(feature = "tracing", instrument(
        name = "resolve_auth",
        parent = parent_span, // build `resolve_auth` span tree
        skip_all,
        fields(
            chain.id = self.chain_id,
            %account_id,
            depth = rev_path.len(),
            // set one of finality / hash / height fields
            at_block.finality = if let BlockReference::Finality(f) = block { Some(f.as_str()) } else { None }.map(field::display),
            at_block.hash = if let BlockReference::Hash(h) = block { Some(h) } else { None }.map(field::display),
            at_block.height = if let BlockReference::Height(h) = block { Some(h) } else { None },
        ),
        err(level = "DEBUG"),
    ))]
    async fn resolve_single(
        &self,
        account_id: AccountId,
        rev_path: Vec<AccountId>,
        authorization: String,
        expect: Option<String>,
        block: BlockReference,
        #[cfg(feature = "tracing")] parent_span: Span,
    ) -> Result<ResolvedAuthorization, ResolveError> {
        let res = match self
            .do_resolve_single(
                &account_id,
                &rev_path,
                authorization.as_ref(),
                expect,
                block,
            )
            .await
        {
            Ok(res) => res,
            Err(err) => return Err(err.at(account_id, rev_path)),
        };

        Ok(ResolvedAuthorization {
            #[cfg(feature = "tracing")]
            span: {
                let span = Span::current();
                // update `at_block.hash` and `at_block.height` with resolved block
                if !matches!(block, BlockReference::Hash(_)) {
                    record_all!(span, at_block.hash = %res.block_hash);
                }
                if !matches!(block, BlockReference::Height(_)) {
                    record_all!(span, at_block.height = res.block_height);
                }
                tracing::debug!(
                    payload = res.res.payload,
                    sub_authorizations = res.res.pending.len(),
                    "authorization resolved"
                );
                span
            },
            account_id,
            rev_path,
            res,
        })
    }

    /// Resolve a single authorization and check that returned payload matches the expected one,
    /// if set
    async fn do_resolve_single(
        &self,
        account_id: &AccountId,
        rev_path: &[AccountId],
        authorization: &str,
        expect: Option<String>,
        block: BlockReference,
    ) -> Result<Resolved, ResolveErrorKind> {
        // try to resolve via both FullAccessKey and `w_resolve_auth()` contract view-method
        let res = match join!(
            self.resolve_access_key(account_id, rev_path, authorization, block),
            self.resolve_contract(account_id, rev_path, authorization, block),
            // TODO: add optional support for fallback to Intents verifier contract as a resolver
        ) {
            // if both failed, but access key authorization at least deserialized successfully,
            // then propagate the error coming from it
            (res @ Err(ResolveErrorKind::AccessKey(_)), Err(_)) => res,
            // successfull resolution via FullAccessKey takes precedence over the contract, since it:
            // * has the same full control over the account
            // * authorizes a payload without pending sub-authorizations
            // * can be used as a last resort for a broken contract
            (access_key, contract) => access_key.or(contract),
        }?;

        // check block returned by RPC first, just in case
        if match block {
            BlockReference::Hash(hash) => res.block_hash != hash,
            BlockReference::Height(height) => res.block_height != height,
            _ => false,
        } {
            return Err(ResolveErrorKind::from(RpcError::InvalidResponse(
                "returned block doesn't match the requested one".to_string(),
            )));
        }

        // check if resolved payload matches the one expected by the parent resolver
        if let Some(expected) = expect
            && expected != res.res.payload
        {
            return Err(ResolveErrorKind::InvalidPayload {
                payload: res.res.payload,
                expected,
            });
        }

        Ok(res)
    }
}

/// A single resolved authorization
struct ResolvedAuthorization {
    /// Account ID which resolved this authorization
    account_id: AccountId,

    /// **REVERSED** path at the time of resolution.
    /// Empty path means it was a top-level authorization.
    rev_path: Vec<AccountId>,

    /// Resolved authorization
    res: Resolved,

    /// Span where this authorization was resolved
    #[cfg(feature = "tracing")]
    span: Span,
}

struct Resolved {
    /// Authorization resolution
    res: AuthorizationResolution,

    /// Resolved block hash
    block_hash: CryptoHash,

    /// Resolved block height
    block_height: u64,
}
