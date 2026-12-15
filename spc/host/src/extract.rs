//! Battle (fork) <-> State (slice): extraction before the turn and the comparison after it.
use ninjask::kinds::*;
use ninjask::rng::Draw;
use ninjask::dex::types::Status;
use ninjask::state::*;
use ninjask::Battle;
use spc_core::*;

pub fn key_words(seed: &str) -> [u32; 8] {
    let hex = seed.strip_prefix("sodium,").unwrap();
    let mut b = [0u8; 32];
    for i in 0..32 {
        b[i] = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    }
    let mut w = [0u32; 8];
    for i in 0..8 {
        w[i] = u32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap());
    }
    w
}

pub fn extract(bt: &Battle, choices: &[(usize, i8); 4]) -> State {
    let mut s = State::default();
    for side in 0..2 {
        for slot in 0..2 {
            let m = &bt.sides[side].mons[slot];
            let x = &mut s.mons[side * 2 + slot];
            x.types = [m.types[0] as u32, m.types[1] as u32];
            x.level = m.level as u32;
            x.status = match m.status {
                Status::None => ST_NONE,
                Status::Brn => ST_BRN,
                _ => panic!("status outside the slice class"),
            };
            x.fainted = m.fainted as u32;
            for i in 0..6 {
                x.stats[i] = m.stats[i] as u32;
            }
            assert_eq!(m.stats[0], m.maxhp);
            x.hp = m.hp as u32;
            for i in 0..7 {
                x.boosts[i] = m.boosts[i] as i32;
            }
            x.speed = m.speed;
            x.ability = m.ability as u32;
            x.item = m.item.map_or(NOITEM, |i| i as u32);
            for i in 0..4 {
                x.moves[i] = m.moves[i].id as u32;
                x.pp[i] = m.moves[i].pp as u32;
            }
            s.choice_slot[side * 2 + slot] = choices[side * 2 + slot].0 as u32;
            s.choice_target[side * 2 + slot] = choices[side * 2 + slot].1 as u32;
        }
        s.left[side] = bt.sides[side].pokemon_left as u32;
        s.bench_alive[side] = bt.sides[side].mons.iter().enumerate().filter(|(i, m)| *i >= 2 && !m.fainted).count() as u32;
    }
    s.weather = match bt.field.weather {
        None => W_NONE,
        Some(Weather::Rain) => W_RAIN,
        Some(Weather::Sun) => W_SUN,
        Some(Weather::Sand) => W_SAND,
        Some(Weather::Snow) => panic!("snow outside the slice class"),
    };
    s.weather_turns = bt.field.weather_turns as u32;
    s.turn = bt.turn;
    s.key = key_words(&bt.rng.showdown_seed().unwrap());
    s.winner = -1;
    s.last_fainted_side = -1;
    s
}

/// The fork's draws as the slice records them.
pub fn fork_draws(draws: &[Draw]) -> Vec<[u32; 4]> {
    draws
        .iter()
        .map(|d| {
            let n = |s: &String| s.parse::<u32>().unwrap();
            match d.method.as_str() {
                "random" => [D_RANDOM, n(&d.args[0]), 0, n(&d.result[0])],
                "randomChance" => [D_CHANCE, n(&d.args[0]), n(&d.args[1]), (d.result[0] == "true") as u32],
                "sample" => [D_SAMPLE, n(&d.args[0]), 0, n(&d.result[0])],
                "shuffle" => {
                    let mut h = 0x811c_9dc5u32;
                    for r in &d.result {
                        h = (h ^ n(r)).wrapping_mul(0x0100_0193);
                    }
                    [D_SHUFFLE, n(&d.args[0]), n(&d.args[1]) << 8 | n(&d.args[2]), h]
                }
                m => panic!("unexpected draw method {m}"),
            }
        })
        .collect()
}

/// What the fork's battle holds after the turn, in the slice's terms (only the fields the slice owns).
pub fn after(bt: &Battle) -> State {
    let mut s = State::default();
    for side in 0..2 {
        for slot in 0..2 {
            let m = &bt.sides[side].mons[slot];
            let x = &mut s.mons[side * 2 + slot];
            x.status = match m.status {
                Status::None => ST_NONE,
                Status::Brn => ST_BRN,
                Status::Fnt => ST_FNT,
                other => panic!("status {other:?} after the turn"),
            };
            x.fainted = m.fainted as u32;
            x.hp = m.hp as u32;
            for i in 0..7 {
                x.boosts[i] = m.boosts[i] as i32;
            }
            x.speed = m.speed;
            for i in 0..4 {
                x.pp[i] = m.moves[i].pp as u32;
            }
        }
        s.left[side] = bt.sides[side].pokemon_left as u32;
    }
    s.weather = match bt.field.weather {
        None => W_NONE,
        Some(Weather::Rain) => W_RAIN,
        Some(Weather::Sun) => W_SUN,
        Some(Weather::Sand) => W_SAND,
        Some(Weather::Snow) => 9,
    };
    s.weather_turns = bt.field.weather_turns as u32;
    s.turn = bt.turn;
    s.key = key_words(&bt.rng.showdown_seed().unwrap());
    s.ended = bt.ended as u32;
    s.winner = match bt.winner {
        Some(w) => w as i32,
        None => -1,
    };
    s.request = match bt.request {
        RequestState::Move => REQ_MOVE,
        RequestState::Switch => REQ_SWITCH,
        RequestState::Ended => REQ_ENDED,
        _ => 99,
    };
    s
}

/// Compare the slice's final state with the fork's. Returns the differing field names.
pub fn diff(a: &State, f: &State, fork_draws: &[[u32; 4]]) -> Vec<String> {
    let mut d = vec![];
    let mut chk = |name: String, x: i64, y: i64| {
        if x != y {
            d.push(format!("{name}: slice {x} fork {y}"));
        }
    };
    for m in 0..4 {
        chk(format!("mon{m}.hp"), a.mons[m].hp as i64, f.mons[m].hp as i64);
        chk(format!("mon{m}.fainted"), a.mons[m].fainted as i64, f.mons[m].fainted as i64);
        chk(format!("mon{m}.status"), a.mons[m].status as i64, f.mons[m].status as i64);
        chk(format!("mon{m}.speed"), a.mons[m].speed as i64, f.mons[m].speed as i64);
        for i in 0..7 {
            chk(format!("mon{m}.boost{i}"), a.mons[m].boosts[i] as i64, f.mons[m].boosts[i] as i64);
        }
        for i in 0..4 {
            chk(format!("mon{m}.pp{i}"), a.mons[m].pp[i] as i64, f.mons[m].pp[i] as i64);
        }
    }
    for s in 0..2 {
        chk(format!("left{s}"), a.left[s] as i64, f.left[s] as i64);
    }
    chk("weather".into(), a.weather as i64, f.weather as i64);
    chk("weather_turns".into(), a.weather_turns as i64, f.weather_turns as i64);
    chk("turn".into(), a.turn as i64, f.turn as i64);
    chk("ended".into(), a.ended as i64, f.ended as i64);
    chk("winner".into(), a.winner as i64, f.winner as i64);
    chk("request".into(), a.request as i64, f.request as i64);
    if a.key != f.key {
        d.push("prng key".into());
    }
    let n = a.nd as usize;
    if n != fork_draws.len() {
        d.push(format!("draw count: slice {n} fork {}", fork_draws.len()));
    } else {
        for i in 0..n.min(MAXD) {
            if a.draws[i] != fork_draws[i] {
                d.push(format!("draw {i}: slice {:?} fork {:?}", a.draws[i], fork_draws[i]));
                break;
            }
        }
    }
    d
}
