# Wallet Contract

A generic minimalistic wallet smart-contract that enables for true _sharded_ and
_extendable_ **account abstraction** on Near Protocol.

> **WARN:** This implementation has not been audited yet. **DO NOT** store any
> significant funds on it.

## Key Features

- Execute _arbitrary_ [**promises**](#promises) (i.e. cross-contract calls).
- [**Extensions**](#extensions) can be implemented as _separate_ third-party
  accounts/contracts on Near with their own arbitrary logic. Installed
  extensions have full control over the wallet-contract instance and can be
  added/removed by the signer or other installed extensions. Enables 2FA, social
  recovery and more.
- [**Signing standards**](#signing-standards) include Ed25519 and **passkeys**
  (`WebAuthn` with P-256 or Ed25519). Anyone can implement additional variants.
- **Non-sequential** timeout-based [nonces](#nonces) enable _concurrent_ request
  and avoid head-of-line blocking.
- `AccountIds` are [deterministically derived](https://github.com/near/NEPs/blob/master/neps/nep-0655.md#derivation)
  from the global contract ID and initial state, so the wallet address is known
  even _prior_ to the first on-chain interaction. This enables truly **sharded**
  and **composable** on-chain interactions with **no factory** needed.
- Multiple **sub-wallets** can share a signer commitment by specifying
  different `subwallet_id`s.
- **Zero Balance Accounts**: optimized to fit within [NEP-448](https://github.com/near/NEPs/blob/master/neps/nep-0448.md)
  ZBA limits (770 bytes), so wallets can be created _without_ acquiring NEAR
  first.
- [Global Contract](https://github.com/near/NEPs/blob/master/neps/nep-0591.md)
  can be _optionally_ **upgradable** via [Global Deployer](../global-deployer/README.md).

## Architecture

A wallet contract has two main entrypoints for executing requests:

- **Signed on-chain messages** via `w_execute_signed(msg, proof)` or as an
  [External Contract Call](https://github.com/near/NEPs/blob/master/neps/nep-0667.md): the signer
  constructs a `request`, wraps it in a signable message, and sends the message and proof.
  The contract checks the proof against the wallet's signer commitment.
- **Extension requests** via `w_execute_extension(request)`: allowed only for
  enabled extensions, no signature is required.

Each `request` contains:

- `internal`: _(optional)_ list of wallet operations: enable/disable signature,
  add/remove extension
- `external`: _(optional)_ promises (i.e. cross-contract calls) to execute.

### Signing Standards

The [Solana variant](signatures/solana/README.md) signs the full
[readable text](signatures/readable/README.md) of an execution or NEP-641
message with `signMessage(bytes, "utf8")`, rather than an opaque digest.

A single wallet-contract variant supports only a single signing standard, which
is fixed at the time of a deployment. Each variant is deployed as a
**separate** global contract.

Each wallet stores a **32-byte signer commitment** at initialization.
For both signed on-chain messages and [NEP-641](https://github.com/near/NEPs/blob/master/neps/nep-0641.md)
off-chain authorizations, the signature scheme verifies the proof and returns the
commitment it authenticated. The wallet accepts only a match with its stored
commitment.

`UniversalStateInit` and extension requests do not need to publish the key.
Sharing **any** Ed25519 or `WebAuthn` proof reveals the key, even off-chain or
before the request executes. The commitment is unsalted, so anyone who knows a
candidate public key can check it, and wallets using the same commitment are
linkable.

The commitment is fixed. However, the signer or an extension can disable signatures
(see [key rotation](#key-rotation)).

### Extensions

Extensions are **separate** third-party accounts/contracts on Near that can
execute arbitrary requests on behalf of the wallet and have the same full power
over the wallet-contract instance as the original signer does. Extensions can be
added or removed by the signer or other installed extensions.

Extensions is an _open ecosystem_ which enable patterns like 2FA, social
recovery, spending limits, session keys, etc.

#### Lockout protection

The contract prevents disabling all authentication methods at once: if signature
is disabled, then at least one extensions must remain enabled. Otherwise, the
whole request fails.

### Nonces

Wallet contract implements **non-sequential** double-timeout window nonces for
replay protection, enabling _concurrent_ request submission from multiple
_non-coordinated_ clients.

- Each signed on-chain message includes a 32-bit `msg.nonce`, `msg.created_at`
  and a corresponding `msg.timeout` which is the _maximum_ validity of this
  nonce after `msg.created_at`.
- At the same time, wallet-contract has its own [`wallet.timeout`](#timeout-selection).
- A signed message with given `msg.nonce` is considered valid between
  `msg.created_at` and `msg.created_at + min(msg.timeout, wallet.timeout)`.

Nonces are rotated every `wallet.timeout` and cleaned up after at most
`2 * wallet.timeout`, meaning that each nonce can be safely re-used only after
at least `2 * wallet.timeout`. Otherwise, if the nonce is re-used too early, the
corresponding signed on-chain message will fail.

> **NOTE**: The contract ensures that `now() - timeout <= created_at <= now()`,
> where `now()` is the current block timestamp. Due to the desentralized nature
> of consensus in blockchains, block timestamps usually lag a bit behind the
> actual time when it's produced. As a result, clients are recommended to set
> `created_at` slightly (e.g. 60 seconds) before the actual time of signing, so
> that it doesn't fail on-chain if it arrives too fast.

#### Optimal nonce generation algorithm

Despite nonces are stored efficiently and cleaned up every `2 * timeout`, it's
still important to generate them efficiently to reduce the storage usage. The
more sequential nonces are, the less space they consume.

- For a **single** signer, it's recommended to generate nonces _incrementally_:

  ```rust,ignore
  let nonce = self.next_nonce;
  self.next_nonce += 1;
  ```

- For _concurrent_ **non-coordinated** signers (e.g. when a user might sign two
  requests concurrently with the same key from different devices), it's
  recommended to generate nonces _semi-sequentially_, i.e. where the nonce is randomized after each 32 sequential ones:

  ```rust,ignore
  const BIT_POS_MASK: u32 = 0b11111;

  if self.next_nonce & BIT_POS_MASK == 0 {
      self.next_nonce = random_u32() & !BIT_POS_MASK;
  }

  let nonce = self.next_nonce;
  self.next_nonce += 1;
  ```

#### Timeout selection

Wallet's `wallet.timeout` is fixed at the time of initialization and **cannot**
be changed afterwards. Nonces are cleaned up every `2 * wallet.timeout`. The
longer the timeout, the more storage usage in highload environments.

Recommended timeout for production use is `1 hour`.

### Subwallets

Changing `subwallet_id` in the initial state derives a distinct deterministic
`AccountId` without changing the commitment. Each signed message names its
intended wallet in `signer_id`.

### Promises

Requests can optionally include arbitrary number of promises (i.e. cross-contract calls), each one with one or more actions.

All created promises are executed concurrently and independently of each other,
without waiting on previous ones to complete

Supported actions within promises are:

| Action               | Description                                                                                            |
| -------------------- | ------------------------------------------------------------------------------------------------------ |
| `FunctionCall`       | Call a contract method                                                                                 |
| `Transfer`           | Send NEAR tokens                                                                                       |
| `UniversalStateInit` | Initialize a [UniversalAccountId](https://github.com/near/NEPs/blob/master/neps/nep-0655.md#stateinit) |

For security reasons, self-calls are **not** supported.

Other actions (e.g. `DeployContract`, `AddKey`, etc.) are intentionally **not**
supported: wallet contracts are not self-upgradable and do not allow creating
subaccounts.

## Example flows

### Key rotation

Despite wallet contract does not support key rotation by itself due to its
design philosophy, it's still possible to implement key rotation via extensions
while keeping the original address.

To rotate a key for the original wallet, the signer needs to:

1. Create a new keypair
1. Derive a new wallet address from the new key's commitment
1. Prepare a request for the new wallet that calls `w_execute_extension()` method
   on the old wallet and disables signature on it, and sign it by the new key.
1. Prepare another request for the old wallet that adds the new wallet as an
   extension, initializes its state and calls `w_execute_signed()` method on it,
   passing there the request and the corresponding proof from the previous step.
1. Sign the nested request by the old key and relay it to the old wallet.

As a result, signer can now sign by the new key extension requests to the old
wallet, while having a full control over the original address.

```mermaid
sequenceDiagram
    actor signer
    participant new_wallet as new wallet: 0s456..
    participant old_wallet as old wallet: 0s123..

    signer -->>+ old_wallet: w_execute_signed(old_msg, old_proof)
    Note over old_wallet: ops: [add_extension: new_wallet]<br/>out: new_wallet.state_init().w_execute_signed(new_msg, new_proof)
    old_wallet ->>- new_wallet: state_init + <br/>w_execute_signed(new_msg, new_proof)
    activate new_wallet
    new_wallet ->>- old_wallet: w_execute_extension(request)
    activate old_wallet
    Note over old_wallet: ops: [signature: disable]
    deactivate old_wallet

    Note over signer: Key was rotated!

    signer -->>+ new_wallet: w_execute_signed()
    new_wallet ->>- old_wallet: w_execute_extension()
```
