//! The turn: queue, move execution, damage, faint handling, the update/residual phases.
use crate::*;

#[derive(Clone, Copy)]
struct Action {
    kind: u32, // 0 before-turn, 1 move, 2 residual
    mon: u32,
    mslot: u32,
    target: u32,
    order: u32,
    priority: i32,
    speed: i32,
}
const A_BEFORE: u32 = 0;
const A_MOVE: u32 = 1;
const A_RESIDUAL: u32 = 2;
const NQ: usize = 6;

fn compare_priority(a: &Action, b: &Action) -> i64 {
    let ao = if a.order == 0 { 4294967296 } else { a.order as i64 };
    let bo = if b.order == 0 { 4294967296 } else { b.order as i64 };
    let d = ao - bo;
    if d != 0 {
        return d;
    }
    let d = (b.priority as i64 * 10) - (a.priority as i64 * 10);
    if d != 0 {
        return d;
    }
    b.speed as i64 - a.speed as i64
}

#[derive(Clone, Copy)]
struct ModHandler {
    priority: i32,
    speed: i32,
    sub_order: u32,
    tag: u32,
}
fn compare_mod(a: &ModHandler, b: &ModHandler) -> i64 {
    let d = b.priority as i64 - a.priority as i64;
    if d != 0 {
        return d;
    }
    let d = b.speed as i64 - a.speed as i64;
    if d != 0 {
        return d;
    }
    a.sub_order as i64 - b.sub_order as i64
}
const SUB_ABILITY: u32 = 7;
const SUB_ITEM: u32 = 8;
const NHS: usize = 16;
const H_NONE: u32 = 0;
const H_ABILITY: u32 = 1;
const H_ITEM: u32 = 2;

#[derive(Clone, Copy)]
struct ResHandler {
    kind: u32, // 0 weather, 1 burn, 2 leftovers
    mon: u32,
    order: u32,
    speed: i32,
    sub_order: u32,
}
fn compare_handlers(a: &ResHandler, b: &ResHandler) -> i64 {
    let d = a.order as i64 - b.order as i64;
    if d != 0 {
        return d;
    }
    let d = b.speed as i64 - a.speed as i64;
    if d != 0 {
        return d;
    }
    a.sub_order as i64 - b.sub_order as i64
}

pub fn run_turn(t: &Tables, s: &mut State) {
    let mut sim = Sim { t, s, sw: [false; NMON] };
    sim.turn();
}

struct Sim<'a, 'b, 'c> {
    t: &'a Tables<'b>,
    s: &'c mut State,
    sw: [bool; NMON],
}

impl<'a, 'b, 'c> Sim<'a, 'b, 'c> {
    #[inline]
    fn ab(&self, m: usize) -> &EffRec {
        &self.t.abilities[self.s.mons[m].ability as usize]
    }
    #[inline]
    fn it(&self, m: usize) -> Option<&EffRec> {
        let i = self.s.mons[m].item;
        if i == NOITEM {
            None
        } else {
            Some(&self.t.items[i as usize])
        }
    }
    fn it_code(&self, m: usize) -> u32 {
        self.it(m).map_or(IT_NONE, |e| e.code)
    }
    fn has_type(&self, m: usize, ty: u32) -> bool {
        self.s.mons[m].types[0] == ty || self.s.mons[m].types[1] == ty
    }
    fn fainted(&self, m: usize) -> bool {
        self.s.mons[m].fainted != 0
    }

