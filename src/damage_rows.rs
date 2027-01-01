//! Damage numbers for a model, as integers: what each move of one's own
//! Pokémon on the field does to each foe there, and, when asked for, what
//! the foes' moves seen so far do to one's own.
//!
//! [`DamageRows::encode`] reads a [`Tracker`] and the player's own team, so a
//! number never holds more than the player knows. What a foe has not shown is
//! taken from one typical set ([`TypicalSet`], the caller's to choose), which
//! is the same for every foe and never the foe's own.
//!
//! The numbers are the declared-state layer's ([`crate::declared`]): the
//! battle's own move step, on a battle of its own with both Pokémon in the
//! state the player sees. What that layer does not answer with a number (a
//! move that hits several times, one of fixed damage, a Pokémon that is
//! transformed) is a row of the kind "no number", which is not "no damage".
//!
//! The rows, [`DAMAGE_LEN`] integers in two blocks of [`DAMAGE_VALUES`] each:
//!
//! 1. own moves: `[own slot 2][move 4][foe place 2][Mega Evolution 2]`;
//! 2. the foes' moves: `[foe place 2][move 4][own slot 2]`, all 0 unless
//!    [`TypicalSet::foe_moves`] is set.
//!
//! Slots, moves and places count as in [`crate::encode::action_row`] and
//! [`crate::encode::ids`], from 0. The row with Mega Evolution is the move of
//! a Pokémon that evolves this turn, and is there when it can.
//!
//! | at | value |
//! |---|---|
//! | 0 | kind: 0 no such row, 1 a number, 2 no number |
//! | 1 | the mean of the 16 rolls, without a critical hit |
//! | 2 | the highest roll |
//! | 3 | the lowest roll |
//! | 4 | the rolls that take all its HP; -1 when something may save it |
//!
//! Damage is in millionths of the HP the target has now, each roll capped at
//! all of it and every division rounded down.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;
use std::sync::Arc;

use serde::Deserialize;
use smallvec::SmallVec;

use crate::declared::damage::{Standing, StatusIn};
use crate::declared::{Combatant, FieldState, KoBlockers, Prober, SideState, Stages};
use crate::dex::team::{champions_stats, MonSet};
use crate::dex::types::*;
use crate::dex::{Dex, IdHasher};
use crate::kinds::{AbilityKind, ItemKind, MoveKind};
use crate::state::{SideCond, Terrain, Weather};
use crate::tracker::{ItemView, MonView, Tracker};

/// Integers per row.
pub const DAMAGE_VALUES: usize = 5;
/// Rows of one's own moves.
const OWN_ROWS: usize = 2 * MOVES * 2 * 2;
/// Rows of the foes' moves.
const FOE_ROWS: usize = 2 * MOVES * 2;
/// Length of what [`DamageRows::encode`] appends.
pub const DAMAGE_LEN: usize = (OWN_ROWS + FOE_ROWS) * DAMAGE_VALUES;
/// Moves per Pokémon in the rows.
const MOVES: usize = 4;
const PPM: u64 = 1_000_000;

/// The sets, and the answers, kept before they are forgotten. Every answer is
/// a function of its question, so forgetting costs time and changes nothing.
const KEPT_SETS: usize = 8192;
const KEPT_ANSWERS: usize = 65_536;
/// Started battles are the large ones of what is kept.
const KEPT_STARTS: usize = 1024;

/// What a foe is taken to have where it has shown nothing.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TypicalSet {
    pub nature: String,
    /// Stat Points in Showdown's stat order.
    pub stat_points: [u16; 6],
    /// Which of its species' abilities, in the order of their ids.
    pub ability: Which,
    /// An item, or `None` for none.
    pub item: Option<String>,
    /// How a shown percentage becomes hit points.
    pub hp_rounding: Rounding,
    /// Items and abilities (ids) with which a count of the rolls that take
    /// all HP would say too much.
    #[serde(default)]
    pub ko_blockers: Blockers,
    /// Fill the second block too.
    #[serde(default)]
    pub foe_moves: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    First,
    Last,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Rounding {
    Floor,
    Nearest,
    Ceil,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Blockers {
    pub items: HashSet<String>,
    pub abilities: HashSet<String>,
}

/// A set as the table of sets tells it from others.
#[derive(Clone, PartialEq, Eq, Hash)]
struct SetKey {
    species: SpeciesId,
    item: Option<ItemId>,
    ability: AbilityId,
    level: u8,
    gender: Option<char>,
    /// One's own set by its moves, nature and points; `None` for a foe's,
    /// which has the typical ones (and no moves: what it holds back is not
    /// known, and no number reads them).
    own: Option<(SmallVec<[MoveId; 4]>, [u16; 6], String)>,
}

/// A Pokémon in the state the player sees.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Fighter {
    set: u32,
    /// The HP, or 0 for all of it.
    hp: u16,
    max: u16,
    status: Status,
    boosts: [i8; 5],
    mega: bool,
    /// The ability in force where the set gives another.
    ability: Option<AbilityId>,
}

