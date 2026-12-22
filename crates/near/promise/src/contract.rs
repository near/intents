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
    /// # Panics
    ///
    /// Panics if `promises` is empty.
    fn w_proxy(&mut self, promises: Vec<NearPromise>) -> Promise;
}
