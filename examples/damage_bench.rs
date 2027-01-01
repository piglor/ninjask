//! What one damage question costs, on one thread:
//! `cargo run --release --example damage_bench -- <dex.json> <teams.txt> [QUESTIONS]`.
//!
//! - `declared`: the declared-state layer ([`Prober::answer`]), which builds
//!   the asked state on a copy of a started battle and runs the move step;
//!   the same questions twice, the second time with every start kept;
//! - `in the battle`: [`Battle::calc`] for each move of each active Pokémon
//!   on each foe, in random games as they stand;
//! - `a copy of a battle`: the part of `declared` that is only copying.

use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use ninjask::battle::{Battle, Team};
use ninjask::declared::{Combatant, FieldState, Prober, Query, SetSpec, SideState, Stages};
use ninjask::dex::team::{parse_packed, MonSet};
use ninjask::dex::types::Category;
use ninjask::rng::Rng;
use ninjask::state::RequestState;
use ninjask::Dex;

fn spec(dex: &Dex, m: &MonSet) -> SetSpec {
    SetSpec {
        species: dex.species(m.species).name.clone(),
        item: m
            .item
            .map_or_else(String::new, |i| dex.item(i).name.clone()),
        ability: dex.ability(m.ability).name.clone(),
        moves: m.moves.iter().map(|&x| dex.mv(x).id.clone()).collect(),
        nature: m.nature.clone(),
        gender: m.gender.clone(),
        points: m.points,
        level: Some(m.level),
    }
}

fn combatant(set: usize, rng: &mut Rng) -> Combatant {
    let mut stage = || [0, 0, 0, 1, -1][rng.random(5) as usize];
    Combatant {
        set: set as u32,
        boosts: Stages {
            atk: stage(),
            def: stage(),
            spa: stage(),
            spd: stage(),
            spe: 0,
        },
        status: None,
        hp: None,
        mega: false,
        ability: None,
    }
}

fn report(what: &str, count: usize, started: Instant) {
    let micros = started.elapsed().as_secs_f64() * 1e6 / count.max(1) as f64;
    println!("{what}: {micros:.2} microseconds each ({count})");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dex = Arc::new(Dex::from_json(&std::fs::read_to_string(&args[1]).unwrap()).unwrap());
    let text = std::fs::read_to_string(&args[2]).unwrap();
    let count: usize = args.get(3).map_or(50_000, |x| x.parse().unwrap());
    let teams: Vec<Vec<MonSet>> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| parse_packed(&dex, l).unwrap())
        .collect();
    let sets: Vec<&MonSet> = teams.iter().flatten().collect();

    let mut prober = Prober::new(dex.clone());
    for (i, set) in sets.iter().enumerate() {
        prober.register_set(i as u32, &spec(&dex, set)).unwrap();
    }
    let mut rng = Rng::new(5);
    // 200 pairs of sets, asked about again and again as a game does.
    let pairs: Vec<(usize, usize)> = (0..200)
        .map(|_| {
            let mut set = || rng.random(sets.len() as u32) as usize;
            (set(), set())
        })
        .collect();
    let side = SideState {
        aurora_veil: false,
        light_screen: false,
        reflect: false,
        tailwind: false,
    };
    let questions: Vec<Query> = (0..count)
        .filter_map(|k| {
            let (a, d) = pairs[k % pairs.len()];
            let attacks: Vec<_> = sets[a]
                .moves
                .iter()
                .filter(|&&m| dex.mv(m).category != Category::Status)
                .collect();
            if attacks.is_empty() {
                return None;
            }
            let mv = *attacks[rng.random(attacks.len() as u32) as usize];
            Some(Query::Damage {
                attacker: combatant(a, &mut rng),
                defender: combatant(d, &mut rng),
                move_id: dex.mv(mv).id.clone(),
                state: FieldState {
                    weather: None,
                    terrain: None,
                    trick_room: false,
                    sides: [side; 2],
                },
                hit_steps: true,
            })
        })
        .collect();
    for pass in ["first pass", "starts kept"] {
        let started = Instant::now();
        for question in &questions {
            black_box(prober.answer(question));
        }
        report(&format!("declared, {pass}"), questions.len(), started);
    }
    println!(
        "answered {}, started {}",
        prober.counts.answered, prober.counts.started
    );

    let prepared: Vec<Team> = teams.iter().map(|t| Team::new(&dex, t)).collect();
    let (mut asked, mut spent) = (0usize, std::time::Duration::ZERO);
    let mut kept: Vec<Battle> = Vec::new();
    let mut game = 0;
    while asked < count {
        let pair = [
            &prepared[game % prepared.len()],
            &prepared[(3 * game + 1) % prepared.len()],
        ];
        let mut b = Battle::from_teams(dex.clone(), pair, ["p1", "p2"], game as u64);
        b.log_enabled = false;
        game += 1;
        for s in 0..2 {
            b.choose(s, "default").unwrap();
        }
        while !b.ended && b.turn < 100 {
            if b.request == RequestState::Move {
                let active = b.all_active();
                let started = Instant::now();
                for &user in active.iter() {
                    for slot in 0..b.mon(user).moves.len() {
                        let id = b.mon(user).moves[slot].id;
                        if dex.mv(id).category == Category::Status {
                            continue;
                        }
                        for &foe in active.iter().filter(|foe| foe.0 != user.0) {
                            black_box(b.calc(user, id, foe));
                            asked += 1;
                        }
                    }
                }
                spent += started.elapsed();
                if kept.len() < 200 {
                    kept.push(b.clone());
                }
            }
            for s in 0..2 {
                if b.side_needs_choice(s) {
                    let choice = b.sample_joint_choice(s, &mut rng);
                    b.choose_listed(s, &choice).unwrap();
                }
            }
        }
    }
    report("in the battle", asked, Instant::now() - spent);
    let started = Instant::now();
    for k in 0..count {
        black_box(kept[k % kept.len()].clone());
    }
    report("a copy of a battle", count, started);
}
