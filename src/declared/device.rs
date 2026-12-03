//! Device tables and query packing for the declared `damage` query (SP-Q spike, M0).
//!
//! The pure function the GPU runs is [`super::device_core::answer`]; this module is its host side: it builds the flat
//! tables from the registered sets and the pinned Showdown export, packs a [`Query`] into a fixed-size record, and turns a
//! record's answer back into the same [`Outcome`] the layer returns (so a result's serialised bytes can be compared).
//!
//! **What is pure** is decided here, once per set and per move, from data and from the dex's own handler tables: a set is
//! pure when its ability's kind is one of the reviewed variants that cannot touch a damage number, its item's kind is one of
//! the plain or the base-power-boost variants, and the dex's event tables give neither of them a handler for an event the
//! pure path does not model (`RELEVANT`). A move is pure when it is a plain damaging move with no callbacks, no multi-hit,
//! no fixed damage and a target type the layer models. Everything else is an abstention the caller sends to
//! the CPU layer; the answer of a pure query is held byte-equal to the CPU layer's by `tests/declared_device.rs`.

use crate::battle::build_mon;
use crate::dex::events::{Event, Role};
use crate::dex::types::*;
use crate::dex::Dex;
use crate::kinds::{AbilityKind, ItemKind, MoveKind};
use crate::state::{Terrain, Weather};

use super::device_core::*;
use super::outcome::{Answer, CritChance, Ko, Outcome, Reason};
use super::spec::Query as Q;
use super::Prober;

/// The events whose handlers change a damage number through a sorted handler list (a base power, an attack or defence
/// stat, a stage, the final damage chain): an ability or item with a handler for one is not on the pure path unless it is a
/// modelled boost (the item boosts, for `BasePower` alone). The other events an entity may handle (`TryHit`, `Immunity`,
/// `ModifyMove`, `SetStatus`, `Damage`, ...) stop or change a move without a number of their own; whether an entity with one
/// is pure is left to the admission run, which exercises every pure move against it in both roles.
const RELEVANT: [Event; 7] = [
    Event::BasePower,
    Event::ModifyAtk,
    Event::ModifySpA,
    Event::ModifyDef,
    Event::ModifySpD,
    Event::ModifyDamage,
    Event::ModifyBoost,
];

/// The events a damage query's path sorts handlers for (bit `i` of the set row's event masks is `PATH_EVENTS[i]`).
pub const PATH_EVENTS: [Event; 11] = [
    Event::BasePower,
    Event::Immunity,
    Event::ModifyAtk,
    Event::ModifyBoost,
    Event::ModifyDamage,
    Event::ModifyDef,
    Event::ModifyMove,
    Event::ModifySpA,
    Event::ModifySpD,
    Event::TryHit,
    Event::TryMove,
];

fn event_mask(h: &crate::dex::events::EventHandlers) -> u32 {
    PATH_EVENTS
        .iter()
        .enumerate()
        .fold(0, |m, (i, &e)| m | ((h.has_event(e) as u32) << i))
}

/// Entities (engine ids) the corpus admitted for the pure path: an ability or an item is on the pure path only when its dex
/// event tables hold no handler the path does not model AND (when an admission is set) it is on these lists. The lists come
/// from an empirical admission run (`spq-host`: the pure path against the CPU layer over a corpus, greedy removal of the
/// entities the differences implicate, a floor on exercising queries); without an admission every event-clean entity is a
/// candidate (the admission run's starting point).
#[derive(Clone, Debug, Default)]
pub struct Admission {
    pub abilities: std::collections::HashSet<String>,
    pub items: std::collections::HashSet<String>,
}

/// The flat device tables for a prober's registered sets.
pub struct Tables {
    pub header: [u32; HEADER_WORDS],
    pub sets: Vec<SetRow>,
    pub moves: Vec<MoveRow>,
    pub chart: Vec<u8>,
}

impl Tables {
    pub fn view(&self) -> super::device_core::Tables<'_> {
        super::device_core::Tables {
            header: &self.header,
            sets: &self.sets,
            moves: &self.moves,
            chart: &self.chart,
        }
    }
}

