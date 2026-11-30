//! SP-C experiments: JIT register caps (with the driver's verbose JIT log, which is ptxas -v), divergence probes, throughput.
use cudarc::driver::sys::*;
use cudarc::driver::*;
use spc_core::*;
use spc_host::{extract::*, harness::*, tables};
use std::ffi::c_void;
use std::time::Instant;

fn bytes_of<T>(v: &[T]) -> &[u32] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u32, v.len() * std::mem::size_of::<T>() / 4) }
}
fn median(v: &mut Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}
fn state_eq(a: &State, b: &State) -> bool {
    bytes_of(std::slice::from_ref(a)) == bytes_of(std::slice::from_ref(b))
}

struct Kernel {
    f: CUfunction,
    log: String,
    regs: i32,
    local: i32,
}
fn load_kernel(ptx: &str, max_regs: Option<u32>) -> Kernel {
    let name = std::ffi::CString::new(std::env::var("KERNEL").unwrap_or("turn_k".into())).unwrap();
    unsafe {
        let mut log = vec![0u8; 16384];
        let mut opts: Vec<CUjit_option> = vec![CUjit_option::CU_JIT_INFO_LOG_BUFFER, CUjit_option::CU_JIT_INFO_LOG_BUFFER_SIZE_BYTES, CUjit_option::CU_JIT_LOG_VERBOSE];
        let mut vals: Vec<*mut c_void> = vec![log.as_mut_ptr() as *mut c_void, 16384usize as *mut c_void, 1usize as *mut c_void];
        if let Some(r) = max_regs {
            opts.push(CUjit_option::CU_JIT_MAX_REGISTERS);
            vals.push(r as usize as *mut c_void);
        }
        let img = std::ffi::CString::new(ptx).unwrap();
        let mut m: CUmodule = std::ptr::null_mut();
        cuModuleLoadDataEx(&mut m, img.as_ptr() as *const c_void, opts.len() as u32, opts.as_mut_ptr(), vals.as_mut_ptr()).result().unwrap();
        let mut f: CUfunction = std::ptr::null_mut();
        cuModuleGetFunction(&mut f, m, name.as_ptr()).result().unwrap();
        let (mut regs, mut local) = (0, 0);
        cuFuncGetAttribute(&mut regs, CUfunction_attribute_enum::CU_FUNC_ATTRIBUTE_NUM_REGS, f).result().unwrap();
        cuFuncGetAttribute(&mut local, CUfunction_attribute_enum::CU_FUNC_ATTRIBUTE_LOCAL_SIZE_BYTES, f).result().unwrap();
        let end = log.iter().position(|&b| b == 0).unwrap_or(log.len());
        Kernel { f, log: String::from_utf8_lossy(&log[..end]).to_string(), regs, local }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ptx = std::fs::read_to_string(&args[1]).unwrap();
    let n_ids: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30000);
    let w = load();
    let tb = tables::build(&w.dex);
    let t = tb.as_tables();
    let mut cases = vec![];
    for id in 0..n_ids {
        if let Some(c) = case(&w, id, false) { cases.push(c); }
    }
    let inputs: Vec<State> = cases.iter().map(|c| c.input).collect();
    let mut cpu_out = inputs.clone();
    for s in cpu_out.iter_mut() { run_turn(&t, s); }
    let nbad = cases.iter().zip(&cpu_out).filter(|(c, s)| !diff(s, &c.fork, &c.fork_draws).is_empty()).count();
    println!("{} real-team cases; slice x86 vs fork mismatching {}", cases.len(), nbad);
    println!("machine load at start: {}", std::fs::read_to_string("/proc/loadavg").unwrap().trim());

    let ctx = CudaContext::new(0).unwrap();
    let stream = ctx.default_stream();
    println!("context stack limit: {} B", ctx.get_limit(CUlimit::CU_LIMIT_STACK_SIZE).unwrap());
    let d_chart = stream.clone_htod(&tb.chart).unwrap();
    let d_imm = stream.clone_htod(&tb.immune).unwrap();
    let d_sand = stream.clone_htod(&tb.sand_immune).unwrap();
    let d_moves = stream.clone_htod(bytes_of(&tb.moves)).unwrap();
    let d_ab = stream.clone_htod(bytes_of(&tb.abilities)).unwrap();
    let d_it = stream.clone_htod(bytes_of(&tb.items)).unwrap();
    let d_par = stream.clone_htod(bytes_of(std::slice::from_ref(&tb.p))).unwrap();
    let (nt, nm, na, ni) = (tb.n_types as u32, tb.moves.len() as u32, tb.abilities.len() as u32, tb.items.len() as u32);
    let ptr = |d: &CudaSlice<u32>| { let (p, _g) = d.device_ptr(&stream); p };
    let ptr_i = |d: &CudaSlice<i32>| { let (p, _g) = d.device_ptr(&stream); p };
    let (p_chart, p_imm, p_sand, p_moves, p_ab, p_it, p_par) = (ptr_i(&d_chart), ptr(&d_imm), ptr(&d_sand), ptr(&d_moves), ptr(&d_ab), ptr(&d_it), ptr(&d_par));

    // run: copy input to work buffer, launch (block), return (output, kernel ms list)
    let run = |k: &Kernel, states: &[State], block: u32, reps: usize, want_out: bool| -> (Vec<State>, Vec<f64>) {
        let flat = bytes_of(states);
        let d_in = stream.clone_htod(flat).unwrap();
        let mut d_work = stream.alloc_zeros::<u32>(flat.len()).unwrap();
        let n = states.len() as u32;
        let mut times = vec![];
        for _ in 0..reps {
            stream.memcpy_dtod(&d_in, &mut d_work).unwrap();
            stream.synchronize().unwrap();
            let (pw, _g) = d_work.device_ptr(&stream);
            let (mut a_chart, mut a_imm, mut a_sand, mut a_moves, mut a_ab, mut a_it, mut a_par, mut a_pw) = (p_chart, p_imm, p_sand, p_moves, p_ab, p_it, p_par, pw);
            let (mut a_nm, mut a_na, mut a_ni, mut a_nt, mut a_n) = (nm, na, ni, nt, n);
            let mut params: [*mut c_void; 13] = [
                &mut a_chart as *mut _ as *mut c_void, &mut a_imm as *mut _ as *mut c_void, &mut a_sand as *mut _ as *mut c_void,
                &mut a_moves as *mut _ as *mut c_void, &mut a_nm as *mut _ as *mut c_void, &mut a_ab as *mut _ as *mut c_void,
                &mut a_na as *mut _ as *mut c_void, &mut a_it as *mut _ as *mut c_void, &mut a_ni as *mut _ as *mut c_void,
                &mut a_par as *mut _ as *mut c_void, &mut a_nt as *mut _ as *mut c_void, &mut a_pw as *mut _ as *mut c_void, &mut a_n as *mut _ as *mut c_void,
            ];
            let t0 = Instant::now();
            unsafe {
                cuLaunchKernel(k.f, (n + block - 1) / block, 1, 1, block, 1, 1, 0, stream.cu_stream(), params.as_mut_ptr(), std::ptr::null_mut()).result().unwrap();
            }
            stream.synchronize().unwrap();
            times.push(t0.elapsed().as_secs_f64() * 1e3);
        }
        let out = if want_out {
            let o: Vec<u32> = stream.clone_dtoh(&d_work).unwrap();
            o.chunks_exact(STATE_WORDS).map(|c| unsafe { std::ptr::read_unaligned(c.as_ptr() as *const State) }).collect()
        } else { vec![] };
        (out, times)
    };

    let reps_fill = (1_000_000 / inputs.len()).max(1);
    let big: Vec<State> = (0..reps_fill).flat_map(|_| inputs.iter().copied()).collect();
    println!("\n== register cap sweep (JIT option CU_JIT_MAX_REGISTERS); {} states per launch, median of 7 ==", big.len());
    for cap in [None, Some(32u32), Some(48), Some(64), Some(96), Some(128), Some(168), Some(200)] {
        let k = load_kernel(&ptx, cap);
        let info: Vec<&str> = k.log.lines().filter(|l| l.contains("Used") || l.contains("spill") || l.contains("stack frame")).collect();
        let (out, _) = run(&k, &inputs, 128, 1, true);
        let bad = out.iter().zip(&cpu_out).filter(|(a, b)| !state_eq(a, b)).count();
        let (_, mut ts) = run(&k, &big, 128, 7, false);
        let ms = median(&mut ts);
        println!("cap {:>9}: regs {:>3} local {:>5} B | bit-equal check: {} mismatching of {} | {:.2} ms = {:.2} M states/s", cap.map_or("none".to_string(), |c| c.to_string()), k.regs, k.local, bad, out.len(), ms, big.len() as f64 / ms / 1e3);
        for l in info.iter().take(3) { println!("      jit: {l}"); }
    }

    // divergence probes at the default cap
    let k = load_kernel(&ptx, None);
    println!("\n== divergence probes (kernel with {} regs) ==", k.regs);
    // unique states replicated 32x: same warp = 32 copies
    let uniq = &inputs[..(1_000_000 / 32).min(inputs.len())];
    let same: Vec<State> = uniq.iter().flat_map(|s| std::iter::repeat(*s).take(32)).collect();
    let mut diffkey = same.clone();
    for (i, s) in diffkey.iter_mut().enumerate() {
        let lane = (i % 32) as u32;
        if lane != 0 { s.key[0] ^= lane.wrapping_mul(0x9E37_79B9); s.key[3] ^= lane.wrapping_mul(0x85EB_CA6B); }
    }
    let mixed: Vec<State> = (0..same.len()).map(|i| inputs[(i * 7919) % inputs.len()]).collect(); // 32 unrelated states per warp
    let (_, mut a) = run(&k, &same, 128, 7, false);
    let (_, mut b) = run(&k, &diffkey, 128, 7, false);
    let (_, mut c) = run(&k, &mixed, 128, 7, false);
    let (ta, tbb, tc) = (median(&mut a), median(&mut b), median(&mut c));
    println!("{} states: warp = 32 identical states (same key): {:.2} ms | same state, 32 different PRNG keys (roll-induced divergence only): {:.2} ms | 32 unrelated real states: {:.2} ms", same.len(), ta, tbb, tc);
    println!("divergence factor vs the zero-divergence launch: roll-induced x{:.2}, state-induced+roll x{:.2}", tbb / ta, tc / ta);
    // work-sorted order
    let (outs, _) = run(&k, &inputs, 128, 1, true);
    let nds: Vec<u32> = outs.iter().map(|s| s.nd).collect();
    let mut idx: Vec<usize> = (0..inputs.len()).collect();
    idx.sort_by_key(|&i| (nds[i], inputs[i].mons[0].moves[inputs[i].choice_slot[0] as usize]));
    let sorted_in: Vec<State> = (0..reps_fill).flat_map(|_| idx.iter().map(|&i| inputs[i])).collect();
    let (_, mut d) = run(&k, &sorted_in, 128, 7, false);
    let (_, mut e) = run(&k, &big, 128, 7, false);
    println!("real mix, in generation order: {:.2} ms; sorted by (PRNG draws, first mover's move): {:.2} ms (x{:.2})", median(&mut e), median(&mut d), median(&mut e) / median(&mut d));
}
