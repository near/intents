#[cfg(feature = "contract")]
mod contract;

use defuse_wallet::{Commitment, RequestMessage, SignatureSchema, offchain::OffchainMessage};

/// An extension-only wallet. No proof authenticates a [commitment](Commitment).
/// Only enabled extensions can execute requests or authorize off-chain messages.
pub struct NoSign;

impl SignatureSchema for NoSign {
    #[inline]
    fn verify_request_msg(_: &RequestMessage, _proof: &[u8]) -> Option<Commitment> {
        None
    }

    #[inline]
    fn verify_offchain_msg(_: &OffchainMessage, _proof: &[u8]) -> Option<Commitment> {
        None
    }
}