/// The row fields of an ability the device models (the steps the CPU layer's `modify_attack`, `modify_defense`,
/// `run_base_power`, `modify_damage_chain`, `stab_modifier` and the immunity step apply for it). `false`: the ability is not
/// modelled (it is pure only when the dex's event tables give it no numeric handler). The ratios are the engine's own, copied
/// from those functions; the admission run holds each equal to the CPU layer.
fn ability_fields(dex: &Dex, id: AbilityId, row: &mut SetRow) -> bool {
    use AbilityKind::*;
    let ty = |name: &str| dex.type_id(name).map_or(0u32, |t| t as u32);
    let bit = |names: &[&str]| names.iter().fold(0u32, |m, n| m | 1u32 << ty(n));
    let kind = dex.ability_kind[id as usize];
    let prio = dex.ability_handlers[id as usize]
        .priority(Event::BasePower, Role::Own)
        .unwrap_or(0) as u32;
    match kind {
        Pinch(t) => (row[S_ATK_KIND], row[S_ATK_ARG], row[S_ATK_NUM], row[S_ATK_DEN]) = (AK_PINCH, t as u32, 3, 2),
        HugePower => (row[S_ATK_KIND], row[S_ATK_NUM], row[S_ATK_DEN]) = (AK_PHYSICAL, 2, 1),
        FireMane => (row[S_ATK_KIND], row[S_ATK_ARG], row[S_ATK_NUM], row[S_ATK_DEN]) = (AK_TYPE, ty("Fire"), 3, 2),
        WaterBubble => {
            (row[S_ATK_KIND], row[S_ATK_ARG], row[S_ATK_NUM], row[S_ATK_DEN]) = (AK_TYPE, ty("Water"), 2, 1);
            (row[S_DATK_MASK], row[S_DATK_NUM], row[S_DATK_DEN]) = (bit(&["Fire"]), 1, 2);
        }
        Technician => {
            (row[S_BP_KIND], row[S_BP_NUM], row[S_BP_DEN], row[S_BP_PRIO]) = (BK_LE60, 3, 2, prio)
        }
        FlagBoost => {
            let (flag, n, d) = match dex.ability(id).id.as_str() {
                "toughclaws" => (MoveFlag::Contact, 5325, 4096),
                "ironfist" => (MoveFlag::Punch, 4915, 4096),
                "strongjaw" => (MoveFlag::Bite, 3, 2),
                "megalauncher" => (MoveFlag::Pulse, 3, 2),
                "sharpness" => (MoveFlag::Slicing, 3, 2),
                _ => return false,
            };
            (row[S_BP_KIND], row[S_BP_ARG], row[S_BP_NUM], row[S_BP_DEN], row[S_BP_PRIO]) =
                (BK_FLAG, 1 << move_flag_bit(flag), n, d, prio);
        }
        ThickFat => (row[S_DATK_MASK], row[S_DATK_NUM], row[S_DATK_DEN]) = (bit(&["Fire", "Ice"]), 1, 2),
        Heatproof => (row[S_DATK_MASK], row[S_DATK_NUM], row[S_DATK_DEN]) = (bit(&["Fire"]), 1, 2),
        PurifyingSalt => (row[S_DATK_MASK], row[S_DATK_NUM], row[S_DATK_DEN]) = (bit(&["Ghost"]), 1, 2),
        FurCoat => (row[S_DDEF_KIND], row[S_DDEF_NUM], row[S_DDEF_DEN]) = (1, 2, 1),
        MarvelScale => (row[S_DDEF_KIND], row[S_DDEF_NUM], row[S_DDEF_DEN]) = (2, 3, 2),
        Multiscale => (row[S_F_KIND], row[S_F_NUM], row[S_F_DEN]) = (FK_FULL_HP, 1, 2),
        Filter => (row[S_F_KIND], row[S_F_NUM], row[S_F_DEN]) = (FK_SUPER, 3, 4),
        Adaptability => row[S_SF2] |= SF2_ADAPT,
        Levitate | Eelevate => row[S_SF2] |= SF2_LEVITATE,
        MoldBreaker => row[S_SF2] |= SF2_BREAKER,
        Unnerve => row[S_SF2] |= SF2_UNNERVE,
        // Its handler (`onAnyModifyDamage`) reaches only an ally of the defender, and the scenario's partner has no ability.
        FriendGuard => {}
        // A Poison-type refusal covers both poison statuses; the codes are `pack_query`'s.
        StatusImmune(st) => {
            row[S_STATUS_BLOCK] |= match st {
                Status::Brn => 1 << 1,
                Status::Par => 1 << 2,
                Status::Psn | Status::Tox => (1 << 3) | (1 << 4),
                Status::Slp => 1 << 5,
                Status::Frz => 1 << 6,
                _ => return false,
            }
        }
        SweetVeil => row[S_STATUS_BLOCK] |= 1 << 5,
        Absorb { type_, .. } => row[S_IMM_TYPE] = type_ as u32 + 1,
        Soundproof => row[S_IMM_FLAG] |= 1 << move_flag_bit(MoveFlag::Sound),
        Bulletproof => row[S_IMM_FLAG] |= 1 << move_flag_bit(MoveFlag::Bullet),
        CritImmune => row[S_SF2] |= SF2_CRIT_IMMUNE,
        Klutz => row[S_SF2] |= SF2_KLUTZ,
        Infiltrator => row[S_SF2] |= SF2_INFILTRATOR,
        SuperLuck => row[S_CRIT_PLUS] += 1,
        Merciless => row[S_SF2] |= SF2_MERCILESS,
        IntimidateImmune if dex.ability(id).id == "scrappy" => row[S_SF2] |= SF2_SCRAPPY,
        _ => return false,
    }
    true
}

