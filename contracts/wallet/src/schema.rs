use defuse_nep641::OffchainMessage;

use crate::{Commitment, OnchainMessage};

/// Defines how a wallet variant authenticates [on-chain](OnchainMessage) and
/// [off-chain](OffchainMessage) messages.
///
/// Return `None` for malformed or invalid proofs. On success, derive the commitment from the
/// identity or policy that actually authorized the message.
///
/// A valid proof alone does not authorize a request. The caller must compare the result with
/// [`Some(wallet.commitment)`](crate::State::commitment).
pub trait SignatureSchema {
    /// Verify an on-chain message and return the commitment to the authenticated identity.
    #[must_use = "compare the result with Some(wallet.commitment)"]
    fn verify_onchain_msg(msg: &OnchainMessage, proof: &[u8]) -> Option<Commitment>;

    /// Verify an off-chain message and return the commitment to the authenticated identity.
    #[must_use = "compare the result with Some(wallet.commitment)"]
    fn verify_offchain_msg(msg: &OffchainMessage, proof: &[u8]) -> Option<Commitment>;
}