/// The field as the numbers see it, one's own side first.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Field {
    weather: Option<Weather>,
    terrain: Option<Terrain>,
    trick_room: bool,
    /// Aurora Veil, Light Screen, Reflect, Tailwind.
    sides: [[bool; 4]; 2],
}

/// Who attacks whom, and where (one's own side first, whoever attacks).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Question {
    attacker: Fighter,
    defender: Fighter,
    field: Field,
    /// Whether the attacker is the foe.
    foe_attacks: bool,
}

/// The moves that damage a foe, in their places.
type Moves = [Option<MoveId>; MOVES];

/// Whose move it is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Own,
    /// One's own Pokémon's, which Mega Evolves this turn.
    OwnEvolving,
    Foe,
}

/// The keys are small numbers of this module's own, so the cheap hash of the dex does.
type Table<K, V> = HashMap<K, V, BuildHasherDefault<IdHasher>>;

/// The 16 rolls of a move, or `None` for one without a number.
type Rolls = Option<[u16; 16]>;

/// The rolls of the moves asked about, in their places, and what the state was when they fell; `None` for a state the engine
/// does not take.
#[derive(Clone, Copy)]
struct Answer {
    standing: Option<Standing>,
    rolls: [Rolls; MOVES],
}

/// What is kept of a question: the same, of every move asked about so far.
struct Kept {
    standing: Option<Standing>,
    rolls: SmallVec<[(MoveId, Rolls); MOVES]>,
}

impl Kept {
    /// The moves of `moves` not asked about yet.
    fn missing(&self, moves: Moves) -> Moves {
        if self.standing.is_none() {
            return [None; MOVES];
        }
        moves.map(|id| id.filter(|id| !self.rolls.iter().any(|(known, _)| known == id)))
    }

    fn answer(&self, moves: Moves) -> Answer {
        let rolls = moves.map(|id| {
            let (_, rolls) = self.rolls.iter().find(|(known, _)| Some(*known) == id)?;
            *rolls
        });
        Answer {
            standing: self.standing,
            rolls,
        }
    }
}

/// HP as a [`Fighter`] has it, in points.
fn full_or(hp: u16, max: u16) -> u16 {
    if hp == 0 {
        max
    } else {
        hp
    }
}

type Row = [i32; DAMAGE_VALUES];
const NO_ROW: Row = [0; DAMAGE_VALUES];
const NO_NUMBER: Row = [2, 0, 0, 0, 0];

/// A place on the field.
enum Place {
    Empty,
    /// Somebody, for whom there is no number.
    Unpriced,
    Fighter(Fighter),
}

/// Makes the rows, and keeps what it worked out for the next ones.
pub struct DamageRows {
    dex: Arc<Dex>,
    typical: TypicalSet,
    item: Option<ItemId>,
    no_ability: AbilityId,
    /// Each species' abilities, in the order the typical set tries them.
    abilities: Vec<SmallVec<[AbilityId; 3]>>,
    prober: Prober,
    sets: Table<SetKey, u32>,
    /// By set: whether its item or an ability of it asks for the HP ([`ability_asks_hp`], [`item_asks_hp`]).
    sets_ask_hp: Vec<bool>,
    answers: Table<Question, Kept>,
    /// The ability a foe with a status and an ability not shown can have.
    allowed: Table<(SetKey, Fighter, Field), Option<AbilityId>>,
    pub counts: RowCounts,
}

/// How much work the rows were; no row depends on it.
#[derive(Clone, Copy, Debug, Default)]
pub struct RowCounts {
    /// Pairs of Pokémon looked at, and those worked out anew.
    pub asked: u64,
    pub worked_out: u64,
    /// Moves worked out anew, and scenario battles started for them.
    pub moves: u64,
    pub started: u64,
}

