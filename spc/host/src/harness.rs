//! One test case = a state of the slice class, the fork's own result for its turn, and the fork's PRNG draws.
use crate::{extract::*, sanitize::*};
use ninjask::battle::Team;
use ninjask::dex::team::parse_packed;
use ninjask::Dex;
use spc_core::State;
use std::sync::Arc;

pub struct World {
    pub dex: Arc<Dex>,
    pub teams: Vec<Team>,
    pub pools: Pools,
}
pub struct Case {
    pub id: u64,
    pub input: State,
    pub fork: State,
    pub fork_draws: Vec<[u32; 4]>,
    pub log: Vec<String>,
}

pub fn load() -> World {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dex = Arc::new(Dex::from_json(&std::fs::read_to_string(root.join("data/derived/format/gen9championsvgc2026regmc.json")).unwrap()).unwrap());
    let teams: Vec<Team> = std::fs::read_to_string(root.join("pools/vgcpastes-regmc.txt")).unwrap().lines().filter(|l| !l.trim().is_empty())
        .map(|l| Team::new(&dex, &parse_packed(&dex, l).unwrap())).collect();
    let pools = pools(&dex);
    World { dex, teams, pools }
}

/// `want_log` keeps the fork's log of the turn (slower).
pub fn case(w: &World, id: u64, want_log: bool) -> Option<Case> {
    let mut bt = build(&w.dex, &w.teams, &w.pools, id, (id % 3) as usize)?;
    let mut x = Xs(id * 77 + 5);
    let mut ch = [(0usize, 0i8); 4];
    for m in 0..4 {
        ch[m] = (x.below(4), 1 + x.below(2) as i8);
    }
    let input = extract(&bt, &ch);
    let n0 = bt.log.len();
    bt.rng.record_draws();
    bt.log_enabled = want_log;
    for s in 0..2 {
        let c: Vec<_> = (0..2).map(|k| ninjask::state::SlotChoice::Move { slot: ch[s * 2 + k].0, target: ch[s * 2 + k].1, mega: false }).collect();
        bt.choose_structured(s, c);
    }
    let fork = after(&bt);
    let fork_draws = fork_draws(&bt.rng.take_draws());
    let log = if want_log { bt.log_lines(ninjask::battle::log::Viewer::Omniscient, n0) } else { vec![] };
    Some(Case { id, input, fork, fork_draws, log })
}