/// The move flags the modelled abilities read, as bit positions of `M_FLAGBITS`.
pub fn move_flag_bit(f: MoveFlag) -> u32 {
    match f {
        MoveFlag::Contact => 0,
        MoveFlag::Punch => 1,
        MoveFlag::Bite => 2,
        MoveFlag::Pulse => 3,
        MoveFlag::Slicing => 4,
        MoveFlag::Sound => 5,
        MoveFlag::Bullet => 6,
        _ => 31,
    }
}

fn ability_pure(dex: &Dex, adm: &Option<Admission>, id: AbilityId) -> bool {
    dex.ability_kind[id as usize] != AbilityKind::Unsupported
        && adm.as_ref().map_or(true, |a| a.abilities.contains(dex.ability(id).id.as_str()))
        && (ability_fields(dex, id, &mut [0u32; SET_WORDS])
            || !RELEVANT
                .iter()
                .any(|&e| dex.ability_handlers[id as usize].has_event(e)))
}

/// `Some((kind, argument))` when the item is pure.
fn item_pure(dex: &Dex, adm: &Option<Admission>, id: Option<ItemId>) -> Option<(u32, u32)> {
    let Some(id) = id else {
        return Some((IK_NONE, 0));
    };
    let kind = dex.item_kind[id as usize];
    if kind == ItemKind::Unsupported
        || !adm.as_ref().map_or(true, |a| a.items.contains(dex.item(id).id.as_str()))
    {
        return None;
    }
    let boost = match kind {
        ItemKind::TypeBoost(t) => (IK_TYPE, t as u32),
        ItemKind::CategoryBoost(c) => (IK_CATEGORY, (c == Category::Special) as u32),
        _ => (IK_NONE, 0),
    };
    let h = &dex.item_handlers[id as usize];
    // Life Orb, Expert Belt and the resist berries are modelled on the final chain (`item_final`).
    if item_final(dex, id).is_some() {
        return Some(boost);
    }
    let allowed = |e: Event| e == Event::BasePower && boost.0 != IK_NONE;
    if RELEVANT.iter().any(|&e| h.has_event(e) && !allowed(e)) {
        return None;
    }
    Some(boost)
}

