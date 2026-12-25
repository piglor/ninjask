//! The `Update` event (`eachEvent('Update')`): the volatiles', abilities'
//! and items' `onUpdate` handlers.

use arrayvec::ArrayVec;

use crate::battle::{Battle, MonRef};
use crate::dex::types::*;
use crate::kinds::{AbilityKind, ItemKind};
use crate::state::*;

impl Battle {
    /// The volatiles' `Update` handlers (subOrder 2): Attract,
    /// Fling and Syrup Bomb. They run in insertion order, and equal ones draw.
    pub(crate) fn volatile_update(&mut self, r: MonRef) {
        use crate::abilities::{compare_mod, ModHandler, SUB_ORDER_ABILITY, SUB_ORDER_ITEM};
        use crate::dex::events::{Event, Role};
        let m = self.mon(r);
        let v = &m.vol;
        let mut hs: ArrayVec<(u32, ResidualVol), 3> = ArrayVec::new();
        if v.attract.is_some() {
            hs.push((v.added[ResidualVol::Attract as usize], ResidualVol::Attract));
        }
        if v.fling {
            hs.push((v.added[ResidualVol::Fling as usize], ResidualVol::Fling));
        }
        if v.syrup_bomb.is_some() {
            hs.push((
                v.added[ResidualVol::SyrupBomb as usize],
                ResidualVol::SyrupBomb,
            ));
        }
        if hs.is_empty() {
            // Showdown's list also holds the ability's and the item's
            // handlers, which tie with nothing here (subOrders 7 and 8): with
            // no volatile in it nothing sorts into a draw.
            return;
        }
        let speed = m.speed;
        hs.sort_by_key(|h| h.0);
        // The ability's and the item's `onUpdate` are in the list Showdown
        // sorts with the volatiles' (the engine runs them in `ability_update`
        // and `item_update`): they tie with nothing, but they are in the
        // `len` of the shuffle that breaks a tie between the volatiles.
        let mut keyed: ArrayVec<(ModHandler, Option<ResidualVol>), 5> = hs
            .into_iter()
            .map(|(_, k)| (ModHandler::new(0, speed, 2), Some(k)))
            .collect();
        if let Some(p) =
            self.dex.ability_handlers[m.ability as usize].priority(Event::Update, Role::Own)
        {
            keyed.push((ModHandler::new(p, speed, SUB_ORDER_ABILITY), None));
        }
        if let Some(item) = m.item.filter(|_| !m.revived) {
            if let Some(p) =
                self.dex.item_handlers[item as usize].priority(Event::Update, Role::Own)
            {
                keyed.push((ModHandler::new(p, speed, SUB_ORDER_ITEM), None));
            }
        }
        if keyed.len() > 1 {
            self.speed_sort_by(&mut keyed, |a, b| compare_mod(&a.0, &b.0));
        }
        for &(_, k) in keyed.iter() {
            match k {
                Some(ResidualVol::Attract) => self.volatiles_on_update(r),
                Some(ResidualVol::Fling) => self.fling_on_update(r),
                Some(_) => self.syrup_bomb_on_update(r),
                None => {}
            }
        }
    }

    /// `addVolatile('syrupbomb', source)` from the move's secondary: nothing
    /// when already there; TryAddVolatile; the start line. Four turns.
    pub(crate) fn add_syrup_bomb(&mut self, t: MonRef, src: MonRef) {
        if self.mon(t).hp == 0 || self.mon(t).vol.syrup_bomb.is_some() {
            return;
        }
        if self.run_try_add_volatile(t, "syrupbomb", false) {
            return;
        }
        let v = &mut self.mon_mut(t).vol;
        v.syrup_bomb = Some(src);
        v.syrup_bomb_duration = 4;
        self.stamp_volatile(t, ResidualVol::SyrupBomb);
        let ti = self.ident(t);
        log_line!(self, "|-start|{ti}|Syrup Bomb");
    }

    /// The `syrupbomb` volatile's `onUpdate` ends it once its thrower has left
    /// the field.
    pub(crate) fn syrup_bomb_on_update(&mut self, r: MonRef) {
        if let Some(src) = self.mon(r).vol.syrup_bomb {
            // removeVolatile does nothing without HP (the holder fell to
            // recoil as its thrower fainted).
            if self.mon(r).hp > 0 && !self.source_active(src) {
                let v = &mut self.mon_mut(r).vol;
                v.syrup_bomb = None;
                v.syrup_bomb_duration = 0;
                let ri = self.ident(r);
                log_line!(self, "|-end|{ri}|Syrup Bomb|[silent]");
            }
        }
    }