impl DamageRows {
    /// Errors name an item or nature the format lacks.
    pub fn new(dex: Arc<Dex>, typical: TypicalSet) -> Result<DamageRows, String> {
        let item = match &typical.item {
            None => None,
            Some(name) => Some(
                dex.item_id(name)
                    .ok_or_else(|| format!("unknown item {name}"))?,
            ),
        };
        if crate::dex::team::nature_name(&typical.nature).is_empty() {
            return Err(format!("unknown nature {}", typical.nature));
        }
        let no_ability = dex
            .ability_id("noability")
            .ok_or("the format has no No Ability")?;
        let abilities = dex
            .species
            .iter()
            .map(|s| {
                let mut list: SmallVec<[AbilityId; 3]> = s
                    .abilities
                    .iter()
                    .filter_map(|(_, name)| dex.ability_id(name))
                    .collect();
                list.sort_by(|&a, &b| dex.ability(a).id.cmp(&dex.ability(b).id));
                list.dedup();
                if typical.ability == Which::Last {
                    list.reverse();
                }
                list
            })
            .collect();
        let mut prober = Prober::new(dex.clone());
        prober.start_limit = KEPT_STARTS;
        prober.set_ko_blockers(KoBlockers {
            items: typical.ko_blockers.items.clone(),
            abilities: typical.ko_blockers.abilities.clone(),
        });
        Ok(DamageRows {
            dex,
            typical,
            item,
            no_ability,
            abilities,
            prober,
            sets: Table::default(),
            sets_ask_hp: Vec::new(),
            answers: Table::default(),
            allowed: Table::default(),
            counts: RowCounts::default(),
        })
    }

    /// Append the [`DAMAGE_LEN`] integers of `t`'s view to `out`. `own` is
    /// the player's team as built. All 0 unless the player has moves to
    /// choose from.
    pub fn encode(&mut self, t: &Tracker, own: &[MonSet], out: &mut Vec<i32>) {
        let start = out.len();
        out.resize(start + DAMAGE_LEN, 0);
        if !t.chooses_moves {
            return;
        }
        if self.sets.len() > KEPT_SETS {
            self.sets.clear();
            self.sets_ask_hp.clear();
            self.answers.clear();
            self.allowed.clear();
            self.prober.forget_sets();
        }
        if self.answers.len() > KEPT_ANSWERS {
            self.answers.clear();
        }
        let out = &mut out[start..];
        let field = field_of(t);
        let mine: [Place; 2] = std::array::from_fn(|slot| self.own_place(t, own, slot));
        let foes: [Place; 2] = std::array::from_fn(|slot| self.foe_place(t, slot, field));
        let foes_attacks: [Moves; 2] = std::array::from_fn(|foe| {
            let m = t.sides[1 - t.me].active(foe);
            m.map_or([None; MOVES], |m| self.attacks(m))
        });
        let evolved = t.sides[t.me].mons.iter().any(|m| m.mega);
        for (slot, place) in mine.iter().enumerate() {
            let Some(m) = t.sides[t.me].active(slot) else {
                continue;
            };
            let moves = self.attacks(m);
            let evolves = !evolved
                && match m.item {
                    ItemView::Known(item) => own_set(&self.dex, own, m)
                        .is_some_and(|set| self.dex.mega_forme(item, set.species).is_some()),
                    _ => false,
                };
            for (foe, target) in foes.iter().enumerate() {
                if self.typical.foe_moves {
                    self.both_ways(place, target, field, [moves, foes_attacks[foe]]);
                }
                for mega in [false, true] {
                    if mega && !evolves {
                        continue;
                    }
                    let way = if mega { Way::OwnEvolving } else { Way::Own };
                    let rows = self.rows(place, target, field, moves, way);
                    for (k, row) in rows.iter().enumerate() {
                        let at = ((slot * MOVES + k) * 2 + foe) * 2 + mega as usize;
                        out[at * DAMAGE_VALUES..][..DAMAGE_VALUES].copy_from_slice(row);
                    }
                }
            }
        }
        if !self.typical.foe_moves {
            return;
        }
        let out = &mut out[OWN_ROWS * DAMAGE_VALUES..];
        for (foe, place) in foes.iter().enumerate() {
            let moves = foes_attacks[foe];
            for (slot, target) in mine.iter().enumerate() {
                let rows = self.rows(place, target, field, moves, Way::Foe);
                for (k, row) in rows.iter().enumerate() {
                    let at = (foe * MOVES + k) * 2 + slot;
                    out[at * DAMAGE_VALUES..][..DAMAGE_VALUES].copy_from_slice(row);
                }
            }
        }
    }

