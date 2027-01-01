//! Fixed-size numeric encodings of a player's view and of its choices, for
//! models: no JSON and no strings. The Python classes hand them over as
//! `bytes` that `numpy.frombuffer` reads without copying (little-endian).
//!
//! - [`observation`]: `OBS_LEN` floats from a [`Tracker`]'s view, so only
//!   what that player knows.
//! - [`ids`]: `IDS_LEN` small integers, the categorical part of the same
//!   view (species, item, ability, moves) for embedding tables, `0` meaning
//!   unknown.
//! - [`places`]: `PLACES_LEN` small integers, where each Pokémon of the same
//!   view stands, in the numbers the choices use.
//! - [`facts`]: `FACTS_LEN` small integers, what else the view knows: own
//!   stats and PP, effects, and how long things have lasted.
//! - [`action_row`]: `ACTION_FIELDS` integers per active slot of a joint
//!   choice, in the order [`Battle::player_choices`] lists them.
//!
//! The player's own side comes first and the foe's second, whichever side
//! the player is; each side has six Pokémon slots in team order.

use crate::dex::types::Status;
use crate::state::{SideCond, SlotChoice, RECHARGE};
use crate::tracker::{ItemView, MonView, Tracker};

/// Raised whenever the same lines and request give other numbers in any buffer of an observation, or the
/// numbers stand elsewhere: a network trained on one format must not read another. 1 is the observation
/// without [`places`] and [`facts`]; 2 has them, and the ability Trace shows on the Pokémon it copied; 3 has damage
/// numbers ([`crate::damage_rows`]) for a status that came before the field an ability sets, where 2 has none.
pub const OBSERVATION_FORMAT: u32 = 3;
/// Floats per Pokémon in [`observation`]: HP fraction, fainted, seen,
/// active, status one-hot (none, burn, paralysis, poison, toxic, sleep,
/// freeze), the seven boost stages over 6, Mega Evolved.
pub const MON_FLOATS: usize = 4 + 7 + 7 + 1;
/// Length of [`observation`]: two sides of six Pokémon and their six side
/// conditions (Tailwind, Reflect, Light Screen, Aurora Veil, Wide Guard,
/// Quick Guard), then weather (rain, sun, sand, snow), terrain (grassy,
/// psychic, electric, misty), Trick Room and Gravity.
pub const OBS_LEN: usize = 2 * (6 * MON_FLOATS + 6) + 4 + 4 + 2;
/// Integers per Pokémon in [`ids`]: species, item, ability, four moves.
pub const MON_IDS: usize = 7;
/// Length of [`ids`]: two sides of six Pokémon.
pub const IDS_LEN: usize = 2 * 6 * MON_IDS;
/// Integers per Pokémon in [`places`]: place, team position.
pub const MON_PLACES: usize = 2;
/// Length of [`places`]: two sides of six Pokémon.
pub const PLACES_LEN: usize = 2 * 6 * MON_PLACES;
/// The effects on a Pokémon that [`facts`] gives a number each, by the name
/// the tracker keeps them under. Perish Song, Stockpile and Supreme Overlord
/// have a count instead; an effect missing here is counted as "other".
pub const VOLATILES: [&str; 40] = [
    "aquaring",
    "attract",
    "charge",
    "commanded",
    "commanding",
    "confusion",
    "curse",
    "destinybond",
    "disable",
    "dragoncheer",
    "encore",
    "endure",
    "flashfire",
    "focusenergy",
    "gastroacid",
    "glaiverush",
    "healblock",
    "imprison",
    "ingrain",
    "leechseed",
    "magnetrise",
    "minimize",
    "mustrecharge",
    "noretreat",
    "octolock",
    "partiallytrapped",
    "powertrick",
    "saltcure",
    "slowstart",
    "smackdown",
    "substitute",
    "syrupbomb",
    "taunt",
    "throatchop",
    "torment",
    "trapped",
    "twoturnmove",
    "typechange",
    "uproar",
    "yawn",
];
/// Integers per Pokémon row in [`facts`].
pub const MON_FACTS: usize = 21;
/// Integers per place on the field in [`facts`].
pub const PLACE_FACTS: usize = 25 + VOLATILES.len();
/// Integers per side in [`facts`], after its Pokémon and its places.
pub const SIDE_FACTS: usize = 24;
/// Integers for the field in [`facts`], after both sides.
pub const FIELD_FACTS: usize = 10;
/// Length of [`facts`].
pub const FACTS_LEN: usize = 2 * (6 * MON_FACTS + 2 * PLACE_FACTS + SIDE_FACTS) + FIELD_FACTS;
/// Integers per active slot in [`action_row`]: kind (0 pass, 1 move,
/// 2 switch, 3 Struggle or recharge), index (the move's slot 1 to 4, or the
/// team position 1 to 6 to switch to), target (foes 1 and 2, allies -1 and
/// -2, 0 for none), Mega Evolution (0 or 1).
pub const ACTION_FIELDS: usize = 4;

