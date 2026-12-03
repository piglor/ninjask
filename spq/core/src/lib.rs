//! SP-Q spike core: `no_std`, no allocation. The declared damage path is the fork's own file `src/declared/device_core.rs`,
//! and its arithmetic the SP-F file `src/moves/damage_pure.rs`, both included by path: the same source is compiled into
//! `ninjask` (std, x86-64) and here (x86-64 host check and `nvptx64`).
#![no_std]

#[path = "../../../src/moves/damage_pure.rs"]
pub mod damage_pure_file;

pub mod moves {
    pub use super::damage_pure_file as damage_pure;
}

#[path = "../../../src/declared/device_core.rs"]
pub mod device_core;
