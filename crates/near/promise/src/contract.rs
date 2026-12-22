use near_sdk::{Promise, ext_contract};

use crate::NearPromise;

#[ext_contract(ext_proxy)]
pub trait Proxy {
    /// Dispatch promises on behalf of the this account, making it a predecessor of all outgoing
    /// calls. On success, returns the **last specified** promise, [detaching](Promise::detach) all
    /// preceding ones.
    ///
    /// Promises execute independenly and may complete in any order. In particular, the returned
    /// promise may resolve before any of detached promises.
    ///
    /// Implementations SHOULD whitelist allowed callers of this method and require a non-zero
    /// attched deposit. They MAY impose any additional restrictions, such as allowlists of
    /// receivers or supported actions.
    ///
    /// # Security
    ///
    /// Callers of this method SHOULD NOT ultimately trust its [return value](near_sdk::env::promise_result_checked):
    /// a failed returned promise is indistinguishable from failure of this very method. Moreover,
    /// a malicious contract implementing this method can reorder, omit or substitute some of
    /// specified promises, or simply return a fake successful result without creating any outgoing
    /// calls.
    ///
    /// # Panics
    ///
    /// Panics if `promises` is empty.
    fn w_proxy(&mut self, promises: Vec<NearPromise>) -> Promise;
}