    /// The moves of `m` that damage a foe, in their places.
    fn attacks(&self, m: &MonView) -> Moves {
        use Target::*;
        std::array::from_fn(|k| {
            let id = m.moves.get(k)?.id;
            let mv = self.dex.mv(id);
            let reaches = matches!(
                mv.target,
                Normal | Any | AdjacentFoe | RandomNormal | AllAdjacentFoes | AllAdjacent
            );
            (mv.category != Category::Status && reaches).then_some(id)
        })
    }

    /// One attacker's rows against one target. `field` has one's own side first.
    fn rows(
        &mut self,
        attacker: &Place,
        defender: &Place,
        field: Field,
        moves: Moves,
        way: Way,
    ) -> [Row; MOVES] {
        let (attacker, defender) = match (attacker, defender) {
            (Place::Empty, _) | (_, Place::Empty) => return [NO_ROW; MOVES],
            (Place::Fighter(a), Place::Fighter(d)) => (a, d),
            _ => return moves.map(|id| if id.is_some() { NO_NUMBER } else { NO_ROW }),
        };
        if moves.iter().all(Option::is_none) {
            return [NO_ROW; MOVES];
        }
        self.counts.asked += 1;
        let mut question = self.question(attacker, defender, field, moves, way);
        let (a, d) = (question.attacker, question.defender);
        let mut kept = self.kept(&question, moves);
        let undisturbed = kept.standing.is_none_or(|s| {
            s.attacker_hp == full_or(a.hp, a.max) && s.defender_hp == full_or(d.hp, d.max)
        });
        if !undisturbed && (a.hp, d.hp) != (attacker.hp, defender.hp) {
            // Declaring the state changed the HP (a berry), by what depends on the HP itself.
            question.attacker.hp = attacker.hp;
            question.defender.hp = defender.hp;
            kept = self.kept(&question, moves);
        }
        let Some(standing) = kept.standing else {
            return moves.map(|id| if id.is_some() { NO_NUMBER } else { NO_ROW });
        };
        let hp = if undisturbed {
            full_or(defender.hp, standing.defender_max)
        } else {
            standing.defender_hp
        };
        std::array::from_fn(|k| match (moves[k], &kept.rolls[k]) {
            (None, _) => NO_ROW,
            (_, None) => NO_NUMBER,
            (_, Some(rolls)) => row_of(rolls, hp, standing.ko_blocked),
        })
    }

    /// What to work out for these moves. The rolls are kept for a band of HP, in which every HP has the same, and for
    /// any HP of a Pokémon that has nothing to ask for it.
    fn question(
        &self,
        attacker: &Fighter,
        defender: &Fighter,
        field: Field,
        moves: Moves,
        way: Way,
    ) -> Question {
        let (mut attacker, mut defender) = (*attacker, *defender);
        if way == Way::OwnEvolving {
            attacker.mega = true;
            // A gained ability gives way to the Mega forme's own; a
            // suppressed one stays suppressed.
            attacker.ability = attacker.ability.filter(|&a| a == self.no_ability);
        }
        let follows = |of: fn(MoveKind) -> bool| {
            let mut kinds = moves.iter().flatten();
            kinds.any(|&id| of(self.dex.move_kind[id as usize]))
        };
        if !follows(follows_user) {
            attacker.hp = self.band(&attacker);
        }
        if !follows(follows_target) {
            defender.hp = self.band(&defender);
        }
        Question {
            attacker,
            defender,
            field,
            foe_attacks: way == Way::Foe,
        }
    }

    /// Work out both ways between one's own Pokémon and a foe at once when neither is known: the state is the same, and
    /// declaring it is most of the work. [`DamageRows::rows`] then finds the answers.
    fn both_ways(&mut self, own: &Place, foe: &Place, field: Field, moves: [Moves; 2]) {
        let (Place::Fighter(own), Place::Fighter(foe)) = (own, foe) else {
            return;
        };
        if moves.iter().any(|moves| moves.iter().all(Option::is_none)) {
            return;
        }
        let out = self.question(own, foe, field, moves[0], Way::Own);
        let back = self.question(foe, own, field, moves[1], Way::Foe);
        // Moves that follow the HP need its exact number, which the other way may not.
        if (out.attacker, out.defender) != (back.defender, back.attacker) {
            return;
        }
        let missing = [self.missing(&out, moves[0]), self.missing(&back, moves[1])];
        if missing
            .iter()
            .any(|moves| moves.iter().all(Option::is_none))
        {
            return;
        }
        let [there, here] = self.work_out(&out.attacker, &out.defender, field, missing);
        self.keep(out, missing[0], there);
        self.keep(back, missing[1], here);
    }

