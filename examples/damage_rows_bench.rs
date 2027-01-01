//! What the damage numbers of an observation cost (`ninjask::damage_rows`): N
//! battles, a random policy, finished battles restarted until GAMES games have
//! finished, and the time of one decision's observation.
//! `cargo run --release --example damage_rows_bench -- <dex.json> <teams.txt> [N] [GAMES] [fast|showdown] [TYPICAL.json] [digest [OUT]]`;
//! without TYPICAL.json the same games are played without the numbers. OUT.bin
//! gets the numbers of every decision and OUT.txt who stood on the field, for
//! `scripts/compare_damage_rows.py`. Set
//! RAYON_NUM_THREADS to vary the thread count.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::Arc;
use std::time::Instant;

use ninjask::batch::{Batch, BatchOptions};
use ninjask::rng::{Rng, Seed};
use ninjask::Dex;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dex = Arc::new(Dex::from_json(&std::fs::read_to_string(&args[1]).unwrap()).unwrap());
    let pool: Vec<String> = std::fs::read_to_string(&args[2])
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(String::from)
        .collect();
    let n: usize = args.get(3).and_then(|x| x.parse().ok()).unwrap_or(256);
    let games: usize = args.get(4).and_then(|x| x.parse().ok()).unwrap_or(10_000);
    let showdown = args.get(5).is_some_and(|m| m == "showdown");
    let options = BatchOptions {
        damage: args
            .get(6)
            .map(|path| serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()),
        ..Default::default()
    };
    let mut batch = Batch::with_options(dex, n, options).unwrap();
    let mut started = 0usize;
    // With an argument more: a digest of every damage number, to compare two builds.
    let digests = args.get(7).is_some();
    let (mut digest, mut rows) = (0u64, 0usize);
    let mut out = args.get(8).map(|path| {
        ["bin", "txt"].map(|end| BufWriter::new(File::create(format!("{path}.{end}")).unwrap()))
    });
    let start = |b: &mut Batch, i: usize, started: &mut usize| {
        let (a, c) = (
            &pool[(7 * *started) % pool.len()],
            &pool[(7 * *started + 3) % pool.len()],
        );
        if showdown {
            let seed = Seed::Showdown(format!(
                "sodium,{:032x}",
                (*started as u128 + 1) * 0x9e37_79b9_7f4a_7c15
            ));
            b.reset_seeded(i, [a, c], &seed, None).unwrap();
        } else {
            b.reset(i, [a, c], *started as u64).unwrap();
        }
        *started += 1;
    };
    for i in 0..n {
        start(&mut batch, i, &mut started);
    }
    let mut rng = Rng::new(1);
    let (mut finished, mut decisions) = (0usize, 0usize);
    let (mut t_obs, mut t_step, mut t_reset) = (0.0, 0.0, 0.0);
    let t0 = Instant::now();
    while finished < games {
        let t = Instant::now();
        let o = batch.observe();
        t_obs += t.elapsed().as_secs_f64();
        let m = o.offsets.len() - 1;
        if digests {
            for &x in &o.damage {
                digest =
                    (digest.rotate_left(5) ^ x as u32 as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
            }
            rows += o.damage.chunks_exact(5).filter(|row| row[0] != 0).count();
        }
        if let Some([numbers, text]) = &mut out {
            for x in &o.damage {
                numbers.write_all(&x.to_le_bytes()).unwrap();
            }
            for who in o.who.chunks_exact(2) {
                let (b, me) = (batch.battle(who[0] as usize).unwrap(), who[1] as usize);
                // The player's own two first, then the foe's.
                for side in [me, 1 - me] {
                    for m in b.sides[side].mons.iter().take(2) {
                        // Who the other player sees: a disguise is priced as what it shows.
                        let seen = match &m.illusion {
                            Some(shown) if side != me => shown,
                            _ => &b.dex.species(m.species).name,
                        };
                        let ability = &b.dex.ability(m.ability).id;
                        write!(text, "{seen},{ability},{}|", m.status.id()).unwrap();
                    }
                }
                let field = (b.field.weather, b.field.terrain);
                writeln!(text, "{:?},{:?}", field.0, field.1).unwrap();
            }
        }
        decisions += m;
        let picks: Vec<(usize, usize, usize)> = (0..m)
            .map(|k| {
                let count = (o.offsets[k + 1] - o.offsets[k]) as u32;
                (
                    o.who[2 * k] as usize,
                    o.who[2 * k + 1] as usize,
                    rng.random(count) as usize,
                )
            })
            .collect();
        let t = Instant::now();
        batch.step(&picks).unwrap();
        t_step += t.elapsed().as_secs_f64();
        let t = Instant::now();
        for i in 0..n {
            if batch.done(i) {
                finished += 1;
                start(&mut batch, i, &mut started);
            }
        }
        t_reset += t.elapsed().as_secs_f64();
    }
    let secs = t0.elapsed().as_secs_f64();
    println!(
        "threads {}: {finished} games, {decisions} decisions in {secs:.2}s: {:.0} games/s, {:.0} decisions/s (observe {:.0}%, step {:.0}%, reset {:.0}%)",
        rayon::current_num_threads(),
        finished as f64 / secs,
        decisions as f64 / secs,
        100.0 * t_obs / secs,
        100.0 * t_step / secs,
        100.0 * t_reset / secs
    );
    if digests {
        println!("{rows} rows, digest {digest:016x}");
    }
    let counts = batch.damage_counts();
    if counts.asked > 0 {
        println!(
            "observe {:.2} microseconds a decision; pairs of Pokémon a decision {:.2}, worked out anew {:.2}; moves {:.2}, battles started {:.2}",
            1e6 * t_obs / decisions as f64,
            counts.asked as f64 / decisions as f64,
            counts.worked_out as f64 / decisions as f64,
            counts.moves as f64 / decisions as f64,
            counts.started as f64 / decisions as f64
        );
    } else {
        println!(
            "observe {:.2} microseconds a decision",
            1e6 * t_obs / decisions as f64
        );
    }
}