/// Append the view's [`OBS_LEN`] floats to `out`.
pub fn observation(t: &Tracker, out: &mut Vec<f32>) {
    let start = out.len();
    let flag = |b: bool| b as u8 as f32;
    for side in [t.me, 1 - t.me] {
        let sv = &t.sides[side];
        for i in 0..6 {
            let Some(m) = sv.mons.get(i) else {
                out.extend(std::iter::repeat_n(0.0, MON_FLOATS));
                continue;
            };
            out.push(if m.maxhp > 0 {
                m.hp as f32 / m.maxhp as f32
            } else {
                0.0
            });
            out.push(flag(m.fainted));
            out.push(flag(m.seen));
            out.push(flag(m.slot.is_some()));
            let status = match m.status {
                Status::None | Status::Fnt => 0,
                Status::Brn => 1,
                Status::Par => 2,
                Status::Psn => 3,
                Status::Tox => 4,
                Status::Slp => 5,
                Status::Frz => 6,
            };
            out.extend((0..7).map(|k| flag(k == status)));
            out.extend(m.boosts.iter().map(|&b| b as f32 / 6.0));
            out.push(flag(m.mega));
        }
        for c in SideCond::ALL {
            out.push(flag(sv.conditions.iter().any(|(k, _)| *k == c)));
        }
    }
    let weather = t.field.weather.map(|(w, _)| w as usize);
    out.extend((0..4).map(|k| flag(weather == Some(k))));
    let terrain = t.field.terrain.map(|(x, _)| x as usize);
    out.extend((0..4).map(|k| flag(terrain == Some(k))));
    out.push(flag(t.field.trick_room.is_some()));
    out.push(flag(t.field.gravity.is_some()));
    debug_assert_eq!(out.len() - start, OBS_LEN);
}

/// Append the view's [`IDS_LEN`] categorical values to `out`. Each is a
/// dex index plus one (0: unknown), except the item: 0 unknown, 1 known to
/// hold nothing, else the item's index plus two. The dex sizes bound them
/// (`Dex.vocab()` in Python).
pub fn ids(t: &Tracker, out: &mut Vec<i16>) {
    let start = out.len();
    for side in [t.me, 1 - t.me] {
        let sv = &t.sides[side];
        for i in 0..6 {
            let Some(m) = sv.mons.get(i) else {
                out.extend(std::iter::repeat_n(0, MON_IDS));
                continue;
            };
            out.push(m.species.map_or(0, |x| x as i16 + 1));
            out.push(match m.item {
                ItemView::Unknown => 0,
                ItemView::None => 1,
                ItemView::Known(x) => x as i16 + 2,
            });
            out.push(m.ability.map_or(0, |x| x as i16 + 1));
            for k in 0..4 {
                out.push(m.moves.get(k).map_or(0, |mv| mv.id as i16 + 1));
            }
        }
    }
    debug_assert_eq!(out.len() - start, IDS_LEN);
}

/// Append the view's [`PLACES_LEN`] places to `out`, for the Pokémon rows of
/// [`observation`] and [`ids`], in the numbers [`action_row`] uses:
///
/// - place: the target number that names the Pokémon. A foe is 1 in the first
///   slot and 2 in the second; one's own is -1 in the first slot (whose part
///   of a choice comes first) and -2 in the second; 0 off the field (a
///   fainted Pokémon has left it).
/// - team position: for one's own Pokémon the index a switch names, 1 to 6
///   in the order of the latest request (1 and 2 are the slots, also while a
///   fainted Pokémon waits there to be replaced); 0 for a foe, whose order
///   the player does not see.
pub fn places(t: &Tracker, out: &mut Vec<i8>) {
    let start = out.len();
    for (side, sign) in [(t.me, -1), (1 - t.me, 1)] {
        let sv = &t.sides[side];
        for i in 0..6 {
            let m = sv.mons.get(i);
            let place = m.and_then(|m| m.slot).map_or(0, |k| sign * (k as i8 + 1));
            let position = m
                .and_then(|m| m.team_pos)
                .filter(|_| side == t.me)
                .map_or(0, |k| k as i8 + 1);
            out.extend([place, position]);
        }
    }
    debug_assert_eq!(out.len() - start, PLACES_LEN);
}