    /// The HP to ask about for a Pokémon that has `f.hp`, moves that follow it aside.
    fn band(&self, f: &Fighter) -> u16 {
        let asks = self.sets_ask_hp[f.set as usize]
            || f.ability.is_some_and(|a| ability_asks_hp(&self.dex, a));
        if asks {
            banded(f.hp, f.max)
        } else {
            0
        }
    }

    /// The moves of `moves` for which there is no answer to `question` yet.
    fn missing(&self, question: &Question, moves: Moves) -> Moves {
        self.answers
            .get(question)
            .map_or(moves, |kept| kept.missing(moves))
    }

    /// Keep the answer for `moves`, which were missing.
    fn keep(&mut self, question: Question, moves: Moves, answer: Answer) {
        let kept = self.answers.entry(question).or_insert_with(|| Kept {
            standing: answer.standing,
            rolls: SmallVec::new(),
        });
        for (id, rolls) in moves.into_iter().zip(answer.rolls) {
            if let Some(id) = id {
                kept.rolls.push((id, rolls));
            }
        }
    }

    /// The answer to `question` for `moves`; those that are new are worked out.
    fn kept(&mut self, question: &Question, moves: Moves) -> Answer {
        let missing = self.missing(question, moves);
        if missing.iter().any(Option::is_some) {
            let q = question;
            let answer = if q.foe_attacks {
                self.work_out(&q.defender, &q.attacker, q.field, [[None; MOVES], missing])[1]
            } else {
                self.work_out(&q.attacker, &q.defender, q.field, [missing, [None; MOVES]])[0]
            };
            self.keep(*question, missing, answer);
        }
        self.answers.get(question).map_or(
            Answer {
                standing: None,
                rolls: [None; MOVES],
            },
            |kept| kept.answer(moves),
        )
    }

    /// The rolls of one's own Pokémon's moves on a foe, and of the foe's on it.
    fn work_out(
        &mut self,
        own: &Fighter,
        foe: &Fighter,
        field: Field,
        moves: [Moves; 2],
    ) -> [Answer; 2] {
        let ids = moves.map(|moves| -> SmallVec<[MoveId; MOVES]> {
            moves.iter().flatten().copied().collect()
        });
        self.counts.worked_out += 1;
        self.counts.moves += ids.iter().map(|ids| ids.len() as u64).sum::<u64>();
        let mut answers = [[None; MOVES]; 2];
        let (own, foe) = (self.combatant(own), self.combatant(foe));
        // A state the engine does not take has no number for any move.
        let standing = self
            .prober
            .rolls_of_moves(
                &own,
                &foe,
                &field_state(&field),
                [&ids[0], &ids[1]],
                &mut answers,
            )
            .ok();
        self.counts.started = self.prober.counts.started;
        std::array::from_fn(|way| {
            let mut answers = answers[way].into_iter();
            let rolls = moves[way].map(|id| {
                let rolls: [u32; 16] = id.and_then(|_| answers.next())??;
                Some(rolls.map(|roll| roll.min(u16::MAX as u32) as u16))
            });
            Answer {
                standing: standing.map(|standing| standing[way]),
                rolls,
            }
        })
    }

    fn combatant(&self, f: &Fighter) -> Combatant {
        let [atk, def, spa, spd, spe] = f.boosts;
        Combatant {
            set: f.set,
            boosts: Stages {
                atk,
                def,
                spa,
                spd,
                spe,
            },
            status: (f.status != Status::None).then(|| f.status.id().to_string()),
            hp: (f.hp > 0).then_some(f.hp as u32),
            mega: f.mega,
            ability: f.ability.map(|a| self.dex.ability(a).id.clone()),
        }
    }

