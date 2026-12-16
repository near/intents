use std::{env, io};

use defuse_wallet_ed25519::{WalletEd25519, crypto::ed25519::ed25519_dalek};
use defuse_wallet_sdk::{
    Wallet,
    mpc::kdf::{
        DeriveExt,
        crypto::{
            RecoverableCurve,
            secp256k1::{Secp256k1, Secp256k1RecoverableSignature, Secp256k1UncompressedPublicKey},
        },
    },
};
use hex_literal::hex;
use near_kit::Near;
use rand::{rand_core::UnwrapErr, rngs::SysRng};

const WALLET_GLOBAL_CONTRACT_ID: [u8; 32] =
    hex!("41a7bbc6a4e5adb793a67b636c1a67479d8159db2373dcc5b773a819846b4422");

const PATH: &str = "derivation path";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 0. Build a wallet
    let wallet = Wallet::new::<WalletEd25519>(WALLET_GLOBAL_CONTRACT_ID, get_signer())
        .with_client(Near::mainnet().build())
        .pay_for_gas(true); // allow paying for gas
    println!("wallet account ID: {}", wallet.account_id());
    println!("fund this account with 0.1 NEAR and press ENTER");
    wait_for_enter();

    // 1. Prepare MPC signer
    let mpc_signer = wallet.mpc_signer::<Secp256k1>(0).await?;

    // 2. Derive MPC public key
    let derived_pk = mpc_signer.derive_public_key(PATH);
    println!(
        "derived public key: {}",
        Secp256k1UncompressedPublicKey::from(derived_pk)
    );

    // 3. Sign via MPC
    let prehash = hex!("0128fdba02691843069aba70c0523b9c43f4b0de4e34962462b0525490780a53");
    let started_at = tokio::time::Instant::now();
    let (signature, recovery_id) = mpc_signer
        // secp256k1 needs 32 byte prehash
        .derive_sign_recoverable(PATH, &prehash)
        .await?;
    println!(
        "signature: {}, (elapsed: {:?})",
        Secp256k1RecoverableSignature::from((signature, recovery_id)),
        started_at.elapsed(),
    );

    // 4. Verify the signature
    assert_eq!(
        Secp256k1::recover(&prehash, &signature, recovery_id),
        Some(derived_pk)
    );
    Ok(())
}

fn get_signer() -> ed25519_dalek::SigningKey {
    env::var("NEAR_PRIVATE_KEY").map_or_else(
        |_| {
            let signer = ed25519_dalek::SigningKey::generate(&mut UnwrapErr(SysRng));
            println!(
                "private key: ed25519:{}",
                bs58::encode(signer.as_bytes()).into_string()
            );
            signer
        },
        |sk| {
            ed25519_dalek::SigningKey::from_bytes(
                &sk.strip_prefix("ed25519:")
                    .and_then(|sk| bs58::decode(sk).into_vec().ok())
                    .and_then(|sk| sk.try_into().ok())
                    .expect("NEAR_PRIVATE_KEY should be in form `ed25519:<base58>`"),
            )
        },
    )
}

fn wait_for_enter() {
    let mut buf = String::new();
    io::stdin().read_line(&mut buf).unwrap();
}
