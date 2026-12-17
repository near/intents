use defuse_nep641::OffchainMessage;

use crate::{Commitment, RequestMessage};

/// Signature schema used by [`Wallet`](crate::contract::Wallet) contract
/// variant.
///
/// By design, each wallet contract variant implements its own schema and
/// gets deployed separately.
pub trait SignatureSchema {
    // TODO: fix docs: replace public_key with commitment
    /// Verify given proof over the on-chain request message against the public key
    /// and return whether verification passed.
    ///
    /// Used by the [`w_execute_signed()`](crate::contract::Wallet::w_execute_signed) contract method.
    #[must_use = "check if verification passed"]
    fn verify_request_msg(commitment: &Commitment, msg: &RequestMessage, proof: &[u8]) -> bool;

    /// Verify given proof over the NEP-641 offchain message against the public key
    /// and return whether verification passed.
    ///
    /// Used by the [`w_resolve_auth()`](defuse_nep641::AuthResolver::w_resolve_auth) contract method.
    #[must_use = "check if verification passed"]
    fn verify_offchain_msg(commitment: &Commitment, msg: &OffchainMessage, proof: &[u8]) -> bool;
}