    /// The number of a set in the table, entered if it is new.
    fn set(&mut self, key: &SetKey) -> u32 {
        if let Some(&id) = self.sets.get(key) {
            return id;
        }
        let (moves, points, nature) = match &key.own {
            Some((moves, points, nature)) => (moves.to_vec(), *points, nature.clone()),
            None => (
                Vec::new(),
                self.typical.stat_points,
                self.typical.nature.clone(),
            ),
        };
        let id = self.prober.add_set(MonSet {
            nickname: String::new(),
            species: key.species,
            item: key.item,
            ability: key.ability,
            moves,
            nature,
            points,
            gender: key.gender.map_or_else(String::new, String::from),
            level: key.level,
            shiny: false,
        });
        self.sets.insert(key.clone(), id);
        // With a Mega Stone, the forme's ability may be the one in force.
        let forme = key
            .item
            .and_then(|item| self.dex.mega_forme(item, key.species));
        let evolved = self.given(forme);
        let asks = key.item.is_some_and(|item| item_asks_hp(&self.dex, item))
            || [Some(key.ability), evolved]
                .into_iter()
                .flatten()
                .any(|a| ability_asks_hp(&self.dex, a));
        debug_assert_eq!(id as usize, self.sets_ask_hp.len());
        self.sets_ask_hp.push(asks);
        id
    }

    /// The ability of `species`' Mega forme.
    fn given(&self, species: Option<SpeciesId>) -> Option<AbilityId> {
        self.abilities[species? as usize].first().copied()
    }

    /// The ability to declare for a Pokémon whose set gives `given`.
    fn in_force(&self, m: &MonView, given: Option<AbilityId>) -> Option<AbilityId> {
        if m.volatiles.iter().any(|v| v == "gastroacid") {
            return Some(self.no_ability);
        }
        if m.ability.is_none() && (m.ability_swapped || m.base_ability.is_some()) {
            // It gave its own away for one that was not shown.
            return Some(self.no_ability);
        }
        m.ability.filter(|&a| Some(a) != given)
    }

    fn own_place(&mut self, t: &Tracker, own: &[MonSet], slot: usize) -> Place {
        let Some(m) = t.sides[t.me].active(slot).filter(|m| m.hp > 0) else {
            return Place::Empty;
        };
        let Some(set) = own_set(&self.dex, own, m).filter(|_| !changed(m)) else {
            return Place::Unpriced;
        };
        let species = self.battle_forme(m, set.species).unwrap_or(set.species);
        let id = self.set(&SetKey {
            species,
            item: match m.item {
                ItemView::Known(item) => Some(item),
                ItemView::None => None,
                ItemView::Unknown => set.item,
            },
            ability: set.ability,
            level: set.level,
            gender: set.gender.chars().next(),
            own: Some((
                set.moves.iter().copied().collect(),
                set.points,
                set.nature.clone(),
            )),
        });
        let given = if m.mega {
            self.given(m.species)
        } else {
            Some(set.ability)
        };
        Place::Fighter(Fighter {
            set: id,
            hp: if m.hp == m.maxhp { 0 } else { m.hp },
            max: m.maxhp,
            status: m.status,
            boosts: stages(m),
            mega: m.mega,
            ability: self.in_force(m, given),
        })
    }

    fn foe_place(&mut self, t: &Tracker, slot: usize, field: Field) -> Place {
        let Some(m) = t.sides[1 - t.me].active(slot).filter(|m| m.hp > 0) else {
            return Place::Empty;
        };
        let (Some(shown), false) = (m.species, changed(m)) else {
            return Place::Unpriced;
        };
        let dex = self.dex.clone();
        let sp = dex.species(shown);
        let item = match m.item {
            ItemView::Known(item) => Some(item),
            ItemView::None => None,
            ItemView::Unknown => self.item,
        };
        let species = if m.mega {
            // What its stone evolves into this forme.
            let base = item.and_then(|i| {
                let pairs = &dex.item(i).mega_stone;
                pairs.iter().find(|(_, mega)| *mega == sp.name)
            });
            let base = base.map_or(&sp.base_species, |(base, _)| base);
            match dex.species_id(base) {
                Some(id) => id,
                None => return Place::Unpriced,
            }
        } else {
            self.battle_forme(m, shown).unwrap_or(shown)
        };
        let mut key = SetKey {
            species,
            item,
            ability: self.no_ability,
            level: m.level,
            gender: m.gender,
            own: None,
        };
        let listed = &self.abilities[species as usize];
        let Some(&first) = listed.first() else {
            return Place::Unpriced;
        };
        let revealed = m.ability.filter(|a| !m.mega && listed.contains(a));
        key.ability = revealed.unwrap_or(first);
        let stats = champions_stats(
            &dex.species(species).base_stats,
            &self.typical.stat_points,
            dex.nature(&self.typical.nature),
        );
        let hp = self.shown_hp(m, stats[0]);
        let mut fighter = Fighter {
            set: 0,
            hp: if hp == stats[0] { 0 } else { hp },
            max: stats[0],
            status: m.status,
            boosts: stages(m),
            mega: m.mega,
            ability: None,
        };
        if m.status != Status::None && m.ability.is_none() {
            match self.allowed_ability(&key, fighter, field) {
                Some(ability) => key.ability = ability,
                None => return Place::Unpriced,
            }
        }
        fighter.set = self.set(&key);
        let given = if m.mega {
            self.given(Some(shown))
        } else {
            Some(key.ability)
        };
        fighter.ability = self.in_force(m, given);
        Place::Fighter(fighter)
    }

