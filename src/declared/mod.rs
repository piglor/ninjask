//! The declared-state layer: the engine behind Areneon's mechanics probe interface.
//!
//! Areneon asks "what does this attacker's move do to this defender in this declared state"
//! (`damage`), "in what order do these declared actions go" (`speed_order`), "does this move work, and
//! with what chance" (`move_outcome`) and "what are this set's stats" (`stats`), for declared sets and an absolute declared state, never a live
//! battle. Pokémon Showdown answers by building a scenario battle and reading its own values
//! (the *probe*, about 1 to 2 ms a query); this module answers the same questions from this
//! engine's calculators ([`crate::calc`], about 10 us a query), through a scenario battle of
//! its own that it builds and declares the same way:
//!
//! 1. two Pokémon a side (a damage query's partner has the species and nothing else: no
//!    ability, no item), started at once with no Team Preview, on Showdown's scenario seed;
//! 2. each combatant's declared Mega Evolution (the engine's own `runMegaEvo`), HP, major status
//!    (the engine's own `SetStatus` events, type immunities ignored: an observed fact) and
//!    stat stages;
//! 3. the declared field, absolute: weather, terrain, Trick Room and the four side conditions
//!    cleared and set through the engine's own setters, so a forme change a weather starts
//!    (Forecast, Mimicry, Flower Gift) happens as it does in play;
//! 4. the stages and items put back after every Evolution (a Mega's ability can lower a stage
//!    or consume an item, and the declaration is absolute).
//!
//! **This layer never guesses.** What it cannot declare the way the reference does, a move whose
//! pre-hit steps it does not model, a state the engine refuses, a history block, is an
//! [`Outcome::Abstain`] naming its entity, and the caller routes that query to the Showdown probe
//! (Showdown stays the oracle and the only authority; the admission ledger is per entity). What
//! it answers it answers in the probe's own closed vocabulary (`computed`, or `unsupported` with
//! the probe's reason), so a result differs from the probe's in no byte.
//!
//! The layer holds no table of game content: every id comes from the [`Dex`] export of the pinned
//! Showdown, every number from the engine. The wire form is [`wire`].

mod classify;
pub(crate) mod damage;
mod history;
mod move_outcome;
mod outcome;
#[cfg(feature = "python")]
pub(crate) mod python;
mod scenario;
mod spec;
mod speed;
mod stats;
pub mod wire;

pub use outcome::{Abstain, ActionOut, Answer, CritChance, Ko, Outcome, Reason, StatsOut};
pub use spec::{
    Action, Combatant, FieldState, History, Query, SetSpec, SideState, Stages, TargetRef,
};

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;
use std::sync::{Arc, OnceLock};

use crate::battle::{Battle, Team};
use crate::dex::team::MonSet;
use crate::dex::types::{AbilityId, ItemId};
use crate::dex::{Dex, IdHasher};
use crate::rng::Rng;

/// A registered set: the engine's `MonSet`, the partner of a damage query's scenario (the same
/// species and moves, no ability, no item), and the item the set declares.
pub(crate) struct Registered {
    pub(crate) mon: MonSet,
    pub(crate) partner: MonSet,
    pub(crate) item: Option<ItemId>,
    /// The two of them ready for a battle, made when first asked for; `None` when the engine does not play them.
    pub(crate) team: OnceLock<Option<Team>>,
}

/// The mechanics config's `ko_blockers`: items and abilities (engine ids) after which the KO
/// counts of a damage answer are withheld.
#[derive(Clone, Debug, Default)]
pub struct KoBlockers {
    pub items: HashSet<String>,
    pub abilities: HashSet<String>,
}

/// How many started scenarios are kept before the older ones are forgotten, at most twice as many in all (a started
/// scenario is a pure function of its key, so forgetting only costs time).
const START_LIMIT: usize = 4096;

