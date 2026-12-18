//! Tests for configuration that is done per resumable through [`ResumableConfig`].

use dlr_wasm_interpreter::{
    decode_and_validate, DispatchMechanism, FuncAddr, Module, ResumableConfig, RuntimeError,
};
use dlr_wasm_interpreter_checked::{Store, Stored, StoredRunState, StoredValue};

const WAT: &str = r#"
(module
    (global $started (export "started") (mut i32) (i32.const 0))

    (func $start
        i32.const 1
        global.set $started)
    (start $start)

    ;; Recursively calls itself `n` times and returns `n`
    (func $recurse (export "recurse") (param $n i32) (result i32)
        local.get $n
        i32.eqz
        if (result i32)
            i32.const 0
        else
            local.get $n
            i32.const 1
            i32.sub
            call $recurse
            i32.const 1
            i32.add
        end)
)
"#;

/// Defines a resumable configuration that counts the executed instructions via the instruction
/// hook and uses a specific dispatch mechanism.
macro_rules! counting_config {
    ($name:ident, $mechanism:expr) => {
        #[derive(Default)]
        struct $name {
            executed_instructions: usize,
        }

        impl ResumableConfig for $name {
            const DISPATCH_MECHANISM: DispatchMechanism = $mechanism;

            fn instruction_hook(&mut self, _bytecode: &[u8], _pc: usize) {
                self.executed_instructions += 1;
            }
        }
    };
}

counting_config!(CountingLoopCall, DispatchMechanism::LoopCall);
counting_config!(CountingLoopMatch, DispatchMechanism::LoopMatch);
#[cfg(feature = "nightly")]
counting_config!(CountingTailCalls, DispatchMechanism::TailCalls);

/// Every instruction costs twice the default amount of fuel.
struct DoubleFuelCost;

impl ResumableConfig for DoubleFuelCost {
    fn get_flat_cost(_instr: u8) -> u64 {
        2
    }

    fn get_fc_extension_flat_cost(_instr: u32) -> u64 {
        2
    }

    fn get_fd_extension_flat_cost(_instr: u32) -> u64 {
        2
    }
}

/// A call stack that is too small for deep recursion
struct SmallCallStack;

impl ResumableConfig for SmallCallStack {
    const MAX_CALL_STACK_SIZE: usize = 4;
}

/// Instantiates the test module in the given store with the default resumable config and returns
/// the `recurse` function.
fn instantiate<'b>(store: &mut Store<'b, ()>, module: &Module<'b>) -> Stored<FuncAddr> {
    let module_addr = store
        .module_instantiate(module, Vec::new(), None, ())
        .unwrap()
        .module_addr;
    store
        .instance_export(module_addr, "recurse")
        .unwrap()
        .as_func()
        .unwrap()
}

/// Invokes `function` with the given resumable config, expecting it to finish.
fn invoke_to_finish<R: ResumableConfig>(
    store: &mut Store<()>,
    function: Stored<FuncAddr>,
    n: u32,
    maybe_fuel: Option<u64>,
    config: R,
) -> (Vec<StoredValue>, Option<u64>, R) {
    match store
        .invoke(function, vec![StoredValue::I32(n)], maybe_fuel, config)
        .unwrap()
    {
        StoredRunState::Finished {
            values,
            maybe_remaining_fuel,
            config,
        } => (values, maybe_remaining_fuel, config),
        _ => panic!("expected execution to finish"),
    }
}

#[test_log::test]
fn start_function_uses_resumable_config() {
    let wasm_bytes = wat::parse_str(WAT).unwrap();
    let module = decode_and_validate(&wasm_bytes, &mut ()).unwrap();
    let mut store = Store::new(());

    let instantiation_outcome = store
        .module_instantiate(&module, Vec::new(), None, CountingLoopCall::default())
        .unwrap();

    // The start function executes `i32.const`, `global.set` and `end`.
    assert_eq!(
        instantiation_outcome.resumable_config.executed_instructions,
        3
    );

    let started = store
        .instance_export(instantiation_outcome.module_addr, "started")
        .unwrap()
        .as_global()
        .unwrap();
    assert_eq!(store.global_read(started), StoredValue::I32(1));
}

#[test_log::test]
fn instruction_hook_state_is_returned_for_all_dispatch_mechanisms() {
    let wasm_bytes = wat::parse_str(WAT).unwrap();
    let module = decode_and_validate(&wasm_bytes, &mut ()).unwrap();
    let mut store = Store::new(());
    let recurse = instantiate(&mut store, &module);

    let (values, _, loop_call) =
        invoke_to_finish(&mut store, recurse, 5, None, CountingLoopCall::default());
    assert_eq!(values, [StoredValue::I32(5)]);
    assert!(loop_call.executed_instructions > 0);

    let (values, _, loop_match) =
        invoke_to_finish(&mut store, recurse, 5, None, CountingLoopMatch::default());
    assert_eq!(values, [StoredValue::I32(5)]);
    assert_eq!(
        loop_match.executed_instructions,
        loop_call.executed_instructions
    );

    #[cfg(feature = "nightly")]
    {
        let (values, _, tail_calls) =
            invoke_to_finish(&mut store, recurse, 5, None, CountingTailCalls::default());
        assert_eq!(values, [StoredValue::I32(5)]);
        assert_eq!(
            tail_calls.executed_instructions,
            loop_call.executed_instructions
        );
    }
}

#[test_log::test]
fn fuel_costs_are_configured_per_resumable() {
    const FUEL: u64 = 1000;

    let wasm_bytes = wat::parse_str(WAT).unwrap();
    let module = decode_and_validate(&wasm_bytes, &mut ()).unwrap();
    let mut store = Store::new(());
    let recurse = instantiate(&mut store, &module);

    let (_, remaining_default, ()) = invoke_to_finish(&mut store, recurse, 5, Some(FUEL), ());
    let (_, remaining_double, DoubleFuelCost) =
        invoke_to_finish(&mut store, recurse, 5, Some(FUEL), DoubleFuelCost);

    let consumed_default = FUEL - remaining_default.unwrap();
    let consumed_double = FUEL - remaining_double.unwrap();
    assert!(consumed_default > 0);
    assert_eq!(consumed_double, 2 * consumed_default);
}

#[test_log::test]
fn stack_size_is_configured_per_resumable() {
    let wasm_bytes = wat::parse_str(WAT).unwrap();
    let module = decode_and_validate(&wasm_bytes, &mut ()).unwrap();
    let mut store = Store::new(());
    let recurse = instantiate(&mut store, &module);

    // The small call stack is exhausted ...
    let result = store.invoke(recurse, vec![StoredValue::I32(10)], None, SmallCallStack);
    assert_eq!(result.err(), Some(RuntimeError::StackExhaustion));

    // ... while the default call stack in the same store is large enough.
    let (values, _, ()) = invoke_to_finish(&mut store, recurse, 10, None, ());
    assert_eq!(values, [StoredValue::I32(10)]);
}