    /// The first ability, in the typical set's order, with which the Pokémon
    /// can have the status it is seen with. Where the field that its own
    /// ability sets keeps the status away with each of them (a Mega forme's
    /// Electric Terrain), the status came before the field.
    fn allowed_ability(&mut self, key: &SetKey, f: Fighter, field: Field) -> Option<AbilityId> {
        // Asked at full HP, whatever it has.
        let question = (key.clone(), Fighter { hp: 0, ..f }, field);
        if let Some(&known) = self.allowed.get(&question) {
            return known;
        }
        let found = [StatusIn::FieldOfAbilities, StatusIn::NoField]
            .into_iter()
            .find_map(|status_in| self.first_allowed(key, f, field, status_in));
        self.allowed.insert(question, found);
        found
    }

    fn first_allowed(
        &mut self,
        key: &SetKey,
        f: Fighter,
        field: Field,
        status_in: StatusIn,
    ) -> Option<AbilityId> {
        for ability in self.abilities[key.species as usize].clone() {
            let set = self.set(&SetKey {
                ability,
                ..key.clone()
            });
            let ill = self.combatant(&Fighter { set, hp: 0, ..f });
            let well = Combatant {
                status: None,
                ..ill.clone()
            };
            let state = field_state(&field);
            let refused = self
                .prober
                .takes_state(&well, &ill, &state, status_in)
                .is_err_and(|e| e.entity.starts_with("state:status"));
            if !refused {
                return Some(ability);
            }
        }
        None
    }

    /// The forme that exists only in battle and that `m` has now, if it is
    /// one of `species`; a Mega forme is declared instead.
    fn battle_forme(&self, m: &MonView, species: SpeciesId) -> Option<SpeciesId> {
        if m.mega {
            return None;
        }
        let base = &self.dex.species(species).base_species;
        [m.forme, m.species].into_iter().flatten().find(|&id| {
            let sp = self.dex.species(id);
            sp.battle_only && !sp.is_mega && sp.base_species == *base
        })
    }

    /// The hit points a foe shown at `m.hp` of `m.maxhp` has of `max`.
    fn shown_hp(&self, m: &MonView, max: u16) -> u16 {
        let (hp, of) = (m.hp as u32 * max as u32, m.maxhp.max(1) as u32);
        let hp = match self.typical.hp_rounding {
            Rounding::Floor => hp / of,
            Rounding::Nearest => (2 * hp + of) / (2 * of),
            Rounding::Ceil => hp.div_ceil(of),
        };
        hp.clamp(1, max as u32) as u16
    }
}

/// `m`'s set in its player's team, by the name a battle gives it.
fn own_set<'a>(dex: &Dex, own: &'a [MonSet], m: &MonView) -> Option<&'a MonSet> {
    own.iter().find(|set| {
        let sp = dex.species(set.species);
        if set.nickname.is_empty() || set.nickname == sp.name {
            m.name == sp.base_species
        } else {
            m.name == set.nickname
        }
    })
}

/// Whether `m` is no longer what its set says in a way no set can say:
/// transformed, or with other types.
fn changed(m: &MonView) -> bool {
    m.transformed.is_some() || m.types.is_some() || m.added_type.is_some()
}

fn stages(m: &MonView) -> [i8; 5] {
    std::array::from_fn(|k| m.boosts[k])
}

