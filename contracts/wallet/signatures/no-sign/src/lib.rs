#[cfg(feature = "contract")]
mod contract;

use defuse_wallet::{Commitment, OnchainMessage, SignatureSchema, offchain::OffchainMessage};

/// An extension-only wallet. No proof authenticates a [commitment](Commitment).
/// Only enabled extensions can execute requests or authorize off-chain messages.
///
/// The [commitment](defuse_wallet::State::commitment) is reserved and SHOULD be set to
/// [`Commitment::default()`] during initialization. Its value affects account derivation but has
/// no effect on authentication.
pub struct NoSign;

impl SignatureSchema for NoSign {
    #[inline]
    fn verify_onchain_msg(_: &OnchainMessage, _proof: &[u8]) -> Option<Commitment> {
        None
    }

    #[inline]
    fn verify_offchain_msg(_: &OffchainMessage, _proof: &[u8]) -> Option<Commitment> {
        None
    }
}
