//! SP-C spike (Redmine #1512): a `no_std`, fixed-capacity, heap-free vertical slice of the Ninjask fork's battle step.
//!
//! What it is: one doubles turn, from "both sides have chosen a move" to "the turn ended or a switch/win is pending", for the
//! class of states described below, written to be bit-equal with the fork's CPU path (`src/battle/*`, `src/moves/*`,
//! `src/events/*`), PRNG draw for draw (Showdown's sodium generator, a ChaCha20 key ratchet).
//!
//! The slice class (anything else is outside it, and the host refuses to feed it):
//! - four active Pokemon, no volatiles, status none or burn, no terrain, no side condition, weather none/rain/sun/sand;
//! - moves: data-only damaging single-target moves (fork `MoveKind::Plain`, no secondary/drain/recoil/multihit/...), priority >= 0;
//! - abilities: none, Technician, Adaptability, Thick Fat; items: none, Life Orb, Leftovers, a type boost, a category boost.
//!
//! Event dispatch is table driven exactly as in the fork: every ability and item has a flat `[event][role] -> priority` table
//! (the fork's `EventHandlers`, built from the pinned Showdown export); `event_sort`, `run_base_power`, the damage chain,
//! `damage_event_sort` and `run_residual` collect handlers from those tables, sort them with the fork's comparators and shuffle
//! ties with the PRNG, then apply the effects this slice knows.
//!
//! Everything is plain `u32`/`i32` `repr(C)` data (no heap, no `String`, no `Vec`, no `dyn`, no `Arc`, no `format!`): a state is
//! `STATE_WORDS` words, so it can be copied to the GPU as is. The log is not produced here (in the real port the host renders
//! the fork's text log from event codes); the slice records its PRNG draws instead.
#![no_std]

mod sim;
pub use sim::run_turn;

pub const NMON: usize = 4; // side * 2 + slot
pub const NEV: usize = 30;
pub const NROLE: usize = 5;
pub const NONE: i32 = i32::MIN;
pub const MAXD: usize = 64; // draws recorded per turn
pub const NOITEM: u32 = u32::MAX;
pub const NO_TYPE: u32 = 255;

pub const ST_NONE: u32 = 0;
pub const ST_BRN: u32 = 1;
pub const ST_FNT: u32 = 2;

pub const W_NONE: u32 = 0;
pub const W_RAIN: u32 = 1;
pub const W_SUN: u32 = 2;
pub const W_SAND: u32 = 3;

pub const REQ_MOVE: u32 = 0;
pub const REQ_SWITCH: u32 = 1;
pub const REQ_ENDED: u32 = 2;

// Ability and item codes: the effects this slice knows. 0 is "no effect modelled".
pub const AB_NONE: u32 = 0;
pub const AB_TECHNICIAN: u32 = 1;
pub const AB_ADAPTABILITY: u32 = 2;
pub const AB_THICKFAT: u32 = 3;
pub const IT_NONE: u32 = 0;
pub const IT_LIFEORB: u32 = 1;
pub const IT_LEFTOVERS: u32 = 2;
pub const IT_TYPEBOOST: u32 = 3; // `EffRec::arg` is the type
pub const IT_CATBOOST: u32 = 4; // `arg` is the category

