//! The pure fixed-point arithmetic of the damage formula (no_std, no allocation, no crate dependencies).
//! Single source: compiled into `ninjask` (re-exported by `moves::damage`) and, by `#[path]`, into the
//! `spf-core` crate that also builds for `nvptx64-nvidia-cuda` (spike SP-F, #1509).

/// Showdown's `trunc`: truncate to an unsigned 32-bit integer.
#[inline]
pub fn trunc(x: f64) -> u32 {
    if x <= 0.0 {
        0
    } else {
        (x as u64 & 0xffff_ffff) as u32
    }
}

/// `battle.modify(value, numerator, denominator)`: apply a ratio with
/// Showdown's 4096-based rounding (round half down).
#[inline]
pub fn modify(value: u32, numerator: u32, denominator: u32) -> u32 {
    let modifier = numerator as u64 * 4096 / denominator as u64;
    (((value as u64 * modifier) + 2048 - 1) / 4096) as u32
}

/// `modify` with a 4096-based modifier already computed (as from a chain).
#[inline]
pub fn modify_4096(value: u32, modifier: u32) -> u32 {
    (((value as u64 * modifier as u64) + 2048 - 1) / 4096) as u32
}

/// A chain of modifiers combined like `chainModify`: each step multiplies
/// the 4096-based running modifier and rounds to nearest.
#[derive(Clone, Copy, Debug)]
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

/// Stat stage multipliers: `floor(stat * table[boost])` or `floor(stat / table[-boost])`.
pub fn apply_boost(stat: u32, boost: i8) -> u32 {
    let b = boost.clamp(-6, 6);
    // table = [1, 1.5, 2, 2.5, 3, 3.5, 4] as fractions of 2
    let num = 2 + b.unsigned_abs() as u32;
    if b >= 0 {
        stat * num / 2
    } else {
        stat * 2 / num
    }
}

/// Base damage before modifiers: int(int(int(2L/5+2) * P * A / D) / 50).
pub fn base_damage(level: u32, base_power: u32, attack: u32, defense: u32) -> u32 {
    let l = 2 * level / 5 + 2;
    let a = l as u64 * base_power as u64 * attack as u64;
    let b = a / defense.max(1) as u64;
    (b / 50) as u32
}

/// The chance of a critical hit at each stage (0 to 4; higher stages are 4).
pub const CRIT_ODDS: [(u32, u32); 5] = [(0, 1), (1, 24), (1, 8), (1, 2), (1, 1)];

/// Inputs to `modifyDamage` that the caller decides (Champions version).
#[derive(Clone, Copy, Debug)]
pub struct DamageMods {
    pub spread: bool,
    /// The second hit of a Parental Bond move (x1/4, unless spread).
    pub parental_bond: bool,
    /// Weather multiplier as a fraction (1/1 when no weather effect).
    pub weather: (u32, u32),
    pub crit: bool,
    /// Random roll in 0..16 (damage factor 100 - roll).
    pub roll: u32,
    /// STAB modifier as a fraction (3/2, or 2/1 with Adaptability), if any.
    pub stab: Option<(u32, u32)>,
    /// Type effectiveness exponent, clamped to -6..=6.
    pub type_mod: i32,
    pub burned_physical: bool,
    /// Final `ModifyDamage` chain (Life Orb, screens...).
    pub final_mod: Chain,
    /// A hit through Protect (Piercing Drill, Unseen Fist) does a quarter.
    pub bypass_protect: bool,
}

/// `modifyDamage` from `data/mods/champions/scripts.ts`.
pub fn modify_damage(base: u32, m: &DamageMods) -> u32 {
    let mut d = base + 2;
    if m.spread {
        d = modify(d, 3, 4);
    } else if m.parental_bond {
        d = modify(d, 1, 4);
    }
    if m.weather != (1, 1) {
        d = modify(d, m.weather.0, m.weather.1);
    }
    if m.crit {
        d = trunc(d as f64 * 1.5);
    }
    // randomizer: trunc(trunc(d * (100 - random(16))) / 100)
    d = d * (100 - m.roll) / 100;
    if let Some((n, den)) = m.stab {
        d = modify(d, n, den);
    }
    if m.type_mod > 0 {
        for _ in 0..m.type_mod {
            d *= 2;
        }
    } else if m.type_mod < 0 {
        for _ in 0..(-m.type_mod) {
            d /= 2;
        }
    }
    if m.burned_physical {
        d = modify(d, 1, 2);
    }
    d = m.final_mod.apply(d);
    if m.bypass_protect {
        d = modify(d, 1, 4);
    }
    if d == 0 {
        return 1;
    }
    d & 0xffff
}
