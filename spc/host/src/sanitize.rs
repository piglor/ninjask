//! Builds the "slice class" of battle states from real fork games: real teams, stats, hit points and boosts; abilities, items,
//! status, weather, volatiles and moves are put into the set the slice supports (see core/src/lib.rs). Everything is derived from
//! the fork's own dex registry (`AbilityKind`, `ItemKind`, `MoveKind`); no game id is written here.
use ninjask::battle::Team;
use ninjask::dex::types::*;
use ninjask::dex::Move;
use ninjask::kinds::*;
use ninjask::rng::Rng;
use ninjask::state::*;
use ninjask::{Battle, Dex};
use std::sync::Arc;

pub struct Xs(pub u64);
impl Xs {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn chance(&mut self, pct: usize) -> bool {
        self.below(100) < pct
    }
}

/// The dex-derived pools the sanitizer draws from.
pub struct Pools {
    pub abilities: Vec<AbilityId>, // supported abilities (the none ability first)
    pub items: Vec<ItemId>,        // supported items (None is a separate choice)
    pub moves: Vec<MoveId>,        // slice-plain damaging moves
}

pub fn slice_plain_move(dex: &Dex, m: &Move) -> bool {
    dex.move_kind[m.idx as usize] == MoveKind::Plain
        && m.category != Category::Status
        && m.target == Target::Normal
        && m.secondaries.is_empty()
        && m.drain.is_none()
        && m.recoil.is_none()
        && m.multihit.is_none()
        && m.self_boosts.is_none()
        && m.self_volatile.is_none()
        && m.boosts.is_none()
        && m.status.is_none()
        && m.volatile_status.is_none()
        && !m.will_crit
        && m.fixed_damage.is_none()
        && m.ohko.is_none()
        && !m.self_switch
        && !m.force_switch
        && !m.breaks_protect
        && !m.smart_target
        && m.override_offensive_stat.is_none()
        && m.override_defensive_stat.is_none()
        && !m.offensive_pokemon_is_target
        && m.self_boost_after.is_none()
        && !m.ignore_defensive
        && !m.ignore_evasion
        && !m.thaws_target
        && m.heal.is_none()
        && !m.has_sheer_force_boost
        && m.priority >= 0
}

pub fn ability_supported(k: AbilityKind) -> bool {
    matches!(k, AbilityKind::None | AbilityKind::Technician | AbilityKind::Adaptability | AbilityKind::ThickFat)
}
pub fn item_supported(k: ItemKind) -> bool {
    matches!(k, ItemKind::LifeOrb | ItemKind::Leftovers | ItemKind::TypeBoost(_) | ItemKind::CategoryBoost(_))
}

pub fn pools(dex: &Dex) -> Pools {
    Pools {
        abilities: (0..dex.abilities.len()).filter(|&i| ability_supported(dex.ability_kind[i])).map(|i| i as AbilityId).collect(),
        items: (0..dex.items.len()).filter(|&i| item_supported(dex.item_kind[i])).map(|i| i as ItemId).collect(),
        moves: dex.moves.iter().filter(|m| slice_plain_move(dex, m)).map(|m| m.idx).collect(),
    }
}

pub struct Cfg {
    pub p_status: usize,
    pub p_weather: usize,
    pub p_speed_tie: usize,
    pub p_low_hp: usize,
    pub p_item: usize,
    pub p_ability: usize,
}
pub const CFG: Cfg = Cfg { p_status: 30, p_weather: 50, p_speed_tie: 25, p_low_hp: 40, p_item: 70, p_ability: 60 };