    // ---- speed ------------------------------------------------------------------------------------------------------
    fn action_speed(&self, m: usize) -> i32 {
        let x = &self.s.mons[m];
        let mut v = apply_boost(x.stats[5], x.boosts[4]);
        if v > 10000 {
            v = 10000;
        }
        v as i32
    }
    fn update_speed(&mut self) {
        let mut m = 0;
        while m < NMON {
            if !self.fainted(m) {
                self.s.mons[m].speed = self.action_speed(m);
            }
            m += 1;
        }
    }
    fn actives(&self) -> ([usize; 4], usize) {
        let mut a = [0usize; 4];
        let mut n = 0;
        let mut m = 0;
        while m < NMON {
            if !self.fainted(m) {
                a[n] = m;
                n += 1;
            }
            m += 1;
        }
        (a, n)
    }
    /// `each_event_order`: the active Pokemon by speed, ties shuffled.
    fn each_event_order(&mut self) -> ([usize; 4], usize) {
        let (a, n) = self.actives();
        let mut keys = [(0i32, 0u8); 4];
        let mut i = 0;
        while i < n {
            keys[i] = (self.s.mons[a[i]].speed, i as u8);
            i += 1;
        }
        self.s.speed_sort_by(&mut keys[..n], |x, y| y.0 as i64 - x.0 as i64);
        let mut out = [0usize; 4];
        let mut i = 0;
        while i < n {
            out[i] = a[keys[i].1 as usize];
            i += 1;
        }
        (out, n)
    }
    fn active_speed_tie(&self) -> bool {
        let (a, n) = self.actives();
        let mut i = 0;
        while i < n {
            let mut j = 0;
            while j < i {
                if self.s.mons[a[j]].speed == self.s.mons[a[i]].speed {
                    return true;
                }
                j += 1;
            }
            i += 1;
        }
        false
    }
    /// `run_update` with no Update handler acting: only the draws of its order.
    fn run_update(&mut self) {
        if self.active_speed_tie() {
            self.each_event_order();
        }
    }

    // ---- table-driven event dispatch ----------------------------------------------------------------------------------
    fn push_own(&self, hs: &mut [ModHandler; NHS], mut n: usize, ev: usize, role: usize, h: usize, tag_a: u32, tag_i: u32) -> usize {
        let sp = self.s.mons[h].speed;
        let p = self.ab(h).prio[ev * NROLE + role];
        if p != NONE {
            hs[n] = ModHandler { priority: p, speed: sp, sub_order: SUB_ABILITY, tag: tag_a };
            n += 1;
        }
        if let Some(it) = self.it(h) {
            let p = it.prio[ev * NROLE + role];
            if p != NONE {
                hs[n] = ModHandler { priority: p, speed: sp, sub_order: SUB_ITEM, tag: tag_i };
                n += 1;
            }
        }
        n
    }
    /// `push_side_event_handlers`: the `role` then the `onAny` handlers of `h`, ability before item in each.
    fn push_side(&self, hs: &mut [ModHandler; NHS], mut n: usize, ev: usize, role: usize, h: usize, with_items: bool) -> usize {
        let sp = self.s.mons[h].speed;
        let mut k = 0;
        while k < 2 {
            let r = if k == 0 { role } else { self.t.p.role_any as usize };
            let p = self.ab(h).prio[ev * NROLE + r];
            if p != NONE {
                hs[n] = ModHandler { priority: p, speed: sp, sub_order: SUB_ABILITY, tag: H_NONE };
                n += 1;
            }
            if with_items {
                if let Some(it) = self.it(h) {
                    let p = it.prio[ev * NROLE + r];
                    if p != NONE {
                        hs[n] = ModHandler { priority: p, speed: sp, sub_order: SUB_ITEM, tag: H_NONE };
                        n += 1;
                    }
                }
            }
            k += 1;
        }
        n
    }
    /// The fork's `event_sort(event, target, source)`: ability and item handlers of the target (own), the source (source role),
    /// and every living active Pokemon (ally/foe/any); only the draws of the sort matter.
    fn event_sort(&mut self, ev: u32, target: usize, source: Option<usize>) {
        let ev = ev as usize;
        let mut hs = [ModHandler { priority: 0, speed: 0, sub_order: 0, tag: 0 }; NHS];
        let mut n = self.push_own(&mut hs, 0, ev, self.t.p.role_own as usize, target, H_NONE, H_NONE);
        if let Some(src) = source {
            n = self.push_own(&mut hs, n, ev, self.t.p.role_source as usize, src, H_NONE, H_NONE);
        }
        let ts = target / 2;
        let mut k = 0;
        while k < 2 {
            let side = if k == 0 { ts } else { 1 - ts };
            let role = if side == ts { self.t.p.role_ally } else { self.t.p.role_foe } as usize;
            let mut slot = 0;
            while slot < 2 {
                let h = side * 2 + slot;
                if self.s.mons[h].hp > 0 {
                    n = self.push_side(&mut hs, n, ev, role, h, true);
                }
                slot += 1;
            }
            k += 1;
        }
        if n > 1 {
            self.s.speed_sort_by(&mut hs[..n], compare_mod);
        }
    }

