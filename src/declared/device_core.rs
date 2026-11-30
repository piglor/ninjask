//! The declared `damage` query as a pure function of flat tables: the part of the declared-state layer a GPU can run.
//!
//! SP-Q spike (M0). This file is `no_std` clean (only `core`, no allocation) and is compiled three ways from this one source:
//! into `ninjask` (std, x86-64, the CPU twin the tests compare with the layer), into `spq-core` for `nvptx64-nvidia-cuda`
//! (sm_120), and by the x86-64 host check. It answers a query only when every step the CPU layer would take is covered by
//! the tables it is given (the *pure class*); for any other query it answers with an abstention code and the caller sends
//! that query to the CPU layer. It never guesses.
//!
//! The tables are built from the pinned Showdown export the fork already reads (`device::Tables::build`): stats, types,
//! item boost, move category, power, target and crit data, the type chart. No game rule is written here beyond the
//! structure of the engine's own damage formula; which abilities, items and moves are "pure" is decided by the table
//! builder from the dex's handler tables, and every answer is held byte-equal to the CPU layer by the tests.

use crate::moves::damage_pure::{apply_boost, base_damage, modify, modify_damage, Chain, DamageMods};

/// Words of one set row.
pub const SET_WORDS: usize = 14;
/// Words of one move row.
pub const MOVE_WORDS: usize = 8;
/// Words of one query record.
pub const Q_WORDS: usize = 24;
/// Words of one answer record.
pub const OUT_WORDS: usize = 48;
/// Words of the header.
pub const HEADER_WORDS: usize = 8;

pub type SetRow = [u32; SET_WORDS];
pub type MoveRow = [u32; MOVE_WORDS];
pub type Query = [u32; Q_WORDS];
pub type Out = [u32; OUT_WORDS];

// Set row: stats HP, Atk, Def, SpA, SpD, Spe; two types (255 none); level; flags; item boost kind and argument.
pub const S_STATS: usize = 0;
pub const S_TYPE0: usize = 6;
pub const S_TYPE1: usize = 7;
pub const S_LEVEL: usize = 8;
pub const S_FLAGS: usize = 9;
pub const S_ITEM_KIND: usize = 10;
pub const S_ITEM_ARG: usize = 11;
/// Bit masks over the path events (`device::PATH_EVENTS`) the set's ability and its item have a handler for: two holders of a
/// handler for one event can tie in the engine's sort, which draws (an `unsupported` answer the pure path does not give).
pub const S_AB_EV: usize = 12;
pub const S_IT_EV: usize = 13;
/// Set flags: the set is pure (its ability and item have no handler this path does not model), and its ability or item
/// is one of the mechanics config's `ko_blockers`.
pub const SF_OK: u32 = 1;
pub const SF_BLOCKER: u32 = 2;
/// Item boost kinds: none, a base-power boost for one move type, one for a move category (0 physical, 1 special).
pub const IK_NONE: u32 = 0;
pub const IK_TYPE: u32 = 1;
pub const IK_CATEGORY: u32 = 2;

// Move row.
pub const M_FLAGS: usize = 0;
pub const M_TYPE: usize = 1;
pub const M_CATEGORY: usize = 2;
pub const M_POWER: usize = 3;
pub const M_SPREAD: usize = 4;
pub const M_CRIT_RATIO: usize = 5;
/// Move flags: the move is on the pure path; it ends in `unsupported (query_kind)` whatever the state; it always crits.
pub const MF_OK: u32 = 1;
pub const MF_UNSUPPORTED: u32 = 2;
pub const MF_WILL_CRIT: u32 = 4;

// Query record.
pub const Q_A: usize = 0;
pub const Q_D: usize = 1;
pub const Q_MV: usize = 2;
pub const Q_A_BOOSTS: usize = 3; // 5 words: atk, def, spa, spd, spe (two's complement)
pub const Q_D_BOOSTS: usize = 8;
pub const Q_A_STATUS: usize = 13;
pub const Q_D_STATUS: usize = 14;
pub const Q_A_HP: usize = 15;
pub const Q_D_HP: usize = 16;
pub const Q_WEATHER: usize = 17;
pub const Q_TERRAIN: usize = 18;
pub const Q_FLAGS: usize = 19;
pub const Q_SIDE0: usize = 20;
pub const Q_SIDE1: usize = 21;
/// "No declared HP" (the full HP).
pub const HP_NONE: u32 = u32::MAX;
/// Query flags: the attacker / defender is declared Mega Evolved.
pub const QF_A_MEGA: u32 = 1;
pub const QF_D_MEGA: u32 = 2;
/// Status codes; anything above `FRZ` is a status this path does not encode.
pub const ST_NONE: u32 = 0;
pub const ST_BRN: u32 = 1;
pub const ST_FRZ: u32 = 6;
/// Weather codes (0 none); a code above `W_SNOW` is a weather this path does not encode.
pub const W_RAIN: u32 = 1;
pub const W_SUN: u32 = 2;
pub const W_SAND: u32 = 3;
pub const W_SNOW: u32 = 4;
/// Side bits.
pub const SIDE_AURORA: u32 = 1;
pub const SIDE_LIGHT: u32 = 2;
pub const SIDE_REFLECT: u32 = 4;

