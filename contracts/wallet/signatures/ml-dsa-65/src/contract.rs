use defuse_wallet::wallet;

use crate::WalletMlDsa65;

wallet! {
    #[wallet(
        schema = WalletMlDsa65,
        metadata(
            standard(standard = "wallet-ml-dsa-65", version = "1.0.0")
        )
    )]
    struct Contract(_);
}
