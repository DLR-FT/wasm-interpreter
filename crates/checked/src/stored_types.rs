use core::{num::NonZeroU64, ops::Deref};

use alloc::vec::Vec;
use dlr_wasm_interpreter::{
    ExternVal, FuncAddr, GlobalAddr, HostCall, HostResumable, Hostcode, InstantiationOutcome,
    MemAddr, ModuleAddr, Resumable, RunState, TableAddr, WasmResumable,
};

use crate::{AbstractStored, StoreId, StoredValue};

/// A generic stored wrapper. This is used to wrap `struct` types such as
/// [`FuncAddr`], [`MemAddr`], etc.
pub struct Stored<T> {
    id: StoreId,
    /// The inner value of this stored object.
    ///
    /// # Safety
    ///
    /// It is important that mutable access to the this inner value is not
    /// exposed to the user directly. Currently, there exist exceptions to
    /// this rule for parts of resumables that are never interpreted as store
    /// objects by the interpreter: [`Stored<WasmResumable<R>>::fuel_mut`],
    /// [`Stored<WasmResumable<R>>::config_mut`] and
    /// [`Stored<HostResumable<R>>::config_mut`].
    inner: T,
}

impl<T> AbstractStored for Stored<T> {
    type BareTy = T;

    unsafe fn from_bare(bare_value: Self::BareTy, id: StoreId) -> Self {
        Self {
            inner: bare_value,
            id,
        }
    }

    fn into_bare(self) -> Self::BareTy {
        self.inner
    }

    fn try_unwrap_into_bare(self, expected_store_id: StoreId) -> Self::BareTy {
        if self.id != expected_store_id {
            panic!("Mismatched store ids");
        }

        self.into_bare()
    }
}

impl<T> Stored<T> {
    pub fn id(&self) -> StoreId {
        self.id
    }
}

impl<T: Clone> Clone for Stored<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            inner: self.inner.clone(),
        }
    }
}

impl<T: Copy> Copy for Stored<T> {}

impl<T: core::fmt::Debug> core::fmt::Debug for Stored<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Stored")
            .field("inner", &self.inner)
            .field("id", &self.id)
            .finish()
    }
}

impl<T: PartialEq> PartialEq for Stored<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id.eq(&other.id) && self.inner.eq(&other.inner)
    }
}

impl<T: Eq> Eq for Stored<T> {}

impl<T> Deref for Stored<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

// Unfortunately we cannot implement `DerefMut` for `Stored`, because that
// allows the user to replace the inner T. Therefore, wrap this method manually.
impl<R> Stored<WasmResumable<R>> {
    pub fn fuel_mut(&mut self) -> &mut Option<u64> {
        self.inner.fuel_mut()
    }

    /// Returns a mutable reference to the resumable configuration of this resumable.
    pub fn config_mut(&mut self) -> &mut R {
        self.inner.config_mut()
    }
}

impl<R> Stored<HostResumable<R>> {
    /// Returns a mutable reference to the resumable configuration of this resumable.
    pub fn config_mut(&mut self) -> &mut R {
        self.inner.config_mut()
    }
}

/// A stored variant of [`ExternVal`]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum StoredExternVal {
    Func(Stored<FuncAddr>),
    Table(Stored<TableAddr>),
    Mem(Stored<MemAddr>),
    Global(Stored<GlobalAddr>),
}

impl AbstractStored for StoredExternVal {
    type BareTy = ExternVal;

    unsafe fn from_bare(bare_value: Self::BareTy, id: StoreId) -> Self {
        match bare_value {
            ExternVal::Func(func_addr) => {
                // SAFETY: Upheld by the caller
                let stored_func_addr = unsafe { Stored::from_bare(func_addr, id) };
                Self::Func(stored_func_addr)
            }
            ExternVal::Table(table_addr) => {
                // SAFETY: Upheld by the caller
                let stored_table_addr = unsafe { Stored::from_bare(table_addr, id) };
                Self::Table(stored_table_addr)
            }
            ExternVal::Mem(mem_addr) => {
                // SAFETY: Upheld by the caller
                let stored_mem_addr = unsafe { Stored::from_bare(mem_addr, id) };
                Self::Mem(stored_mem_addr)
            }
            ExternVal::Global(global_addr) => {
                // SAFETY: Upheld by the caller
                let stored_global_addr = unsafe { Stored::from_bare(global_addr, id) };
                Self::Global(stored_global_addr)
            }
        }
    }

    fn into_bare(self) -> Self::BareTy {
        match self {
            StoredExternVal::Func(stored_func_addr) => {
                ExternVal::Func(stored_func_addr.into_bare())
            }
            StoredExternVal::Table(stored_table_addr) => {
                ExternVal::Table(stored_table_addr.into_bare())
            }
            StoredExternVal::Mem(stored_mem_addr) => ExternVal::Mem(stored_mem_addr.into_bare()),
            StoredExternVal::Global(stored_global_addr) => {
                ExternVal::Global(stored_global_addr.into_bare())
            }
        }
    }