/// `(kind, argument, numerator, denominator)` of an item's step on the final damage chain.
fn item_final(dex: &Dex, id: ItemId) -> Option<(u32, u32, u32, u32)> {
    match dex.item_kind[id as usize] {
        ItemKind::LifeOrb => Some((IF_ALWAYS, 0, 5324, 4096)),
        ItemKind::ExpertBelt => Some((IF_SUPER, 0, 4915, 4096)),
        ItemKind::ResistBerry(t) => Some((IF_RESIST, t as u32, 1, 2)),
        _ => None,
    }
}

fn move_row(dex: &Dex, id: MoveId) -> MoveRow {
    let mv = dex.mv(id);
    let mut row = [0u32; MOVE_WORDS];
    let unsupported = mv.category == Category::Status
        || mv.multihit.is_some()
        || mv.fixed_damage.is_some()
        || mv.ohko.is_some()
        || mv.callbacks.iter().any(|c| c == "damageCallback");
    if unsupported {
        row[M_FLAGS] = MF_UNSUPPORTED;
        return row;
    }
    use Target::*;
    let target_ok = matches!(
        mv.target,
        Normal | AdjacentFoe | Any | AllAdjacentFoes | AllAdjacent | RandomNormal
    );
    let ok = dex.move_kind[id as usize] == MoveKind::Plain
        && mv.callbacks.is_empty()
        && target_ok
        && mv.override_offensive_stat.is_none()
        && mv.override_defensive_stat.is_none()
        && !mv.ignore_defensive
        && !mv.offensive_pokemon_is_target
        && !mv.has(MoveFlag::Powder)
        && !mv.smart_target
        && !mv.breaks_protect;
    if ok {
        row[M_FLAGS] = MF_OK | if mv.will_crit { MF_WILL_CRIT } else { 0 };
    }
    row[M_TYPE] = mv.type_ as u32;
    row[M_CATEGORY] = (mv.category == Category::Special) as u32;
    row[M_POWER] = mv.base_power as u32;
    row[M_SPREAD] = matches!(mv.target, AllAdjacent | AllAdjacentFoes) as u32;
    row[M_CRIT_RATIO] = mv.crit_ratio as u32;
    for f in [MoveFlag::Contact, MoveFlag::Punch, MoveFlag::Bite, MoveFlag::Pulse, MoveFlag::Slicing, MoveFlag::Sound, MoveFlag::Bullet] {
        if mv.has(f) {
            row[M_FLAGBITS] |= 1 << move_flag_bit(f);
        }
    }
    row
}

