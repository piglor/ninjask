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
pub const SET_WORDS: usize = 44;
/// Words of one move row.
pub const MOVE_WORDS: usize = 8;
/// Words of one query record.
pub const Q_WORDS: usize = 24;
/// Words of one answer record.
pub const OUT_WORDS: usize = 48;
/// Words of the header.
pub const HEADER_WORDS: usize = 12;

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
/// Second flag word: Levitate (a Ground move is immune), Mold Breaker (the attacker ignores the defender's ability),
/// Adaptability (STAB 2/1), Unnerve (the defender's foes eat no berry).
pub const S_SF2: usize = 14;
pub const SF2_LEVITATE: u32 = 1;
pub const SF2_BREAKER: u32 = 2;
pub const SF2_ADAPT: u32 = 4;
pub const SF2_UNNERVE: u32 = 8;
/// The holder takes no critical hit (Battle Armor, Shell Armor); ignores screens (Infiltrator); ignores the Normal and
/// Fighting immunities (Scrappy); Merciless (a poisoned target is always crit).
pub const SF2_CRIT_IMMUNE: u32 = 16;
pub const SF2_INFILTRATOR: u32 = 32;
pub const SF2_SCRAPPY: u32 = 64;
pub const SF2_MERCILESS: u32 = 128;
/// Klutz: the holder's item has no effect (the builder clears the item's fields).
pub const SF2_KLUTZ: u32 = 256;
/// The holder's own step on its attack stat chain (as the attacker): none; a boost for a move type at 1/3 HP or less (the
/// pinch abilities); a boost for physical moves; a boost for one move type.
pub const S_ATK_KIND: usize = 15;
pub const S_ATK_ARG: usize = 16;
pub const S_ATK_NUM: usize = 17;
pub const S_ATK_DEN: usize = 18;
pub const AK_NONE: u32 = 0;
pub const AK_PINCH: u32 = 1;
pub const AK_PHYSICAL: u32 = 2;
pub const AK_TYPE: u32 = 3;
/// The holder's step on the attacker's stat chain when it is the defender: a move-type bit mask, the ratio.
pub const S_DATK_MASK: usize = 19;
pub const S_DATK_NUM: usize = 20;
pub const S_DATK_DEN: usize = 21;
/// The holder's step on its Defense chain (as the defender): none; physical moves; physical moves while statused.
pub const S_DDEF_KIND: usize = 22;
pub const S_DDEF_NUM: usize = 23;
pub const S_DDEF_DEN: usize = 24;
/// The holder's ability step on the base power chain: none; at most 60 base power; a move-flag mask. The priorities order
/// it against the item's step (equal: abstain).
pub const S_BP_KIND: usize = 25;
pub const S_BP_ARG: usize = 26;
pub const S_BP_NUM: usize = 27;
pub const S_BP_DEN: usize = 28;
pub const S_BP_PRIO: usize = 29;
pub const S_IT_BP_PRIO: usize = 30;
pub const BK_NONE: u32 = 0;
pub const BK_LE60: u32 = 1;
pub const BK_FLAG: u32 = 2;
/// The holder's ability step on the final damage chain as the defender: none; at full HP; against a super effective hit.
pub const S_F_KIND: usize = 31;
pub const S_F_NUM: usize = 32;
pub const S_F_DEN: usize = 33;
pub const FK_NONE: u32 = 0;
pub const FK_FULL_HP: u32 = 1;
pub const FK_SUPER: u32 = 2;
/// The holder's item step on the final chain: the attacker's Life Orb (always) or Expert Belt (super effective), the
/// defender's resist berry (a super effective hit of its type, or any hit for the Normal berry).
pub const S_IF_KIND: usize = 34;
pub const S_IF_ARG: usize = 35;
pub const S_IF_NUM: usize = 36;
pub const S_IF_DEN: usize = 37;
pub const IF_NONE: u32 = 0;
pub const IF_ALWAYS: u32 = 1;
pub const IF_SUPER: u32 = 2;
pub const IF_RESIST: u32 = 3;
/// Bit `c` set: a declared status with code `c` is refused by the holder's ability (the scenario refuses it too).
pub const S_STATUS_BLOCK: usize = 38;
/// The type (plus one; 0 none) of an absorbing ability's immunity, and the move flags (`M_FLAGBITS`) an ability makes it immune to.
pub const S_IMM_TYPE: usize = 39;
pub const S_IMM_FLAG: usize = 40;
/// Added to the move's crit stage by the attacker's ability and item (Super Luck, Scope Lens).
pub const S_CRIT_PLUS: usize = 41;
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
/// Bits of the move's flags the modelled abilities read (`device::MOVE_FLAG_BITS`).
pub const M_FLAGBITS: usize = 6;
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
pub const C_ABSTAIN_ORDER: u32 = 9;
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
pub const H_NORMAL: usize = 8;
pub const H_FIGHTING: usize = 9;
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