/// Counters for diagnostics; no answer depends on them.
#[derive(Clone, Debug, Default)]
pub struct Counts {
    pub answered: u64,
    pub unsupported: u64,
    pub abstained: u64,
    pub started: u64,
    pub reused: u64,
    /// Abstentions by entity.
    pub by_entity: HashMap<String, u64>,
}

pub struct Prober {
    pub(crate) dex: Arc<Dex>,
    pub(crate) sets: Vec<Option<Registered>>,
    pub(crate) blockers: KoBlockers,
    pub(crate) starts: HashMap<Vec<u32>, Battle>,
    /// The scenarios kept before `starts` was last full: one still in use moves back.
    pub(crate) old_starts: HashMap<Vec<u32>, Battle>,
    /// The pairs of sets asked for once since this was last emptied: a start is kept when it is asked for again.
    pub(crate) asked_once: HashSet<[u32; 2], BuildHasherDefault<IdHasher>>,
    /// The generator every scenario starts with.
    pub(crate) scenario_rng: Option<Rng>,
    pub counts: Counts,
    /// How many started scenarios are kept ([`START_LIMIT`] unless set).
    pub(crate) start_limit: usize,
    /// The queue note of the last `move_outcome` query (see [`Prober::answer_observed`]).
    watch: move_outcome::QueueWatch,
    queue_read: Option<bool>,
}

impl Prober {
    pub fn new(dex: Arc<Dex>) -> Prober {
        Prober {
            dex,
            sets: Vec::new(),
            blockers: KoBlockers::default(),
            starts: HashMap::new(),
            old_starts: HashMap::new(),
            asked_once: HashSet::default(),
            scenario_rng: scenario::first_rng(),
            counts: Counts::default(),
            start_limit: START_LIMIT,
            watch: move_outcome::QueueWatch::default(),
            queue_read: None,
        }
    }

    pub fn set_ko_blockers(&mut self, blockers: KoBlockers) {
        self.blockers = blockers;
    }

    pub(crate) fn clear_starts_if_full(&mut self) {
        if self.starts.len() >= self.start_limit {
            self.old_starts = std::mem::take(&mut self.starts);
        }
    }

    /// Register set number `id`. A set the dex does not know (an unknown species, item, ability
    /// or move) is an error naming the field; queries over it are abstained.
    pub fn register_set(&mut self, id: u32, spec: &SetSpec) -> Result<(), String> {
        let dex = &self.dex;
        let species = dex
            .species_id(&spec.species)
            .ok_or_else(|| format!("unknown species {}", spec.species))?;
        let item = if spec.item.is_empty() {
            None
        } else {
            Some(
                dex.item_id(&spec.item)
                    .ok_or_else(|| format!("unknown item {}", spec.item))?,
            )
        };
        let ability = dex
            .ability_id(&spec.ability)
            .ok_or_else(|| format!("unknown ability {}", spec.ability))?;
        let no_ability = dex
            .ability_id("noability")
            .ok_or_else(|| "the dex has no No Ability".to_string())?;
        let mut moves = Vec::with_capacity(spec.moves.len());
        for m in &spec.moves {
            moves.push(dex.move_id(m).ok_or_else(|| format!("unknown move {m}"))?);
        }
        let level = dex.format.level.or(spec.level).unwrap_or(100);
        // Showdown's Pokemon constructor: a nickname equal to the species name is none.
        let mon = MonSet {
            nickname: String::new(),
            species,
            item,
            ability,
            moves: moves.clone(),
            nature: spec.nature.clone(),
            points: spec.points,
            gender: spec.gender.clone(),
            level,
            shiny: false,
        };
        let slot = id as usize;
        if self.sets.len() <= slot {
            self.sets.resize_with(slot + 1, || None);
        }
        self.sets[slot] = Some(self.with_partner(mon, no_ability));
        // A started scenario that held the replaced set is stale.
        self.starts.clear();
        self.old_starts.clear();
        self.asked_once.clear();
        Ok(())
    }