/// Append the view's [`FACTS_LEN`] further facts to `out`: one's own side,
/// the foe's, then the field. "Age" is 0 when a thing is absent, else 1 plus
/// the end-of-turn phases since it started; ids are dex indices plus one, 0
/// for none or unknown.
///
/// Per side, six Pokémon rows as in [`ids`], [`MON_FACTS`] each:
///
/// | at | value |
/// |---|---|
/// | 0 | level |
/// | 1 | gender: 1 male, 2 female, 0 neither or unknown |
/// | 2 | max HP (own side, else 0) |
/// | 3..8 | Attack, Defense, Sp. Atk, Sp. Def, Speed (own side, else 0) |
/// | 8..12 | PP left of the four moves of [`ids`], as last shown by a request; -1 unknown |
/// | 12..16 | times each of them was seen used |
/// | 16 | ability it goes back to when it leaves |
/// | 17 | item last seen leaving it |
/// | 18 | Battle Bond has boosted |
/// | 19 | a berry Cud Chew may eat again |
/// | 20 | known moves past the fourth, which [`ids`] leaves out |
///
/// then its two places, first and second slot, [`PLACE_FACTS`] each, all 0
/// when nobody stands there:
///
/// | at | value |
/// |---|---|
/// | 0 | the Pokémon's row, 1 to 6 (7: past the sixth) |
/// | 1 | last move |
/// | 2 | species it transformed into |
/// | 3, 4 | types a type change gave it |
/// | 5 | added type |
/// | 6 | 1 plus the turns since it came in |
/// | 7 | uses in a row of a rampage |
/// | 8 | Ally Switch's counter |
/// | 9 | has no move left this turn (a forced switch during a turn) |
/// | 10 | came in this turn |
/// | 11 | was hurt this turn |
/// | 12, 13 | a stat rose, fell this turn |
/// | 14 | its Illusion was broken |
/// | 15 | the foe sees it as another Pokémon, or it is known to be shown so |
/// | 16 | the one that binds it holds a Binding Band |
/// | 17 | cannot switch out, as far as the view knows |
/// | 18..21 | full length of Taunt, Encore, Disable, 0 unknown |
/// | 21 | 1 plus its Perish Song count |
/// | 22 | layers of Stockpile |
/// | 23 | fainted allies Supreme Overlord counts |
/// | 24 | effects not in [`VOLATILES`] |
/// | 25.. | each of [`VOLATILES`]: its age, 1 when the start is unknown |
///
/// then [`SIDE_FACTS`]: the ages of the six side conditions of
/// [`observation`] and of Safeguard; layers of Spikes and Toxic Spikes;
/// Stealth Rock; Sticky Web; Pokémon brought; for each slot the age of a
/// Wish, a waiting Healing Wish, the age of a Future Sight; and for each slot
/// what the request says: trapped, maybe trapped, maybe disabled (own side).
///
/// Last [`FIELD_FACTS`]: the turn; whether its end-of-turn phase is over; the
/// ages of weather, terrain, Trick Room, Gravity, Magic Room, Wonder Room and
/// Fairy Lock; whether team sheets are open.
pub fn facts(t: &Tracker, out: &mut Vec<i16>) {
    let start = out.len();
    let small = |x: u32| x.min(i16::MAX as u32) as i16;
    let id = |x: Option<u16>| x.map_or(0, |x| x as i16 + 1);
    let age = |since: Option<u32>| since.map_or(0, |s| small(1 + t.residuals_since(s)));
    for side in [t.me, 1 - t.me] {
        let (sv, own) = (&t.sides[side], side == t.me);
        for i in 0..6 {
            let Some(m) = sv.mons.get(i) else {
                out.extend([0; MON_FACTS]);
                continue;
            };
            out.push(m.level as i16);
            out.push(match m.gender {
                Some('M') => 1,
                Some('F') => 2,
                _ => 0,
            });
            out.push(if own { m.maxhp as i16 } else { 0 });
            out.extend(m.stats.unwrap_or_default().map(|x| x as i16));
            let moves = |f: &dyn Fn(&crate::tracker::MoveView) -> i16, none: i16| -> [i16; 4] {
                std::array::from_fn(|k| m.moves.get(k).map_or(none, f))
            };
            out.extend(moves(&|mv| mv.pp.map_or(-1, i16::from), -1));
            out.extend(moves(&|mv| small(mv.uses as u32), 0));
            out.push(id(m.base_ability));
            out.push(id(m.prev_item));
            out.push(m.bond_triggered as i16);
            out.push(m.cud_chew as i16);
            out.push(m.moves.len().saturating_sub(4) as i16);
        }
        for slot in 0..2 {
            match sv.mons.iter().position(|m| m.slot == Some(slot)) {
                Some(k) => place_facts(t, side, k, out),
                None => out.extend([0; PLACE_FACTS]),
            }
        }
        out.extend(SideCond::ALL.map(|c| age(sv.condition_since(c))));
        out.push(age(sv.safeguard));
        out.push(sv.spikes as i16);
        out.push(sv.toxic_spikes as i16);
        out.push(sv.stealth_rock as i16);
        out.push(sv.sticky_web as i16);
        out.push(sv.team_size as i16);
        for slot in &sv.slots {
            out.extend([age(slot.wish), slot.healing_wish as i16, age(slot.future)]);
        }
        for r in t.request {
            let said = [r.trapped, r.maybe_trapped, r.maybe_disabled];
            out.extend(said.map(|x| (own && x) as i16));
        }
    }
    out.push(small(t.turn));
    out.push(t.upkeep_done as i16);
    out.push(age(t.field.weather.map(|(_, s)| s)));
    out.push(age(t.field.terrain.map(|(_, s)| s)));
    out.push(age(t.field.trick_room));
    out.push(age(t.field.gravity));
    out.push(age(t.field.magic_room));
    out.push(age(t.field.wonder_room));
    out.push(age(t.field.fairy_lock));
    out.push(t.open_sheets as i16);
    debug_assert_eq!(out.len() - start, FACTS_LEN);
}

