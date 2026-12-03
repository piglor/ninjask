//! SP-F spike core: `no_std`, no allocation. The damage arithmetic is the fork's own file, included by path:
//! the same source is compiled into `ninjask` (std, x86-64) and here (x86-64 host check and `nvptx64`).
#![no_std]

#[path = "../../../src/moves/damage_pure.rs"]
pub mod damage_pure;

use damage_pure::{apply_boost, base_damage, modify_damage, Chain, DamageMods};

/// Words per record (all `u32`; `type_mod`, boosts are two's complement).
pub const WORDS: usize = 18;

/// One input of the evaluation: `getDamage`'s base inputs, boosts and `modifyDamage`'s mods with `roll` ignored.
#[inline(always)]
pub fn eval(r: &[u32; WORDS]) -> [u32; 16] {
    let atk = apply_boost(r[2], r[16] as i32 as i8);
    let def = apply_boost(r[3], r[17] as i32 as i8);
    let base = base_damage(r[0], r[1], atk, def);
    let mut mods = DamageMods {
        spread: r[4] != 0,
        parental_bond: r[5] != 0,
        weather: (r[6], r[7]),
        crit: r[8] != 0,
        roll: 0,
        stab: if r[11] == 0 { None } else { Some((r[10], r[11])) },
        type_mod: r[12] as i32,
        burned_physical: r[13] != 0,
        final_mod: Chain(r[14]),
        bypass_protect: r[15] != 0,
    };
    let mut out = [0u32; 16];
    let mut i = 0;
    while i < 16 {
        mods.roll = i as u32;
        out[i] = modify_damage(base, &mods);
        i += 1;
    }
    out
}
