use near_account_id::AccountId;

use crate::NonceError;

/// An error that can occur in [`Wallet`](crate::contract::Wallet) contract.
#[cfg_attr(feature = "near-contract", derive(::near_sdk::FunctionError))]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ContractError {
    #[error("no promises were given, at least one is required")]
    EmptyPromises,

    #[error("extension '{0}' is already enabled")]
    ExtensionEnabled(AccountId),

    #[error("extension '{0}' is not enabled")]
    ExtensionNotEnabled(AccountId),

    #[error("message is from the future")]
    FromTheFuture,

    #[error("insufficient attached deposit")]
    InsufficientDeposit,

    #[error("invalid chain_id")]
    InvalidChainId,

    #[error("invalid path")]
    InvalidPath,

    #[error("invalid proof")]
    InvalidProof,

    #[error("invalid message")]
    InvalidMessage,

    #[error("invalid signer_id: {0}")]
    InvalidSignerId(AccountId),

    #[cfg(feature = "json")]
    #[error("JSON: {0}")]
    JSON(#[from] serde_json::Error),

    #[error("lockout: signature is disabled and extensions are empty")]
    Lockout,

    #[error("nonce: {0}")]
    Nonce(#[from] NonceError),

    #[error("self-calls are not allowed")]
    SelfCallsNotAllowed,

    #[error("signature is disabled, use extensions to act on behalf of this wallet")]
    SignatureDisabled,

    #[error("this signature mode is already set")]
    ThisSignatureModeAlreadySet,

    #[error("this request does not authorize gas payment, use a relayer instead")]
    UnauthorizedGasPayment,

    #[error("unsupported promise action")]
    UnsupportedPromiseAction,
}