pub const CAT_PHYSICAL: u32 = 1;
pub const CAT_SPECIAL: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MoveRec {
    pub bp: u32,
    pub ty: u32,
    pub cat: u32,
    pub accuracy: u32, // 0: never misses
    pub priority: i32,
    pub crit_ratio: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EffRec {
    pub code: u32,
    pub arg: u32,
    pub prio: [i32; NEV * NROLE], // event * NROLE + role; NONE: no handler
}
impl EffRec {
    pub const EMPTY: EffRec = EffRec { code: 0, arg: 0, prio: [NONE; NEV * NROLE] };
}

/// Read-only tables: built on the host from the pinned Showdown export through the fork's own `Dex`, uploaded once.
pub struct Tables<'a> {
    pub n_types: usize,
    pub chart: &'a [i32],       // [att * n_types + def] effectiveness exponent
    pub immune: &'a [u32],      // [att * n_types + def]
    pub sand_immune: &'a [u32], // [type]
    pub moves: &'a [MoveRec],
    pub abilities: &'a [EffRec],
    pub items: &'a [EffRec],
    pub p: Params,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Params {
    pub ty_flying: u32,
    pub ty_ground: u32,
    pub ty_fire: u32,
    pub ty_water: u32,
    pub ty_ice: u32,
    pub ty_rock: u32,
    pub ev_base_power: u32,
    pub ev_modify_accuracy: u32,
    pub ev_modify_atk: u32,
    pub ev_modify_spa: u32,
    pub ev_modify_def: u32,
    pub ev_modify_spd: u32,
    pub ev_modify_boost: u32,
    pub ev_modify_damage: u32,
    pub ev_damage: u32,
    pub role_own: u32,
    pub role_source: u32,
    pub role_ally: u32,
    pub role_foe: u32,
    pub role_any: u32,
    pub ord_brn: u32,
    pub ord_weather: u32,
    pub ord_leftovers: u32,
    pub sub_leftovers: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MonS {
    pub types: [u32; 2],
    pub level: u32,
    pub status: u32,
    pub fainted: u32,
    pub stats: [u32; 6], // 0: max hp
    pub hp: u32,
    pub boosts: [i32; 7],
    pub speed: i32,
    pub ability: u32,
    pub item: u32,
    pub moves: [u32; 4],
    pub pp: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct State {
    pub mons: [MonS; NMON],
    pub weather: u32,
    pub weather_turns: u32,
    pub left: [u32; 2],        // pokemon_left
    pub bench_alive: [u32; 2], // non-fainted benched Pokemon (can_switch)
    pub turn: u32,
    pub key: [u32; 8], // the sodium key, little-endian words
    pub choice_slot: [u32; NMON],
    pub choice_target: [u32; NMON], // 1 or 2: the foe in active slot target - 1
    // results
    pub ended: u32,
    pub winner: i32, // -1: none or tie
    pub request: u32,
    pub last_fainted_side: i32,
    pub nfaint: u32,
    pub faint_q: [u32; NMON],
    pub nd: u32,
    pub draws: [[u32; 4]; MAXD],
}
impl Default for State {
    fn default() -> Self {
        // all zero
        unsafe { core::mem::zeroed() }
    }
}
pub const STATE_WORDS: usize = core::mem::size_of::<State>() / 4;

// ------------------------------------------------------------------------------------------------------------------
// The fork's fixed-point arithmetic (src/moves/damage.rs), unchanged.
#[inline]
pub fn modify(value: u32, numerator: u32, denominator: u32) -> u32 {
    let modifier = numerator as u64 * 4096 / denominator as u64;
    (((value as u64 * modifier) + 2048 - 1) / 4096) as u32
}
#[inline]
pub fn modify_4096(value: u32, modifier: u32) -> u32 {
    (((value as u64 * modifier as u64) + 2048 - 1) / 4096) as u32
}
#[derive(Clone, Copy)]
pub struct Chain(pub u32);
impl Chain {
    pub const ONE: Chain = Chain(4096);
    pub fn then(self, numerator: u32, denominator: u32) -> Chain {
        let next = numerator as u64 * 4096 / denominator as u64;
        Chain(((self.0 as u64 * next + 2048) >> 12) as u32)
    }
    pub fn apply(self, value: u32) -> u32 {
        if self.0 == 4096 {
            value
        } else {
            modify_4096(value, self.0)
        }
    }
}
pub fn apply_boost(stat: u32, boost: i32) -> u32 {
    let b = boost.clamp(-6, 6);
    let num = 2 + b.unsigned_abs();
    if b >= 0 {
        stat * num / 2
    } else {
        stat * 2 / num
    }
}
pub fn base_damage(level: u32, base_power: u32, attack: u32, defense: u32) -> u32 {
    let l = 2 * level / 5 + 2;
    let a = l as u64 * base_power as u64 * attack as u64;
    let b = a / defense.max(1) as u64;
    (b / 50) as u32
}
pub const CRIT_ODDS: [(u32, u32); 5] = [(0, 1), (1, 24), (1, 8), (1, 2), (1, 1)];

pub struct DamageMods {
    pub weather: (u32, u32),
    pub crit: bool,
    pub roll: u32,
    pub stab: Option<(u32, u32)>,
    pub type_mod: i32,
    pub burned_physical: bool,
    pub final_mod: Chain,
}
pub fn modify_damage(base: u32, m: &DamageMods) -> u32 {
    let mut d = base + 2;
    if m.weather != (1, 1) {
        d = modify(d, m.weather.0, m.weather.1);
    }
    if m.crit {
        d = (d * 3) / 2; // trunc(d * 1.5), exact here
    }
    d = d * (100 - m.roll) / 100;
    if let Some((n, den)) = m.stab {
        d = modify(d, n, den);
    }
    if m.type_mod > 0 {
        let mut i = 0;
        while i < m.type_mod {
            d *= 2;
            i += 1;
        }
    } else if m.type_mod < 0 {
        let mut i = 0;
        while i < -m.type_mod {
            d /= 2;
            i += 1;
        }
    }
    if m.burned_physical {
        d = modify(d, 1, 2);
    }
    d = m.final_mod.apply(d);
    if d == 0 {
        return 1;
    }
    d & 0xffff
}

// ------------------------------------------------------------------------------------------------------------------
// Showdown's sodium PRNG (src/rng.rs): a ChaCha20 block per draw, the key ratcheted to the block's first 32 bytes.
#[inline(always)]
fn quarter(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}
fn chacha_block(key: &[u32; 8]) -> [u32; 16] {
    let mut init = [0u32; 16];
    init[0] = 0x6170_7865;
    init[1] = 0x3320_646e;
    init[2] = 0x7962_2d32;
    init[3] = 0x6b20_6574;
    let mut i = 0;
    while i < 8 {
        init[4 + i] = key[i];
        i += 1;
    }
    init[12] = 0;
    init[13] = u32::from_le_bytes(*b"Libs");
    init[14] = u32::from_le_bytes(*b"odiu");
    init[15] = u32::from_le_bytes(*b"mDRG");
    let mut s = init;
    let mut r = 0;
    while r < 10 {
        quarter(&mut s, 0, 4, 8, 12);
        quarter(&mut s, 1, 5, 9, 13);
        quarter(&mut s, 2, 6, 10, 14);
        quarter(&mut s, 3, 7, 11, 15);
        quarter(&mut s, 0, 5, 10, 15);
        quarter(&mut s, 1, 6, 11, 12);
        quarter(&mut s, 2, 7, 8, 13);
        quarter(&mut s, 3, 4, 9, 14);
        r += 1;
    }
    let mut out = [0u32; 16];
    let mut i = 0;
    while i < 16 {
        out[i] = s[i].wrapping_add(init[i]);
        i += 1;
    }
    out
}

pub const D_RANDOM: u32 = 1;
pub const D_CHANCE: u32 = 2;
pub const D_SAMPLE: u32 = 3;
pub const D_SHUFFLE: u32 = 4;

impl State {
    #[inline]
    fn next_u32(&mut self) -> u32 {
        let b = chacha_block(&self.key);
        let mut i = 0;
        while i < 8 {
            self.key[i] = b[i];
            i += 1;
        }
        // bytes 32..36 big-endian
        b[8].swap_bytes()
    }
    #[inline]
    fn draw(&mut self, n: u32) -> u32 {
        ((self.next_u32() as u64 * n as u64) >> 32) as u32
    }
    fn rec(&mut self, kind: u32, a: u32, b: u32, r: u32) {
        let i = self.nd as usize;
        if i < MAXD {
            self.draws[i] = [kind, a, b, r];
        }
        self.nd += 1;
    }
    pub fn random(&mut self, n: u32) -> u32 {
        let r = self.draw(n);
        self.rec(D_RANDOM, n, 0, r);
        r
    }
    pub fn chance(&mut self, num: u32, den: u32) -> bool {
        let r = self.draw(den) < num;
        self.rec(D_CHANCE, num, den, r as u32);
        r
    }
    pub fn sample(&mut self, n: u32) -> u32 {
        let r = self.draw(n);
        self.rec(D_SAMPLE, n, 0, r);
        r
    }
    /// Fisher-Yates shuffle of `items[start..end]` (Showdown `shuffle`), recorded as one call whose result is an FNV hash of the
    /// permutation `order` (`new[i] = old[order[i]]`).
    pub fn shuffle<T: Copy>(&mut self, items: &mut [T], start: usize, end: usize) {
        let len = items.len();
        let mut order = [0u8; 16];
        let mut i = 0;
        while i < len {
            order[i] = i as u8;
            i += 1;
        }
        let mut at = start;
        while at + 1 < end {
            let next = at + self.draw((end - at) as u32) as usize;
            if at != next {
                order.swap(at, next);
            }
            at += 1;
        }
        let mut h = 0x811c_9dc5u32;
        let mut i = 0;
        while i < len {
            h = (h ^ order[i] as u32).wrapping_mul(0x0100_0193);
            i += 1;
        }
        self.rec(D_SHUFFLE, len as u32, (start as u32) << 8 | end as u32, h);
        let mut copy = [items[0]; 16];
        let mut i = 0;
        while i < len {
            copy[i] = items[i];
            i += 1;
        }
        let mut i = 0;
        while i < len {
            items[i] = copy[order[i] as usize];
            i += 1;
        }
    }
    /// Showdown `speedSort`: selection sort by `cmp` (negative: the first goes first), ties shuffled. At most 16 items.
    pub fn speed_sort_by<T: Copy, F: Fn(&T, &T) -> i64>(&mut self, list: &mut [T], cmp: F) {
        if list.len() < 2 {
            return;
        }
        let mut sorted = 0;
        while sorted + 1 < list.len() {
            let mut best = sorted;
            let mut i = sorted + 1;
            while i < list.len() {
                if cmp(&list[best], &list[i]) > 0 {
                    best = i;
                }
                i += 1;
            }
            list.swap(sorted, best);
            let mut ties = 1;
            let mut i = best + 1;
            while i < list.len() {
                if cmp(&list[sorted], &list[i]) == 0 {
                    list.swap(sorted + ties, i);
                    ties += 1;
                }
                i += 1;
            }
            if ties > 1 {
                self.shuffle(list, sorted, sorted + ties);
            }
            sorted += ties;
        }
    }
}
