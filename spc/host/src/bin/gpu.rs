//! SP-C host: runs the `no_std` battle-turn slice on the GPU over thousands of real-team states and compares, bit for bit,
//! the final state and every PRNG draw with (a) the slice's x86 build and (b) the fork's own CPU turn; then measures.
use cudarc::driver::*;
use cudarc::nvrtc::Ptx;
use spc_core::*;
use spc_host::{extract::*, harness::*, tables};
use std::time::Instant;

fn bytes_of<T>(v: &[T]) -> &[u32] {
    assert_eq!(std::mem::size_of::<T>() % 4, 0);
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u32, v.len() * std::mem::size_of::<T>() / 4) }
}
fn state_eq(a: &State, b: &State) -> bool {
    bytes_of(std::slice::from_ref(a)) == bytes_of(std::slice::from_ref(b))
}
fn median(v: &mut Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}
fn load_avg() -> String {
    std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim().to_string()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ptx = std::fs::read_to_string(&args[1]).unwrap();
    let n_ids: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30000);
    println!("machine load (/proc/loadavg) at start: {}", load_avg());
    let w = load();
    let tb = tables::build(&w.dex);
    let t = tb.as_tables();
    println!("State = {} bytes ({} words); tables: chart {} immune {} moves {} abilities {} items {} (EffRec {} bytes)", std::mem::size_of::<State>(), STATE_WORDS,
        tb.chart.len(), tb.immune.len(), tb.moves.len(), tb.abilities.len(), tb.items.len(), std::mem::size_of::<EffRec>());

    // cases (the fork's own turn is run here, once, for the expected results)
    let t0 = Instant::now();
    let mut cases = vec![];
    for id in 0..n_ids {
        if let Some(c) = case(&w, id, false) { cases.push(c); }
    }
    println!("{} real-team cases built in {:.1} s (the fork ran each turn once)", cases.len(), t0.elapsed().as_secs_f64());
    let inputs: Vec<State> = cases.iter().map(|c| c.input).collect();

    // x86 build of the slice
    let mut cpu_out = inputs.clone();
    let t1 = Instant::now();
    for s in cpu_out.iter_mut() { run_turn(&t, s); }
    let slice_cpu_s = t1.elapsed().as_secs_f64();
    let mut bad_fork = 0;
    for (c, s) in cases.iter().zip(&cpu_out) {
        if !diff(s, &c.fork, &c.fork_draws).is_empty() { bad_fork += 1; }
    }
    println!("slice x86 vs fork: {} states, mismatching {}", cases.len(), bad_fork);

    // GPU
    let ctx = CudaContext::new(0).unwrap();
    println!("device: {} cc={:?}", ctx.name().unwrap(), ctx.compute_capability().unwrap());
    let stream = ctx.default_stream();
    let t2 = Instant::now();
    let m = ctx.load_module(Ptx::from_src(ptx)).unwrap();
    let kname = std::env::var("KERNEL").unwrap_or("turn_k".into());
    println!("kernel: {kname}");
    let f = m.load_function(&kname).unwrap();
    println!("PTX JIT-load for sm_120: {:.0} ms", t2.elapsed().as_secs_f64() * 1e3);
    println!("kernel attributes: registers/thread {}, local memory/thread {} B, shared {} B, const {} B, max threads/block {}",
        f.num_regs().unwrap(), f.local_size_bytes().unwrap(), f.shared_size_bytes().unwrap(), f.const_size_bytes().unwrap(), f.max_threads_per_block().unwrap());

    for b in [32u32, 64, 128, 256] { println!("occupancy: block {b}: {} resident block(s)/SM", f.occupancy_max_active_blocks_per_multiprocessor(b, 0, None).unwrap()); }
    let d_chart = stream.clone_htod(&tb.chart).unwrap();
    let d_imm = stream.clone_htod(&tb.immune).unwrap();
    let d_sand = stream.clone_htod(&tb.sand_immune).unwrap();
    let d_moves = stream.clone_htod(bytes_of(&tb.moves)).unwrap();
    let d_ab = stream.clone_htod(bytes_of(&tb.abilities)).unwrap();
    let d_it = stream.clone_htod(bytes_of(&tb.items)).unwrap();
    let d_par = stream.clone_htod(bytes_of(std::slice::from_ref(&tb.p))).unwrap();
    let nt = tb.n_types as u32;
    let (nm, na, ni) = (tb.moves.len() as u32, tb.abilities.len() as u32, tb.items.len() as u32);

    let run = |states: &[State], block: u32, reps: usize| -> (Vec<State>, Vec<f64>) {
        let flat = bytes_of(states);
        let d_in = stream.clone_htod(flat).unwrap();
        let mut d_work = stream.alloc_zeros::<u32>(flat.len()).unwrap();
        let n = states.len() as u32;
        let cfg = LaunchConfig { grid_dim: ((n + block - 1) / block, 1, 1), block_dim: (block, 1, 1), shared_mem_bytes: 0 };
        let mut times = vec![];
        for _ in 0..reps {
            stream.memcpy_dtod(&d_in, &mut d_work).unwrap();
            stream.synchronize().unwrap();
            let t = Instant::now();
            let mut lb = stream.launch_builder(&f);
            lb.arg(&d_chart).arg(&d_imm).arg(&d_sand).arg(&d_moves).arg(&nm).arg(&d_ab).arg(&na).arg(&d_it).arg(&ni).arg(&d_par).arg(&nt).arg(&mut d_work).arg(&n);
            unsafe { lb.launch(cfg).unwrap(); }
            stream.synchronize().unwrap();
            times.push(t.elapsed().as_secs_f64() * 1e3);
        }
        let out: Vec<u32> = stream.clone_dtoh(&d_work).unwrap();
        let st: Vec<State> = out.chunks_exact(STATE_WORDS).map(|c| unsafe { std::ptr::read_unaligned(c.as_ptr() as *const State) }).collect();
        (st, times)
    };

    let (gpu_out, _) = run(&inputs, 128, 1);
    let (mut bad_cpu, mut bad_fork_gpu, mut draws, mut bad_bits) = (0, 0, 0usize, 0);
    for ((c, g), s) in cases.iter().zip(&gpu_out).zip(&cpu_out) {
        if !state_eq(g, s) { bad_cpu += 1; }
        if !diff(g, &c.fork, &c.fork_draws).is_empty() { bad_fork_gpu += 1; }
        draws += c.fork_draws.len();
        if g.nd as usize != c.fork_draws.len() { bad_bits += 1; }
    }
    println!("GPU vs slice-x86 (whole State, every byte incl. the draw log): {} states, mismatching {}", cases.len(), bad_cpu);
    println!("GPU vs fork (state after the turn + PRNG key + every draw): {} states, {} draws, mismatching {} (draw-count mismatches {})", cases.len(), draws, bad_fork_gpu, bad_bits);
    if bad_cpu + bad_fork_gpu + bad_fork > 0 { std::process::exit(1); }

    // ---- measurements -------------------------------------------------------------------------------------------------
    println!("\n== measurements (NON-IDLE machine; load {}; GPU shared with the desktop) ==", load_avg());
    // replicate to a big batch
    let reps_fill = (1_000_000 / inputs.len()).max(1);
    let big: Vec<State> = (0..reps_fill).flat_map(|_| inputs.iter().copied()).collect();
    let nbig = big.len();
    for block in [32u32, 64, 128, 256] {
        let (_, mut ts) = run(&big, block, 7);
        let k = median(&mut ts);
        println!("kernel, {nbig} states, block {block}: median {k:.2} ms = {:.2} M states/s", nbig as f64 / k / 1e3);
    }
    // work per state (draws) and warp efficiency
    let nds: Vec<u32> = gpu_out.iter().map(|s| s.nd).collect();
    let eff = |v: &[u32]| -> f64 {
        let (mut sum, mut cap) = (0f64, 0f64);
        for ch in v.chunks(32) { sum += ch.iter().map(|&x| x as f64).sum::<f64>(); cap += 32.0 * *ch.iter().max().unwrap() as f64; }
        sum / cap
    };
    let mean_nd = nds.iter().map(|&x| x as f64).sum::<f64>() / nds.len() as f64;
    let mut sorted = nds.clone(); sorted.sort();
    println!("PRNG draws per turn: mean {mean_nd:.1}, max {}; warp lock-step efficiency on draw count (32 consecutive states): unsorted {:.1}%, sorted by draws {:.1}%",
        sorted.last().unwrap(), eff(&nds) * 100.0, eff(&sorted) * 100.0);
    // sorted by draw count: states in the same order as sorted nds
    let mut idx: Vec<usize> = (0..inputs.len()).collect();
    idx.sort_by_key(|&i| nds[i]);
    let sorted_in: Vec<State> = (0..reps_fill).flat_map(|_| idx.iter().map(|&i| inputs[i])).collect();
    let (_, mut ts) = run(&sorted_in, 128, 7);
    let ks = median(&mut ts);
    let (_, mut ts) = run(&big, 128, 7);
    let ku = median(&mut ts);
    println!("kernel, block 128: unsorted {ku:.2} ms vs states sorted by draw count {ks:.2} ms (x{:.2})", ku / ks);

    // CPU baselines, one thread
    let mut ms_slice = vec![];
    for _ in 0..3 {
        let mut st = big[..200_000.min(nbig)].to_vec();
        let t = Instant::now();
        for s in st.iter_mut() { run_turn(&t_ref(&tb), s); }
        ms_slice.push(t.elapsed().as_secs_f64() * 1e3 / st.len() as f64);
    }
    let per_slice = median(&mut ms_slice);
    println!("slice, x86-64, 1 thread: {:.3} us/turn = {:.2} M states/s", per_slice * 1e3, 1.0 / per_slice / 1e3);
    let _ = slice_cpu_s;
    let (nf, sf) = fork_timing(&w, 0..20000);
    println!("fork's own turn (Battle::choose_structured x2, log off, battle cloned outside the timer), 1 thread: {:.3} us/turn = {:.3} M states/s over {nf} turns", sf / nf as f64 * 1e6, nf as f64 / sf / 1e6);
    println!("load at end: {}", load_avg());
}
fn t_ref(tb: &tables::TablesOwned) -> Tables<'_> { tb.as_tables() }