    // ---- the turn -----------------------------------------------------------------------------------------------------
    fn turn(&mut self) {
        self.s.request = REQ_MOVE;
        self.update_speed();
        let mut acts = [Action { kind: A_MOVE, mon: 0, mslot: 0, target: 0, order: 200, priority: 0, speed: 0 }; 4];
        let mut m = 0;
        while m < NMON {
            let ms = self.s.choice_slot[m];
            let mv = &self.t.moves[self.s.mons[m].moves[ms as usize] as usize];
            acts[m] = Action {
                kind: A_MOVE,
                mon: m as u32,
                mslot: ms,
                target: self.s.choice_target[m],
                order: 200,
                priority: mv.priority,
                speed: self.s.mons[m].speed,
            };
            m += 1;
        }
        self.s.speed_sort_by(&mut acts[..], compare_priority);
        let mut q = [Action { kind: A_BEFORE, mon: 0, mslot: 0, target: 0, order: 4, priority: 0, speed: 1 }; NQ];
        let mut i = 0;
        while i < 4 {
            q[1 + i] = acts[i];
            i += 1;
        }
        q[5] = Action { kind: A_RESIDUAL, mon: 0, mslot: 0, target: 0, order: 300, priority: 0, speed: 1 };
        let mut head = 0;
        while head < NQ {
            let a = q[head];
            head += 1;
            let stop = self.run_action(a, &mut q, head);
            if stop || self.s.ended != 0 {
                return;
            }
        }
        self.end_turn();
    }

    fn end_turn(&mut self) {
        self.s.turn += 1;
        self.s.request = REQ_MOVE;
    }

    fn run_action(&mut self, a: Action, q: &mut [Action; NQ], head: usize) -> bool {
        match a.kind {
            A_BEFORE => {
                if self.active_speed_tie() {
                    self.each_event_order();
                }
            }
            A_MOVE => {
                if self.fainted(a.mon as usize) {
                    return false;
                }
                self.run_move(a.mon as usize, a.mslot as usize, a.target);
            }
            _ => {
                self.update_speed();
                self.run_residual();
            }
        }
        self.faint_messages_check(true);
        if self.s.ended != 0 {
            return true;
        }
        if head == NQ {
            self.check_fainted();
        }
        self.run_update();
        // switch requests
        let mut any = false;
        let mut side = 0;
        while side < 2 {
            let mut need = self.sw[side * 2] || self.sw[side * 2 + 1];
            if need && self.s.bench_alive[side] == 0 {
                self.sw[side * 2] = false;
                self.sw[side * 2 + 1] = false;
                need = false;
            }
            any |= need;
            side += 1;
        }
        if any {
            self.s.request = REQ_SWITCH;
            return true;
        }
        // Gen 8+: re-sort the remaining actions by current speed when a move is next.
        if head < NQ && q[head].kind == A_MOVE {
            self.update_speed();
            let mut i = head;
            while i < NQ {
                let b = q[i];
                if b.kind == A_MOVE {
                    let m = b.mon as usize;
                    // resolve_action's get_target looks the target up again: a fainted one draws a random living foe
                    let fs = 1 - m / 2;
                    if self.fainted(fs * 2 + (b.target as usize - 1)) {
                        let mut nf = 0;
                        let mut slot = 0;
                        while slot < 2 {
                            let f = fs * 2 + slot;
                            if !self.fainted(f) && self.s.mons[f].hp > 0 {
                                nf += 1;
                            }
                            slot += 1;
                        }
                        if nf > 0 {
                            self.s.sample(nf);
                        }
                    }
                    let mv = &self.t.moves[self.s.mons[m].moves[b.mslot as usize] as usize];
                    q[i].priority = mv.priority;
                    q[i].speed = if !self.fainted(m) { self.s.mons[m].speed } else { self.action_speed(m) };
                } else {
                    q[i].priority = 0;
                    q[i].speed = 1;
                }
                i += 1;
            }
            self.s.speed_sort_by(&mut q[head..NQ], compare_priority);
        }
        false
    }

