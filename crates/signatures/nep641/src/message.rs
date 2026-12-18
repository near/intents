use core::time::Duration;

pub use defuse_time::Timestamp;
use near_account_id::AccountId;

#[cfg(feature = "borsh")]
use ::{defuse_borsh_utils::As, defuse_time::borsh::TimestampNanoSeconds};
#[cfg(feature = "arbitrary")]
use defuse_time::arbitrary::RangeNanos;

/// Signable offchain message.
///
/// The [verifying](crate::AuthResolver::w_resolve_auth) contract MUST verify a signature over
/// this entire message, including **all** of its fields, and panic if the signature is invalid.
///
/// See the documentation of each individual field for additional requirements.
#[cfg_attr(
    feature = "serde",
    derive(::serde::Serialize, ::serde::Deserialize),
    cfg_attr(feature = "schemars-v0_8", derive(::schemars::JsonSchema))
)]
#[cfg_attr(feature = "arbitrary", derive(::arbitrary::Arbitrary))]
#[cfg_attr(
    feature = "borsh",
    derive(::borsh::BorshSerialize, ::borsh::BorshDeserialize),
    cfg_attr(feature = "borsh-schema", derive(::borsh::BorshSchema))
)]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OffchainMessage {
    /// Chain ID.
    ///
    /// The [verifying](crate::AuthResolver::w_resolve_auth) contract MUST panic if it doesn't
    /// match its chain ID.
    pub chain_id: String,

    /// Signer ID.
    ///
    /// The [verifying](crate::AuthResolver::w_resolve_auth) contract MUST panic if it doesn't
    /// match its current account ID.
    pub signer_id: AccountId,

    /// Path to the top-level [resolver](crate::AuthResolver) ID.
    ///
    /// The path is oriented "bottom-top", where the parent resolver ID is the _first_ element and
    /// the top-level resolver ID is the _last_ one. Empty path means that this message is a
    /// top-level authorization itself.
    ///
    /// The verifying contract MUST panic if it doesn't match the `path` passed as an argument
    /// to [`w_resolve_auth(path, authorization)`](crate::AuthResolver::w_resolve_auth) method.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub path: Vec<AccountId>,

    /// UNIX timestamp at the time of signing.
    ///
    /// The [verifying](crate::AuthResolver::w_resolve_auth) contract MUST panic if the timestamp
    /// is later than the current block timestamp. This prevents an offchain resolver from
    /// validating this authorization against chain state from the past, which may also happen
    /// unintentionally when its RPC endpoint lags behind the tip of the network.
    ///
    /// The contract MAY also panic if it performs some additional checks, such as TTL.
    ///
    /// Clients are recommended to set it slightly (e.g. 60 seconds) before the actual signing
    /// time to accommodate clock skew and the normal lag of block timestamps.
    #[cfg_attr(
        feature = "arbitrary",
        arbitrary(with = ::arbitrary_with::As::<RangeNanos::<0>>::arbitrary),
    )]
    #[cfg_attr(
        feature = "borsh",
        borsh(
            serialize_with = "As::<TimestampNanoSeconds<u64>>::serialize",
            deserialize_with = "As::<TimestampNanoSeconds<u64>>::deserialize",
        ),
        cfg_attr(
            feature = "borsh-schema",
            borsh(schema(with_funcs(
                definitions = "As::<TimestampNanoSeconds<u64>>::add_definitions_recursively",
                declaration = "As::<TimestampNanoSeconds<u64>>::declaration",
            )))
        )
    )]
    pub timestamp: Timestamp,

    /// The authorized payload.
    ///
    /// dApps and protocols are recommended to use human-readable [`JsonPayload`] top-level
    /// structure for user-facing interactions and maximum compatibility across wallets.
    pub payload: String,
}

impl OffchainMessage {
    /// A prefix used for [canonical hash](Self::hash).
    pub const DOMAIN_SEPARATOR: &[u8] = b"NEAR_NEP641_OFFCHAIN_MESSAGE/V1";

