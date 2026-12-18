use defuse_nep641::OffchainMessage;

use crate::{Commitment, RequestMessage};

/// Defines how a wallet variant authenticates on-chain and off-chain messages.
///
/// Return `None` for malformed or invalid proofs. On success, derive the
/// commitment from the identity that actually authorized the message.
///
/// A valid proof alone does not authorize a request. The caller must compare
/// the result with [`Some(wallet.commitment)`](crate::State::commitment);
pub trait SignatureSchema {
    /// Verify an on-chain request and return the commitment to the authenticated identity.
    #[must_use = "compare the result with Some(wallet.commitment)"]
    fn verify_request_msg(msg: &RequestMessage, proof: &[u8]) -> Option<Commitment>;

    /// Verify an off-chain message and return the commitment to the authenticated identity.
    #[must_use = "compare the result with Some(wallet.commitment)"]
    fn verify_offchain_msg(msg: &OffchainMessage, proof: &[u8]) -> Option<Commitment>;
}
