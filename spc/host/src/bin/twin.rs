//! The CPU twin: for N states of the slice class (real teams and stats, sanitized), run the fork's own turn and the `no_std`
//! slice on the same state, and compare the final state and every PRNG draw.
use spc_host::{extract::*, harness::*, tables};
use std::collections::BTreeMap;

fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1000);
    let show: Option<u64> = std::env::var("SHOW").ok().and_then(|v| v.parse().ok());
    let w = load();
    let tb = tables::build(&w.dex);
    let t = tb.as_tables();
    let (mut ok, mut skipped, mut bad, mut shown, mut ndraws) = (0u64, 0u64, 0u64, 0, 0u64);
    let mut kinds = BTreeMap::<String, u64>::new();
    let mut cov = BTreeMap::<&str, u64>::new();
    for id in 0..n {
        let Some(c) = case(&w, id, show == Some(id)) else { skipped += 1; continue };
        let mut st = c.input;
        spc_core::run_turn(&t, &mut st);
        let d = diff(&st, &c.fork, &c.fork_draws);
        if show == Some(id) {
            println!("fork draws: {:?}\nslice draws: {:?}", c.fork_draws, &st.draws[..(st.nd as usize).min(64)]);
            for l in &c.log { println!("{l}"); }
        }
        ndraws += c.fork_draws.len() as u64;
        ok += 1;
        let (fd, fork) = (&c.fork_draws, &c.fork);
        let has = |k: u32| fd.iter().any(|d| d[0] == k);
        let mut tick = |k: &'static str| *cov.entry(k).or_default() += 1;
        if has(spc_core::D_SHUFFLE) { tick("states with a tie shuffle"); }
        if has(spc_core::D_SAMPLE) { tick("states with a retarget sample"); }
        if fork.mons.iter().any(|m| m.fainted != 0) { tick("states with a faint"); }
        if fork.ended != 0 { tick("states ending the game"); }
        if fork.request == spc_core::REQ_SWITCH { tick("states ending in a switch request"); }
        if fork.request == spc_core::REQ_MOVE { tick("states completing the turn"); }
        if fd.iter().any(|d| d[0] == spc_core::D_CHANCE && d[1] == 1 && d[3] == 1) { tick("states with a critical hit"); }
        if fd.iter().any(|d| d[0] == spc_core::D_CHANCE && d[2] == 100 && d[3] == 0) { tick("states with a miss"); }
        if c.input.weather != 0 { tick("states with weather"); }
        if c.input.weather != 0 && fork.weather == 0 { tick("states where the weather ran out"); }
        if c.input.mons.iter().any(|m| m.status == spc_core::ST_BRN) { tick("states with a burn"); }
        if c.input.mons.iter().any(|m| m.item != spc_core::NOITEM) { tick("states with an item"); }
        if !d.is_empty() {
            bad += 1;
            for l in &d { *kinds.entry(l.split(':').next().unwrap().to_string()).or_default() += 1; }
            if shown < 6 { shown += 1; println!("state {}: {} diffs; first: {}", c.id, d.len(), d[0..d.len().min(3)].join(" | ")); }
        }
    }
    println!("states {ok} (skipped {skipped}), PRNG draws compared {ndraws}, mismatching states {bad}");
    for (k, v) in cov { println!("  coverage: {k}: {v}"); }
    for (k, v) in kinds { println!("  {k}: {v}"); }
    if bad > 0 { std::process::exit(1); }
}
