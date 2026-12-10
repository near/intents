use futures::join;
use near_account_id::AccountId;
use near_digest::{Digest, sha3::Keccak256};
use near_global_contracts::{PublicKeyHandle, UniversalStateInit, UniversalStateInitV1};
use near_kit::{
    AccountIdRef,
    rpc::{AccessKeyPermissionView, BlockReference, RpcError},
};
#[cfg(feature = "tracing")]
use tracing::instrument;

use crate::{
    AuthorizationResolution,
    access_keys::{AccessKeyAuthorization, PublicKey},
    resolver::{ResolveErrorKind, Resolved, RpcResolver},
};

impl RpcResolver {
    /// Try to resolve a single authorization via `FullAccessKey`
    #[cfg_attr(
        feature = "tracing",
        instrument(level = "DEBUG", skip_all, err(level = "TRACE"))
    )]
    pub(super) async fn resolve_access_key(
        &self,
        account_id: &AccountId,
        rev_path: &[AccountId],
        auth: &str,
        block: BlockReference,
    ) -> Result<Resolved, ResolveErrorKind> {
        let auth: AccessKeyAuthorization = serde_json::from_str(auth)?;

        // check chain_id
        if auth.msg.chain_id != self.chain_id {
            return Err(AccessKeyError::InvalidChainId.into());
        }

        // check signer_id
        if auth.msg.signer_id != *account_id {
            return Err(AccessKeyError::InvalidSignerId(auth.msg.signer_id).into());
        }

        // check REVERSED path
        if !auth.msg.path.iter().eq(rev_path.iter().rev()) {
            return Err(AccessKeyError::InvalidPath.into());
        }

        // verify signature
        if !auth.verify() {
            return Err(AccessKeyError::InvalidSignature.into());
        }

        let (block, access_key) = {
            let rpc_pk = auth.access_key.clone().into();
            if let BlockReference::Hash(block_hash) = block {
                // fetch the block concurrently with access key only if block_hash is already known
                join!(
                    // TODO: cache resolved blocks with some TTL and other limis?
                    self.client.block(block_hash),
                    self.client.view_access_key(account_id, &rpc_pk, block_hash)
                )
            } else {
                // otherwise, fetch the block first
                let block = self.client.block(block).await?;
                // and then the access key against fetched block hash
                let access_key = self
                    .client
                    .view_access_key(account_id, &rpc_pk, block.header.hash)
                    .await;
                (Ok(block), access_key)
            }
        };
        let block = block?;

        // check timestamp
        if auth.msg.timestamp.as_nanos() > block.header.timestamp.into() {
            return Err(AccessKeyError::FromTheFuture.into());
        }

        // check full access key
        match access_key {
            // Access key exists -> allow only if it has FullAccess permission.
            Ok(ref access_key) => {
                if !matches!(
                    access_key.permission,
                    AccessKeyPermissionView::FullAccess
                        | AccessKeyPermissionView::GasKeyFullAccess { .. }
                ) {
                    return Err(AccessKeyError::NoFullAccess(auth.access_key.into()).into());
                }
            }

            // Account exists but it doesn't have this public key added as an access key -> reject.
            // Even if this is an implicit account ID derived from this public key, it could have
            // been deleted by the owner.
            Err(RpcError::AccessKeyNotFound { .. }) => {
                return Err(AccessKeyError::NotFound(auth.access_key.into()).into());
            }

            // Account doesn't exist on-chain or has not been initialized yet -> allow only if it's
            // an implicit account derived from this public key, since it can be initialized any time
            // in the future.
            Err(RpcError::AccountNotFound { .. } | RpcError::UninitializedAccount { .. }) => {
                if !self.check_implicit_has_access_key(account_id, &auth.access_key) {
                    return Err(AccessKeyError::Uninitialized(auth.access_key.into()).into());
                }
            }

            // Other RPC error -> reject.
            Err(err) => return Err(err.into()),
        }

        // authorize signed payload, without any pending sub-authorizations
        Ok(Resolved {
            res: AuthorizationResolution::new(auth.msg.payload),
            block_hash: block.header.hash,
            block_height: block.header.height,
        })
    }

    /// Check whether a given account ID can be initialized from a (possibly known) state init
    /// which contains given access key.
    fn check_implicit_has_access_key(&self, account_id: &AccountIdRef, pk: &PublicKey) -> bool {
        let pkh: PublicKeyHandle = pk.into();

        // check if we have state init for this account first
        if let Some(UniversalStateInit::V1(state_init)) = self
            .state_inits
            .get(account_id)
            .map(UniversalStateInit::try_from)
            .and_then(Result::ok)
        {
            // this account ID can be initialized only from this state_init,
            // so we check if it has given access key in it.
            return state_init.access_keys.contains(&pkh);
        }

        // otherwise, construct state_init from a single access key and check if it derives
        // to the same account ID
        if UniversalStateInit::V1(UniversalStateInitV1::default().with_access_key(pkh))
            .derive_account_id()
            == account_id
        {
            return true;
        }

        // otherwise, fallback to legacy implicit AccountIds
        match pk {
            PublicKey::Ed25519(pk) => {
                // https://docs.near.org/concepts/protocol/account-id#implicit-address
                hex::encode(pk) == account_id
            }
            PublicKey::Secp256k1(pk) => {
                // https://ethereum.org/en/developers/docs/accounts/#account-creation
                format!("0x{}", hex::encode(&Keccak256::digest(pk)[12..32])) == account_id
            }
            #[allow(unreachable_patterns)] // future public keys will use Universal AccountIds
            _ => false,
        }
    }
}