    /// `mon` with the partner of a damage query (`partnerOf`): the species and nothing else of its own.
    fn with_partner(&self, mon: MonSet, no_ability: AbilityId) -> Registered {
        Registered {
            partner: MonSet {
                nickname: self.dex.species(mon.species).name.clone(),
                item: None,
                ability: no_ability,
                ..mon.clone()
            },
            item: mon.item,
            mon,
            team: OnceLock::new(),
        }
    }

    /// Enter a set the caller has in the engine's own form, after the last one; its number.
    pub(crate) fn add_set(&mut self, mon: MonSet) -> u32 {
        let no_ability = self.dex.ability_id("noability");
        let set = no_ability.map(|none| self.with_partner(mon, none));
        self.sets.push(set);
        self.sets.len() as u32 - 1
    }

    /// Forget every set, and the scenarios started with them.
    pub(crate) fn forget_sets(&mut self) {
        self.sets.clear();
        self.starts.clear();
        self.old_starts.clear();
        self.asked_once.clear();
    }

    /// Answer one query. Never panics on a refusal: an abstention is an outcome.
    pub fn answer(&mut self, query: &Query) -> Outcome {
        self.answer_observed(query).0
    }

    /// Compare a damage query's answer with the battle: every roll, without and with a crit, played through the same move step on the same
    /// declared state. A query without `hit_steps` leaves the two steps of the hit loop before the damage out of that play too.
    /// `None` for a query with nothing to compare (another kind, a refused or a multi-hit move).
    pub fn check(&mut self, query: &Query) -> Option<Result<(), String>> {
        match query {
            Query::Damage {
                attacker,
                defender,
                move_id,
                state,
                hit_steps,
            } => self.check_damage(attacker, defender, move_id, state, *hit_steps),
            _ => None,
        }
    }

    /// Answer one query and say what the engine's run did to the action queue. The note is for a `move_outcome` answer that
    /// ran and is `Some(true)` when the before-move event or the move step accessed the queue
    /// after the branch's other actions were queued, `Some(false)` when neither did: the answer then cannot depend on which later
    /// actions the branch queued. A `computed` answer always has one; an `unsupported` one only when it was decided after the
    /// queue was set up (a draw on a passing path, more than the path limit), which no corpus case reaches: every unsupported
    /// builder variant (2416 of the generator's 7711) is decided before, and has none. It is `None` for every other answer, and for one decided before the queue was set up (a tie
    /// of two actions): the reference leaves no note there either. It never changes the answer's bytes.
    pub fn answer_observed(&mut self, query: &Query) -> (Outcome, Option<bool>) {
        self.queue_read = None;
        let out = match query {
            Query::Stats { set } => self.stats(*set),
            Query::Damage {
                attacker,
                defender,
                move_id,
                state,
                hit_steps,
            } => self.damage(attacker, defender, move_id, state, *hit_steps),
            Query::SpeedOrder {
                sides,
                actions,
                state,
            } => self.speed_order(sides, actions, state),
            Query::MoveOutcome {
                sides,
                actions,
                asked,
                target,
                state,
                history,
            } => self.move_outcome(sides, actions, *asked, *target, state, history.as_ref()),
        };
        match &out {
            Outcome::Computed { .. } => self.counts.answered += 1,
            Outcome::Unsupported { .. } => self.counts.unsupported += 1,
            Outcome::Abstain { abstain } => {
                self.counts.abstained += 1;
                *self
                    .counts
                    .by_entity
                    .entry(abstain.entity.clone())
                    .or_insert(0) += 1;
            }
        }
        let note = match (&out, query) {
            (Outcome::Abstain { .. }, _)
            | (_, Query::Stats { .. } | Query::Damage { .. } | Query::SpeedOrder { .. }) => None,
            _ => self.queue_read,
        };
        (out, note)
    }
}