impl Prober {
    /// The device tables: one row per registered set slot (an unregistered slot is not pure), one per dex move, the type
    /// chart. A pure function of the dex, the registered sets and the `ko_blockers`.
    pub fn device_tables(&self) -> Tables {
        let dex = &*self.dex;
        let n = dex.type_names.len();
        let ty = |name: &str| dex.type_id(name).map_or(DEV_NO_TYPE, |t| t as u32);
        let mut header = [0u32; HEADER_WORDS];
        header[H_NTYPES] = n as u32;
        header[H_GROUND] = dex.ids.types.ground.map_or(DEV_NO_TYPE, |t| t as u32);
        header[H_FLYING] = dex.ids.types.flying.map_or(DEV_NO_TYPE, |t| t as u32);
        header[H_TYPELESS] = dex.ids.types.typeless.map_or(DEV_NO_TYPE, |t| t as u32);
        header[H_WATER] = ty("Water");
        header[H_FIRE] = ty("Fire");
        header[H_ROCK] = ty("Rock");
        header[H_ICE] = ty("Ice");
        header[H_NORMAL] = ty("Normal");
        header[H_FIGHTING] = ty("Fighting");
        let mut chart = vec![0u8; n * n];
        for defender in 0..n {
            for attack in 0..n {
                chart[defender * n + attack] = if dex.is_immune(attack as TypeId, defender as TypeId) {
                    3
                } else {
                    match dex.effectiveness_exp(attack as TypeId, defender as TypeId) {
                        1 => 1,
                        -1 => 2,
                        _ => 0,
                    }
                };
            }
        }
        let sets = self
            .sets
            .iter()
            .map(|slot| {
                let mut row = [0u32; SET_WORDS];
                let Some(reg) = slot else { return row };
                let mon = build_mon(dex, &reg.mon, 0);
                for (i, s) in mon.stats.iter().enumerate() {
                    row[S_STATS + i] = *s as u32;
                }
                row[S_STATS] = mon.maxhp as u32;
                row[S_TYPE0] = mon.types[0] as u32;
                row[S_TYPE1] = mon.types[1] as u32;
                row[S_LEVEL] = mon.level as u32;
                let item = item_pure(dex, &self.device_admission, reg.item);
                if ability_pure(dex, &self.device_admission, reg.mon.ability) && item.is_some() {
                    row[S_FLAGS] |= SF_OK;
                }
                let (kind, arg) = item.unwrap_or((IK_NONE, 0));
                row[S_ITEM_KIND] = kind;
                row[S_ITEM_ARG] = arg;
                ability_fields(dex, reg.mon.ability, &mut row);
                if let Some(i) = reg.item {
                    row[S_IT_BP_PRIO] = dex.item_handlers[i as usize].priority(Event::BasePower, Role::Own).unwrap_or(0) as u32;
                    if dex.item_kind[i as usize] == ItemKind::ScopeLens {
                        row[S_CRIT_PLUS] += 1;
                    }
                    if let Some((k, arg, n, d)) = item_final(dex, i) {
                        (row[S_IF_KIND], row[S_IF_ARG], row[S_IF_NUM], row[S_IF_DEN]) = (k, arg, n, d);
                    }
                }
                if row[S_SF2] & SF2_KLUTZ != 0 {
                    // Klutz: the item does nothing (`ignoring_item`).
                    for w in [S_ITEM_KIND, S_ITEM_ARG, S_IT_BP_PRIO, S_IF_KIND, S_IF_ARG, S_IF_NUM, S_IF_DEN] {
                        row[w] = 0;
                    }
                    row[S_CRIT_PLUS] = row[S_CRIT_PLUS].saturating_sub(reg.item.is_some_and(|i| dex.item_kind[i as usize] == ItemKind::ScopeLens) as u32);
                }
                row[S_AB_EV] = event_mask(&dex.ability_handlers[reg.mon.ability as usize]);
                row[S_IT_EV] = reg.item.map_or(0, |i| event_mask(&dex.item_handlers[i as usize]));
                let blocked = reg
                    .item
                    .is_some_and(|i| self.blockers.items.contains(dex.item(i).id.as_str()))
                    || self
                        .blockers
                        .abilities
                        .contains(dex.ability(reg.mon.ability).id.as_str());
                if blocked {
                    row[S_FLAGS] |= SF_BLOCKER;
                }
                row
            })
            .collect();
        let moves = (0..dex.moves.len())
            .map(|i| move_row(dex, i as MoveId))
            .collect();
        Tables {
            header,
            sets,
            moves,
            chart,
        }
    }

