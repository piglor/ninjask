use ninjask::battle::Team;
use ninjask::dex::team::parse_packed;
use ninjask::Dex;
use spc_host::sanitize::*;
use std::sync::Arc;
fn main() {
    let dex = Arc::new(Dex::from_json(&std::fs::read_to_string("../data/derived/format/gen9championsvgc2026regmc.json").unwrap()).unwrap());
    let teams: Vec<Team> = std::fs::read_to_string("../pools/vgcpastes-regmc.txt").unwrap().lines().filter(|l| !l.trim().is_empty())
        .map(|l| Team::new(&dex, &parse_packed(&dex, l).unwrap())).collect();
    let pl = pools(&dex);
    let id: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    let bt = build(&dex, &teams, &pl, id, (id % 3) as usize).unwrap();
    println!("req {:?} turn {} mid {} queue {} choice {:?} {:?}", bt.request, bt.turn, bt.mid_turn, bt.queue.len(), bt.sides[0].choice, bt.sides[1].choice);
    for s in 0..2 { println!("side {s} n_active {} mons {}", bt.sides[s].n_active, bt.sides[s].mons.len()); for m in &bt.sides[s].mons { println!("  {} active {} fainted {} hp {}", m.name, m.is_active, m.fainted, m.hp); } }
}