/// Play `warm` real random turns of a real pair of pool teams, then put the four actives into the slice class.
/// Returns None when a side lacks two living actives (the state is skipped, counted by the caller).
pub fn build(dex: &Arc<Dex>, teams: &[Team], pools: &Pools, id: u64, warm: usize) -> Option<Battle> {
    let mut x = Xs(0x9E3779B97F4A7C15 ^ id.wrapping_mul(0xD1B54A32D192ED03));
    for _ in 0..4 { x.next(); }
    let (a, b) = (x.below(teams.len()), x.below(teams.len()));
    let mut seed = String::from("sodium,");
    for _ in 0..4 { seed.push_str(&format!("{:016x}", x.next())); }
    let rng = Rng::from_showdown_seed(&seed).ok()?;
    let mut bt = Battle::from_teams_rng(dex.clone(), [&teams[a], &teams[b]], ["a", "b"], rng);
    let mut crng = Rng::new(x.next());
    for s in 0..2 {
        let n = bt.sides[s].mons.len();
        let o: Vec<usize> = (0..n).collect();
        bt.choose_team(s, o);
    }
    for _ in 0..warm {
        if bt.ended { return None; }
        for s in 0..2 {
            if bt.request == RequestState::Ended || !bt.side_needs_choice(s) { continue; }
            let c = bt.sample_joint_choice(s, &mut crng);
            bt.choose_structured(s, c);
        }
    }
    if bt.ended || bt.request != RequestState::Move { return None; }
    for s in 0..2 {
        for slot in 0..2 {
            let m = &bt.sides[s].mons[slot];
            if m.fainted || m.hp == 0 || !m.is_active { return None; }
        }
    }
    bt.sides[0].choice = None;
    bt.sides[1].choice = None;
    sanitize(&mut bt, dex, pools, &mut x);
    Some(bt)
}

pub fn sanitize(bt: &mut Battle, dex: &Dex, pools: &Pools, x: &mut Xs) {
    let c = &CFG;
    bt.field = Default::default();
    for s in 0..2 {
        bt.sides[s].conds = Default::default();
        for slot in 0..2 {
            let m = &mut bt.sides[s].mons[slot];
            m.vol = Volatiles::default();
            m.ability_state = Default::default();
            m.status = if x.chance(c.p_status) { Status::Brn } else { Status::None };
            m.status_state = m.status;
            m.toxic_stage = 0;
            m.last_move = None;
            m.attacked_by.clear();
            m.hurt_this_turn = None;
            m.used_item_this_turn = false;
            m.moved_this_turn = false;
            m.item = if x.chance(c.p_item) { Some(pools.items[x.below(pools.items.len())]) } else { None };
            m.last_item = None;
            let ab = if x.chance(c.p_ability) { pools.abilities[x.below(pools.abilities.len())] } else { dex.ability_id("No Ability").or(dex.ability_id("noability")).unwrap_or(pools.abilities[0]) };
            m.ability = ab;
            m.base_ability = ab;
            // moves: own plain moves first, then random plain ones
            let mut mv: Vec<MoveId> = m.moves.iter().map(|ms| ms.id).filter(|&id| pools.moves.contains(&id)).collect();
            while mv.len() < 4 {
                let cand = pools.moves[x.below(pools.moves.len())];
                if !mv.contains(&cand) { mv.push(cand); }
            }
            m.moves = mv.iter().map(|&id| { let pp = dex.mv(id).pp.max(1); MoveSlot { id, pp, max_pp: pp, disabled: false, used: false } }).collect();
            if x.chance(c.p_low_hp) { m.hp = (1 + x.below(m.maxhp as usize / 2 + 1)) as u16; }
            for bst in m.boosts.iter_mut() { *bst = 0; }
            if x.chance(25) { let k = x.below(5); m.boosts[k] = x.below(7) as i8 - 3; }
        }
    }
    if x.chance(c.p_speed_tie) {
        let (s1, s2) = (x.below(2), x.below(2));
        let (t1, t2) = (x.below(2), x.below(2));
        let sp = bt.sides[s1].mons[t1].stats[Stat::Spe as usize];
        bt.sides[s2].mons[t2].stats[Stat::Spe as usize] = sp;
    }
    if x.chance(c.p_weather) {
        bt.field.weather = Some([Weather::Sun, Weather::Rain, Weather::Sand][x.below(3)]);
        bt.field.weather_turns = (1 + x.below(5)) as u8;
    }
}

/// A random joint choice: every active uses one of its (slice-plain) moves on a foe location.
pub fn choose(bt: &mut Battle, x: &mut Xs) {
    for s in 0..2 {
        let c: Vec<SlotChoice> = (0..2).map(|_| SlotChoice::Move { slot: x.below(4), target: 1 + x.below(2) as i8, mega: false }).collect();
        bt.choose_structured(s, c);
    }
}