    /// Pack a query for the device. `None` for a query that is not a `damage` query, or one a record cannot hold (a move
    /// that is not an engine move under that id): the caller answers it with the CPU layer.
    pub fn pack_query(&self, query: &Q) -> Option<Query> {
        let Q::Damage {
            attacker,
            defender,
            move_id,
            state,
        } = query
        else {
            return None;
        };
        let id = self
            .dex
            .move_id(move_id)
            .filter(|&id| self.dex.mv(id).id == *move_id)?;
        let mut q = [0u32; Q_WORDS];
        q[Q_A] = attacker.set;
        q[Q_D] = defender.set;
        q[Q_MV] = id as u32;
        for (i, b) in attacker.boosts.as_array().iter().enumerate() {
            q[Q_A_BOOSTS + i] = *b as i32 as u32;
        }
        for (i, b) in defender.boosts.as_array().iter().enumerate() {
            q[Q_D_BOOSTS + i] = *b as i32 as u32;
        }
        let status = |s: &Option<String>| match s {
            None => ST_NONE,
            Some(id) => match Status::from_id(id) {
                Some(Status::Brn) => 1,
                Some(Status::Par) => 2,
                Some(Status::Psn) => 3,
                Some(Status::Tox) => 4,
                Some(Status::Slp) => 5,
                Some(Status::Frz) => 6,
                _ => 255,
            },
        };
        q[Q_A_STATUS] = status(&attacker.status);
        q[Q_D_STATUS] = status(&defender.status);
        q[Q_A_HP] = attacker.hp.unwrap_or(HP_NONE);
        q[Q_D_HP] = defender.hp.unwrap_or(HP_NONE);
        q[Q_WEATHER] = match &state.weather {
            None => 0,
            Some(id) => match Weather::from_id(id) {
                Some(Weather::Rain) => W_RAIN,
                Some(Weather::Sun) => W_SUN,
                Some(Weather::Sand) => W_SAND,
                Some(Weather::Snow) => W_SNOW,
                None => 255,
            },
        };
        q[Q_TERRAIN] = match &state.terrain {
            None => 0,
            Some(id) => Terrain::from_id(id).map_or(255, |_| 1),
        };
        q[Q_FLAGS] = (attacker.mega as u32) * QF_A_MEGA | (defender.mega as u32) * QF_D_MEGA;
        let side = |s: &super::spec::SideState| {
            (s.aurora_veil as u32) * SIDE_AURORA
                | (s.light_screen as u32) * SIDE_LIGHT
                | (s.reflect as u32) * SIDE_REFLECT
        };
        q[Q_SIDE0] = side(&state.sides[0]);
        q[Q_SIDE1] = side(&state.sides[1]);
        Some(q)
    }
}

/// The layer's outcome for an answer record, or `None` for an abstention.
pub fn unpack(out: &Out) -> Option<Outcome> {
    match out[O_CODE] {
        C_UNSUPPORTED => Some(Outcome::Unsupported {
            reason: Reason::QueryKind,
            position: None,
        }),
        C_COMPUTED => {
            let mut no_crit = [0u32; 16];
            let mut crit = [0u32; 16];
            no_crit.copy_from_slice(&out[O_NO_CRIT..O_NO_CRIT + 16]);
            crit.copy_from_slice(&out[O_CRIT..O_CRIT + 16]);
            let crit_chance = match out[O_CRIT_KIND] {
                CK_NEVER => CritChance::Never,
                CK_ALWAYS => CritChance::Always,
                _ => CritChance::Chance {
                    numerator: out[O_CRIT_NUM],
                    denominator: out[O_CRIT_DEN],
                },
            };
            let ko = if out[O_KO_BLOCKED] != 0 {
                Ko::Unsupported {
                    reason: "ko_state_change",
                }
            } else {
                Ko::Counts {
                    ohko_no_crit: out[O_OHKO],
                    ohko_crit: out[O_OHKO_CRIT],
                    thko_no_crit: out[O_THKO],
                }
            };
            Some(Outcome::Computed {
                answer: Answer::Damage {
                    no_crit,
                    crit,
                    crit_chance,
                    hp_current: out[O_HP],
                    hp_max: out[O_MAXHP],
                    ko,
                },
            })
        }
        _ => None,
    }
}

/// The CPU twin of the kernel: the pure answer of one query over the tables, or `None` (an abstention).
pub fn answer_pure(prober: &Prober, tables: &Tables, query: &Q) -> Option<Outcome> {
    let q = prober.pack_query(query)?;
    let mut out = [0u32; OUT_WORDS];
    answer(&tables.view(), &q, &mut out);
    unpack(&out)
}