    fn check_fainted(&mut self) {
        let mut m = 0;
        while m < NMON {
            if self.fainted(m) {
                self.s.mons[m].status = ST_FNT;
                self.sw[m] = true;
            }
            m += 1;
        }
    }

    fn queue_faint(&mut self, m: usize) {
        let mut i = 0;
        while i < self.s.nfaint as usize {
            if self.s.faint_q[i] == m as u32 {
                return;
            }
            i += 1;
        }
        self.s.faint_q[self.s.nfaint as usize] = m as u32;
        self.s.nfaint += 1;
        self.sw[m] = false;
    }

    fn faint_messages_check(&mut self, check_win: bool) {
        if self.s.ended != 0 || self.s.nfaint == 0 {
            return;
        }
        let n = self.s.nfaint as usize;
        let q = self.s.faint_q;
        self.s.nfaint = 0;
        let mut any = false;
        let mut i = 0;
        while i < n {
            let m = q[i] as usize;
            i += 1;
            if self.fainted(m) {
                continue;
            }
            let side = m / 2;
            if self.s.left[side] > 0 {
                self.s.left[side] -= 1;
            }
            let x = &mut self.s.mons[m];
            x.fainted = 1;
            x.speed = x.stats[5] as i32;
            x.boosts = [0; 7];
            self.s.last_fainted_side = side as i32;
            any = true;
        }
        if any && check_win {
            self.check_win();
        }
    }

    fn check_win(&mut self) {
        if self.s.ended != 0 {
            return;
        }
        let l = self.s.left;
        if l[0] == 0 && l[1] == 0 {
            self.win(self.s.last_fainted_side);
        } else if l[1] == 0 {
            self.win(0);
        } else if l[0] == 0 {
            self.win(1);
        }
    }
    fn win(&mut self, side: i32) {
        self.s.ended = 1;
        self.s.winner = side;
        self.s.request = REQ_ENDED;
    }

    // ---- HP ----------------------------------------------------------------------------------------------------------
    /// `damage_event_sort`: the Damage handlers' sort (own ability and item; every living Pokemon's onAny ability).
    fn damage_event_sort(&mut self, m: usize) {
        let ev = self.t.p.ev_damage as usize;
        let mut hs = [ModHandler { priority: 0, speed: 0, sub_order: 0, tag: 0 }; NHS];
        let sp = self.s.mons[m].speed;
        let mut n = 0;
        let p = self.ab(m).prio[ev * NROLE + self.t.p.role_own as usize];
        if p != NONE {
            hs[n] = ModHandler { priority: p, speed: sp, sub_order: 7, tag: 0 };
            n += 1;
        }
        if let Some(it) = self.it(m) {
            let p = it.prio[ev * NROLE + self.t.p.role_own as usize];
            if p != NONE {
                hs[n] = ModHandler { priority: p, speed: sp, sub_order: 8, tag: 0 };
                n += 1;
            }
        }
        let (a, na) = self.actives();
        let mut i = 0;
        while i < na {
            let q = a[i];
            if self.s.mons[q].hp > 0 {
                let p = self.ab(q).prio[ev * NROLE + self.t.p.role_any as usize];
                if p != NONE {
                    hs[n] = ModHandler { priority: p, speed: self.s.mons[q].speed, sub_order: 7, tag: 0 };
                    n += 1;
                }
            }
            i += 1;
        }
        if n > 1 {
            self.s.speed_sort_by(&mut hs[..n], compare_mod);
        }
    }
    /// `apply_damage` / `apply_move_damage` for the class (no Endure, Disguise, Sturdy, Focus items...). Returns HP removed.
    fn damage(&mut self, m: usize, amount: u32) -> u32 {
        if self.s.mons[m].hp == 0 || amount == 0 {
            return 0;
        }
        self.damage_event_sort(m);
        let x = &mut self.s.mons[m];
        let dealt = amount.max(1).min(x.hp);
        x.hp -= dealt;
        if x.hp == 0 {
            self.queue_faint(m);
        }
        dealt
    }
    fn heal(&mut self, m: usize, amount: u32) {
        let x = &mut self.s.mons[m];
        if x.hp == 0 || x.hp >= x.stats[0] || amount == 0 {
            return;
        }
        let healed = amount.max(1).min(x.stats[0] - x.hp);
        x.hp += healed;
    }

