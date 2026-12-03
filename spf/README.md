# SP-F spike: single-source Rust on the GPU (K0)

Spike only (branch `spike-sp-f`, never merged). `src/moves/damage_pure.rs` is the fork's damage arithmetic (`trunc`,
`modify`, `Chain`, `apply_boost`, `base_damage`, `DamageMods`, `modify_damage`) moved out of `moves/damage.rs`
(re-exported there) and compiled three ways: into `ninjask` (std), into `spf-core` (`#![no_std]`, by `#[path]`), and by
`spf-kernel` to PTX for `nvptx64-nvidia-cuda` sm_120. `spf-host` loads the PTX with cudarc (driver API, dynamic
loading of libcuda, no CUDA toolkit installed) and compares every output word with the fork's std build.

Reproduce (toolchain `nightly-2026-07-27`, rustc 1.99.0-nightly dc3f85158 2026-07-26, LLVM 22.1.8-rust-1.99.0-nightly):

    cd spf && rustup show                      # installs the pinned nightly, nvptx64 target, rust-src, llvm-bitcode-linker
    rustup component add llvm-tools --toolchain nightly-2026-07-27
    ./build-ptx.sh
    cargo build --release -p spf-host -j6
    ./target/release/spf-host target/nvptx64-nvidia-cuda/release/spf_kernel.ptx fixtures/damage-records.bin

`fixtures/damage-records.bin` (1,500 records, 16 u32 each) is the damage inputs of `tests/fixtures/declared/cases.jsonl`
captured by `NINJASK_DATA=<dir with format/gen9championsvgc2026regmc.json> SPF_OUT=... cargo test --features spf-capture --test spf_capture`.
