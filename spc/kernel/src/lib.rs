#![no_std]
#![feature(abi_ptx, stdarch_nvptx, asm_experimental_arch)]
use core::arch::nvptx::*;
use spc_core::*;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // No formatting: trap.
    unsafe { core::arch::asm!("trap", options(noreturn)) }
}

/// One thread per state: runs one turn in place. The tables are flat device arrays (`Tables` rebuilt from raw pointers).
#[no_mangle]
pub unsafe extern "ptx-kernel" fn turn_k(
    chart: *const i32,
    immune: *const u32,
    sand: *const u32,
    moves: *const MoveRec,
    n_moves: u32,
    abil: *const EffRec,
    n_abil: u32,
    items: *const EffRec,
    n_items: u32,
    params: *const Params,
    n_types: u32,
    states: *mut State,
    n: u32,
) {
    let i = (_block_idx_x() as u32) * (_block_dim_x() as u32) + (_thread_idx_x() as u32);
    if i >= n {
        return;
    }
    let nt = n_types as usize;
    let t = Tables {
        n_types: nt,
        chart: core::slice::from_raw_parts(chart, nt * nt),
        immune: core::slice::from_raw_parts(immune, nt * nt),
        sand_immune: core::slice::from_raw_parts(sand, nt),
        moves: core::slice::from_raw_parts(moves, n_moves as usize),
        abilities: core::slice::from_raw_parts(abil, n_abil as usize),
        items: core::slice::from_raw_parts(items, n_items as usize),
        p: *params,
    };
    let sp = states.add(i as usize);
    let mut s = *sp;
    run_turn(&t, &mut s);
    *sp = s;
}

/// Variant: works on the global-memory state directly (no local copy). The tables are flat device arrays (`Tables` rebuilt from raw pointers).
#[no_mangle]
pub unsafe extern "ptx-kernel" fn turn_k_inplace(
    chart: *const i32,
    immune: *const u32,
    sand: *const u32,
    moves: *const MoveRec,
    n_moves: u32,
    abil: *const EffRec,
    n_abil: u32,
    items: *const EffRec,
    n_items: u32,
    params: *const Params,
    n_types: u32,
    states: *mut State,
    n: u32,
) {
    let i = (_block_idx_x() as u32) * (_block_dim_x() as u32) + (_thread_idx_x() as u32);
    if i >= n {
        return;
    }
    let nt = n_types as usize;
    let t = Tables {
        n_types: nt,
        chart: core::slice::from_raw_parts(chart, nt * nt),
        immune: core::slice::from_raw_parts(immune, nt * nt),
        sand_immune: core::slice::from_raw_parts(sand, nt),
        moves: core::slice::from_raw_parts(moves, n_moves as usize),
        abilities: core::slice::from_raw_parts(abil, n_abil as usize),
        items: core::slice::from_raw_parts(items, n_items as usize),
        p: *params,
    };
    let sp = states.add(i as usize);
    run_turn(&t, &mut *sp);
}
