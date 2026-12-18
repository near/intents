use defuse_nep641::OffchainMessage;

use crate::{Commitment, RequestMessage};

/// Signature schema used by [`Wallet`](crate::contract::Wallet) contract
/// variant.
///
/// By design, each wallet contract variant implements its own schema and
/// gets deployed separately.
pub trait SignatureSchema {
    /// Verify the proof over the given on-chain message and return
    /// the commitment authenticated by it.
    ///
    /// The caller MUST check that the returned commitment is authorized.
    #[must_use = "check if verification passed"]
    fn verify_request_msg(msg: &RequestMessage, proof: &[u8]) -> Option<Commitment>;

    /// Verify the proof over the given off-chain message and return
    /// the commitment authenticated by it.
    ///
    /// The caller MUST check that the returned commitment is authorized.
    #[must_use = "check if verification passed"]
    fn verify_offchain_msg(msg: &OffchainMessage, proof: &[u8]) -> Option<Commitment>;
}
