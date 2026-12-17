#[cfg(feature = "contract")]
mod contract;

use defuse_wallet::{Commitment, RequestMessage, SignatureSchema, offchain::OffchainMessage};

/// [`SignatureSchema`] which always rejects the signature.
///
/// This can be useful to deploy "1-of-M multisig"/"fan-out" wallet, where
/// extensions are defined at the initialization stage (i.e. `state_init`).
/// So only extensions can execute requests via `w_execute_extension()`.
pub struct NoSign;

impl SignatureSchema for NoSign {
    #[inline]
    fn verify_request_msg(_: &Commitment, _: &RequestMessage, _: &[u8]) -> bool {
        false
    }
    #[inline]
    fn verify_offchain_msg(_: &Commitment, _: &OffchainMessage, _: &[u8]) -> bool {
        false
    }
}