    /// Create a new offchain message for given `signer_id` as a top-level resolver.
    ///
    /// By default, a current `timestamp` is used and `chain_id` is set to `mainnet`.
    ///
    /// # Example
    ///
    /// ```rust
    /// # use defuse_nep641::OffchainMessage;
    /// # use near_account_id::AccountIdRef;
    /// let signer_id = AccountIdRef::new_or_panic("wallet.near");
    /// let msg = OffchainMessage::new(signer_id, "payload");
    ///
    /// assert_eq!(msg.chain_id, "mainnet");
    /// assert_eq!(msg.signer_id, signer_id);
    /// assert!(msg.is_top_level());
    /// assert_eq!(msg.payload, "payload");
    /// ```
    #[cfg(feature = "std")]
    #[must_use]
    #[inline]
    pub fn new(signer_id: impl Into<AccountId>, payload: impl Into<String>) -> Self {
        Self {
            chain_id: "mainnet".to_string(), // MAINNET by default
            signer_id: signer_id.into(),
            path: Vec::new(), // signer is top-level resolver
            timestamp: Timestamp::now(),
            payload: payload.into(),
        }
    }

    /// Set a custom [`chain_id`](field@Self::chain_id) instead of default `mainnet`.
    ///
    /// # Example
    ///
    /// ```rust
    /// # use defuse_nep641::OffchainMessage;
    /// # use near_account_id::AccountIdRef;
    /// # let signer_id = AccountIdRef::new_or_panic("wallet.near");
    /// let mut msg = OffchainMessage::new(signer_id, "payload");
    /// assert_eq!(msg.chain_id, "mainnet"); // default
    ///
    /// msg = msg.with_chain_id("testnet");
    /// assert_eq!(msg.chain_id, "testnet");
    /// ```
    #[must_use]
    #[inline]
    pub fn with_chain_id(mut self, chain_id: impl Into<String>) -> Self {
        self.chain_id = chain_id.into();
        self
    }

    /// Append a given parent resolver to the [`path`](field@Self::path), making it a top-level resolver.
    ///
    /// # Example
    ///
    /// ```rust
    /// # use defuse_nep641::OffchainMessage;
    /// # use near_account_id::AccountIdRef;
    /// let extension = AccountIdRef::new_or_panic("extension.near");
    /// let wallet = AccountIdRef::new_or_panic("wallet.near");
    ///
    /// // extension -> wallet
    /// let msg = OffchainMessage::new(extension, "payload")
    ///     .via_resolver(wallet);
    ///
    /// assert_eq!(msg.signer_id, extension);
    /// assert_eq!(msg.depth(), 1);
    /// assert_eq!(msg.top_level_id(), wallet);
    /// ```
    #[must_use]
    #[inline]
    pub fn via_resolver(mut self, account_id: impl Into<AccountId>) -> Self {
        self.path.push(account_id.into());
        self
    }

    /// Append a chain of resolvers to the [`path`](field@Self::path).
    ///
    /// # Example
    ///
    /// ```rust
    /// # use defuse_nep641::OffchainMessage;
    /// # use near_account_id::AccountId;
    /// let extension: AccountId = "extension.near".parse().unwrap();
    /// let sub_wallet: AccountId = "sub.wallet.near".parse().unwrap();
    /// let wallet: AccountId = "wallet.near".parse().unwrap();
    ///
    /// // extension -> sub_wallet -> wallet
    /// let msg = OffchainMessage::new(&extension, "payload")
    ///     .via_resolvers([sub_wallet, wallet]);
    ///
    /// assert_eq!(msg.signer_id, extension);
    /// assert_eq!(msg.depth(), 2);
    /// assert_eq!(msg.top_level_id(), "wallet.near");
    /// ```
    #[must_use]
    #[inline]
    pub fn via_resolvers(mut self, path: impl IntoIterator<Item = AccountId>) -> Self {
        self.path.extend(path);
        self
    }