// Answer record.
pub const O_CODE: usize = 0;
pub const O_NO_CRIT: usize = 1;
pub const O_CRIT: usize = 17;
pub const O_CRIT_KIND: usize = 33;
pub const O_CRIT_NUM: usize = 34;
pub const O_CRIT_DEN: usize = 35;
pub const O_HP: usize = 36;
pub const O_MAXHP: usize = 37;
pub const O_KO_BLOCKED: usize = 38;
pub const O_OHKO: usize = 39;
pub const O_OHKO_CRIT: usize = 40;
pub const O_THKO: usize = 41;
/// Answer codes: 0 computed; 1 `unsupported (query_kind)`; anything else is an abstention.
pub const C_COMPUTED: u32 = 0;
pub const C_UNSUPPORTED: u32 = 1;
pub const C_ABSTAIN_SET: u32 = 2;
pub const C_ABSTAIN_MOVE: u32 = 3;
pub const C_ABSTAIN_MEGA: u32 = 4;
pub const C_ABSTAIN_FIELD: u32 = 5;
pub const C_ABSTAIN_STATE: u32 = 6;
pub const C_ABSTAIN_SCREENS: u32 = 7;
pub const C_ABSTAIN_TIE: u32 = 8;
/// Crit kinds.
pub const CK_NEVER: u32 = 0;
pub const CK_ALWAYS: u32 = 1;
pub const CK_CHANCE: u32 = 2;

// Header: type count, and the ids of the types the pure path names (Ground, Flying, ???, Water, Fire, Rock, Ice).
pub const H_NTYPES: usize = 0;
pub const H_GROUND: usize = 1;
pub const H_FLYING: usize = 2;
pub const H_TYPELESS: usize = 3;
pub const H_WATER: usize = 4;
pub const H_FIRE: usize = 5;
pub const H_ROCK: usize = 6;
pub const H_ICE: usize = 7;
/// "No such type".
pub const DEV_NO_TYPE: u32 = 255;

/// The chance of a critical hit at each stage (`CRIT_ODDS` of `moves::damage`).
const CRIT_ODDS: [(u32, u32); 5] = [(0, 1), (1, 24), (1, 8), (1, 2), (1, 1)];

/// The flat tables a query is answered against.
#[derive(Clone, Copy)]
pub struct Tables<'a> {
    pub header: &'a [u32; HEADER_WORDS],
    pub sets: &'a [SetRow],
    pub moves: &'a [MoveRow],
    /// `chart[defender * n_types + attacker]`: 0 neutral, 1 super effective, 2 resisted, 3 immune.
    pub chart: &'a [u8],
}

#[inline(always)]
fn has_type(s: &SetRow, ty: u32) -> bool {
    ty != DEV_NO_TYPE && (s[S_TYPE0] == ty || s[S_TYPE1] == ty)
}

#[inline(always)]
fn chart_code(t: &Tables, defender_type: u32, attack: u32) -> u8 {
    if defender_type == DEV_NO_TYPE {
        return 0;
    }
    t.chart[defender_type as usize * t.header[H_NTYPES] as usize + attack as usize]
}

/// The effectiveness exponent of one defending type (`Dex::effectiveness_exp`).
#[inline(always)]
fn exponent(t: &Tables, defender_type: u32, attack: u32) -> i32 {
    match chart_code(t, defender_type, attack) {
        1 => 1,
        2 => -1,
        _ => 0,
    }
}

