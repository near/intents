//! Wallet Relayer

use std::{
    error::Error as StdError,
    fmt::{Debug, Display},
    sync::Arc,
};

use async_trait::async_trait;
use defuse_wallet::RawStateInit;
use impl_tools::autoimpl;
use near_kit::{
    Error, Gas, NearToken, SigningNear,
    protocol::{Action, InvalidTxError},
    rpc::{RpcError, SendTxResponse},
    transaction::{Included, WaitLevel},
};
use serde::{Deserialize, Serialize};

use crate::{BLOCKCHAIN_LAG, SignedRequest, Timestamp, client::WalletContract};

/// Request for [relaying](WalletRelayer) messages
/// to [`w_execute_signed()`](crate::contract::Wallet::w_execute_signed)
/// method on [`msg.signer_id`](field@crate::RequestMessage::signer_id) contract.
#[cfg_attr(feature = "schemars-v0_8", derive(::schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WalletRelayRequest {
    /// Signed request: [`RequestMessage`](crate::RequestMessage) along with a proof.
    pub signed: SignedRequest,

    /// Optionally initialize the contract before calling
    /// [`w_execute_signed()`](crate::contract::Wallet::w_execute_signed).
    ///
    /// This is only required for the first transaction. If the contract is
    /// already initialized, this is no-op.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_init: Option<RawStateInit>,
}

impl WalletRelayRequest {
    #[must_use]
    #[inline]
    pub const fn new(signed: SignedRequest) -> Self {
        Self {
            signed,
            state_init: None,
        }
    }

    #[must_use]
    #[inline]
    pub fn state_init(mut self, state_init: impl Into<RawStateInit>) -> Self {
        self.state_init = Some(state_init.into());
        self
    }
}

/// Relayer for [`Wallet`](crate::Wallet) requests
#[trait_variant::make(Send)]
#[autoimpl(for<T: ?Sized + trait> &T, &mut T, Box<T>, Arc<T>)]
pub trait WalletRelayer: Sync {
    type Error: Debug + Display;

    // TODO: ask for compensation?
    // async fn cover_gas_costs(&self, gas: Gas) -> Result<Vec<NearPromise>, Self::Error>;

    /// Relay wallet request to [`w_execute_signed()`](crate::contract::Wallet::w_execute_signed)
    /// method on [`msg.signer_id`](field@crate::RequestMessage::signer_id) contract
    async fn relay_wallet_msg(
        &self,
        request: WalletRelayRequest,
    ) -> Result<SendTxResponse, Self::Error>;
}

impl<W: WaitLevel> WalletRelayer for SigningNear<W> {
    type Error = Error;

    #[cfg_attr(feature = "tracing", tracing::instrument(skip_all, fields(
        relayer.account_id = %self.account_id(),
        msg.signer_id = %request.signed.msg.signer_id,
        msg.hash = %near_kit::CryptoHash::from_bytes(request.signed.msg.hash()),
    )))]
    async fn relay_wallet_msg(
        &self,
        request: WalletRelayRequest,
    ) -> Result<SendTxResponse, Self::Error> {
        const MAX_GAS: Gas = Gas::from_pgas(1);

        if request.signed.msg.chain_id != self.near().chain_id() {
            return Err(Error::Validation("invalid chain_id".to_string()));
        }
        if Timestamp::now()
            < request
                .signed
                .msg
                .created_at
                .saturating_sub_unsigned(BLOCKCHAIN_LAG)
        {
            return Err(Error::Validation("from the future".to_string()));
        }

        if request.signed.msg.request.estimate_gas() > MAX_GAS {
            return Err(Error::Validation("gas limit exceeded".to_string()));
        }

        let mut tx = self.transaction(&request.signed.msg.signer_id);

        if let Some(state_init) = request.state_init {
            if state_init.derive_account_id_unchecked() != request.signed.msg.signer_id {
                return Err(Error::Validation("invalid state_init".to_string()));
            }

            tx = tx.add_action(Action::universal_state_init(
                state_init,
                // wallet-contract should fit into ZBA limits
                NearToken::ZERO,
            ));
        }

        tx = tx.add_action(WalletContract::w_execute_signed(&request.signed).gas(MAX_GAS));

        tokio::time::timeout(
            request
                .signed
                .msg
                .deadline()
                // add more buffer for short-living requests
                .saturating_add_unsigned(BLOCKCHAIN_LAG)
                .duration_since(Timestamp::now())
                .map_err(|_elapsed| Error::InvalidTx(InvalidTxError::Expired.into()))?,
            tx.wait_until::<Included>(),
        )
        .await
        .map_err(|_| {
            Error::Rpc(
                RpcError::Timeout {
                    message: "request timeout exceeded while waiting for RPC response".to_string(),
                    transaction_hash: None,
                    cause: None,
                }
                .into(),
            )
        })
        .flatten()
    }
}

#[async_trait]
pub(crate) trait DynWalletRelayer: Send + Sync {
    async fn dyn_relay_signed_msg(
        &self,
        request: WalletRelayRequest,
    ) -> anyhow::Result<SendTxResponse>;
}

#[async_trait]
impl<R> DynWalletRelayer for R
where
    R: WalletRelayer,
    R::Error: StdError + Send + Sync + 'static,
{
    async fn dyn_relay_signed_msg(
        &self,
        request: WalletRelayRequest,
    ) -> anyhow::Result<SendTxResponse> {
        self.relay_wallet_msg(request).await.map_err(Into::into)
    }
}

impl WalletRelayer for dyn DynWalletRelayer + '_ {
    type Error = anyhow::Error;

    async fn relay_wallet_msg(
        &self,
        request: WalletRelayRequest,
    ) -> Result<SendTxResponse, Self::Error> {
        self.dyn_relay_signed_msg(request).await
    }
}
