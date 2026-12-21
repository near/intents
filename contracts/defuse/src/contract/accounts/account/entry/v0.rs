use borsh::{BorshDeserialize, BorshSerialize};
use defuse_bitmap::{U248, U256};
use impl_tools::autoimpl;
use near_sdk::store::{IterableSet, LookupMap};

use defuse_core::{Nonces, PublicKey};

use crate::contract::{
    accounts::{
        Account, AccountState, MaybeLegacyAccountNonces,
        account::{AccountFlags, AccountPrefix},
    },
    prefix::NestPrefix,
};

/// Legacy: V0 of [`Account`]
#[cfg_attr(feature = "abi", derive(::borsh::BorshSchema))]
#[derive(Debug, BorshSerialize, BorshDeserialize)]
#[autoimpl(Deref using self.state)]
#[autoimpl(DerefMut using self.state)]
pub struct AccountV0 {
    pub(super) nonces: Nonces<LookupMap<U248, U256>>,

    pub(super) implicit_public_key_removed: bool,
    pub(super) public_keys: IterableSet<PublicKey>,

    pub state: AccountState,

    pub(super) prefix: Vec<u8>,
}

impl From<AccountV0> for Account {
    fn from(
        AccountV0 {
            nonces,
            implicit_public_key_removed,
            public_keys,
            state,
            prefix,
        }: AccountV0,
    ) -> Self {
        Self {
            nonces: MaybeLegacyAccountNonces::with_legacy(
                nonces,
                LookupMap::with_hasher(prefix.as_slice().nest(AccountPrefix::OptimizedNonces)),
            ),
            flags: if implicit_public_key_removed {
                AccountFlags::IMPLICIT_PUBLIC_KEY_REMOVED
            } else {
                AccountFlags::empty()
            },
            public_keys,
            state,
            prefix,
        }
    }
}

/// Legacy implementation of [`AccountV0`]
#[cfg(test)]
pub(super) mod tests {
    use super::*;

    use defuse_bitmap::U256;
    use near_sdk::{
        AccountIdRef,
        store::{IterableSet, LookupMap},
    };

    use defuse_core::{
        Result,
        accounts::{AccountEvent, PublicKeyEvent},
        events::DefuseEvent,
        intents::MaybeIntentEvent,
    };
    use std::borrow::Cow;

    impl AccountV0 {
        #[allow(clippy::used_underscore_items)]
        #[inline]
        pub fn new<S>(prefix: S, me: &AccountIdRef) -> Self
        where
            S: near_sdk::IntoStorageKey,
        {
            let prefix = prefix.into_storage_key();

            Self {
                nonces: Nonces::new(LookupMap::new(
                    #[allow(deprecated)]
                    prefix.as_slice().nest(AccountPrefix::_LegacyNonces),
                )),
                implicit_public_key_removed: !me.get_account_type().is_implicit(),
                public_keys: IterableSet::new(prefix.as_slice().nest(AccountPrefix::PublicKeys)),
                state: AccountState::new(prefix.as_slice().nest(AccountPrefix::State)),
                prefix,
            }
        }

        #[inline]
        #[must_use]
        pub fn add_public_key(&mut self, me: &AccountIdRef, public_key: PublicKey) -> bool {
            if !self.maybe_add_public_key(me, public_key) {
                return false;
            }

            DefuseEvent::PublicKeyAdded(MaybeIntentEvent::new_fn_call(AccountEvent::new(
                Cow::Borrowed(me),
                PublicKeyEvent {
                    public_key: Cow::Borrowed(&public_key),
                },
            )))
            .emit();

            true
        }

        #[inline]
        #[must_use]
        fn maybe_add_public_key(&mut self, me: &AccountIdRef, public_key: PublicKey) -> bool {
            if me == public_key.to_implicit_account_id() {
                let was_removed = self.implicit_public_key_removed;
                self.implicit_public_key_removed = false;
                was_removed
            } else {
                self.public_keys.insert(public_key)
            }
        }

        #[inline]
        #[must_use]
        pub fn remove_public_key(&mut self, me: &AccountIdRef, public_key: &PublicKey) -> bool {
            if !self.maybe_remove_public_key(me, public_key) {
                return false;
            }

            DefuseEvent::PublicKeyRemoved(MaybeIntentEvent::new_fn_call(AccountEvent::new(
                Cow::Borrowed(me),
                PublicKeyEvent {
                    public_key: Cow::Borrowed(public_key),
                },
            )))
            .emit();

            true
        }

        #[inline]
        #[must_use]
        fn maybe_remove_public_key(&mut self, me: &AccountIdRef, public_key: &PublicKey) -> bool {
            if me == public_key.to_implicit_account_id() {
                let was_removed = self.implicit_public_key_removed;
                self.implicit_public_key_removed = true;
                !was_removed
            } else {
                self.public_keys.remove(public_key)
            }
        }

        #[inline]
        pub fn commit_nonce(&mut self, n: U256) -> Result<()> {
            self.nonces.commit(n)
        }
    }
}