/// Access key [`ResolveErrorKind`]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AccessKeyError {
    #[error("message is from the future")]
    FromTheFuture,

    #[error("invalid chain_id")]
    InvalidChainId,

    #[error("invalid path")]
    InvalidPath,

    #[error("invalid signer_id: {0}")]
    InvalidSignerId(AccountId),

    #[error("invalid signature")]
    InvalidSignature,

    #[error("account doesn't have this access key: {0}")]
    NotFound(PublicKeyHandle),

    #[error("access key without FullAccess permission: {0}")]
    NoFullAccess(PublicKeyHandle),

    #[error(
        "account is uninitialized, its initialization state is not known and cannot be derived from a single access key: {0}"
    )]
    Uninitialized(PublicKeyHandle),
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use defuse_time::Timestamp;
    use near_kit::{
        NearToken,
        protocol::Action,
        signer::{InMemorySigner, SecretKey, Signer},
        transaction::Final,
    };
    use near_kit_sandbox::Sandbox;

    use crate::{
        OffchainMessage,
        access_keys::{AccessKeySchema, Signature},
    };

    use super::*;

    #[tokio::test]
    async fn full_access_key() {
        const PAYLOAD: &str = "Hello, Near!";

        let sandbox = Sandbox::builder().fresh().await.unwrap();
        let near = sandbox.root_account();

        let msg = OffchainMessage {
            chain_id: near.near().chain_id().to_string(),
            signer_id: near.account_id().clone(),
            path: vec![],
            timestamp: Timestamp::now() - Duration::from_mins(1),
            payload: PAYLOAD.to_string(),
        };

        let signed = near
            .signer()
            .key()
            .sign_nep413(near.account_id(), &msg.clone().into())
            .await
            .unwrap();
        let authorization: String = AccessKeyAuthorization {
            msg,
            via: AccessKeySchema::Nep413 { callback_url: None },
            access_key: PublicKey::from_kit(signed.public_key).unwrap(),
            signature: Signature::from_kit(signed.signature).unwrap(),
        }
        .into();

        let resolver = RpcResolver::new(near.near().rpc().clone())
            .await
            .expect("failed to initialize RPC resolver")
            // set explicitly, we're testing a top-level auth via FullAccessKey
            .with_max_sub_authorizations(0)
            .with_max_depth(0);

        let resolved = resolver
            .resolve_auth(near.account_id(), &authorization)
            .await
            .expect("invalid authorization");

        println!("{authorization}\n{} -> {resolved}", near.account_id());
        assert_eq!(PAYLOAD, resolved, "resolved invalid payload");

        let new_key = SecretKey::generate_ed25519();
        let new_signer = InMemorySigner::implicit(new_key.clone()).unwrap();
        // check on other account
        resolver
            .resolve_auth(new_signer.account_id(), &authorization)
            .await
            .expect_err("authorization must be invalid only for non-signer accounts");

        // rotate key on the same account
        near.transaction(near.account_id())
            .add_action(Action::add_full_access_key(new_key.public_key()))
            .add_action(Action::delete_key(near.signer().public_key()))
            .wait_until::<Final>() // wait for finalization
            .await
            .unwrap()
            .checked()
            .unwrap();

        resolver
            .resolve_auth(near.account_id(), &authorization)
            .await
            .expect_err("old authorization must be invalid after key rotation");
    }

    #[tokio::test]
    async fn implicit() {
        const PAYLOAD: &str = "Hello, Near!";

        let sandbox = Sandbox::builder().fresh().await.unwrap();
        let near = sandbox.root_account();

        let signer = InMemorySigner::universal(SecretKey::generate_ed25519());

        let msg = OffchainMessage {
            chain_id: near.near().chain_id().to_string(),
            signer_id: signer.account_id().clone(),
            path: vec![],
            timestamp: Timestamp::now() - Duration::from_mins(1),
            payload: PAYLOAD.to_string(),
        };

        let signed = signer
            .key()
            .sign_nep413(signer.account_id(), &msg.clone().into())
            .await
            .unwrap();
        let authorization: String = AccessKeyAuthorization {
            msg,
            via: AccessKeySchema::Nep413 { callback_url: None },
            access_key: PublicKey::from_kit(signed.public_key).unwrap(),
            signature: Signature::from_kit(signed.signature).unwrap(),
        }
        .into();

        let resolver = RpcResolver::new(near.near().rpc().clone())
            .await
            .expect("failed to initialize RPC resolver")
            // set explicitly, we're testing a top-level auth via FullAccessKey
            .with_max_sub_authorizations(0)
            .with_max_depth(0);

        let resolved = resolver
            .resolve_auth(signer.account_id(), &authorization)
            .await
            .expect("invalid authorization");

        println!("{authorization}\n{} -> {resolved}", near.account_id());
        assert_eq!(PAYLOAD, resolved, "resolved invalid payload");

        let new_key = SecretKey::generate_ed25519();
        let new_signer = InMemorySigner::universal(new_key.clone());
        // check on other account
        resolver
            .resolve_auth(new_signer.account_id(), &authorization)
            .await
            .expect_err("authorization must be invalid only for non-signer accounts");

        // fund & initialize an account
        near.transaction(signer.account_id())
            .add_action(Action::transfer(NearToken::from_near(10)))
            .add_action(Action::universal_state_init(
                UniversalStateInit::V1(
                    UniversalStateInitV1::default().with_access_key(signer.public_key()),
                ),
                NearToken::ZERO,
            ))
            .wait_until::<Final>()
            .await
            .unwrap()
            .checked()
            .unwrap();
        // rotate key on the same account
        near.near()
            .with_signer(signer.clone())
            .transaction(signer.account_id())
            .add_action(Action::add_full_access_key(new_key.public_key()))
            .add_action(Action::delete_key(signer.public_key()))
            .wait_until::<Final>() // wait for finalization
            .await
            .unwrap()
            .checked()
            .unwrap();

        resolver
            .resolve_auth(signer.account_id(), &authorization)
            .await
            .expect_err("old authorization must be invalid after key rotation");
    }

    #[tokio::test]
    async fn implicit_two_access_keys() {
        const PAYLOAD: &str = "Hello, Near!";

        let sandbox = Sandbox::builder().fresh().await.unwrap();
        let near = sandbox.root_account();

        let sk1 = SecretKey::generate_ed25519();
        let sk2 = SecretKey::generate_ed25519();
        let state_init = UniversalStateInit::V1(
            UniversalStateInitV1::default()
                .with_access_key(sk1.public_key())
                .with_access_key(sk2.public_key()),
        );

        let signer = InMemorySigner::new(
            state_init.derive_account_id(),
            // sign messages with sk1
            sk1,
        );

        let msg = OffchainMessage {
            chain_id: near.near().chain_id().to_string(),
            signer_id: signer.account_id().clone(),
            path: vec![],
            timestamp: Timestamp::now() - Duration::from_mins(1),
            payload: PAYLOAD.to_string(),
        };

        let signed = signer
            .key()
            .sign_nep413(signer.account_id(), &msg.clone().into())
            .await
            .unwrap();
        let authorization: String = AccessKeyAuthorization {
            msg,
            via: AccessKeySchema::Nep413 { callback_url: None },
            access_key: PublicKey::from_kit(signed.public_key).unwrap(),
            signature: Signature::from_kit(signed.signature).unwrap(),
        }
        .into();

        let resolver = RpcResolver::new(near.near().rpc().clone())
            .await
            .expect("failed to initialize RPC resolver")
            // set explicitly, we're testing a top-level auth via FullAccessKey
            .with_max_sub_authorizations(0)
            .with_max_depth(0)
            .with_state_init(&state_init);

        let resolved = resolver
            .resolve_auth(signer.account_id(), &authorization)
            .await
            .expect("invalid authorization");

        println!("{authorization}\n{} -> {resolved}", near.account_id());
        assert_eq!(PAYLOAD, resolved, "resolved invalid payload");

        let new_key = SecretKey::generate_ed25519();
        let new_signer = InMemorySigner::universal(new_key.clone());
        // check on other account
        resolver
            .resolve_auth(new_signer.account_id(), &authorization)
            .await
            .expect_err("authorization must be invalid only for non-signer accounts");

        // fund & initialize an account
        near.transaction(signer.account_id())
            .add_action(Action::transfer(NearToken::from_near(10)))
            .add_action(Action::universal_state_init(state_init, NearToken::ZERO))
            .wait_until::<Final>()
            .await
            .unwrap()
            .checked()
            .unwrap();
        // rotate key on the same account
        near.near()
            .with_signer(signer.clone())
            .transaction(signer.account_id())
            .add_action(Action::add_full_access_key(new_key.public_key()))
            .add_action(Action::delete_key(signer.public_key()))
            .wait_until::<Final>() // wait for finalization
            .await
            .unwrap()
            .checked()
            .unwrap();

        resolver
            .resolve_auth(signer.account_id(), &authorization)
            .await
            .expect_err("old authorization must be invalid after key rotation");
    }
}