    fn try_unwrap_into_bare(self, expected_store_id: StoreId) -> Self::BareTy {
        match self {
            StoredExternVal::Func(stored_func_addr) => {
                ExternVal::Func(stored_func_addr.try_unwrap_into_bare(expected_store_id))
            }
            StoredExternVal::Table(stored_table_addr) => {
                ExternVal::Table(stored_table_addr.try_unwrap_into_bare(expected_store_id))
            }
            StoredExternVal::Mem(stored_mem_addr) => {
                ExternVal::Mem(stored_mem_addr.try_unwrap_into_bare(expected_store_id))
            }
            StoredExternVal::Global(stored_global_addr) => {
                ExternVal::Global(stored_global_addr.try_unwrap_into_bare(expected_store_id))
            }
        }
    }
}

impl StoredExternVal {
    pub fn id(&self) -> StoreId {
        match self {
            StoredExternVal::Func(stored) => stored.id,
            StoredExternVal::Table(stored) => stored.id,
            StoredExternVal::Mem(stored) => stored.id,
            StoredExternVal::Global(stored) => stored.id,
        }
    }

    pub fn as_func(self) -> Option<Stored<FuncAddr>> {
        match self {
            StoredExternVal::Func(func_addr) => Some(func_addr),
            _ => None,
        }
    }

    pub fn as_table(self) -> Option<Stored<TableAddr>> {
        match self {
            StoredExternVal::Table(table_addr) => Some(table_addr),
            _ => None,
        }
    }

    pub fn as_mem(self) -> Option<Stored<MemAddr>> {
        match self {
            StoredExternVal::Mem(mem_addr) => Some(mem_addr),
            _ => None,
        }
    }

    pub fn as_global(self) -> Option<Stored<GlobalAddr>> {
        match self {
            StoredExternVal::Global(global_addr) => Some(global_addr),
            _ => None,
        }
    }
}

/// A stored variant of [`Resumable`]
pub enum StoredResumable<R = ()> {
    Wasm(Stored<WasmResumable<R>>),
    Host {
        host_call: StoredHostCall,
        host_resumable: Stored<HostResumable<R>>,
    },
}

impl<R> AbstractStored for StoredResumable<R> {
    type BareTy = Resumable<R>;

    unsafe fn from_bare(bare_value: Self::BareTy, id: StoreId) -> Self {
        match bare_value {
            Resumable::Wasm(wasm_resumable) => {
                // SAFETY: Upheld by caller
                Self::Wasm(unsafe { Stored::from_bare(wasm_resumable, id) })
            }
            Resumable::Host {
                host_call,
                host_resumable,
            } => {
                Self::Host {
                    // SAFETY: Upheld by caller
                    host_call: unsafe { StoredHostCall::from_bare(host_call, id) },
                    // SAFETY: Upheld by caller
                    host_resumable: unsafe { Stored::from_bare(host_resumable, id) },
                }
            }
        }
    }

    fn into_bare(self) -> Self::BareTy {
        match self {
            Self::Wasm(wasm_resumable) => Resumable::Wasm(wasm_resumable.into_bare()),
            Self::Host {
                host_call,
                host_resumable,
            } => Resumable::Host {
                host_call: host_call.into_bare(),
                host_resumable: host_resumable.into_bare(),
            },
        }
    }

    fn try_unwrap_into_bare(self, expected_store_id: StoreId) -> Self::BareTy {
        match self {
            StoredResumable::Wasm(stored) => {
                Resumable::Wasm(stored.try_unwrap_into_bare(expected_store_id))
            }
            StoredResumable::Host {
                host_call,
                host_resumable,
            } => Resumable::Host {
                host_call: host_call.try_unwrap_into_bare(expected_store_id),
                host_resumable: host_resumable.try_unwrap_into_bare(expected_store_id),
            },
        }
    }
}

impl<R> StoredResumable<R> {
    /// A stored variant of [`Resumable::as_wasm`].
    pub fn as_wasm(self) -> Option<Stored<WasmResumable<R>>> {
        match self {
            StoredResumable::Wasm(wasm_resumable) => Some(wasm_resumable),
            StoredResumable::Host { .. } => None,
        }
    }

    /// A stored variant of [`Resumable::as_host`]
    pub fn as_host(self) -> Option<(StoredHostCall, Stored<HostResumable<R>>)> {
        match self {
            StoredResumable::Wasm(_) => None,
            StoredResumable::Host {
                host_call,
                host_resumable,
            } => Some((host_call, host_resumable)),
        }
    }
}

/// A stored variant of [`HostCall`]
pub struct StoredHostCall {
    /// Must contain the correct parameter types for the host function with host
    /// code `hostcode`.
    pub params: Vec<StoredValue>,
    pub hostcode: Hostcode,
}

impl AbstractStored for StoredHostCall {
    type BareTy = HostCall;