    /// Showdown `eachEvent('Update')`, on each active Pokémon in speed order:
    /// its volatiles' handlers (subOrder 2), then its ability's (7), then its
    /// item's (8), as in Showdown. A Pokémon at 0 HP that has not fainted yet
    /// still has the first two (a Wandering Spirit swap into Thermal
    /// Exchange).
    #[track_caller]
    pub(crate) fn run_update(&mut self) {
        if crate::approx::on(crate::approx::SKIP_UPDATE) {
            return;
        }
        // Usually no handler can act: then only the order's draws (and its
        // trace) matter, and without a speed tie it makes none.
        // One pass over the active Pokémon: whether a handler may act, and
        // whether two speeds tie.
        let mut speeds = [0i32; crate::state::MAX_ACTIVE];
        let (mut n, mut tie, mut acts) = (0, false, false);
        for (s, side) in self.sides.iter().enumerate() {
            for (slot, m) in side.mons.iter().enumerate().take(side.n_active) {
                if m.is_active && !m.fainted {
                    acts |= self.update_may_act((s, slot));
                    tie |= speeds[..n].contains(&m.speed);
                    if n < speeds.len() {
                        speeds[n] = m.speed;
                        n += 1;
                    }
                }
            }
        }
        if !acts {
            // The sort draws only between equal speeds.
            if tie || self.rng.trace.is_some() {
                self.each_event_order();
            }
            return;
        }
        for r in self.each_event_order() {
            // `runEvent('Update', pokemon)` collects the Pokémon's handlers
            // once, before it runs any of them: an item or ability the
            // earlier handlers give it (Symbiosis after a Fling, Trace) acts
            // at the next Update, and one they take away still has its
            // handler called (which then eats or uses nothing).
            let ability = self.mon(r).ability;
            let item = self.mon(r).item;
            self.volatile_update(r);
            self.ability_update(r, ability);
            self.item_update(r, item);
        }
    }

    /// Whether any of `r`'s `Update` handlers could act now: a superset of
    /// the conditions `volatile_update`, `ability_update` and `item_update`
    /// test. When it is false for every active Pokémon, none of them does
    /// anything, so none can make another's act either.
    fn update_may_act(&self, r: MonRef) -> bool {
        let m = self.mon(r);
        let v = &m.vol;
        if v.attract.is_some() || v.fling || v.syrup_bomb.is_some() {
            return true;
        }
        let ability = match self.raw_ability_kind(r) {
            AbilityKind::Disguise | AbilityKind::Commander => true,
            AbilityKind::StatusImmune(_)
            | AbilityKind::ThermalExchange
            | AbilityKind::WaterBubble => m.status != Status::None,
            AbilityKind::Trace => m.ability_state.seek == Some(true),
            AbilityKind::IntimidateImmune => v.taunt > 0 || v.confusion > 0,
            _ => false,
        };
        if ability {
            return true;
        }
        if m.hp == 0 {
            return false;
        }
        match self.held_item_kind(r) {
            Some(ItemKind::SitrusBerry | ItemKind::OranBerry) => m.hp as u32 * 2 <= m.maxhp as u32,
            Some(ItemKind::CureBerry(_)) => m.status != Status::None || v.confusion > 0,
            Some(ItemKind::MentalHerb) => {
                v.attract.is_some()
                    || v.taunt > 0
                    || v.encore.is_some()
                    || v.torment
                    || v.disable.is_some()
                    || v.heal_block > 0
            }
            Some(ItemKind::LeppaBerry) => m.moves.iter().any(|ms| ms.pp == 0),
            _ => false,
        }
    }

