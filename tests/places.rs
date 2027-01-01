//! Where each Pokémon stands, as `Batch::observe` reports it, and the two
//! kinds of refusal of `Batch::step`, in games on Showdown seeds. The format
//! export and the generated teams are fixtures of the repository.

use std::sync::Arc;

use ninjask::batch::{Batch, Observation, ACTION_WIDTH};
use ninjask::encode::{
    facts, ids, ACTION_FIELDS, FACTS_LEN, FIELD_FACTS, IDS_LEN, MON_FACTS, MON_FLOATS, MON_IDS,
    OBS_LEN, PLACES_LEN, PLACE_FACTS, SIDE_FACTS, VOLATILES,
};
use ninjask::rng::{Rng, Seed};
use ninjask::state::RequestState;
use ninjask::tracker::Tracker;
use ninjask::Dex;

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/areneon")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn dex() -> Arc<Dex> {
    Arc::new(Dex::from_json(&fixture("dex-gen9championsvgc2026regmc-a2eddd7d.json")).unwrap())
}

fn teams() -> Vec<String> {
    fixture("teams.txt")
        .lines()
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

fn seed(k: u64) -> Seed {
    Seed::Showdown(format!(
        "sodium,{:032x}",
        0x9e37_79b9_7f4a_7c15u128 * (k as u128 + 1)
    ))
}

fn start(dex: &Arc<Dex>, teams: [&str; 2], k: u64) -> Batch {
    let mut batch = Batch::new(dex.clone(), 1);
    batch.reset_seeded(0, teams, &seed(k), None).unwrap();
    assert!(batch.battle(0).unwrap().rng.showdown_seed().is_some());
    batch
}

/// Submit both players' choices.
fn both(batch: &mut Batch, p1: &str, p2: &str) {
    for (how, _) in batch.choose(&[(0, 0, p1), (0, 1, p2)]).unwrap() {
        assert_eq!(how, ninjask::batch::Chosen::Accepted, "{p1} / {p2}");
    }
}

/// Decision `k`'s (place, team position) of row `i`, the player's own side
/// (0) or the foe's (1).
fn place(o: &Observation, k: usize, side: usize, i: usize) -> (i8, i8) {
    let at = k * PLACES_LEN + 2 * (6 * side + i);
    (o.places[at], o.places[at + 1])
}

fn rows(o: &Observation, k: usize, side: usize) -> Vec<(i8, i8)> {
    (0..6).map(|i| place(o, k, side, i)).collect()
}

const QUIET: [usize; 2] = [0, 1];

#[test]
fn sending_the_leads_to_the_other_places_changes_the_places_and_nothing_else() {
    let (dex, teams) = (dex(), teams());
    let pair = QUIET.map(|i| teams[i].as_str());
    let mut seen = Vec::new();
    for order in ["team 1234", "team 2134"] {
        let mut batch = start(&dex, pair, 3);
        let preview = batch.observe();
        assert!((0..2).all(|k| rows(&preview, k, 0).iter().all(|r| r.0 == 0)));
        assert!((0..2).all(|k| rows(&preview, k, 1).iter().all(|r| *r == (0, 0))));
        both(&mut batch, order, "team 1234");
        seen.push(batch.observe());
    }
    let (straight, swapped) = (&seen[0], &seen[1]);
    // Without the places the two positions look the same to both players.
    assert_eq!(straight.obs, swapped.obs);
    assert_eq!(straight.ids, swapped.ids);
    let bench = [(0, 3), (0, 4), (0, 0), (0, 0)];
    assert_eq!(
        rows(straight, 0, 0),
        [&[(-1, 1), (-2, 2)][..], &bench].concat()
    );
    assert_eq!(
        rows(swapped, 0, 0),
        [&[(-2, 2), (-1, 1)][..], &bench].concat()
    );
    // The foe sees who stands where, never a team position.
    let off = [(0, 0); 4];
    assert_eq!(rows(straight, 1, 1), [&[(1, 0), (2, 0)][..], &off].concat());
    assert_eq!(rows(swapped, 1, 1), [&[(2, 0), (1, 0)][..], &off].concat());
    assert_eq!(rows(straight, 1, 0), rows(swapped, 1, 0));
}

#[test]
fn ally_switch_swaps_the_two_places_for_both_players() {
    let (dex, teams) = (dex(), teams());
    let user = teams
        .iter()
        .find(|t| t.starts_with("Alakazam|") && t.contains("IcePunch,Encore,AllySwitch"))
        .unwrap();
    let mut batch = start(&dex, [user, &teams[0]], 5);
    both(&mut batch, "team 1234", "team 1234");
    let before = batch.observe();
    assert_eq!(rows(&before, 0, 0)[..2], [(-1, 1), (-2, 2)]);
    assert_eq!(rows(&before, 1, 1)[..2], [(1, 0), (2, 0)]);
    // Ally Switch and Rest at full HP against Reflect and Wish.
    both(&mut batch, "move 3, move 2", "move 1, move 1");
    let after = batch.observe();
    assert_eq!(rows(&after, 0, 0)[..2], [(-2, 2), (-1, 1)]);
    assert_eq!(rows(&after, 1, 1)[..2], [(2, 0), (1, 0)]);
    // The rows keep their Pokémon.
    for k in 0..2 {
        for m in 0..12 {
            let at = k * IDS_LEN + m * MON_IDS;
            assert_eq!(before.ids[at], after.ids[at]);
        }
    }
}

/// Play games with random legal choices and hand every observation, before
/// its choices are applied, to `check`.
fn play(batch: &mut Batch, policy: &mut Rng, mut check: impl FnMut(&Batch, &Observation)) {
    for _ in 0..600 {
        let o = batch.observe();
        let n = o.offsets.len() - 1;
        if n == 0 {
            return;
        }
        check(batch, &o);
        let picks: Vec<(usize, usize, usize)> = (0..n)
            .map(|k| {
                let count = o.offsets[k + 1] - o.offsets[k];
                let (i, s) = (o.who[2 * k] as usize, o.who[2 * k + 1] as usize);
                (i, s, policy.random(count) as usize)
            })
            .collect();
        batch.step(&picks).unwrap();
    }
}

#[test]
fn the_places_are_the_numbers_of_the_choices_and_of_the_battle() {
    let (dex, teams) = (dex(), teams());
    // An Illusion is shown as another Pokémon, rightly; leave it out here.
    let teams: Vec<&String> = teams.iter().filter(|t| !t.contains("|Illusion|")).collect();
    let (mut moves, mut switches, mut foes) = (0, 0, 0);
    for g in 0..16 {
        let pair = [
            teams[(5 * g) % teams.len()],
            teams[(5 * g + 2) % teams.len()],
        ];
        let mut batch = start(&dex, pair.map(String::as_str), g as u64);
        play(&mut batch, &mut Rng::new(g as u64), |batch, o| {
            let battle = batch.battle(0).unwrap();
            for k in 0..o.offsets.len() - 1 {
                let s = o.who[2 * k + 1] as usize;
                let id = |side: usize, i: usize, f: usize| {
                    o.ids[k * IDS_LEN + (6 * side + i) * MON_IDS + f]
                };
                let active = |side: usize, i: usize| {
                    o.obs[k * OBS_LEN + side * (6 * MON_FLOATS + 6) + i * MON_FLOATS + 3] == 1.0
                };
                let (own, foe) = (rows(o, k, 0), rows(o, k, 1));
                for i in 0..6 {
                    assert_eq!(own[i].0 != 0, active(0, i));
                    assert_eq!(foe[i].0 != 0, active(1, i));
                    if own[i].1 > 0 {
                        let m = &battle.sides[s].mons[own[i].1 as usize - 1];
                        assert_eq!(id(0, i, 0), m.base_species as i16 + 1);
                    }
                    if own[i].0 != 0 {
                        assert_eq!(own[i].0, -own[i].1);
                    }
                    if foe[i].0 != 0 {
                        foes += 1;
                        let m = &battle.sides[1 - s].mons[foe[i].0 as usize - 1];
                        assert!(m.is_active && !m.fainted);
                        assert!([m.species, m.base_species].contains(&(id(1, i, 0) as u16 - 1)));
                    }
                }
                let on_field = |rows: &[(i8, i8)], p: i8| rows.iter().filter(|r| r.0 == p).count();
                if battle.request != RequestState::TeamPreview {
                    for slot in 0..2i8 {
                        let alive = |s: usize| !battle.sides[s].mons[slot as usize].fainted;
                        assert_eq!(on_field(&own, -slot - 1), alive(s) as usize);
                        assert_eq!(on_field(&foe, slot + 1), alive(1 - s) as usize);
                    }
                }
                if o.preview[k] == 1 {
                    continue;
                }
                for a in o.offsets[k]..o.offsets[k + 1] {
                    let at = a as usize * ACTION_WIDTH;
                    for slot in 0..2 {
                        let part = &o.actions[at + slot * ACTION_FIELDS..][..ACTION_FIELDS];
                        match part[0] {
                            1 => {
                                moves += 1;
                                let i = own
                                    .iter()
                                    .position(|r| r.0 == -(slot as i8) - 1)
                                    .expect("a Pokémon moves from its place");
                                let m = &battle.sides[s].mons[slot];
                                let known = m.moves[part[1] as usize - 1].id as i16 + 1;
                                assert_eq!(id(0, i, 2 + part[1] as usize), known);
                            }
                            2 => {
                                switches += 1;
                                assert_eq!(own.iter().filter(|r| r.1 == part[1]).count(), 1);
                            }
                            _ => {}
                        }
                    }
                }
            }
        });
    }
    assert!(moves > 1000 && switches > 1000 && foes > 200);
}

#[test]
fn step_reports_a_choice_refused_for_something_hidden_and_keeps_the_decision() {
    let (dex, teams) = (dex(), teams());
    // Every Pokémon of the second team traps its foes, which the request hides.
    let trapper = teams[QUIET[1]]
        .split(']')
        .map(|set| {
            let mut f: Vec<&str> = set.split('|').collect();
            f[3] = "ShadowTag";
            f.join("|")
        })
        .collect::<Vec<_>>()
        .join("]");
    let mut batch = start(&dex, [&teams[QUIET[0]], &trapper], 9);
    both(&mut batch, "team 1234", "team 1234");
    let o = batch.observe();
    let offered = |o: &Observation| -> Vec<usize> {
        (o.offsets[0]..o.offsets[1])
            .filter(|&a| o.actions[a as usize * ACTION_WIDTH + ACTION_FIELDS] == 2)
            .map(|a| (a - o.offsets[0]) as usize)
            .collect()
    };
    let switch = offered(&o)[0];
    let r = batch.step(&[(0, 0, switch)]).unwrap()[0];
    assert!(r.refused && !r.invalid && !r.ended);
    assert!(batch.pending().contains(&(0, 0)));
    // What the refusal revealed: the second Pokémon is offered no switch now.
    let again = batch.observe();
    assert!(offered(&again).is_empty());
    let r = batch.step(&[(0, 0, 0)]).unwrap()[0];
    assert!(!r.refused && !r.invalid && !r.ended);
    assert!(!batch.pending().contains(&(0, 0)));
}

/// A player's facts after `lines`, for the first player.
fn facts_after(lines: &[&str]) -> Vec<i16> {
    let mut t = Tracker::new(dex(), 0);
    for l in lines {
        t.feed(l);
    }
    let mut out = Vec::new();
    facts(&t, &mut out);
    assert_eq!(out.len(), FACTS_LEN);
    ids(&t, &mut Vec::new());
    out
}

#[test]
fn the_facts_hold_effects_by_place_and_how_long_things_have_lasted() {
    let start = [
        "|switch|p1a: Snorlax|Snorlax, L50, M|100/100",
        "|switch|p1b: Pelipper|Pelipper, L50, F|100/100",
        "|switch|p2a: Umbreon|Umbreon, L50, M|100/100",
        "|switch|p2b: Clefable|Clefable, L50, F|100/100",
        "|turn|1",
        "|-weather|RainDance",
        "|-sidestart|p2: Player 2|move: Tailwind",
        "|-start|p2b: Clefable|confusion",
        "|-start|p1a: Snorlax|perish3",
        "|move|p2a: Umbreon|Snarl|p1a: Snorlax",
        "|upkeep",
        "|turn|2",
    ];
    let side = 6 * MON_FACTS + 2 * PLACE_FACTS + SIDE_FACTS;
    let place = |s: usize, p: usize| s * side + 6 * MON_FACTS + p * PLACE_FACTS;
    let confusion = 25 + VOLATILES.iter().position(|v| *v == "confusion").unwrap();
    let f = facts_after(&start);
    // Rows: level and gender, a move seen used once, PP unknown.
    assert_eq!(f[..2], [50, 1]);
    assert_eq!(f[MON_FACTS..MON_FACTS + 2], [50, 2]);
    assert_eq!(f[side + 8..side + 16], [-1, -1, -1, -1, 1, 0, 0, 0]);
    // Places: row, last move, turns since it came in, effects.
    assert_eq!([0, 1].map(|p| f[place(0, p)]), [1, 2]);
    assert_eq!([0, 1].map(|p| f[place(1, p)]), [1, 2]);
    assert!(f[place(1, 0) + 1] > 0 && f[place(1, 1) + 1] == 0);
    assert_eq!(f[place(1, 1) + 6], 3);
    assert_eq!(f[place(1, 1) + confusion], 2);
    assert_eq!(f[place(1, 0) + confusion], 0);
    assert_eq!(f[place(0, 0) + 21], 4);
    assert!((0..2).all(|s| (0..2).all(|p| f[place(s, p) + 24] == 0)));
    // Tailwind of the foe's side, and the field: turn, rain.
    let conditions = place(1, 2);
    assert_eq!((f[conditions], f[place(0, 2)]), (2, 0));
    let field = FACTS_LEN - FIELD_FACTS;
    assert_eq!(f[field..field + 4], [2, 0, 2, 0]);
    // A Pokémon that came in last turn can still use Fake Out; an unknown effect is counted.
    let mut later = start.to_vec();
    later.extend([
        "|switch|p2b: Gengar|Gengar, L50, M|100/100",
        "|-start|p2b: Gengar|Something New",
        "|upkeep",
        "|turn|3",
    ]);
    let f = facts_after(&later);
    assert_eq!((f[place(1, 1)], f[place(1, 1) + 6]), (3, 2));
    assert_eq!(f[place(1, 1) + confusion], 0);
    assert_eq!(f[place(1, 1) + 24], 1);
}