/// A chain of up to two steps `then`d in order (a step is `(numerator, denominator)`; `(0, 0)` is no step).
#[inline(always)]
fn chain2(s1: (u32, u32), s2: (u32, u32)) -> Chain {
    let mut c = Chain::ONE;
    if s1.1 != 0 {
        c = c.then(s1.0, s1.1);
    }
    if s2.1 != 0 {
        c = c.then(s2.0, s2.1);
    }
    c
}

/// One hit's damage base for one stat pair (`damage_base`'s tail): boosts, the attack chain, weather and ability defence,
/// `base_damage`.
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
    atk_chain: Chain,
    d_status: bool,
) -> u32 {
    let atk_stat = if physical { 1 } else { 3 };
    let def_stat = if physical { 2 } else { 4 };
    let attack = atk_chain.apply(apply_boost(a[S_STATS + atk_stat], atk_boost as i8));
    let mut defense = apply_boost(d[S_STATS + def_stat], def_boost as i8);
    // `modify_defense`: Sandstorm raises a Rock type's Special Defense, Snow an Ice type's Defense (not chained) ...
    if weather == W_SAND && !physical && has_type(d, t.header[H_ROCK]) {
        defense = modify(defense, 3, 2);
    } else if weather == W_SNOW && physical && has_type(d, t.header[H_ICE]) {
        defense = modify(defense, 3, 2);
    }
    // ... then the defender's chained Defense step (Fur Coat, Marvel Scale).
    if physical && d[S_DDEF_KIND] != 0 && (d[S_DDEF_KIND] == 1 || d_status) {
        defense = Chain::ONE.then(d[S_DDEF_NUM], d[S_DDEF_DEN]).apply(defense);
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
    // A status the holder's ability refuses cannot be declared (the scenario refuses it, an abstention).
    if (a[S_STATUS_BLOCK] >> q[Q_A_STATUS]) & 1 != 0 && q[Q_A_STATUS] != ST_NONE
        || (d[S_STATUS_BLOCK] >> q[Q_D_STATUS]) & 1 != 0 && q[Q_D_STATUS] != ST_NONE
    {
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
    // The attacker's Mold Breaker ignores the defender's ability (its Levitate).
    let breaker = a[S_SF2] & SF2_BREAKER != 0;

    // Immunity: a Ground move meets the ground (a Flying type, or Levitate, is off it), any other type meets the chart.
    let scrappy = a[S_SF2] & SF2_SCRAPPY != 0
        && (move_type == t.header[H_NORMAL] || move_type == t.header[H_FIGHTING]);
    let by_ability = !breaker
        && ((d[S_IMM_TYPE] != 0 && d[S_IMM_TYPE] - 1 == move_type) || (d[S_IMM_FLAG] & mv[M_FLAGBITS]) != 0);
    let immune = by_ability
        || if move_type == t.header[H_GROUND] {
            has_type(d, t.header[H_FLYING]) || (d[S_SF2] & SF2_LEVITATE != 0 && !breaker)
        } else {
            !scrappy && (chart_code(t, d[S_TYPE0], move_type) == 3 || chart_code(t, d[S_TYPE1], move_type) == 3)
        };

    if immune {
        out[O_CRIT_KIND] = CK_NEVER;
    } else {
        let crit_immune = d[S_SF2] & SF2_CRIT_IMMUNE != 0 && !breaker;
        let mut ratio = mv[M_CRIT_RATIO] + a[S_CRIT_PLUS];
        if a[S_SF2] & SF2_MERCILESS != 0 && (q[Q_D_STATUS] == 3 || q[Q_D_STATUS] == 4) {
            ratio = 5;
        }
        if ratio > 4 {
            ratio = 4;
        }
        if crit_immune {
            out[O_CRIT_KIND] = CK_NEVER;
        } else if mv[M_FLAGS] & MF_WILL_CRIT != 0 {
            out[O_CRIT_KIND] = CK_ALWAYS;
        } else if ratio == 0 {
            out[O_CRIT_KIND] = CK_NEVER;
        } else {
            out[O_CRIT_KIND] = CK_CHANCE;
            out[O_CRIT_NUM] = CRIT_ODDS[ratio as usize].0;
            out[O_CRIT_DEN] = CRIT_ODDS[ratio as usize].1;
        }
        let a_hp_now = if a_hp == HP_NONE { a[S_STATS] } else { a_hp };
        let item_kind = a[S_ITEM_KIND];

        // Base power: the sorted `BasePower` chain, the attacker's ability step and its item's boost, by priority.
        let bp0 = if mv[M_POWER] < 1 { 1 } else { mv[M_POWER] };
        let ab_applies = match a[S_BP_KIND] {
            BK_LE60 => bp0 <= 60,
            BK_FLAG => mv[M_FLAGBITS] & a[S_BP_ARG] != 0,
            _ => false,
        };
        let it_applies = (item_kind == IK_TYPE && a[S_ITEM_ARG] == move_type)
            || (item_kind == IK_CATEGORY && a[S_ITEM_ARG] == mv[M_CATEGORY]);
        let it_step = if item_kind == IK_TYPE { (4915, 4096) } else { (4505, 4096) };
        let ab_step = (a[S_BP_NUM], a[S_BP_DEN]);
        let bp_chain = if ab_applies && it_applies {
            if a[S_BP_PRIO] == a[S_IT_BP_PRIO] {
                return C_ABSTAIN_ORDER;
            }
            // Higher priority first.
            if (a[S_BP_PRIO] as i32) > (a[S_IT_BP_PRIO] as i32) {
                chain2(ab_step, it_step)
            } else {
                chain2(it_step, ab_step)
            }
        } else if ab_applies {
            chain2(ab_step, (0, 0))
        } else if it_applies {
            chain2(it_step, (0, 0))
        } else {
            Chain::ONE
        };
        let mut bp = bp_chain.apply(bp0);
        if bp < 1 {
            bp = 1;
        }

        // The attack chain (code order, no sort): the attacker's own step, then the defender's step against the move's type.
        let a_step = match a[S_ATK_KIND] {
            AK_PINCH if a[S_ATK_ARG] == move_type && a_hp_now * 3 <= a[S_STATS] => (a[S_ATK_NUM], a[S_ATK_DEN]),
            AK_PHYSICAL if physical => (a[S_ATK_NUM], a[S_ATK_DEN]),
            AK_TYPE if a[S_ATK_ARG] == move_type => (a[S_ATK_NUM], a[S_ATK_DEN]),
            _ => (0, 0),
        };
        // A defender's ability a Mold Breaker attacker ignores gives no step.
        let d_step = if !breaker && move_type < 32 && (d[S_DATK_MASK] >> move_type) & 1 != 0 {
            (d[S_DATK_NUM], d[S_DATK_DEN])
        } else {
            (0, 0)
        };
        let atk_chain = chain2(a_step, d_step);
        let d_status = q[Q_D_STATUS] != ST_NONE;

        // Stages: a critical hit ignores a lowered attack and a raised defence.
        let ab = q[Q_A_BOOSTS + if physical { 0 } else { 2 }] as i32;
        let db = q[Q_D_BOOSTS + if physical { 1 } else { 3 }] as i32;
        let base = base_for(t, a, d, weather, physical, bp, ab, db, atk_chain, d_status);
        let base_crit = base_for(t, a, d, weather, physical, bp, if ab < 0 { 0 } else { ab }, if db > 0 { 0 } else { db }, atk_chain, d_status);

        // Type effectiveness (clamped), STAB (never for the typeless type), weather, burn, spread.
        let mut tm = exponent(t, d[S_TYPE0], move_type) + exponent(t, d[S_TYPE1], move_type);
        if tm > 6 {
            tm = 6;
        } else if tm < -6 {
            tm = -6;
        }
        let stab = if move_type != t.header[H_TYPELESS] && has_type(a, move_type) {
            if a[S_SF2] & SF2_ADAPT != 0 { Some((2, 1)) } else { Some((3, 2)) }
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

        // The final chain: the steps that apply, at most one (their order is a sort on speeds).
        let s1 = q[Q_SIDE1];
        let weakens = a[S_SF2] & SF2_INFILTRATOR == 0
            && ((s1 & SIDE_REFLECT != 0 && physical) || (s1 & SIDE_LIGHT != 0 && !physical) || (s1 & SIDE_AURORA != 0));
        let mut steps = 0u32;
        let mut step = (0u32, 0u32);
        // The attacker's item.
        match a[S_IF_KIND] {
            IF_ALWAYS => { steps += 1; step = (a[S_IF_NUM], a[S_IF_DEN]); }
            IF_SUPER if tm > 0 => { steps += 1; step = (a[S_IF_NUM], a[S_IF_DEN]); }
            _ => {}
        }
        // The defender's ability (unless the attacker breaks it).
        if !breaker {
            match d[S_F_KIND] {
                FK_FULL_HP if d_hp >= d[S_STATS] => { steps += 1; step = (d[S_F_NUM], d[S_F_DEN]); }
                FK_SUPER if tm > 0 => { steps += 1; step = (d[S_F_NUM], d[S_F_DEN]); }
                _ => {}
            }
        }
        // The defender's resist berry, eaten unless the attacker's side has Unnerve.
        if d[S_IF_KIND] == IF_RESIST
            && d[S_IF_ARG] == move_type
            && (tm > 0 || move_type == t.header[H_NORMAL])
            && a[S_SF2] & SF2_UNNERVE == 0
        {
            steps += 1;
            step = (d[S_IF_NUM], d[S_IF_DEN]);
        }
        let no_crit_steps = steps + weakens as u32;
        if no_crit_steps > 1 || steps > 1 {
            return C_ABSTAIN_ORDER;
        }
        let item_chain = if steps == 1 { chain2(step, (0, 0)) } else { Chain::ONE };
        let screen_chain = if weakens { Chain::ONE.then(2732, 4096) } else { item_chain };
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
        let mut mods_crit = DamageMods { crit: true, final_mod: item_chain, ..mods };
        let mut i = 0usize;
        while i < 16 {
            mods.roll = i as u32;
            mods_crit.roll = i as u32;
            out[O_NO_CRIT + i] = modify_damage(base, &mods);
            out[O_CRIT + i] = if crit_immune { out[O_NO_CRIT + i] } else { modify_damage(base_crit, &mods_crit) };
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