    // ---- moves --------------------------------------------------------------------------------------------------------
    fn run_move(&mut self, m: usize, mslot: usize, tloc: u32) {
        let side = m / 2;
        let fs = 1 - side;
        let mut t = fs * 2 + (tloc as usize - 1);
        if self.fainted(t) {
            // get_random_target: a random living foe (one draw even with a single foe)
            let mut foes = [0u32; 2];
            let mut nf = 0;
            let mut slot = 0;
            while slot < 2 {
                let f = fs * 2 + slot;
                if !self.fainted(f) && self.s.mons[f].hp > 0 {
                    foes[nf] = f as u32;
                    nf += 1;
                }
                slot += 1;
            }
            if nf == 0 {
                // no living foe: the move has no target (`-fail`), after its PP
                if self.s.mons[m].pp[mslot] > 0 {
                    self.s.mons[m].pp[mslot] -= 1;
                }
                self.faint_messages_check(true);
                self.check_win();
                return;
            } else {
                t = foes[self.s.sample(nf as u32) as usize] as usize;
            }
        }
        // PP
        if self.s.mons[m].pp[mslot] > 0 {
            self.s.mons[m].pp[mslot] -= 1;
        }
        let mr = self.t.moves[self.s.mons[m].moves[mslot] as usize];
        self.use_damaging_move(m, t, &mr);
        self.faint_messages_check(true);
        self.check_win();
    }

    fn use_damaging_move(&mut self, m: usize, t: usize, mr: &MoveRec) {
        let p = self.t.p;
        // type immunity (run_immunity): a Ground move needs a grounded (non-Flying) target; others use the chart
        let immune = if mr.ty == p.ty_ground {
            self.has_type(t, p.ty_flying)
        } else {
            let mut imm = false;
            let mut k = 0;
            while k < 2 {
                let x = self.s.mons[t].types[k];
                if x != NO_TYPE && self.t.immune[mr.ty as usize * self.t.n_types + x as usize] != 0 {
                    imm = true;
                }
                k += 1;
            }
            imm
        };
        if immune {
            return;
        }
        // accuracy
        self.event_sort(p.ev_modify_accuracy, t, Some(m));
        if mr.accuracy != 0 {
            self.event_sort(p.ev_modify_boost, m, None);
            self.event_sort(p.ev_modify_boost, t, None);
            let mut boost = self.s.mons[m].boosts[5];
            boost = (boost - self.s.mons[t].boosts[6]).clamp(-6, 6);
            let mut a = mr.accuracy;
            if boost > 0 {
                a = a * (3 + boost as u32) / 3;
            } else if boost < 0 {
                a = a * 3 / (3 + (-boost) as u32);
            }
            if !self.s.chance(a, 100) {
                return;
            }
        }
        // one hit
        let crit = self.get_damage_crit(mr);
        let dmg = self.damage_value(m, t, mr, crit);
        self.damage(t, dmg);
        self.run_update();
        // faint_messages_check(user_down): the win waits while the user stands
        let user_down = self.s.mons[m].hp == 0;
        self.faint_messages_check(user_down);
        // hit_count > 0
        self.run_update();
        // after_move_secondary_self: Life Orb recoil
        if self.it_code(m) == IT_LIFEORB && m != t {
            let amount = (self.s.mons[m].stats[0] / 10).max(1);
            self.damage(m, amount);
        }
    }