/// One hit's damage base for one stat pair (`damage_base`'s tail): boosts, weather defence, `base_damage`.
#[inline(always)]
fn base_for(
    t: &Tables,
    a: &SetRow,
    d: &SetRow,
    weather: u32,
    physical: bool,
    bp: u32,
    atk_boost: i32,
    def_boost: i32,
) -> u32 {
    let atk_stat = if physical { 1 } else { 3 };
    let def_stat = if physical { 2 } else { 4 };
    let attack = apply_boost(a[S_STATS + atk_stat], atk_boost as i8);
    let mut defense = apply_boost(d[S_STATS + def_stat], def_boost as i8);
    // `modify_defense`: Sandstorm raises a Rock type's Special Defense, Snow an Ice type's Defense (not chained).
    if weather == W_SAND && !physical && has_type(d, t.header[H_ROCK]) {
        defense = modify(defense, 3, 2);
    } else if weather == W_SNOW && physical && has_type(d, t.header[H_ICE]) {
        defense = modify(defense, 3, 2);
    }
    base_damage(a[S_LEVEL], bp, attack, defense)
}

/// Answer one query. `out` is fully written.
pub fn answer(t: &Tables, q: &Query, out: &mut Out) {
    *out = [0; OUT_WORDS];
    out[O_CODE] = inner(t, q, out);
}

