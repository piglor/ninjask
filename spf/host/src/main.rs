//! SP-F host: loads the PTX built from the fork's `damage_pure.rs`, runs it over real and fuzzed records and
//! compares every output word with the fork's own std build of the same functions.
use cudarc::driver::*;
use cudarc::nvrtc::Ptx;
use ninjask::moves::damage as fork;
use spf_core::WORDS;
use std::time::Instant;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u32 {
        (self.next() % n) as u32
    }
}

/// The reference: the fork's own (std, x86-64) functions, composed as `calc.rs` composes them.
fn reference(r: &[u32; WORDS]) -> [u32; 16] {
    let atk = fork::apply_boost(r[2], r[16] as i32 as i8);
    let def = fork::apply_boost(r[3], r[17] as i32 as i8);
    let base = fork::base_damage(r[0], r[1], atk, def);
    let mut m = fork::DamageMods {
        spread: r[4] != 0,
        parental_bond: r[5] != 0,
        weather: (r[6], r[7]),
        crit: r[8] != 0,
        roll: 0,
        stab: if r[11] == 0 { None } else { Some((r[10], r[11])) },
        type_mod: r[12] as i32,
        burned_physical: r[13] != 0,
        final_mod: fork::Chain(r[14]),
        bypass_protect: r[15] != 0,
    };
    let mut out = [0u32; 16];
    for (i, o) in out.iter_mut().enumerate() {
        m.roll = i as u32;
        *o = fork::modify_damage(base, &m);
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ptx = std::fs::read_to_string(&args[1]).unwrap();
    let raw = std::fs::read(&args[2]).unwrap();
    let words: Vec<u32> = raw.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let real: Vec<[u32; WORDS]> = words
        .chunks_exact(16)
        .map(|c| {
            let mut r = [0u32; WORDS];
            r[..16].copy_from_slice(c);
            r
        })
        .collect();
    println!("real captured records: {}", real.len());

    let mut sets: Vec<(&str, Vec<[u32; WORDS]>)> = vec![("real", real.clone())];
    let mut rng = Rng(0x9e3779b97f4a7c15);
    let mut b = Vec::new();
    for r in &real {
        for _ in 0..80 {
            let mut v = *r;
            v[1] = 1 + rng.below(250);
            v[2] = 1 + rng.below(700);
            v[3] = 1 + rng.below(700);
            v[16] = (rng.below(13) as i32 - 6) as u32;
            v[17] = (rng.below(13) as i32 - 6) as u32;
            b.push(v);
        }
    }
    sets.push(("real-mods-perturbed-base", b));
    let mut c = Vec::new();
    for _ in 0..1_000_000 {
        let mut v = [0u32; WORDS];
        v[0] = 1 + rng.below(100);
        v[1] = 1 + rng.below(300);
        v[2] = rng.below(1000);
        v[3] = rng.below(1000); // includes 0: base_damage's .max(1)
        v[4] = rng.below(2);
        v[5] = rng.below(2);
        let w = [(1, 1), (3, 2), (1, 2), (6144, 4096)][rng.below(4) as usize];
        v[6] = w.0;
        v[7] = w.1;
        v[8] = rng.below(2);
        let s = [(0, 0), (3, 2), (2, 1), (5461, 4096)][rng.below(4) as usize];
        v[10] = s.0;
        v[11] = if s.0 == 0 { 0 } else { s.1 };
        v[12] = (rng.below(13) as i32 - 6) as u32;
        v[13] = rng.below(2);
        v[14] = 1 + rng.below(16384);
        v[15] = rng.below(2);
        v[16] = (rng.below(15) as i32 - 7) as u32; // beyond +-6: apply_boost clamps
        v[17] = (rng.below(15) as i32 - 7) as u32;
        c.push(v);
    }
    sets.push(("fuzz-mods", c));

    let ctx = CudaContext::new(0).unwrap();
    println!("device: {} cc={:?}", ctx.name().unwrap(), ctx.compute_capability().unwrap());
    let stream = ctx.default_stream();
    let t = Instant::now();
    let m = ctx.load_module(Ptx::from_src(ptx)).unwrap();
    let f = m.load_function("damage_k").unwrap();
    println!("PTX JIT-load for sm_120: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);

    let mut total_inputs = 0usize;
    let mut total_bad = 0usize;
    for (name, recs) in &sets {
        let n = recs.len() as u32;
        let flat: Vec<u32> = recs.iter().flatten().copied().collect();
        let d_in = stream.clone_htod(&flat).unwrap();
        let mut d_out = stream.alloc_zeros::<u32>(recs.len() * 16).unwrap();
        let cfg = LaunchConfig { grid_dim: ((n + 127) / 128, 1, 1), block_dim: (128, 1, 1), shared_mem_bytes: 0 };
        let mut lb = stream.launch_builder(&f);
        lb.arg(&d_in).arg(&mut d_out).arg(&n);
        unsafe { lb.launch(cfg).unwrap(); }
        let gpu = stream.clone_dtoh(&d_out).unwrap();
        let (mut bad, mut bad_core) = (0usize, 0usize);
        for (i, r) in recs.iter().enumerate() {
            let want = reference(r);
            let core = spf_core::eval(r);
            if gpu[i * 16..i * 16 + 16] != want {
                bad += 1;
            }
            if core != want {
                bad_core += 1;
            }
        }
        println!(
            "{name}: {} records = {} output words; GPU != fork-std: {bad}; spf-core x86 != fork-std: {bad_core}",
            recs.len(),
            recs.len() * 16
        );
        total_inputs += recs.len();
        total_bad += bad + bad_core;
    }
    println!("TOTAL records {total_inputs}, mismatches {total_bad}");

    // Throughput: the fuzz set, 1M records (16M outputs), median of 7.
    let recs = &sets[2].1;
    let n = recs.len() as u32;
    let flat: Vec<u32> = recs.iter().flatten().copied().collect();
    let d_in = stream.clone_htod(&flat).unwrap();
    let mut d_out = stream.alloc_zeros::<u32>(recs.len() * 16).unwrap();
    let cfg = LaunchConfig { grid_dim: ((n + 127) / 128, 1, 1), block_dim: (128, 1, 1), shared_mem_bytes: 0 };
    let mut gpu_ms = vec![];
    for _ in 0..9 {
        stream.synchronize().unwrap();
        let t = Instant::now();
        let mut lb = stream.launch_builder(&f);
        lb.arg(&d_in).arg(&mut d_out).arg(&n);
        unsafe { lb.launch(cfg).unwrap(); }
        stream.synchronize().unwrap();
        gpu_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    gpu_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let g = gpu_ms[4];
    let mut cpu_ms = vec![];
    let mut sink = 0u32;
    for _ in 0..5 {
        let t = Instant::now();
        for r in recs {
            sink = sink.wrapping_add(reference(std::hint::black_box(r))[7]);
        }
        cpu_ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    cpu_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let cpu = cpu_ms[2];
    println!(
        "throughput (NON-IDLE machine, GPU shared with desktop): {} records x16 rolls: GPU kernel median {:.3} ms = {:.1} M rec/s; CPU 1 thread median {:.1} ms = {:.2} M rec/s; ratio {:.0}x (sink {sink})",
        n, g, n as f64 / g / 1e3, cpu, n as f64 / cpu / 1e3, cpu / g
    );
}