    fn get_damage_crit(&mut self, mr: &MoveRec) -> bool {
        let ratio = mr.crit_ratio.min(4);
        if ratio == 0 {
            false
        } else {
            let (n, d) = CRIT_ODDS[ratio as usize];
            self.s.chance(n, d)
        }
    }

    fn damage_value(&mut self, m: usize, t: usize, mr: &MoveRec, crit: bool) -> u32 {
        let p = self.t.p;
        let physical = mr.cat == CAT_PHYSICAL;
        // base power through the BasePower event
        let mut bp = mr.bp.max(1);
        {
            let ev = p.ev_base_power as usize;
            let mut hs = [ModHandler { priority: 0, speed: 0, sub_order: 0, tag: 0 }; NHS];
            let mut n = self.push_own(&mut hs, 0, ev, p.role_own as usize, m, H_ABILITY, H_ITEM);
            let ms = m / 2;
            let mut k = 0;
            while k < 2 {
                let side = if k == 0 { ms } else { 1 - ms };
                let role = if side == ms { p.role_ally } else { p.role_foe } as usize;
                let mut slot = 0;
                while slot < 2 {
                    let h = side * 2 + slot;
                    if self.s.mons[h].hp > 0 {
                        // abilities only (`ability_handlers(r).priority(event, side_role / Any)`)
                        n = self.push_side(&mut hs, n, ev, role, h, false);
                    }
                    slot += 1;
                }
                k += 1;
            }
            // the target's onSource handler (ability)
            let sp = self.s.mons[t].speed;
            let pr = self.ab(t).prio[ev * NROLE + p.role_source as usize];
            if pr != NONE {
                hs[n] = ModHandler { priority: pr, speed: sp, sub_order: SUB_ABILITY, tag: H_NONE };
                n += 1;
            }
            if n > 1 {
                self.s.speed_sort_by(&mut hs[..n], compare_mod);
            }
            let mut chain = Chain::ONE;
            let base = bp;
            let mut i = 0;
            while i < n {
                let mut f: Option<(u32, u32)> = None;
                if hs[i].tag == H_ABILITY {
                    if self.ab(m).code == AB_TECHNICIAN && base <= 60 {
                        f = Some((3, 2));
                    }
                } else if hs[i].tag == H_ITEM {
                    if let Some(it) = self.it(m) {
                        if it.code == IT_TYPEBOOST && it.arg == mr.ty {
                            f = Some((4915, 4096));
                        } else if it.code == IT_CATBOOST && it.arg == mr.cat {
                            f = Some((4505, 4096));
                        }
                    }
                }
                if let Some((nn, dd)) = f {
                    chain = chain.then(nn, dd);
                }
                i += 1;
            }
            bp = chain.apply(bp).max(1);
        }
        // calculateStat's ModifyBoost, then ModifyAtk/SpA and ModifyDef/SpD
        self.event_sort(p.ev_modify_boost, m, None);
        self.event_sort(p.ev_modify_boost, t, None);
        let (atk_i, def_i) = if physical { (1usize, 2usize) } else { (3, 4) };
        self.event_sort(if physical { p.ev_modify_atk } else { p.ev_modify_spa }, m, Some(t));
        self.event_sort(if physical { p.ev_modify_def } else { p.ev_modify_spd }, t, Some(m));
        let mut atk_boost = self.s.mons[m].boosts[atk_i - 1];
        let mut def_boost = self.s.mons[t].boosts[def_i - 1];
        if crit {
            atk_boost = atk_boost.max(0);
            def_boost = def_boost.min(0);
        }
        let level = self.s.mons[m].level;
        let mut attack = apply_boost(self.s.mons[m].stats[atk_i], atk_boost);
        // modify_attack: the target's Thick Fat against Fire and Ice
        {
            let mut chain = Chain::ONE;
            if self.ab(t).code == AB_THICKFAT && (mr.ty == p.ty_fire || mr.ty == p.ty_ice) {
                chain = chain.then(1, 2);
            }
            attack = chain.apply(attack);
        }
        let mut defense = apply_boost(self.s.mons[t].stats[def_i], def_boost);
        // modify_defense: Sandstorm raises the Special Defense of Rock types
        if self.s.weather == W_SAND && !physical && self.has_type(t, p.ty_rock) {
            defense = modify(defense, 3, 2);
        }
        let base = base_damage(level, bp, attack, defense);
        let roll = self.s.random(16);
        // modifiers after the roll
        let mut type_mod = 0i32;
        let mut k = 0;
        while k < 2 {
            let x = self.s.mons[t].types[k];
            if x != NO_TYPE {
                type_mod += self.t.chart[mr.ty as usize * self.t.n_types + x as usize];
            }
            k += 1;
        }
        let type_mod = type_mod.clamp(-6, 6);
        let weather = match (self.s.weather, mr.ty) {
            (W_RAIN, ty) if ty == p.ty_water => (3, 2),
            (W_SUN, ty) if ty == p.ty_fire => (3, 2),
            (W_RAIN, ty) if ty == p.ty_fire => (1, 2),
            (W_SUN, ty) if ty == p.ty_water => (1, 2),
            _ => (1, 1),
        };
        let stab = if self.has_type(m, mr.ty) {
            if self.ab(m).code == AB_ADAPTABILITY {
                Some((2, 1))
            } else {
                Some((3, 2))
            }
        } else {
            None
        };
        let final_mod = self.damage_chain(m, t);
        let mods = DamageMods {
            weather,
            crit,
            roll,
            stab,
            type_mod,
            burned_physical: physical && self.s.mons[m].status == ST_BRN,
            final_mod,
        };
        modify_damage(base, &mods)
    }