fn field_of(t: &Tracker) -> Field {
    let side = |s: usize| {
        let has = |c: SideCond| t.sides[s].conditions.iter().any(|(k, _)| *k == c);
        [
            SideCond::AuroraVeil,
            SideCond::LightScreen,
            SideCond::Reflect,
            SideCond::Tailwind,
        ]
        .map(has)
    };
    Field {
        weather: t.field.weather.map(|(w, _)| w),
        terrain: t.field.terrain.map(|(x, _)| x),
        trick_room: t.field.trick_room.is_some(),
        sides: [side(t.me), side(1 - t.me)],
    }
}

fn field_state(f: &Field) -> FieldState {
    let side = |[aurora_veil, light_screen, reflect, tailwind]: [bool; 4]| SideState {
        aurora_veil,
        light_screen,
        reflect,
        tailwind,
    };
    FieldState {
        weather: f.weather.map(|w| w.id().to_string()),
        terrain: f.terrain.map(|t| t.id().to_string()),
        trick_room: f.trick_room,
        sides: f.sides.map(side),
    }
}

/// The row of a move with these rolls against a target that has `hp`.
fn row_of(rolls: &[u16; 16], hp: u16, ko_blocked: bool) -> Row {
    let hp = hp.max(1);
    let (mut sum, mut highest, mut lowest, mut kos) = (0u64, 0u16, u16::MAX, 0);
    for &roll in rolls {
        let dealt = roll.min(hp);
        sum += dealt as u64;
        highest = highest.max(dealt);
        lowest = lowest.min(dealt);
        kos += (roll >= hp) as i32;
    }
    let share = |sum: u64, rolls: u64| (sum * PPM / (hp as u64 * rolls)) as i32;
    [
        1,
        share(sum, rolls.len() as u64),
        share(highest as u64, 1),
        share(lowest as u64, 1),
        if ko_blocked { -1 } else { kos },
    ]
}

/// The highest HP that no threshold tells from `hp` of `max`: full, a half, a third, 33 in 100 and a quarter are all that
/// the damage of a move asks for, unless it follows the HP itself ([`follows_user`], [`follows_target`]). 0 stays all of it.
fn banded(hp: u16, max: u16) -> u16 {
    let max = max as u32;
    [
        max / 4,
        max * 33 / 100,
        max / 3,
        max / 2,
        max.saturating_sub(1),
    ]
    .into_iter()
    .map(|top| top as u16)
    .find(|&top| hp <= top)
    .map_or(hp, |top| if hp == 0 { 0 } else { top })
}

/// Whether the damage of a hit can depend on the HP of a Pokémon through its ability: one that asks for it, or that becomes
/// another Pokémon's when it comes in.
pub fn ability_asks_hp(dex: &Dex, ability: AbilityId) -> bool {
    matches!(
        dex.ability_kind[ability as usize],
        AbilityKind::Multiscale
            | AbilityKind::Pinch(_)
            | AbilityKind::GaleWings
            | AbilityKind::Trace
            | AbilityKind::Imposter
    )
}

/// The same through its item.
pub fn item_asks_hp(dex: &Dex, item: ItemId) -> bool {
    matches!(
        dex.item_kind[item as usize],
        ItemKind::SitrusBerry | ItemKind::OranBerry
    )
}

/// The same through a move, by the user's HP or the target's.
pub fn move_asks_hp(dex: &Dex, id: MoveId) -> bool {
    let kind = dex.move_kind[id as usize];
    follows_user(kind) || follows_target(kind)
}

/// Moves whose power follows the user's HP, and those whose power follows the target's.
fn follows_user(kind: MoveKind) -> bool {
    matches!(kind, MoveKind::HpPower | MoveKind::LowHpPower)
}

fn follows_target(kind: MoveKind) -> bool {
    matches!(kind, MoveKind::HardPress | MoveKind::CrushGrip)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two HP of one band are on the same side of every threshold, and a band's own HP stays in it.
    #[test]
    fn a_band_is_told_apart_by_no_threshold() {
        let sides = |hp: u32, max: u32| {
            (
                hp == max,
                hp * 2 <= max,
                hp * 3 <= max,
                hp * 4 <= max,
                hp * 100 > max * 33,
            )
        };
        for max in 4..=400u16 {
            for hp in 1..max {
                let top = banded(hp, max);
                assert!(top >= hp && banded(top, max) == top, "{hp} of {max}");
                assert_eq!(
                    sides(hp as u32, max as u32),
                    sides(top as u32, max as u32),
                    "{hp} of {max}"
                );
            }
            assert_eq!(banded(0, max), 0);
        }
    }
}
