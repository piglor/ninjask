//! The HP of a Pokémon changes the damage of a hit only through what `ninjask::damage_rows` says it does: the damage numbers of an
//! observation are kept for every HP otherwise. Every ability, item and move of the Regulation M-D export is tried at the thresholds.
//! Needs the format export (`common`); skipped without it.

mod common;

use std::collections::BTreeSet;
use std::sync::Arc;

use ninjask::damage_rows::{ability_asks_hp, item_asks_hp, move_asks_hp};
use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::{json, Value};

const MOVES: [&str; 6] = [
    "flamethrower",
    "surf",
    "extremespeed",
    "earthquake",
    "fling",
    "knockoff",
];

struct Asker {
    prober: Prober,
    /// Answers with a number.
    numbers: usize,
}

impl Asker {
    fn register(&mut self, id: u32, species: &str, ability: &str, item: &str) {
        let set: SetSpec = serde_json::from_value(json!({
            "species": species, "item": item, "ability": ability, "moves": ["protect"],
            "nature": "hardy", "points": [0, 0, 0, 0, 0, 0], "level": 50,
        }))
        .unwrap();
        self.prober.register_set(id, &set).expect("the set");
    }

    /// The answer to set 0 and set 1 hitting each other with `hp` for set 0, its HP and counts of knock-outs aside.
    fn hit(&mut self, attacks: bool, mv: &str, hp: Option<u32>) -> (Value, u64) {
        let fighter = |set: u32, hp: Option<u32>| {
            json!({"set": set, "boosts": {"atk": 0, "def": 0, "spa": 0, "spd": 0, "spe": 0},
                   "status": null, "hp": hp, "mega": false})
        };
        let (own, other) = (fighter(0, hp), fighter(1, None));
        let (attacker, defender) = if attacks { (own, other) } else { (other, own) };
        let side = json!({"aurora_veil": false, "light_screen": false, "reflect": false, "tailwind": false});
        let query: Query = serde_json::from_value(json!({
            "kind": "damage", "attacker": attacker, "defender": defender, "move": mv, "hit_steps": true,
            "state": {"weather": null, "terrain": null, "trick_room": false, "sides": [side, side]},
        }))
        .unwrap();
        let mut answer = serde_json::to_value(self.prober.answer(&query)).unwrap();
        let mut max = 0;
        if let Some(damage) = answer.get_mut("answer").and_then(Value::as_object_mut) {
            damage.remove("ko").expect("the count");
            let now = damage.remove("hp_current").expect("the HP").as_u64();
            max = damage["hp_max"].as_u64().unwrap();
            self.numbers += 1;
            if !attacks {
                assert_eq!(now, Some(hp.map_or(max, u64::from)), "{mv}: the HP moved");
            }
        }
        (answer, max)
    }

    /// Whether the HP of set 0 changes the answer, as attacker or as target.
    fn hp_matters(&mut self, mv: &str, max: u32) -> bool {
        let points = [1, max / 4, max / 3, max / 2, max / 2 + 1, max - 1];
        [true, false].into_iter().any(|attacks| {
            let (full, _) = self.hit(attacks, mv, None);
            points
                .iter()
                .any(|&hp| self.hit(attacks, mv, Some(hp)).0 != full)
        })
    }
}

#[test]
fn only_what_asks_for_the_hp_changes_the_damage_with_it() {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        return;
    };
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let mut p = Asker {
        prober: Prober::new(dex.clone()),
        numbers: 0,
    };
    let none = "No Ability";
    p.register(0, "Garchomp", none, "");
    p.register(1, "Garchomp", none, "");
    let max = p.hit(false, "surf", None).1 as u32;
    assert!(max > 100);

    let mut found = BTreeSet::new();
    let mut wrong = Vec::new();
    let mut check = |p: &mut Asker, name: &str, moves: &[&str], asks: bool| {
        for mv in moves {
            if p.hp_matters(mv, max) {
                found.insert(name.to_string());
                if !asks {
                    wrong.push(format!("{name}, {mv}"));
                }
            }
        }
    };
    for foe in [none, "Multiscale", "Blaze"] {
        p.register(1, "Garchomp", foe, "");
        for (i, ability) in dex.abilities.iter().enumerate() {
            p.register(0, "Garchomp", &ability.name, "");
            check(&mut p, &ability.name, &MOVES, ability_asks_hp(&dex, i as _));
        }
    }
    p.register(1, "Garchomp", none, "");
    for (i, item) in dex.items.iter().enumerate() {
        // A berry that is eaten moves the HP itself, which `hit` takes for a fault.
        if !item_asks_hp(&dex, i as _) {
            p.register(0, "Garchomp", none, &item.name);
            check(&mut p, &item.name, &MOVES, false);
        }
    }
    p.register(0, "Garchomp", none, "");
    for (i, mv) in dex.moves.iter().enumerate() {
        check(&mut p, &mv.id, &[&mv.id], move_asks_hp(&dex, i as _));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(p.numbers > 10_000, "{} numbers", p.numbers);
    // The check finds what does.
    for name in ["Multiscale", "Blaze", "Torrent"] {
        assert!(found.contains(name), "{name} in {found:?}");
    }
    assert!(found.len() > 4, "no move in {found:?}");
}
