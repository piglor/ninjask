#![no_std]
#![feature(abi_ptx, stdarch_nvptx, asm_experimental_arch)]
use core::arch::nvptx::*;
use spf_core::WORDS;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // No formatting: trap.
    unsafe { core::arch::asm!("trap", options(noreturn)) }
}

/// One thread per record: reads WORDS u32, writes 16 u32.
#[no_mangle]
pub unsafe extern "ptx-kernel" fn damage_k(recs: *const u32, out: *mut u32, n: u32) {
    let i = (_block_idx_x() as u32) * (_block_dim_x() as u32) + (_thread_idx_x() as u32);
    if i >= n {
        return;
    }
    let mut r = [0u32; WORDS];
    let src = recs.add(i as usize * WORDS);
    let mut k = 0;
    while k < WORDS {
        r[k] = *src.add(k);
        k += 1;
    }
    let o = spf_core::eval(&r);
    let dst = out.add(i as usize * 16);
    let mut k = 0;
    while k < 16 {
        *dst.add(k) = o[k];
        k += 1;
    }
}