    /// `modify_damage_chain`: the ModifyDamage handlers sorted (ties shuffled), then Life Orb applied.
    fn damage_chain(&mut self, m: usize, t: usize) -> Chain {
        let p = self.t.p;
        let ev = p.ev_modify_damage as usize;
        let mut hs = [ModHandler { priority: 0, speed: 0, sub_order: 0, tag: 0 }; NHS];
        let sp = self.s.mons[m].speed;
        let mut n = 0;
        let pa = self.ab(m).prio[ev * NROLE + p.role_own as usize];
        if pa != NONE {
            hs[n] = ModHandler { priority: pa, speed: sp, sub_order: 7, tag: H_NONE };
            n += 1;
        }
        if let Some(it) = self.it(m) {
            let pi = it.prio[ev * NROLE + p.role_own as usize];
            if pi != NONE {
                hs[n] = ModHandler { priority: pi, speed: sp, sub_order: 8, tag: if it.code == IT_LIFEORB { H_ITEM } else { H_NONE } };
                n += 1;
            }
        }
        let ms = m / 2;
        let mut k = 0;
        while k < 2 {
            let side = if k == 0 { ms } else { 1 - ms };
            let role = if side == ms { p.role_ally } else { p.role_foe } as usize;
            let mut slot = 0;
            while slot < 2 {
                let h = side * 2 + slot;
                if self.s.mons[h].hp > 0 {
                    n = self.push_side(&mut hs, n, ev, role, h, true);
                }
                slot += 1;
            }
            k += 1;
        }
        let spt = self.s.mons[t].speed;
        let pa = self.ab(t).prio[ev * NROLE + p.role_source as usize];
        if pa != NONE {
            hs[n] = ModHandler { priority: pa, speed: spt, sub_order: 7, tag: H_NONE };
            n += 1;
        }
        if let Some(it) = self.it(t) {
            let pi = it.prio[ev * NROLE + p.role_source as usize];
            if pi != NONE {
                hs[n] = ModHandler { priority: pi, speed: spt, sub_order: 8, tag: H_NONE };
                n += 1;
            }
        }
        if n > 1 {
            self.s.speed_sort_by(&mut hs[..n], compare_mod);
        }
        let mut chain = Chain::ONE;
        let mut i = 0;
        while i < n {
            if hs[i].tag == H_ITEM {
                chain = chain.then(5324, 4096);
            }
            i += 1;
        }
        chain
    }

