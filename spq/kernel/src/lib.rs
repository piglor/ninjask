#![no_std]
#![feature(abi_ptx, stdarch_nvptx, asm_experimental_arch)]
use core::arch::nvptx::*;
use spq_core::device_core::*;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { core::arch::asm!("trap", options(noreturn)) }
}

/// One thread per query record: reads Q_WORDS u32, writes OUT_WORDS u32 (`device_core::answer`).
///
/// `header`: HEADER_WORDS u32; `sets`: n_sets * SET_WORDS; `moves`: n_moves * MOVE_WORDS; `chart`: n_types^2 bytes.
#[no_mangle]
pub unsafe extern "ptx-kernel" fn damage_k(
    header: *const u32,
    sets: *const u32,
    n_sets: u32,
    moves: *const u32,
    n_moves: u32,
    chart: *const u8,
    chart_len: u32,
    queries: *const u32,
    out: *mut u32,
    n: u32,
) {
    let i = (_block_idx_x() as u32) * (_block_dim_x() as u32) + (_thread_idx_x() as u32);
    if i >= n {
        return;
    }
    let t = Tables {
        header: &*(header as *const [u32; HEADER_WORDS]),
        sets: core::slice::from_raw_parts(sets as *const SetRow, n_sets as usize),
        moves: core::slice::from_raw_parts(moves as *const MoveRow, n_moves as usize),
        chart: core::slice::from_raw_parts(chart, chart_len as usize),
    };
    let q = &*(queries.add(i as usize * Q_WORDS) as *const Query);
    let mut o: Out = [0; OUT_WORDS];
    answer(&t, q, &mut o);
    let dst = out.add(i as usize * OUT_WORDS);
    let mut k = 0;
    while k < OUT_WORDS {
        *dst.add(k) = o[k];
        k += 1;
    }
}
