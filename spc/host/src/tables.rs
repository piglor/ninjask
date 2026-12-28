//! Flat tables for the slice, built from the fork's `Dex` (itself built from the pinned Showdown export).
use ninjask::dex::events::{Event, Role};
use ninjask::dex::types::*;
use ninjask::kinds::*;
use ninjask::Dex;
use spc_core::*;

pub struct TablesOwned {
    pub n_types: usize,
    pub chart: Vec<i32>,
    pub immune: Vec<u32>,
    pub sand_immune: Vec<u32>,
    pub moves: Vec<MoveRec>,
    pub abilities: Vec<EffRec>,
    pub items: Vec<EffRec>,
    pub p: Params,
}

impl TablesOwned {
    pub fn as_tables(&self) -> Tables<'_> {
        Tables {
            n_types: self.n_types,
            chart: &self.chart,
            immune: &self.immune,
            sand_immune: &self.sand_immune,
            moves: &self.moves,
            abilities: &self.abilities,
            items: &self.items,
            p: self.p,
        }
    }
}

fn prio_table(h: &ninjask::dex::events::EventHandlers) -> [i32; NEV * NROLE] {
    let mut t = [NONE; NEV * NROLE];
    for (e, ev) in Event::ALL.into_iter().enumerate() {
        for (r, role) in Role::ALL.into_iter().enumerate() {
            if let Some(p) = h.priority(ev, role) {
                t[e * NROLE + r] = p;
            }
        }
    }
    t
}

pub fn build(dex: &Dex) -> TablesOwned {
    let n = dex.type_names.len();
    let mut chart = vec![0i32; n * n];
    let mut immune = vec![0u32; n * n];
    for a in 0..n {
        for d in 0..n {
            chart[a * n + d] = dex.effectiveness_exp(a as TypeId, d as TypeId);
            immune[a * n + d] = dex.is_immune(a as TypeId, d as TypeId) as u32;
        }
    }
    let sand_immune: Vec<u32> = (0..n).map(|t| dex.type_immune_to_effect(t as TypeId, "sandstorm") as u32).collect();
    let moves = dex
        .moves
        .iter()
        .map(|m| MoveRec {
            bp: m.base_power as u32,
            ty: m.type_ as u32,
            cat: match m.category {
                Category::Physical => CAT_PHYSICAL,
                Category::Special => CAT_SPECIAL,
                Category::Status => 0,
            },
            accuracy: m.accuracy.map_or(0, |a| a as u32),
            priority: m.priority as i32,
            crit_ratio: m.crit_ratio as u32,
        })
        .collect();
    let abilities = (0..dex.abilities.len())
        .map(|i| {
            let code = match dex.ability_kind[i] {
                AbilityKind::Technician => AB_TECHNICIAN,
                AbilityKind::Adaptability => AB_ADAPTABILITY,
                AbilityKind::ThickFat => AB_THICKFAT,
                _ => AB_NONE,
            };
            EffRec { code, arg: 0, prio: prio_table(&dex.ability_handlers[i]) }
        })
        .collect();
    let items = (0..dex.items.len())
        .map(|i| {
            let (code, arg) = match dex.item_kind[i] {
                ItemKind::LifeOrb => (IT_LIFEORB, 0),
                ItemKind::Leftovers => (IT_LEFTOVERS, 0),
                ItemKind::TypeBoost(t) => (IT_TYPEBOOST, t as u32),
                ItemKind::CategoryBoost(c) => (
                    IT_CATBOOST,
                    match c {
                        Category::Physical => CAT_PHYSICAL,
                        Category::Special => CAT_SPECIAL,
                        Category::Status => 0,
                    },
                ),
                _ => (IT_NONE, 0),
            };
            EffRec { code, arg, prio: prio_table(&dex.item_handlers[i]) }
        })
        .collect();
    let ty = |n: &str| dex.type_id(n).expect("type") as u32;
    let ord = |id: &str, field: &str, default: f64| dex.cond_num(id, field).unwrap_or(default) as u32;
    let ow = [ord("raindance", "onFieldResidualOrder", 1.0), ord("sunnyday", "onFieldResidualOrder", 1.0), ord("sandstorm", "onFieldResidualOrder", 1.0)];
    assert!(ow[0] == ow[1] && ow[1] == ow[2], "weather residual orders differ: the slice reads one");
    let p = Params {
        ty_flying: ty("Flying"),
        ty_ground: ty("Ground"),
        ty_fire: ty("Fire"),
        ty_water: ty("Water"),
        ty_ice: ty("Ice"),
        ty_rock: ty("Rock"),
        ev_base_power: Event::BasePower as u32,
        ev_modify_accuracy: Event::ModifyAccuracy as u32,
        ev_modify_atk: Event::ModifyAtk as u32,
        ev_modify_spa: Event::ModifySpA as u32,
        ev_modify_def: Event::ModifyDef as u32,
        ev_modify_spd: Event::ModifySpD as u32,
        ev_modify_boost: Event::ModifyBoost as u32,
        ev_modify_damage: Event::ModifyDamage as u32,
        ev_damage: Event::Damage as u32,
        role_own: Role::Own as u32,
        role_source: Role::Source as u32,
        role_ally: Role::Ally as u32,
        role_foe: Role::Foe as u32,
        role_any: Role::Any as u32,
        ord_brn: ord("brn", "onResidualOrder", 10.0),
        ord_weather: ow[0],
        // The fork writes Leftovers' handler as the literals (5, 4) in `mon_residual_handlers` (Showdown's items.ts
        // onResidualOrder 5, onResidualSubOrder 4): a rule constant in the fork's code, not in its dex.
        ord_leftovers: 5,
        sub_leftovers: 4,
    };
    TablesOwned { n_types: n, chart, immune, sand_immune, moves, abilities, items, p }
}
