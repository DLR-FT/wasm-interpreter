//! TODO

use alloc::vec::Vec;
use core::num::NonZeroU64;

use crate::{
    execution::runtime_structure::{store::Hostcode, value_stack::Stack},
    FuncAddr, Value,
};

/// A [`WasmResumable`] is an object used to resume execution of Wasm code.
///
/// Every resumable carries its own [`ResumableConfig`](crate::ResumableConfig) value `R`, which is
/// passed in when the resumable is created and handed back once execution has finished.
///
/// # Safety
///
/// TODO:
///
/// - stack must be initialized with correct parameters to function
///   referenced by function address
/// - program counter must be valid for the bytecode of function referenced by the function address
/// - stp must point to the correct sidetable entry for the function referenced by function address
#[derive(Debug, Clone)]
pub struct WasmResumable<R = ()> {
    pub(crate) inner: WasmResumableInner,
    pub(crate) config: R,
}

/// The part of a [`WasmResumable`] that is independent of its
/// [`ResumableConfig`](crate::ResumableConfig).
///
/// This is stored as a separate inner type, so that instruction handlers do not need to be generic
/// over the resumable configuration and so that the configuration can be borrowed separately from
/// the rest of the resumable.
#[derive(Debug, Clone)]
pub(crate) struct WasmResumableInner {
    pub(crate) stack: Stack,
    pub(crate) pc: usize,
    pub(crate) stp: usize,
    pub(crate) current_func_addr: FuncAddr,
    pub(crate) maybe_fuel: Option<u64>,
}

impl<R> WasmResumable<R> {
    pub fn fuel(&self) -> Option<u64> {
        self.inner.maybe_fuel
    }

    pub fn fuel_mut(&mut self) -> &mut Option<u64> {
        &mut self.inner.maybe_fuel
    }

    /// Returns a reference to the resumable configuration of this resumable.
    pub fn config(&self) -> &R {
        &self.config
    }

    /// Returns a mutable reference to the resumable configuration of this resumable.
    pub fn config_mut(&mut self) -> &mut R {
        &mut self.config
    }
}

/// A [`HostCall`] object contains information required for executing a specific
/// host function.
#[derive(Clone, Debug)]
pub struct HostCall {
    /// Must contain the correct parameter types for the host function with host
    /// code `hostcode`.
    pub params: Vec<Value>,
    pub hostcode: Hostcode,
}

/// A [`HostResumable`] is used to resume execution after executing its
/// [`HostCall`].
///
/// When a host function is called, a [`HostResumable`] and [`HostCall`] are
/// returned. After the [`HostCall`] was used to execute the host function, the
/// [`HostResumable`] is used together with the return values of the host call
/// to resume execution.
#[derive(Debug)]
pub struct HostResumable<R = ()> {
    pub(crate) host_func_addr: FuncAddr,
    pub(crate) continuation: HostResumableContinuation<R>,
}

/// Describes how execution continues after a host call has finished.
#[derive(Debug)]
pub(crate) enum HostResumableContinuation<R> {
    /// The host function was called from Wasm code. Execution continues in this [`WasmResumable`].
    Wasm(WasmResumable<R>),
    /// The host function was invoked directly. Once the host call has finished, execution has
    /// finished as well.
    Finish { maybe_fuel: Option<u64>, config: R },
}

impl<R> HostResumable<R> {
    /// Returns a reference to the resumable configuration of this resumable.
    pub fn config(&self) -> &R {
        match &self.continuation {
            HostResumableContinuation::Wasm(wasm_resumable) => wasm_resumable.config(),
            HostResumableContinuation::Finish { config, .. } => config,
        }
    }

    /// Returns a mutable reference to the resumable configuration of this resumable.
    pub fn config_mut(&mut self) -> &mut R {
        match &mut self.continuation {
            HostResumableContinuation::Wasm(wasm_resumable) => wasm_resumable.config_mut(),
            HostResumableContinuation::Finish { config, .. } => config,
        }
    }
}

#[derive(Debug)]
pub enum Resumable<R = ()> {
    Wasm(WasmResumable<R>),
    Host {
        host_call: HostCall,
        host_resumable: HostResumable<R>,
    },
}

impl<R> Resumable<R> {
    /// Tries to convert this [`Resumable`] into a [`WasmResumable`]
    pub fn as_wasm(self) -> Option<WasmResumable<R>> {
        match self {
            Self::Wasm(wasm_resumable) => Some(wasm_resumable),
            Self::Host { .. } => None,
        }
    }

    /// Tries to convert this [`Resumable`] into a [`HostCall`] and
    /// [`HostResumable`]
    pub fn as_host(self) -> Option<(HostCall, HostResumable<R>)> {
        match self {
            Self::Wasm(_) => None,
            Self::Host {
                host_call,
                host_resumable,
            } => Some((host_call, host_resumable)),
        }
    }

    /// Returns a reference to the resumable configuration of this resumable.
    pub fn config(&self) -> &R {
        match self {
            Self::Wasm(wasm_resumable) => wasm_resumable.config(),
            Self::Host { host_resumable, .. } => host_resumable.config(),
        }
    }

    /// Returns a mutable reference to the resumable configuration of this resumable.
    pub fn config_mut(&mut self) -> &mut R {
        match self {
            Self::Wasm(wasm_resumable) => wasm_resumable.config_mut(),
            Self::Host { host_resumable, .. } => host_resumable.config_mut(),
        }
    }
}

/// Represents the state of a possibly interrupted resumable.
pub enum RunState<R = ()> {
    /// represents a resumable that has executed completely with return values `values` and possibly remaining fuel
    /// `maybe_remaining_fuel` (has `Some(remaining_fuel)` for fuel-metered operations and `None` otherwise). The
    /// resumable configuration `config` that the resumable was created with is handed back.
    Finished {
        values: Vec<Value>,
        maybe_remaining_fuel: Option<u64>,
        config: R,
    },
    /// represents a resumable that has ran out of fuel during execution, missing at least `required_fuel` units of fuel
    /// to continue further execution (this is None if unknown).
    Resumable {
        resumable: WasmResumable<R>,
        required_fuel: Option<NonZeroU64>,
    },
    /// A host function was called by Wasm code. Use the [`HostCall`] to execute
    /// the host function and resume execution using the [`HostResumable`] and
    /// the return values produced by execution.
    HostCalled {
        host_call: HostCall,
        resumable: HostResumable<R>,
    },
}