    /// Shift the [`timestamp`](field@Self::timestamp) earlier by a given duration.
    ///
    /// This can be used to adjust the timestamp slightly before the actual time of signing,
    /// so it doesn't fail if gets resolved too fast.
    ///
    /// # Example
    ///
    /// ```rust
    /// # use core::time::Duration;
    /// use defuse_nep641::{OffchainMessage, Timestamp};
    /// # use near_account_id::AccountIdRef;
    ///
    /// # let signer_id = AccountIdRef::new_or_panic("wallet.near");
    /// let msg = OffchainMessage::new(signer_id, "payload")
    ///     .with_lag_behind(Duration::from_mins(1));
    ///
    /// assert!(msg.timestamp < Timestamp::now());
    /// ```
    #[must_use]
    #[inline]
    pub fn with_lag_behind(mut self, dur: Duration) -> Self {
        self.timestamp = self
            .timestamp
            .saturating_sub_unsigned(dur)
            // prevent negative values
            .max(Timestamp::UNIX_EPOCH);
        self
    }

    /// Set a custom [`timestamp`](field@Self::timestamp).
    ///
    /// Use [`.with_lag_behind(dur)`](Self::with_lag_behind) to adjust the already
    /// configured timestamp.
    #[must_use]
    #[inline]
    pub const fn with_timestamp(mut self, timestamp: Timestamp) -> Self {
        self.timestamp = timestamp;
        self
    }

    /// Returns whether this message is a top-level authorization.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_nep641::{OffchainMessage, Timestamp};
    /// let msg = OffchainMessage {
    ///     chain_id: "mainnet".to_string(),
    ///     signer_id: "wallet.near".parse().unwrap(),
    ///     path: [].into(),
    ///     timestamp: Timestamp::now(),
    ///     payload: "Hello, Near!".to_string(),
    /// };
    /// assert!(msg.is_top_level());
    ///
    /// let msg = OffchainMessage {
    ///     chain_id: "mainnet".to_string(),
    ///     signer_id: "wallet.near".parse().unwrap(),
    ///     path: vec!["v1.signer".parse().unwrap()],
    ///     timestamp: Timestamp::now(),
    ///     payload: "Hello, Near!".to_string(),
    /// };
    /// assert!(!msg.is_top_level());
    /// ```
    #[inline]
    pub const fn is_top_level(&self) -> bool {
        self.path.as_slice().is_empty()
    }

    /// Returns depth of this authorization, i.e. how many hops away the top-level resolver ID is.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_nep641::{OffchainMessage, Timestamp};
    /// let msg = OffchainMessage {
    ///     chain_id: "mainnet".to_string(),
    ///     signer_id: "wallet.near".parse().unwrap(),
    ///     path: [].into(),
    ///     timestamp: Timestamp::now(),
    ///     payload: "Hello, Near!".to_string(),
    /// };
    /// assert_eq!(msg.depth(), 0);
    ///
    /// let msg = OffchainMessage {
    ///     chain_id: "mainnet".to_string(),
    ///     signer_id: "extension.near".parse().unwrap(),
    ///     path: vec![
    ///         "wallet.near".parse().unwrap(),
    ///         "v1.signer".parse().unwrap(),
    ///     ],
    ///     timestamp: Timestamp::now(),
    ///     payload: "Hello, Near!".to_string(),
    /// };
    /// assert_eq!(msg.depth(), 2);
    /// ```
    #[inline]
    pub const fn depth(&self) -> usize {
        self.path.as_slice().len()
    }

    /// Returns a top-level resolver account ID that this message authorizes the payload for.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_nep641::{OffchainMessage, Timestamp};
    /// let msg = OffchainMessage {
    ///     chain_id: "mainnet".to_string(),
    ///     signer_id: "wallet.near".parse().unwrap(),
    ///     path: [].into(),
    ///     timestamp: Timestamp::now(),
    ///     payload: "Hello, Near!".to_string(),
    /// };
    /// assert_eq!(msg.top_level_id(), "wallet.near");
    ///
    /// let msg = OffchainMessage {
    ///     chain_id: "mainnet".to_string(),
    ///     signer_id: "extension.near".parse().unwrap(),
    ///     path: vec![
    ///         "wallet.near".parse().unwrap(),
    ///         "v1.signer".parse().unwrap(),
    ///     ],
    ///     timestamp: Timestamp::now(),
    ///     payload: "Hello, Near!".to_string(),
    /// };
    /// assert_eq!(msg.top_level_id(), "v1.signer");
    /// ```
    #[inline]
    pub const fn top_level_id(&self) -> &AccountId {
        if let Some(top_level) = self.path.as_slice().last() {
            return top_level;
        }
        &self.signer_id
    }