    /// The abilities' `onUpdate`: Disguise, status-immune abilities cure,
    /// Trace, Oblivious, Own Tempo. `ability` is the one `r` had when the
    /// Update collected its handlers (the handler is that ability's, whatever
    /// `r` has now); `runEvent` skips it only if `r` ignores its ability now.
    pub(crate) fn ability_update(&mut self, r: MonRef, ability: AbilityId) {
        let kind = self.dex.ability_kind[ability as usize];
        // Only these abilities have an Update handler (Oblivious and Own
        // Tempo are IntimidateImmune).
        if !matches!(
            kind,
            AbilityKind::Disguise
                | AbilityKind::StatusImmune(_)
                | AbilityKind::ThermalExchange
                | AbilityKind::WaterBubble
                | AbilityKind::Trace
                | AbilityKind::IntimidateImmune
                | AbilityKind::Commander
        ) || self.ability_ignored(r)
        {
            return;
        }
        if kind == AbilityKind::Commander {
            self.commander_on_update(r);
            return;
        }
        let (oblivious, own_tempo) = {
            let id = self.dex.ability(ability).id.as_str();
            (id == "oblivious", id == "owntempo")
        };
        // A busted Disguise changes Mimikyu's forme for good and costs it
        // an eighth of its max HP.
        if kind == AbilityKind::Disguise
            && self.disguised(r)
            && self.mon(r).ability_state.busted == Some(true)
        {
            self.forme_change(r, "Mimikyu-Busted", true, Some("Disguise"));
            let amount = (self.mon(r).maxhp as u32 / 8).max(1);
            self.apply_damage(r, amount, "|[from] pokemon: Mimikyu-Busted");
        }
        let st = self.mon(r).status;
        let cures = match kind {
            AbilityKind::StatusImmune(s) => st == s || (s == Status::Psn && st == Status::Tox),
            AbilityKind::ThermalExchange | AbilityKind::WaterBubble => st == Status::Brn,
            _ => false,
        };
        if cures {
            if self.log_enabled {
                let ident = self.ident(r);
                let name = self.dex.ability(ability).name.clone();
                log_line!(self, "|-activate|{ident}|ability: {name}");
            }
            self.cure_status(r);
        }
        if kind == AbilityKind::Trace && self.mon(r).ability_state.seek == Some(true) {
            self.trace_update(r);
        }
        // Oblivious ends an Attract, then a Taunt, that got through (Mold
        // Breaker's).
        // removeVolatile does nothing without HP (a Pokémon Wandering
        // Spirit gave Oblivious as it fell): the activation shows, but the
        // volatile and the end message its onEnd sends stay.
        let alive = self.mon(r).hp > 0;
        if self.mon(r).vol.attract.is_some() && oblivious {
            let ri = self.ident(r);
            log_line!(self, "|-activate|{ri}|ability: Oblivious");
            if alive {
                self.end_attract(r);
            }
            log_line!(self, "|-end|{ri}|move: Attract|[from] ability: Oblivious");
        }
        if self.mon(r).vol.taunt > 0 && oblivious {
            let ident = self.ident(r);
            log_line!(self, "|-activate|{ident}|ability: Oblivious");
            if alive {
                self.mon_mut(r).vol.taunt = 0;
                log_line!(self, "|-end|{ident}|move: Taunt");
            }
        }
        if self.mon(r).vol.confusion > 0 && own_tempo {
            let ident = self.ident(r);
            log_line!(self, "|-activate|{ident}|ability: Own Tempo");
            if alive {
                self.mon_mut(r).vol.confusion = 0;
                log_line!(self, "|-end|{ident}|confusion");
            }
        }
    }

    /// The items' `onUpdate`: healing and cure berries, Mental Herb and
    /// Leppa Berry. Items do nothing without HP. `item` is the one `r` held
    /// when the Update collected its handlers: its handler runs unless `r`
    /// ignores its item now, but eats or uses only that item. `eatItem` and
    /// `useItem` fail when it went away, and when another one is held now
    /// (`this.item !== sourceEffect.id && source === this`).
    pub(crate) fn item_update(&mut self, r: MonRef, item: Option<ItemId>) {
        let Some(id) = item.filter(|_| self.mon(r).item == item) else {
            return;
        };
        if self.mon(r).hp == 0 || self.item_ignored_now(r) {
            return;
        }
        let m = self.mon(r);
        // Only these items have an Update handler.
        match self.dex.item_kind[id as usize] {
            ItemKind::SitrusBerry | ItemKind::OranBerry => {
                if m.hp as u32 * 2 <= m.maxhp as u32 {
                    self.eat_item(r);
                }
            }
            ItemKind::CureBerry(c) => {
                if c.cures(m.status) || (c.cures_confusion() && m.vol.confusion > 0) {
                    self.eat_item(r);
                }
            }
            ItemKind::MentalHerb => {
                let v = self.mon(r).vol;
                if (v.attract.is_some()
                    || v.taunt > 0
                    || v.encore.is_some()
                    || v.torment
                    || v.disable.is_some()
                    || v.heal_block > 0)
                    && self.use_item(r)
                {
                    self.mental_herb(r);
                }
            }
            ItemKind::LeppaBerry if self.mon(r).moves.iter().any(|ms| ms.pp == 0) => {
                self.eat_item(r);
            }
            _ => {}
        }
    }
}
