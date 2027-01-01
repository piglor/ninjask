//! A digest of everything a [`Batch`] player sees, to show that two builds
//! play the same games and report the same bytes:
//! `cargo run --release --example batch_digest -- <dex.json> <teams.txt> [GAMES] [N] [showdown|fast] [per-game-output]`.
//!
//! Plays GAMES seeded games in N slots with a seeded random policy over the
//! listed choices. Each game's hash covers every observation row (floats,
//! ids, legal choices, preview flag), every step result, and at the end the
//! log of each viewer, the turn, the winner and the generator's next draw.
//! The policy is seeded per game, so a game's hash depends neither on N nor
//! on the thread count. The optional last argument writes one line per
//! game, to find the first one that differs.

use std::io::Write;
use std::sync::Arc;

use ninjask::batch::{Batch, ACTION_WIDTH};
use ninjask::battle::log::Viewer;
use ninjask::encode::{FACTS_LEN, IDS_LEN, OBS_LEN, PLACES_LEN};
use ninjask::rng::{Rng, Seed};
use ninjask::Dex;

/// FNV-1a over 64 bits.
struct Hash(u64);

impl Hash {
    fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ x as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

struct Game {
    number: usize,
    hash: Hash,
    policy: Rng,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dex = Arc::new(Dex::from_json(&std::fs::read_to_string(&args[1]).unwrap()).unwrap());
    let text = std::fs::read_to_string(&args[2]).unwrap();
    let pool: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let games: usize = args.get(3).map_or(2000, |x| x.parse().unwrap());
    let n: usize = args.get(4).map_or(256, |x| x.parse().unwrap()).min(games);
    let showdown = args.get(5).is_none_or(|m| m == "showdown");

    let mut batch = Batch::new(dex, n);
    let mut results = vec![0u64; games];
    let mut started = 0;
    let (mut decisions, mut refused, mut turns) = (0u64, 0u64, 0u64);
    let start = |batch: &mut Batch, i: usize, g: usize| {
        let pair = [
            pool[(7 * g + g / pool.len()) % pool.len()],
            pool[(3 * g + 1) % pool.len()],
        ];
        let seed = if showdown {
            let key = (g as u128 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c835);
            Seed::Showdown(format!("sodium,{key:032x}"))
        } else {
            Seed::Fast(g as u64)
        };
        batch.reset_seeded(i, pair, &seed, None).unwrap();
        Game {
            number: g,
            hash: Hash(0xcbf2_9ce4_8422_2325),
            policy: Rng::new(1_000_003 + g as u64),
        }
    };
    let mut live: Vec<Option<Game>> = (0..n)
        .map(|i| {
            started += 1;
            Some(start(&mut batch, i, started - 1))
        })
        .collect();
    while live.iter().any(Option::is_some) {
        let o = batch.observe();
        let mut picks = Vec::with_capacity(o.preview.len());
        for k in 0..o.preview.len() {
            let (i, s) = (o.who[2 * k] as usize, o.who[2 * k + 1] as usize);
            let (from, to) = (o.offsets[k] as usize, o.offsets[k + 1] as usize);
            let game = live[i].as_mut().unwrap();
            game.hash.bytes(&[s as u8, o.preview[k]]);
            for x in &o.obs[k * OBS_LEN..(k + 1) * OBS_LEN] {
                game.hash.bytes(&x.to_le_bytes());
            }
            for x in &o.ids[k * IDS_LEN..(k + 1) * IDS_LEN] {
                game.hash.bytes(&x.to_le_bytes());
            }
            for x in &o.places[k * PLACES_LEN..(k + 1) * PLACES_LEN] {
                game.hash.bytes(&x.to_le_bytes());
            }
            for x in &o.facts[k * FACTS_LEN..(k + 1) * FACTS_LEN] {
                game.hash.bytes(&x.to_le_bytes());
            }
            for x in &o.actions[from * ACTION_WIDTH..to * ACTION_WIDTH] {
                game.hash.bytes(&x.to_le_bytes());
            }
            picks.push((i, s, game.policy.random((to - from) as u32) as usize));
        }
        decisions += picks.len() as u64;
        for (r, &(i, _, _)) in batch.step(&picks).unwrap().iter().zip(&picks) {
            refused += r.refused as u64;
            let game = live[i].as_mut().unwrap();
            game.hash.bytes(&[r.refused as u8, r.ended as u8]);
        }
        for (i, slot) in live.iter_mut().enumerate() {
            if slot.is_none() || !batch.done(i) {
                continue;
            }
            let mut game = slot.take().unwrap();
            let b = batch.battle(i).unwrap();
            for viewer in [Viewer::Omniscient, Viewer::Side(0), Viewer::Side(1)] {
                for line in b.log_lines(viewer, 0) {
                    game.hash.bytes(line.as_bytes());
                    game.hash.bytes(b"\n");
                }
            }
            let end = format!("{} {:?} {}", b.turn, b.winner, b.rng.clone().next_u32());
            game.hash.bytes(end.as_bytes());
            turns += b.turn as u64;
            results[game.number] = game.hash.0;
            if started < games {
                *slot = Some(start(&mut batch, i, started));
                started += 1;
            }
        }
    }
    if let Some(path) = args.get(6) {
        let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        for (g, h) in results.iter().enumerate() {
            writeln!(f, "{g} {h:016x}").unwrap();
        }
    }
    let mut all = Hash(0xcbf2_9ce4_8422_2325);
    for h in &results {
        all.bytes(&h.to_le_bytes());
    }
    println!(
        "games {games} turns {turns} decisions {decisions} refused {refused} digest {:016x}",
        all.0
    );
}
