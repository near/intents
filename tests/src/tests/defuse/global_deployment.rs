use std::collections::BTreeMap;

use defuse_sandbox::{
    extensions::{
        defuse::{
            DefuseExt, DefuseSignerExt,
            core::{
                amounts::Amounts,
                intents::tokens::Transfer,
                token_id::{TokenId, nep141::Nep141TokenId},
            },
        },
        global_deployer::{GDDeployerExt, GlobalDeployerExt, contract::State as DeployerState},
        mt::{Mt, MtExt},
        mt_receiver::MtReceiverStubDeployerExt,
    },
    kit::{
        NearToken, SigningNear,
        json_types::U128,
        protocol::{Action, GlobalContractId, PublishMode, UseGlobalContractAction},
        rpc::{Finality, RpcError},
    },
    nep655::DeployUniversalAccountExt,
};
use defuse_test_utils::wasms::{DEFUSE_WASM, DEPLOYER_WASM, MT_RECEIVER_STUB_WASM};
use multi_token_receiver_stub::MTReceiverMode;
use near_digest::{Digest, sha2::Sha256};
use rstest::rstest;

use crate::tests::defuse::env::{Env, env};

// DeployGlobalContract applies code through a separate distribution receipt
// with no execution outcome, so tx finality does not guarantee it is queryable yet.
async fn wait_for_global_contract(near: &SigningNear, id: GlobalContractId) {
    for _ in 0..50 {
        match near
            .near()
            .rpc()
            .view_global_contract_code(id.clone(), Finality::Final)
            .await
        {
            Ok(_) => return,
            Err(RpcError::GlobalContractNotFound { .. } | RpcError::AccountNotFound { .. }) => {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
            Err(err) => panic!("unexpected error: {err:?}"),
        }
    }
    panic!("global contract not visible at final: {id:?}");
}

#[rstest]
#[tokio::test]
async fn different_states_produce_different_addresses(
    #[future(awt)] env: Env,
) -> anyhow::Result<()> {
    let global_contract_id = env
        .deploy_mt_receiver_stub_global("mt-receiver-global", MT_RECEIVER_STUB_WASM.clone())
        .await?;

    let mut state_a = BTreeMap::new();
    state_a.insert(b"key".to_vec(), b"value_a".to_vec());

    let mut state_b = BTreeMap::new();
    state_b.insert(b"key".to_vec(), b"value_b".to_vec());

    let account_a = env
        .deploy_universal_account(
            global_contract_id.clone(),
            state_a,
            NearToken::from_yoctonear(0),
        )
        .await?;

    let account_b = env
        .deploy_universal_account(global_contract_id, state_b, NearToken::from_yoctonear(0))
        .await?;

    assert_ne!(
        account_a, account_b,
        "Different states should produce different deterministic account IDs"
    );

    let accept_all_msg = serde_json::to_string(&MTReceiverMode::AcceptAll).unwrap();

    let (_, refunds_a) = env
        .mt_on_transfer(
            account_a.clone(),
            env.account_id(),
            [],
            ["token1".to_string()],
            [100],
            &accept_all_msg,
        )
        .await?;
    assert_eq!(refunds_a, vec![U128(0)], "AcceptAll should return 0 refund");

    let (_, refunds_b) = env
        .mt_on_transfer(
            account_b,
            env.account_id(),
            [],
            ["token1".to_string()],
            [200],
            &accept_all_msg,
        )
        .await?;
    assert_eq!(refunds_b, vec![U128(0)], "AcceptAll should return 0 refund");

    let refund_all_msg = serde_json::to_string(&MTReceiverMode::RefundAll).unwrap();
    let (_, refunds_refund) = env
        .mt_on_transfer(
            account_a,
            env.account_id(),
            [],
            ["token1".to_string()],
            [500],
            &refund_all_msg,
        )
        .await?;
    assert_eq!(refunds_refund, vec![U128(500)]);

    Ok(())
}

#[rstest]
#[tokio::test]
async fn defuse_uses_global_controller(#[future(awt)] env: Env) -> anyhow::Result<()> {
    let (alice, bob, ft) = futures::join!(
        env.create_named_user("alice"),
        env.create_named_user("bob"),
        env.create_named_token("testtoken")
    );
    env.initial_ft_storage_deposit([alice.account_id(), bob.account_id()], [ft.contract_id()])
        .await;
    env.defuse_ft_deposit_to(ft.contract_id(), 10_000, alice.account_id(), None)
        .await?;

    let token_id = TokenId::Nep141(Nep141TokenId::new(ft.contract_id().clone())).to_string();

    let deployer_hash: [u8; 32] = Sha256::digest(&*DEPLOYER_WASM).into();
    let deployer_hash_id = GlobalContractId::CodeHash(deployer_hash);

    env.root
        .transaction(env.root.account_id())
        .add_action(Action::publish(
            DEPLOYER_WASM.clone(),
            PublishMode::Immutable,
        ))
        .await?
        .checked()?;
    wait_for_global_contract(&env.root, deployer_hash_id.clone()).await;

    let mutable_global_deployer = env
        .root
        .deploy_gd_instance(
            deployer_hash_id,
            DeployerState::owner(env.root.account_id().clone()).pre_approve(deployer_hash),
        )
        .await?;
    let first_controller_id = mutable_global_deployer.contract_id().clone();
    env.root
        .gd_deploy(
            &first_controller_id,
            &DEPLOYER_WASM,
            NearToken::from_near(50),
        )
        .await?;
    wait_for_global_contract(
        &env.root,
        GlobalContractId::AccountId(first_controller_id.clone()),
    )
    .await;

    let defuse_hash: [u8; 32] = Sha256::digest(&*DEFUSE_WASM).into();
    let defuse_controller = env
        .root
        .deploy_gd_instance(
            GlobalContractId::AccountId(first_controller_id),
            DeployerState::owner(env.root.account_id().clone()).pre_approve(defuse_hash),
        )
        .await?;
    let defuse_controller_id = defuse_controller.contract_id().clone();
    env.root
        .gd_deploy(
            &defuse_controller_id,
            &DEFUSE_WASM,
            NearToken::from_near(200),
        )
        .await?;
    wait_for_global_contract(
        &env.root,
        GlobalContractId::AccountId(defuse_controller_id.clone()),
    )
    .await;

    env.defuse_near
        .transaction(env.defuse_near.account_id())
        .add_action(Action::UseGlobalContract(UseGlobalContractAction {
            contract_identifier: GlobalContractId::AccountId(defuse_controller_id),
        }))
        .await?
        .checked()?;

    let alice_before = env
        .contract::<Mt>(env.defuse.contract_id())
        .mt_balance_of(alice.account_id(), &token_id)
        .await?
        .0;
    let bob_before = env
        .contract::<Mt>(env.defuse.contract_id())
        .mt_balance_of(bob.account_id(), &token_id)
        .await?
        .0;
    assert_eq!(alice_before, 10_000);
    assert_eq!(bob_before, 0);

    let transfer_payload = alice
        .sign_defuse_payload_default(
            &env.defuse,
            [Transfer {
                receiver_id: bob.account_id().clone(),
                tokens: Amounts::new(BTreeMap::from([(
                    TokenId::Nep141(Nep141TokenId::new(ft.contract_id().clone())),
                    1_000,
                )])),
                memo: None,
                notification: None,
            }],
        )
        .await?;
    env.defuse_execute_intents(env.defuse.contract_id().clone(), [transfer_payload])
        .await?;

    let alice_after = env
        .contract::<Mt>(env.defuse.contract_id())
        .mt_balance_of(alice.account_id(), &token_id)
        .await?
        .0;
    let bob_after = env
        .contract::<Mt>(env.defuse.contract_id())
        .mt_balance_of(bob.account_id(), &token_id)
        .await?
        .0;
    assert_eq!(alice_after, 9_000);
    assert_eq!(bob_after, 1_000);

    Ok(())
}