/// The [`PLACE_FACTS`] of the Pokémon in row `k` of `side`, which is on the
/// field (the second table of [`facts`]).
fn place_facts(t: &Tracker, side: usize, k: usize, out: &mut Vec<i16>) {
    let m: &MonView = &t.sides[side].mons[k];
    let start = out.len();
    let small = |x: u32| x.min(i16::MAX as u32) as i16;
    let id = |x: Option<u16>| x.map_or(0, |x| x as i16 + 1);
    let ty = |i: usize| m.types.as_ref().and_then(|v| v.get(i)).copied();
    out.push(k.min(6) as i16 + 1);
    out.push(id(m.last_move));
    out.push(id(m.transformed));
    out.push(id(ty(0).map(u16::from)));
    out.push(id(ty(1).map(u16::from)));
    out.push(id(m.added_type.map(u16::from)));
    out.push(small(1 + t.turn.saturating_sub(m.entered_turn)));
    out.push(m.locked.map_or(0, |(uses, _)| uses as i16));
    out.push(
        m.ally_switch
            .map_or(0, |(counter, _)| small(counter as u32)),
    );
    let flags = [
        m.acted_this_turn,
        m.entered_this_turn,
        m.hurt_this_turn,
        m.stats_raised_this_turn,
        m.stats_lowered_this_turn,
        m.illusion_broken,
        m.shown_as.is_some(),
        m.bound_band,
        t.trap_state(side, k).0,
    ];
    out.extend(flags.map(i16::from));
    out.extend(["taunt", "encore", "disable"].map(|v| m.volatile_length(v).map_or(0, i16::from)));
    // The counts and the effects, whose places are filled as they are met.
    let counts = out.len();
    out.extend([0; 4 + VOLATILES.len()]);
    let counted = |v: &str, name: &str| -> Option<i16> { v.strip_prefix(name)?.parse().ok() };
    for v in &m.volatiles {
        if let Ok(at) = VOLATILES.binary_search(&v.as_str()) {
            out[counts + 4 + at] = m
                .volatile_since(v)
                .map_or(1, |s| small(1 + t.residuals_since(s)));
        } else if let Some(n) = counted(v, "perish") {
            out[counts] = n + 1;
        } else if let Some(n) = counted(v, "stockpile") {
            out[counts + 1] = n;
        } else if let Some(n) = counted(v, "fallen") {
            out[counts + 2] = n;
        } else {
            out[counts + 3] += 1;
        }
    }
    debug_assert_eq!(out.len() - start, PLACE_FACTS);
}

/// Append a joint choice's [`ACTION_FIELDS`] values per slot to `out`.
pub fn action_row(choice: &[SlotChoice], out: &mut Vec<i8>) {
    for c in choice {
        match *c {
            SlotChoice::Pass => out.extend([0, 0, 0, 0]),
            SlotChoice::Switch { index } => out.extend([2, index as i8 + 1, 0, 0]),
            SlotChoice::Move { slot, target, mega } if slot >= RECHARGE => {
                out.extend([3, 1, target, mega as i8])
            }
            SlotChoice::Move { slot, target, mega } => {
                out.extend([1, slot as i8 + 1, target, mega as i8])
            }
        }
    }
}