    /// Returns canonical hash of this offchain message, calculated as:
    ///
    /// ```text
    /// SHA3_256(b"NEAR_NEP641_OFFCHAIN_MESSAGE/V1" || borsh(msg))
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the message cannot be Borsh-encoded. Use [`Self::try_hash`]
    /// for untrusted messages.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use defuse_nep641::OffchainMessage;
    /// # use hex_literal::hex;
    /// let msg = OffchainMessage {
    ///     chain_id: "mainnet".to_string(),
    ///     signer_id: "extension.near".parse().unwrap(),
    ///     path: vec!["wallet.near".parse().unwrap()],
    ///     timestamp: "2026-08-05T07:28:00.123456789Z".parse().unwrap(),
    ///     payload: "Hello, Near!".to_string(),
    /// };
    ///
    /// assert_eq!(
    ///     msg.hash(),
    ///     hex!("ac9fc5df2a1da51c4e0446185c8e5b58b65f37d12c544d144fa8f026239962ae"),
    /// );
    /// ```
    #[cfg(all(feature = "digest", feature = "borsh"))]
    #[inline]
    pub fn hash(&self) -> [u8; 32] {
        self.try_hash().expect("borsh: failed to serialize")
    }

    /// Compute the [canonical hash](Self::hash), returning an error if the
    /// message cannot be borsh-encoded (e.g. `timestamp` is before the Unix epoch).
    #[cfg(all(feature = "digest", feature = "borsh"))]
    pub fn try_hash(&self) -> borsh::io::Result<[u8; 32]> {
        use digest_io::IoWrapper;
        use near_digest::{Digest, sha3::Sha3_256};

        let mut hasher = IoWrapper(Sha3_256::new_with_prefix(Self::DOMAIN_SEPARATOR));
        borsh::to_writer(&mut hasher, self)?;
        Ok(hasher.0.finalize().into())
    }

    /// Deterministically convert this message into NEP-413 payload, with optional callback URL.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use hex_literal::hex;
    /// use defuse_nep641::OffchainMessage;
    /// use defuse_nep413::Nep413Payload;
    ///
    /// let msg = OffchainMessage {
    ///     chain_id: "mainnet".to_string(),
    ///     signer_id: "extension.near".parse().unwrap(),
    ///     path: vec![
    ///         "wallet.near".parse().unwrap(),
    ///         "v1.signer".parse().unwrap(),
    ///     ],
    ///     // in `recipient` it will be truncated down to seconds, see below
    ///     timestamp: "2026-08-05T07:28:00.123456789Z".parse().unwrap(),
    ///     payload: "Hello, Near!".to_string(),
    /// };
    ///
    /// assert_eq!(
    ///     msg.into_nep413_payload("https://wallet.com/callback".to_string()),
    ///     Nep413Payload {
    ///         message: "Hello, Near!".to_string(), // msg.payload
    ///         nonce: hex!("039f8afb4ef2d76c621d3952f214bd2a080ce977ef351d52ff65a090eebbf72c"), // msg.hash()
    ///         // <chain_id>: <signer_id>[ -> path]... @ <timestamp>
    ///         recipient: "mainnet: extension.near -> wallet.near -> v1.signer @ 2026-08-05T07:28:00Z".to_string(),
    ///         callback_url: Some("https://wallet.com/callback".to_string()),
    ///     },
    /// );
    /// ```
    #[cfg(feature = "nep413")]
    pub fn into_nep413_payload(
        self,
        callback_url: impl Into<Option<String>>,
    ) -> ::defuse_nep413::Nep413Payload {
        use defuse_nep413::Nep413Payload;
        use itertools::Itertools;

        Nep413Payload {
            // bound full message contents via hash
            nonce: self.hash(),
            // `<chain_id>: <signer_id>[ -> path]... @ <timestamp>`
            recipient: format!(
                "{}: {} @ {}",
                self.chain_id,
                std::iter::once(&self.signer_id)
                    .chain(&self.path)
                    .join(" -> "),
                // truncate down to seconds to reduce UI cluttering
                self.timestamp.truncate_subsecs(),
            ),
            // the actual authorized payload
            message: self.payload,
            callback_url: callback_url.into(),
        }
    }
}

