//! The declared-state layer's input: a set table and queries over it.
//!
//! The shapes mirror Areneon's `MechanicsQuery` (`damage`, `speed_order`, `move_outcome`, `stats`), with each
//! PokePaste replaced by the index of a set the caller registered first (the caller has judged
//! the paste: the engine's own validator is the authority on legality, never this crate). Every
//! struct refuses a field it does not know (`deny_unknown_fields`), so a query that carries
//! something this layer does not implement (a new field of a later contract) is refused, never
//! silently read without it. A `move_outcome` query's `history` is the caller's RESOLVED history (each unknown fact at one of
//! its ends, [`History`]); the facts this layer does not declare are abstentions (`history.rs`).

use serde::Deserialize;

/// One Pokémon as the caller's validator accepted it: names (any spelling `to_id` maps to an id),
/// Stat Points in Showdown's stat order (HP, Atk, Def, SpA, SpD, Spe), the format's level when
/// `level` is absent.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SetSpec {
    pub species: String,
    #[serde(default)]
    pub item: String,
    pub ability: String,
    pub moves: Vec<String>,
    pub nature: String,
    #[serde(default)]
    pub gender: String,
    pub points: [u16; 6],
    pub level: Option<u8>,
}

/// Absolute stat stages.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Stages {
    pub atk: i8,
    pub def: i8,
    pub spa: i8,
    pub spd: i8,
    pub spe: i8,
}

impl Stages {
    pub fn as_array(&self) -> [i8; 5] {
        [self.atk, self.def, self.spa, self.spd, self.spe]
    }
}

/// One Pokémon with its declared state.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Combatant {
    /// Index into the set table.
    pub set: u32,
    pub boosts: Stages,
    pub status: Option<String>,
    pub hp: Option<u32>,
    pub mega: bool,
    /// The ability in force (an engine id, `noability` for a suppressed one) where the set, or its Mega forme, gives another.
    /// Only a `damage` query answers it; the other kinds abstain.
    #[serde(default)]
    pub ability: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SideState {
    pub aurora_veil: bool,
    pub light_screen: bool,
    pub reflect: bool,
    pub tailwind: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FieldState {
    pub weather: Option<String>,
    pub terrain: Option<String>,
    pub trick_room: bool,
    pub sides: [SideState; 2],
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub side: usize,
    pub position: usize,
    /// A move id, or `None` for a switch.
    #[serde(rename = "move")]
    pub move_id: Option<String>,
    pub mega: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Query {
    Stats {
        set: u32,
    },
    Damage {
        attacker: Combatant,
        defender: Combatant,
        #[serde(rename = "move")]
        move_id: String,
        state: FieldState,
        /// The damage after the two steps the hit loop runs before it, the move's own `onTryHit` (Brick Break ends the screens) and
        /// `TryPrimaryHit` (a gem's boost). Without it, the damage on the declared state as it stands.
        #[serde(default)]
        hit_steps: bool,
    },
    SpeedOrder {
        sides: [Vec<Combatant>; 2],
        actions: Vec<Action>,
        state: FieldState,
    },
    MoveOutcome {
        sides: [Vec<Combatant>; 2],
        actions: Vec<Action>,
        /// The index in `actions` of the asked action (a move).
        asked: usize,
        target: TargetRef,
        state: FieldState,
        /// The resolved history of the query: absent is a fresh scenario.
        #[serde(default)]
        history: Option<History>,
    },
}

/// The Pokémon the asked move is aimed at.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TargetRef {
    pub side: usize,
    pub position: usize,
}

/// A fact that may be the JSON `null`: absent is `None`, `null` is `Some(None)`.
fn some_null<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// The facts of one Pokémon with every unknown fact resolved to one of its ends (Areneon's `CombatantFacts`). A list-valued
/// fact the layer does not declare (`attacked_by`, `volatiles`) is kept as the JSON it came as: only its emptiness is read.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Facts {
    pub move_actions: Option<u32>,
    pub stall_counter: Option<u32>,
    pub times_attacked: Option<u32>,
    pub hurt_this_turn: Option<bool>,
    pub attacked_by: Option<Vec<serde_json::Value>>,
    pub last_move_failed: Option<bool>,
    pub stats_raised_this_turn: Option<bool>,
    pub stats_lowered_this_turn: Option<bool>,
    pub ate_berry: Option<bool>,
    #[serde(default, deserialize_with = "some_null")]
    pub last_item: Option<Option<String>>,
    pub moves_used: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some_null")]
    pub last_move: Option<Option<String>>,
    pub volatiles: Option<Vec<serde_json::Value>>,
}

/// One declared Pokémon's facts: `place` counts the declared Pokémon side by side (the position a draw reports).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CombatantHistory {
    pub side: usize,
    pub position: usize,
    pub place: u32,
    pub facts: Facts,
}

/// One side's facts.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SideHistory {
    pub total_fainted: Option<u32>,
    pub pending_slots: Option<Vec<serde_json::Value>>,
}

/// A query's history with every unknown fact at one of its ends (Areneon's `ResolvedHistory`).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct History {
    /// The end a volatile's start draws answer at; only a declared volatile has draws, and the layer declares none.
    pub draws: Option<String>,
    pub turn: Option<u32>,
    #[serde(default, deserialize_with = "some_null")]
    pub field_last_move: Option<Option<String>>,
    pub sides: Vec<SideHistory>,
    pub combatants: Vec<CombatantHistory>,
}
