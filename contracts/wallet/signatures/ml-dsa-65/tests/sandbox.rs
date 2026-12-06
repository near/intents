#![cfg(feature = "signer")]

use std::{env, fs, path::Path};

use defuse_wallet_ml_dsa_65::{
    WalletMlDsa65, WalletMlDsa65Proof, WalletMlDsa65Signer, crypto::ml_dsa::ml_dsa,
};
use defuse_wallet_sdk::{
    Request, Wallet, WalletBuilder, WalletSigner,
    relayer::{WalletRelayRequest, WalletRelayer},
};
use near_kit::{
    SigningNear,
    protocol::{Action, PublishMode},
    transaction::Final,
};
use near_kit_sandbox::Sandbox;
use sha2::{Digest, Sha256};
use tokio::sync::OnceCell;

type Signer = WalletMlDsa65Signer<ml_dsa::SigningKey<ml_dsa::MlDsa65>>;

fn signer(seed: u8) -> Signer {
    WalletMlDsa65Signer(ml_dsa::SigningKey::from_seed(&[seed; 32].into()))
}

/// Shared sandbox with the contract published, and a wallet of given signer
async fn wallet(signer: Signer) -> (SigningNear, Wallet<WalletMlDsa65>) {
    static CODE_HASH: OnceCell<[u8; 32]> = OnceCell::const_new();

    let near = Sandbox::builder()
        .shared()
        .await
        .expect("failed to start sandbox")
        .root_account();

    let code_hash = *CODE_HASH
        .get_or_init(|| async {
            let wasm = read_wasm("defuse-wallet-ml-dsa-65.wasm");
            let code_hash = Sha256::digest(&wasm).into();
            near.transaction(near.account_id())
                .add_action(Action::publish(wasm, PublishMode::Immutable))
                .await
                .unwrap()
                .checked()
                .unwrap();
            code_hash
        })
        .await;

    let wallet = WalletBuilder::new()
        .build(code_hash, signer)
        .with_client(near.clone())
        .with_relayer(near.clone());

    (near, wallet)
}

#[tokio::test]
async fn execute_signed() {
    let (near, wallet) = wallet(signer(1)).await;

    // the first request also initializes the wallet
    for _ in 0..2 {
        let sent = wallet.sign_and_send(Request::new()).await.unwrap();
        near.near()
            .tx_status(&sent.transaction_hash, sent.sender_id)
            .wait_until::<Final>()
            .await
            .unwrap()
            .checked()
            .expect("valid proof should be accepted");
    }
}

#[tokio::test]
async fn execute_signed_invalid_proof() {
    let (near, wallet) = wallet(signer(2)).await;
    let (msg, proof) = wallet.sign(Request::new()).await.unwrap();

    let valid: WalletMlDsa65Proof = serde_json::from_str(&proof).unwrap();
    let other: WalletMlDsa65Proof =
        serde_json::from_str(&signer(3).sign_request_msg(&msg).await.unwrap()).unwrap();

    for (case, proof) in [
        // valid proof of another key: fails the public key hash check
        ("other public key", other.clone()),
        // signature of another key: fails `ml_dsa_verify()`
        (
            "other signature",
            WalletMlDsa65Proof {
                signature: other.signature,
                ..valid
            },
        ),
    ] {
        let sent = near
            .relay_wallet_msg(
                WalletRelayRequest::new(msg.clone(), serde_json::to_string(&proof).unwrap())
                    .deterministic_state_init(wallet.deterministic_state_init().clone()),
            )
            .await
            .unwrap();
        near.near()
            .tx_status(&sent.transaction_hash, sent.sender_id)
            .wait_until::<Final>()
            .await
            .unwrap()
            .checked()
            .expect_err(case);
    }
}

fn read_wasm(path: impl AsRef<Path>) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../")
        // if out dir path is absolute - base is ignored during join
        .join(env::var("DEFUSE_USE_OUT_DIR").as_deref().unwrap_or("./res"))
        .join(path);
    let path = fs::canonicalize(&path)
        .unwrap_or_else(|e| panic!("Failed to canonicalize path: {} {e}", path.display()));
    fs::read(&path)
        .unwrap_or_else(|e| panic!("Failed to read WASM file at {}: {e}", path.display()))
}