    unsafe fn from_bare(bare_value: Self::BareTy, id: StoreId) -> Self {
        Self {
            // SAFETY: Upheld by caller
            params: unsafe { Vec::from_bare(bare_value.params, id) },
            hostcode: bare_value.hostcode,
        }
    }

    fn into_bare(self) -> Self::BareTy {
        HostCall {
            params: self.params.into_bare(),
            hostcode: self.hostcode,
        }
    }

    fn try_unwrap_into_bare(self, expected_store_id: StoreId) -> Self::BareTy {
        HostCall {
            params: self.params.try_unwrap_into_bare(expected_store_id),
            hostcode: self.hostcode,
        }
    }
}

/// A stored variant of [`RunState`]
pub enum StoredRunState<R = ()> {
    Finished {
        values: Vec<StoredValue>,
        maybe_remaining_fuel: Option<u64>,
        config: R,
    },
    Resumable {
        resumable: Stored<WasmResumable<R>>,
        required_fuel: Option<NonZeroU64>,
    },
    HostCalled {
        host_call: StoredHostCall,
        resumable: Stored<HostResumable<R>>,
    },
}

impl<R> AbstractStored for StoredRunState<R> {
    type BareTy = RunState<R>;

    unsafe fn from_bare(bare_value: Self::BareTy, id: StoreId) -> Self {
        match bare_value {
            RunState::Finished {
                values,
                maybe_remaining_fuel,
                config,
            } => Self::Finished {
                // SAFETY: Upheld by the caller
                values: unsafe { Vec::from_bare(values, id) },
                maybe_remaining_fuel,
                config,
            },
            RunState::Resumable {
                resumable,
                required_fuel,
            } => Self::Resumable {
                // SAFETY: Upheld by the caller
                resumable: unsafe { Stored::from_bare(resumable, id) },
                required_fuel,
            },
            RunState::HostCalled {
                host_call,
                resumable,
            } => Self::HostCalled {
                // SAFETY: Upheld by caller
                host_call: unsafe { StoredHostCall::from_bare(host_call, id) },
                // SAFETY: Upheld by caller
                resumable: unsafe { Stored::from_bare(resumable, id) },
            },
        }
    }

    fn into_bare(self) -> Self::BareTy {
        match self {
            StoredRunState::Finished {
                values,
                maybe_remaining_fuel,
                config,
            } => RunState::Finished {
                values: values.into_bare(),
                maybe_remaining_fuel,
                config,
            },
            StoredRunState::Resumable {
                resumable,
                required_fuel,
            } => RunState::Resumable {
                resumable: resumable.into_bare(),
                required_fuel,
            },
            StoredRunState::HostCalled {
                host_call,
                resumable,
            } => RunState::HostCalled {
                host_call: host_call.into_bare(),
                resumable: resumable.into_bare(),
            },
        }
    }

    fn try_unwrap_into_bare(self, expected_store_id: StoreId) -> Self::BareTy {
        match self {
            StoredRunState::Finished {
                values,
                maybe_remaining_fuel,
                config,
            } => RunState::Finished {
                values: values.try_unwrap_into_bare(expected_store_id),
                maybe_remaining_fuel,
                config,
            },
            StoredRunState::Resumable {
                resumable,
                required_fuel,
            } => RunState::Resumable {
                resumable: resumable.try_unwrap_into_bare(expected_store_id),
                required_fuel,
            },
            StoredRunState::HostCalled {
                host_call,
                resumable,
            } => RunState::HostCalled {
                host_call: host_call.try_unwrap_into_bare(expected_store_id),
                resumable: resumable.try_unwrap_into_bare(expected_store_id),
            },
        }
    }
}

/// A stored variant of [`InstantiationOutcome`]
pub struct StoredInstantiationOutcome<R = ()> {
    pub module_addr: Stored<ModuleAddr>,
    pub maybe_remaining_fuel: Option<u64>,
    pub resumable_config: R,
}

impl<R> AbstractStored for StoredInstantiationOutcome<R> {
    type BareTy = InstantiationOutcome<R>;

    unsafe fn from_bare(bare_value: Self::BareTy, id: StoreId) -> Self {
        Self {
            // SAFETY: Upheld by the caller
            module_addr: unsafe { Stored::from_bare(bare_value.module_addr, id) },
            maybe_remaining_fuel: bare_value.maybe_remaining_fuel,
            resumable_config: bare_value.resumable_config,
        }
    }

    fn into_bare(self) -> Self::BareTy {
        InstantiationOutcome {
            module_addr: self.module_addr.into_bare(),
            maybe_remaining_fuel: self.maybe_remaining_fuel,
            resumable_config: self.resumable_config,
        }
    }

    fn try_unwrap_into_bare(self, expected_store_id: StoreId) -> Self::BareTy {
        InstantiationOutcome {
            module_addr: self.module_addr.try_unwrap_into_bare(expected_store_id),
            maybe_remaining_fuel: self.maybe_remaining_fuel,
            resumable_config: self.resumable_config,
        }
    }
}
