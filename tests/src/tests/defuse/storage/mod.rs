use crate::{
    sandbox::{extensions::wnear::WNearExt, kit::NearToken},
    tests::defuse::env::{Env, env},
};
use defuse_sandbox::extensions::defuse::{
    DefuseExt, DefuseSignerExt, core::intents::tokens::StorageDeposit,
};
use futures::FutureExt;
use rstest::rstest;

const MIN_FT_STORAGE_DEPOSIT_VALUE: NearToken =
    NearToken::from_yoctonear(1_250_000_000_000_000_000_000);

const ONE_YOCTO_NEAR: NearToken = NearToken::from_yoctonear(1);

#[rstest]
#[trace]
#[case(MIN_FT_STORAGE_DEPOSIT_VALUE, Some(MIN_FT_STORAGE_DEPOSIT_VALUE))]
#[trace]
#[case(
    MIN_FT_STORAGE_DEPOSIT_VALUE.checked_sub(ONE_YOCTO_NEAR).unwrap(), // Sending less than the required min leads to nothing being deposited
    None
)]
#[trace]
#[case(
    MIN_FT_STORAGE_DEPOSIT_VALUE.checked_add(ONE_YOCTO_NEAR).unwrap(),
    Some(MIN_FT_STORAGE_DEPOSIT_VALUE)
)]
#[tokio::test]
async fn storage_deposit_success(
    #[case] amount_to_deposit: NearToken,
    #[case] expected_deposited: Option<NearToken>,
    #[notrace]
    #[future(awt)]
    env: Env,
) {
    let (user, other_user, ft) =
        futures::join!(env.create_user(), env.create_user(), env.create_token());

    futures::try_join!(
        env.fund_account_with_near(user.account_id(), NearToken::from_near(1000)),
        env.fund_account_with_near(other_user.account_id(), NearToken::from_near(1000))
    )
    .unwrap();

    futures::join!(
        async {
            assert!(
                ft.storage_balance_of(user.account_id())
                    .await
                    .unwrap()
                    .is_none()
            );
        },
        async {
            assert!(
                ft.storage_balance_of(other_user.account_id())
                    .await
                    .unwrap()
                    .is_none()
            );
        }
    );

    // For intents contract to have a balance in wnear, we make a storage deposit for it
    futures::join!(
        env.wnear
            .storage_deposit(env.defuse.contract_id(), NearToken::from_near(1), true)
            .into_future()
            .map(|r| r.unwrap().checked().unwrap()),
        ft.storage_deposit(user.account_id(), NearToken::from_near(1), true)
            .into_future()
            .map(|r| r.unwrap().checked().unwrap()),
    );

    {
        futures::join!(
            async {
                assert_eq!(
                    ft.storage_balance_of(user.account_id())
                        .await
                        .unwrap()
                        .unwrap()
                        .total,
                    MIN_FT_STORAGE_DEPOSIT_VALUE
                );
            },
            async {
                assert!(
                    ft.storage_balance_of(other_user.account_id())
                        .await
                        .unwrap()
                        .is_none()
                );
            },
        );
    }

    // The user should have enough wnear in his account (in his account in the wnear contract)
    other_user
        .near_deposit(env.wnear.contract_id(), NearToken::from_near(100))
        .await
        .unwrap();

    // Fund the user's account with near in the intents contract for the storage deposit intent
    env.defuse_ft_deposit_to(
        env.wnear.contract_id(),
        NearToken::from_near(10).as_yoctonear(),
        other_user.account_id(),
        None,
    )
    .await
    .unwrap();

    let storage_deposit_payload = other_user
        .sign_defuse_payload_default(
            &env.defuse,
            [StorageDeposit {
                contract_id: ft.contract_id().clone(),
                deposit_for_account_id: other_user.account_id().clone(),
                amount: amount_to_deposit,
            }],
        )
        .await
        .unwrap();

    env.defuse_simulate_and_execute_intents(env.defuse.contract_id(), [storage_deposit_payload])
        .await
        .unwrap();

    {
        let storage_balance_ft1_user2 = ft
            .storage_balance_of(other_user.account_id())
            .await
            .unwrap();

        assert_eq!(
            storage_balance_ft1_user2.map(|v| v.total),
            expected_deposited
        );
    }
}

#[rstest]
#[tokio::test]
async fn storage_deposit_fails_user_has_no_balance_in_intents(#[future(awt)] env: Env) {
    let (user, other_user, ft) =
        futures::join!(env.create_user(), env.create_user(), env.create_token());

    futures::try_join!(
        env.fund_account_with_near(user.account_id(), NearToken::from_near(1000)),
        env.fund_account_with_near(other_user.account_id(), NearToken::from_near(1000))
    )
    .unwrap();
    {
        futures::join!(
            async {
                assert!(
                    ft.storage_balance_of(user.account_id())
                        .await
                        .unwrap()
                        .is_none()
                );
            },
            async {
                assert!(
                    ft.storage_balance_of(other_user.account_id())
                        .await
                        .unwrap()
                        .is_none()
                );
            },
        );
    }

    // For intents contract to have a balance in wnear, we make a storage deposit for it
    futures::join!(
        env.wnear
            .storage_deposit(env.defuse.contract_id(), NearToken::from_near(1), true)
            .into_future()
            .map(|r| r.unwrap().checked().unwrap()),
        ft.storage_deposit(user.account_id(), NearToken::from_near(1), true)
            .into_future()
            .map(|r| r.unwrap().checked().unwrap()),
    );

    {
        futures::join!(
            async {
                assert_eq!(
                    ft.storage_balance_of(user.account_id())
                        .await
                        .unwrap()
                        .unwrap()
                        .total,
                    MIN_FT_STORAGE_DEPOSIT_VALUE
                );
            },
            async {
                assert!(
                    ft.storage_balance_of(other_user.account_id())
                        .await
                        .unwrap()
                        .is_none()
                );
            }
        );
    }

    // The user should have enough wnear in his account (in his account in the wnear contract)
    other_user
        .near_deposit(env.wnear.contract_id(), NearToken::from_near(100))
        .await
        .unwrap();

    let signed_intents = [other_user
        .sign_defuse_payload_default(
            &env.defuse,
            [StorageDeposit {
                contract_id: ft.contract_id().clone(),
                deposit_for_account_id: other_user.account_id().clone(),
                amount: MIN_FT_STORAGE_DEPOSIT_VALUE,
            }],
        )
        .await
        .unwrap()];

    // Fails because the user does not own any wNEAR in the intents smart contract. They should first deposit wNEAR.
    env.defuse_simulate_and_execute_intents(env.defuse.contract_id(), signed_intents)
        .await
        .unwrap_err();
}
