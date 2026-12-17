use defuse_wallet::{schema::hash_pk::HashPk, wallet};

use crate::WalletEd25519;

wallet! {
    #[wallet(
        schema = HashPk<WalletEd25519>,
        metadata(
            standard(standard = "wallet-ed25519", version = "1.0.0")
        )
    )]
    struct Contract(_);
}