fn inner(t: &Tables, q: &Query, out: &mut Out) -> u32 {
    let (ai, di, mi) = (q[Q_A] as usize, q[Q_D] as usize, q[Q_MV] as usize);
    if ai >= t.sets.len() || di >= t.sets.len() {
        return C_ABSTAIN_SET;
    }
    let (a, d) = (&t.sets[ai], &t.sets[di]);
    if a[S_FLAGS] & SF_OK == 0 || d[S_FLAGS] & SF_OK == 0 {
        return C_ABSTAIN_SET;
    }
    if (a[S_AB_EV] & d[S_AB_EV]) | (a[S_IT_EV] & d[S_IT_EV]) != 0 {
        return C_ABSTAIN_TIE;
    }
    if q[Q_FLAGS] & (QF_A_MEGA | QF_D_MEGA) != 0 {
        return C_ABSTAIN_MEGA;
    }
    let weather = q[Q_WEATHER];
    if weather > W_SNOW || q[Q_TERRAIN] != 0 {
        return C_ABSTAIN_FIELD;
    }
    if q[Q_A_STATUS] > ST_FRZ || q[Q_D_STATUS] > ST_FRZ {
        return C_ABSTAIN_STATE;
    }
    // Declared HP: 1 to the maximum.
    let a_hp = q[Q_A_HP];
    if a_hp != HP_NONE && (a_hp == 0 || a_hp > a[S_STATS]) {
        return C_ABSTAIN_STATE;
    }
    let d_hp_decl = q[Q_D_HP];
    if d_hp_decl != HP_NONE && (d_hp_decl == 0 || d_hp_decl > d[S_STATS]) {
        return C_ABSTAIN_STATE;
    }
    let d_hp = if d_hp_decl == HP_NONE { d[S_STATS] } else { d_hp_decl };
    // The screens' handlers join one sort; with two or more their order (a rounding chain) is a tie the engine draws.
    let screens = q[Q_SIDE0].count_ones() + q[Q_SIDE1].count_ones();
    if screens > 1 {
        return C_ABSTAIN_SCREENS;
    }
    if mi >= t.moves.len() {
        return C_ABSTAIN_MOVE;
    }
    let mv = &t.moves[mi];
    if mv[M_FLAGS] & MF_UNSUPPORTED != 0 {
        return C_UNSUPPORTED;
    }
    if mv[M_FLAGS] & MF_OK == 0 {
        return C_ABSTAIN_MOVE;
    }

    let move_type = mv[M_TYPE];
    let physical = mv[M_CATEGORY] == 0;
    out[O_HP] = d_hp;
    out[O_MAXHP] = d[S_STATS];

    // Immunity: a Ground move meets the ground (a Flying type is off it), any other type meets the chart.
    let immune = if move_type == t.header[H_GROUND] {
        has_type(d, t.header[H_FLYING])
    } else {
        chart_code(t, d[S_TYPE0], move_type) == 3 || chart_code(t, d[S_TYPE1], move_type) == 3
    };

    if immune {
        out[O_CRIT_KIND] = CK_NEVER;
    } else {
        let mut ratio = mv[M_CRIT_RATIO];
        if ratio > 4 {
            ratio = 4;
        }
        if mv[M_FLAGS] & MF_WILL_CRIT != 0 {
            out[O_CRIT_KIND] = CK_ALWAYS;
        } else if ratio == 0 {
            out[O_CRIT_KIND] = CK_NEVER;
        } else {
            out[O_CRIT_KIND] = CK_CHANCE;
            out[O_CRIT_NUM] = CRIT_ODDS[ratio as usize].0;
            out[O_CRIT_DEN] = CRIT_ODDS[ratio as usize].1;
        }
        // Base power: the item's `BasePower` handler (one chain step), at least 1.
        let mut bp = mv[M_POWER];
        if bp < 1 {
            bp = 1;
        }
        let mut chain = Chain::ONE;
        if a[S_ITEM_KIND] == IK_TYPE && a[S_ITEM_ARG] == move_type {
            chain = chain.then(4915, 4096);
        } else if a[S_ITEM_KIND] == IK_CATEGORY && a[S_ITEM_ARG] == mv[M_CATEGORY] {
            chain = chain.then(4505, 4096);
        }
        bp = chain.apply(bp);
        if bp < 1 {
            bp = 1;
        }
        // Stages: a critical hit ignores a lowered attack and a raised defence.
        let ab = q[Q_A_BOOSTS + if physical { 0 } else { 2 }] as i32;
        let db = q[Q_D_BOOSTS + if physical { 1 } else { 3 }] as i32;
        let base = base_for(t, a, d, weather, physical, bp, ab, db);
        let base_crit = base_for(t, a, d, weather, physical, bp, if ab < 0 { 0 } else { ab }, if db > 0 { 0 } else { db });

        // Type effectiveness (clamped), STAB (never for the typeless type), weather, burn, spread.
        let mut tm = exponent(t, d[S_TYPE0], move_type) + exponent(t, d[S_TYPE1], move_type);
        if tm > 6 {
            tm = 6;
        } else if tm < -6 {
            tm = -6;
        }
        let stab = if move_type != t.header[H_TYPELESS] && has_type(a, move_type) {
            Some((3, 2))
        } else {
            None
        };
        let water = t.header[H_WATER];
        let fire = t.header[H_FIRE];
        let wmod = if (weather == W_RAIN && move_type == water) || (weather == W_SUN && move_type == fire) {
            (3, 2)
        } else if (weather == W_RAIN && move_type == fire) || (weather == W_SUN && move_type == water) {
            (1, 2)
        } else {
            (1, 1)
        };
        // The defender's side screens: one active Pokemon each side ... two, always, here.
        let s1 = q[Q_SIDE1];
        let weakens = (s1 & SIDE_REFLECT != 0 && physical)
            || (s1 & SIDE_LIGHT != 0 && !physical)
            || (s1 & SIDE_AURORA != 0);
        let screen_chain = if weakens { Chain::ONE.then(2732, 4096) } else { Chain::ONE };
        let mut mods = DamageMods {
            spread: mv[M_SPREAD] != 0,
            parental_bond: false,
            weather: wmod,
            crit: false,
            roll: 0,
            stab,
            type_mod: tm,
            burned_physical: physical && q[Q_A_STATUS] == ST_BRN,
            final_mod: screen_chain,
            bypass_protect: false,
        };
        let mut mods_crit = DamageMods { crit: true, final_mod: Chain::ONE, ..mods };
        let mut i = 0usize;
        while i < 16 {
            mods.roll = i as u32;
            mods_crit.roll = i as u32;
            out[O_NO_CRIT + i] = modify_damage(base, &mods);
            out[O_CRIT + i] = modify_damage(base_crit, &mods_crit);
            i += 1;
        }
    }

    // KO counts from the roll vectors (withheld when the defender holds a blocker).
    if d[S_FLAGS] & SF_BLOCKER != 0 {
        out[O_KO_BLOCKED] = 1;
    } else {
        let mut ohko = 0u32;
        let mut ohko_crit = 0u32;
        let mut thko = 0u32;
        let mut i = 0usize;
        while i < 16 {
            if out[O_NO_CRIT + i] >= d_hp {
                ohko += 1;
            }
            if out[O_CRIT + i] >= d_hp {
                ohko_crit += 1;
            }
            let mut j = 0usize;
            while j < 16 {
                if out[O_NO_CRIT + i] + out[O_NO_CRIT + j] >= d_hp {
                    thko += 1;
                }
                j += 1;
            }
            i += 1;
        }
        out[O_OHKO] = ohko;
        out[O_OHKO_CRIT] = ohko_crit;
        out[O_THKO] = thko;
    }
    C_COMPUTED
}