impl Prober {
    /// The engine ids of a registered set's moves (for corpus builders).
    pub fn set_move_ids(&self, set: u32) -> Option<Vec<String>> {
        let reg = self.sets.get(set as usize)?.as_ref()?;
        Some(reg.mon.moves.iter().map(|&m| self.dex.mv(m).id.clone()).collect())
    }

    /// Whether the move (an engine id) is a damaging move.
    pub fn is_damaging(&self, id: &str) -> bool {
        self.dex
            .move_id(id)
            .is_some_and(|m| self.dex.mv(m).category != Category::Status)
    }
}

impl Prober {
    /// Why a registered set is not pure: `ability:<id>` or `item:<id>` (diagnostics for the corpus report).
    pub fn set_why(&self, set: u32) -> String {
        let Some(Some(reg)) = self.sets.get(set as usize) else {
            return "unregistered".to_string();
        };
        let dex = &*self.dex;
        if !ability_pure(dex, &self.device_admission, reg.mon.ability) {
            return format!("ability:{}", dex.ability(reg.mon.ability).id);
        }
        if item_pure(dex, &self.device_admission, reg.item).is_none() {
            return format!("item:{}", dex.item(reg.item.unwrap()).id);
        }
        "pure".to_string()
    }
}

impl Prober {
    /// A registered set's species, ability and item ids (diagnostics).
    pub fn set_desc(&self, set: u32) -> String {
        match self.sets.get(set as usize) {
            Some(Some(r)) => format!(
                "{}/{}/{}",
                self.dex.species(r.mon.species).id,
                self.dex.ability(r.mon.ability).id,
                r.item.map_or("-", |i| self.dex.item(i).id.as_str())
            ),
            _ => "unregistered".to_string(),
        }
    }
}

impl Prober {
    /// Restrict the pure path to the admitted entities (`None`: every event-clean entity is a candidate).
    pub fn set_device_admission(&mut self, admission: Option<Admission>) {
        self.device_admission = admission;
    }

    /// The engine ids of a registered set's ability and item, and whether the set is a candidate (event-clean) at all.
    pub fn set_entities(&self, set: u32) -> Option<(String, Option<String>)> {
        let reg = self.sets.get(set as usize)?.as_ref()?;
        Some((
            self.dex.ability(reg.mon.ability).id.clone(),
            reg.item.map(|i| self.dex.item(i).id.clone()),
        ))
    }

    /// Every event-clean ability id and item id of the dex (the admission run's candidates).
    pub fn device_candidates(&self) -> Admission {
        let dex = &*self.dex;
        let abilities = (0..dex.abilities.len() as AbilityId)
            .filter(|&i| ability_pure(dex, &None, i))
            .map(|i| dex.ability(i).id.clone())
            .collect();
        let items = (0..dex.items.len() as ItemId)
            .filter(|&i| item_pure(dex, &None, Some(i)).is_some())
            .map(|i| dex.item(i).id.clone())
            .collect();
        Admission { abilities, items }
    }
}

impl Prober {
    /// The engine id of a dex move (corpus builders).
    pub fn move_name(&self, id: u32) -> String {
        self.dex.mv(id as MoveId).id.clone()
    }
}

impl Prober {
    pub fn n_abilities(&self) -> u32 {
        self.dex.abilities.len() as u32
    }
    pub fn ability_name(&self, i: u32) -> String {
        self.dex.ability(i as AbilityId).id.clone()
    }
}

impl Prober {
    /// Register set `to` as a copy of registered set `from` holding no item (an admission corpus builder: a trigger that needs
    /// an empty hand, such as Magician's, must be exercised).
    pub fn register_itemless_clone(&mut self, from: u32, to: u32) -> bool {
        let Some(Some(reg)) = self.sets.get(from as usize) else { return false };
        let mut mon = reg.mon.clone();
        mon.item = None;
        let mut partner = reg.partner.clone();
        partner.item = None;
        let slot = to as usize;
        if self.sets.len() <= slot {
            self.sets.resize_with(slot + 1, || None);
        }
        self.sets[slot] = Some(super::Registered { mon, partner, item: None });
        self.starts.clear();
        true
    }
}
