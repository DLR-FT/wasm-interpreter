//! Configuration of fuel consumption per instruction
//!
//! This example shows how to configure how much fuel is consumed by each instruction. This is done
//! by defining a new struct [`MyCustomFuelConfig`], implementing [`ResumableConfig`] for it and
//! then passing it into [`Store::invoke`] (or [`Store::create_resumable`]).
//!
//! Fuel costs are configured per resumable. Therefore, different function invocations within the
//! same store can use different fuel configurations.

use std::error::Error;

use dlr_wasm_interpreter::{
    decode_and_validate, instructions, ResumableConfig, RunState, Store, Value,
};

const WAT_CODE: &str = r#"
(module
    (func (export "add_then_sub") (param $a i32) (param $b i32) (result i32)
        local.get $a
        local.get $b
        i32.add
        local.get $b
        i32.sub))
"#;

fn main() -> Result<(), Box<dyn Error>> {
    let wasm_bytecode = wat::parse_str(WAT_CODE)?;
    let module = decode_and_validate(&wasm_bytecode, &mut ())?;

    let mut store: Store<()> = Store::new(());

    // SAFETY: There are no extern values.
    let module_addr = unsafe { store.module_instantiate(&module, vec![], None, ()) }?.module_addr;

    // SAFETY: The module address was just returned from module instantiation in the same store.
    let add_then_sub = unsafe { store.instance_export(module_addr, "add_then_sub") }?
        .as_func()
        .ok_or("add_then_sub is not a function")?;

    // Invoke the function with 100 units of fuel and our custom fuel configuration. See `fuel.rs`
    // for how to handle execution running out of fuel.
    //
    // SAFETY: The function address was just returned from the same store. Also, no addresses are
    // passed as parameters.
    let run_state = unsafe {
        store.invoke(
            add_then_sub,
            vec![Value::I32(3), Value::I32(4)],
            Some(100),
            MyCustomFuelConfig,
        )
    }?;

    let RunState::Finished {
        values,
        maybe_remaining_fuel,
        ..
    } = run_state
    else {
        return Err("expected execution to finish with enough fuel".into());
    };

    println!(
        "Returned {values:?} with {} fuel remaining",
        maybe_remaining_fuel.expect("fuel to be enabled")
    );

    Ok(())
}

pub struct MyCustomFuelConfig;

impl ResumableConfig for MyCustomFuelConfig {
    /// Returns a flat amount of fuel consumed for any given instruction.
    ///
    /// We recommend explicitly inlining these functions. Because of the way we call it internally,
    /// it is very likely for it to be completely optimized away, when it is fairly simple.
    #[inline(always)]
    fn get_flat_cost(instr: u8) -> u64 {
        match instr {
            // Let's say we want additions to be very expensive...
            instructions::I32_ADD
            | instructions::I64_ADD
            | instructions::F32_ADD
            | instructions::F64_ADD => 20,

            // ...and subtractions to be very cheap...
            instructions::I32_SUB
            | instructions::I64_SUB
            | instructions::F32_SUB
            | instructions::F64_SUB => 1,

            // ... with everything else in the middle.
            _ => 10,
        }
    }

    #[inline(always)]
    fn get_fc_extension_flat_cost(_instr: u32) -> u64 {
        // Let's use 10 fuel for FC and FD extensions as well.
        10
    }

    #[inline(always)]
    fn get_fd_extension_flat_cost(_instr: u32) -> u64 {
        10
    }

    /// Some instructions operate on N elements. For example, memory.copy copies N bytes. For these
    /// it is possible to specify how much fuel is needed per element in addition to the flat amount.
    #[inline(always)]
    fn get_cost_per_element(_instr: u8) -> u64 {
        0
    }

    /// This works exactly like [`Self::get_cost_per_element`] but for FC extension instructions
    /// (including table.copy, memory.fill, table.init).
    #[inline(always)]
    fn get_fc_extension_cost_per_element(_instr: u32) -> u64 {
        0
    }
}