    // ---- residual -------------------------------------------------------------------------------------------------------
    fn run_residual(&mut self) {
        let mut hs = [ResHandler { kind: 0, mon: 0, order: 0, speed: 0, sub_order: 0 }; 16];
        let mut n = 0;
        if self.s.weather != W_NONE {
            hs[n] = ResHandler { kind: 0, mon: 0, order: self.t.p.ord_weather, speed: 0, sub_order: 5 };
            n += 1;
        }
        let mut side = 0;
        while side < 2 {
            let mut slot = 0;
            while slot < 2 {
                let m = side * 2 + slot;
                let sp = self.s.mons[m].speed;
                if self.s.mons[m].status == ST_BRN {
                    hs[n] = ResHandler { kind: 1, mon: m as u32, order: self.t.p.ord_brn, speed: sp, sub_order: 0 };
                    n += 1;
                }
                if self.it_code(m) == IT_LEFTOVERS {
                    hs[n] = ResHandler { kind: 2, mon: m as u32, order: self.t.p.ord_leftovers, speed: sp, sub_order: self.t.p.sub_leftovers };
                    n += 1;
                }
                slot += 1;
            }
            side += 1;
        }
        self.s.speed_sort_by(&mut hs[..n], compare_handlers);
        let mut i = 0;
        while i < n {
            let h = hs[i];
            i += 1;
            let m = h.mon as usize;
            if h.kind != 0 && self.fainted(m) {
                continue;
            }
            // Some(false): ran, the faint check follows; None: effect gone
            let ran = match h.kind {
                0 => self.residual_weather(),
                1 => {
                    if self.s.mons[m].status != ST_BRN {
                        false
                    } else {
                        let amount = (self.s.mons[m].stats[0] / 16).max(1);
                        self.damage(m, amount);
                        true
                    }
                }
                _ => {
                    let amount = (self.s.mons[m].stats[0] / 16).max(1);
                    self.heal(m, amount);
                    true
                }
            };
            if ran {
                self.faint_messages_check(true);
                if self.s.ended != 0 {
                    return;
                }
            }
        }
    }

    /// The weather's residual handler. Returns true when it ran (the faint check follows).
    fn residual_weather(&mut self) -> bool {
        let w = self.s.weather;
        if w == W_NONE {
            return false;
        }
        if self.s.weather_turns > 0 {
            self.s.weather_turns -= 1;
            if self.s.weather_turns == 0 {
                // clear_weather: the weather change event orders the actives (tie draws)
                self.s.weather = W_NONE;
                self.each_event_order();
                return false;
            }
        }
        // run_weather: the actives by speed (ties drawn), then Sandstorm damages the ones it affects
        let (order, n) = self.each_event_order_weather();
        let mut i = 0;
        while i < n {
            let m = order[i];
            i += 1;
            if self.s.mons[m].hp == 0 {
                continue;
            }
            if w == W_SAND {
                let mut immune = false;
                let mut k = 0;
                while k < 2 {
                    let x = self.s.mons[m].types[k];
                    if x != NO_TYPE && self.t.sand_immune[x as usize] != 0 {
                        immune = true;
                    }
                    k += 1;
                }
                if !immune {
                    let amount = (self.s.mons[m].stats[0] / 16).max(1);
                    self.damage(m, amount);
                }
            }
        }
        self.run_update();
        true
    }
    /// `run_weather`'s own sort: the non-fainted actives by stored speed, ties shuffled.
    fn each_event_order_weather(&mut self) -> ([usize; 4], usize) {
        self.each_event_order()
    }
}