#[cfg(feature = "nep413")]
const _: () = {
    use defuse_nep413::Nep413Payload;

    impl From<OffchainMessage> for Nep413Payload {
        /// Convert into NEP-413 message **without** callback URL
        #[inline]
        fn from(msg: OffchainMessage) -> Self {
            msg.into_nep413_payload(None)
        }
    }

    #[cfg(feature = "near-kit")]
    impl From<OffchainMessage> for ::near_kit::standards::nep413::SignMessageParams {
        /// Convert into NEP-413 message **without** callback URL
        #[inline]
        fn from(msg: OffchainMessage) -> Self {
            Nep413Payload::from(msg).into()
        }
    }
};

/// Domain-separated JSON [payload](field@OffchainMessage::payload).
#[cfg(feature = "json")]
#[cfg_attr(feature = "schemars-v0_8", derive(::schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Hash, ::serde::Serialize, ::serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonPayload {
    /// dApp or protocol domain, e.g. `near.com` or `Near MPC`.
    pub domain: String,

    /// An action to be taken on dApp/protocol, e.g. `Login` or `Sign`.
    pub action: String,

    /// A generic dApp/protocol-specific message in human-readable format, e.g. plain text or JSON.
    ///
    /// The message can contain arbitrary data, such as timestamps, deadlines, TTLs, nonces, etc...
    pub msg: String,
}

#[cfg(feature = "json")]
const _: () = {
    use core::str::FromStr;

    impl From<&JsonPayload> for String {
        #[inline]
        fn from(value: &JsonPayload) -> Self {
            // pretty JSON for better readability
            serde_json::to_string_pretty(value).expect("JSON")
        }
    }

    impl From<JsonPayload> for String {
        #[inline]
        fn from(value: JsonPayload) -> Self {
            (&value).into()
        }
    }

    impl FromStr for JsonPayload {
        type Err = serde_json::Error;

        #[inline]
        fn from_str(s: &str) -> Result<Self, Self::Err> {
            serde_json::from_str(s)
        }
    }

    impl TryFrom<&str> for JsonPayload {
        type Error = serde_json::Error;

        #[inline]
        fn try_from(s: &str) -> Result<Self, Self::Error> {
            Self::from_str(s)
        }
    }

    impl TryFrom<&String> for JsonPayload {
        type Error = serde_json::Error;

        #[inline]
        fn try_from(s: &String) -> Result<Self, Self::Error> {
            s.as_str().try_into()
        }
    }

    impl TryFrom<String> for JsonPayload {
        type Error = serde_json::Error;

        #[inline]
        fn try_from(s: String) -> Result<Self, Self::Error> {
            (&s).try_into()
        }
    }
};

#[cfg(all(test, feature = "borsh", feature = "digest", feature = "json"))]
mod tests {
    use super::*;

    /// Canonical test vectors, published for implementations in other languages.
    const VECTORS: &str = include_str!("../vectors/offchain_message.json");

    #[derive(::serde::Deserialize)]
    struct TestVectors {
        domain_separator: String,
        vectors: Vec<TestVector>,
    }

    #[derive(::serde::Deserialize)]
    struct TestVector {
        name: String,
        message: OffchainMessage,
        hash: String,
    }

    #[test]
    fn offchain_message_hash_vectors() {
        let TestVectors {
            domain_separator,
            vectors,
        } = serde_json::from_str(VECTORS).expect("invalid test vectors");

        assert_eq!(
            domain_separator.as_bytes(),
            OffchainMessage::DOMAIN_SEPARATOR,
            "domain separator drifted from the test vectors",
        );
        assert!(!vectors.is_empty(), "no test vectors");

        for TestVector {
            name,
            message,
            hash,
        } in vectors
        {
            assert_eq!(hex::encode(message.hash()), hash, "vector '{name}'");
        }
    }
}
