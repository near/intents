pub use defuse_crypto::p256::{P256CompressedPublicKey, P256Signature};
pub use defuse_webauthn::p256::P256;

use crate::WalletWebauthnAlgorithm;

impl WalletWebauthnAlgorithm for P256 {
    type PublicKey = P256CompressedPublicKey;
    type Signature = P256Signature;
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use defuse_crypto::p256::p256::{ecdsa::SigningKey, elliptic_curve::Generate};
    use defuse_wallet::{
        AccountId, Commitment, DEFAULT_TIMEOUT, Gas, NearPromise, NearToken, OnchainMessage,
        Request, SignatureScheme, Timestamp, actions::FunctionCall, offchain::OffchainMessage,
    };
    use defuse_wallet_sdk::{MAINNET, WalletSigner};
    use defuse_webauthn::IgnoreUserVerification;
    use hex_literal::hex;
    use rand::rng;
    use rstest::rstest;

    use crate::{WalletWebauthn, mock::MockWalletWebauthnSigner};

    use super::*;

    type S = WalletWebauthn<P256, IgnoreUserVerification>;

    #[rstest]
    #[case(
        hex!("7152292b6316c265a6aea73f947129a3265bff228336ff3abea04bff59f416b0"),
        OnchainMessage {
            pay_for_gas: false,
            chain_id: "mainnet".to_string(),
            signer_id: "0se5eba21e8f191e1880e453794bc551dfa50a3419".parse().unwrap(),
            nonce: 2845491008,
            created_at: "2026-07-07T11:13:29Z".parse().unwrap(),
            timeout: Duration::from_hours(1),
            request: NearPromise::new("v1.signer".parse::<AccountId>().unwrap())
                .function_call(
                    FunctionCall::name("sign")
                        .args(hex!("7b2272657175657374223a7b227061796c6f61645f7632223a7b224563647361223a2230303030303030303030303030303030303030303030303030303030303030303030303030303030303030303030303030303030303030303030303030303030227d2c22646f6d61696e5f6964223a302c2270617468223a22227d7d"))
                        .attach_deposit(NearToken::from_yoctonear(1))
                        .gas(Gas::from_gas(0))
                )
                .into(),
        },
        &hex!(
            // P-256 compressed public_key
            "02c0cad83d84b6bf228366971ddcb1738b9af862c64446a9feea85964743a5b390"
            // authenticator_data
            "2500000049960de5880e8c687434170f6476605b8fe4aeb9a28632c7995cf3ba"
            "831d97631d00000000"
            // client_data_json
            "860000007b2274797065223a22776562617574686e2e676574222c226368616c"
            "6c656e6765223a226649566774524f4156525a327055327353647a4234416d76"
            "4d434256624e364f4869467965435f395a3355222c226f726967696e223a2268"
            "7474703a2f2f6c6f63616c686f73743a35313733222c2263726f73734f726967"
            "696e223a66616c73657d"
            // P-256 signature (r || s)
            "47b3d7f1b7a1c4515f6bc87f78ca1749781c8ffa72ce550316898df1803ed50d"
            "1230531a1b805b28925e4005898e7e7c64003c01c7664433ef22a15949c05f58"
        )
    )]
    fn verify_onchain_msg(
        #[case] commitment: impl Into<Commitment>,
        #[case] msg: OnchainMessage,
        #[case] proof: &[u8],
    ) {
        assert_eq!(
            S::verify_onchain_msg(&msg, proof),
            Some(commitment.into()),
            "signature is invalid"
        );
    }

    #[tokio::test]
    async fn sign_verify_onchain_msg() {
        let signer = MockWalletWebauthnSigner::new(SigningKey::generate_from_rng(&mut rng()));

        let msg = OnchainMessage {
            pay_for_gas: false,
            chain_id: MAINNET.to_string(),
            signer_id: "signer.near".parse().unwrap(),
            nonce: 0,
            created_at: Timestamp::now(),
            timeout: DEFAULT_TIMEOUT,
            request: Request::new(),
        };

        let proof = WalletSigner::<S>::sign_onchain_msg(&signer, &msg)
            .await
            .unwrap();

        assert_eq!(
            S::verify_onchain_msg(&msg, &proof),
            Some(WalletSigner::<S>::commitment(&signer)),
            "signer produced invalid signature"
        );
    }

    #[tokio::test]
    async fn sign_verify_offchain_msg() {
        let signer = MockWalletWebauthnSigner::new(SigningKey::generate_from_rng(&mut rng()));
        let msg = OffchainMessage::new("signer.near".parse::<AccountId>().unwrap(), "payload");
        let proof = WalletSigner::<S>::sign_offchain_msg(&signer, &msg)
            .await
            .unwrap();
        assert_eq!(
            S::verify_offchain_msg(&msg, &proof),
            Some(WalletSigner::<S>::commitment(&signer)),
        );
    }
}
