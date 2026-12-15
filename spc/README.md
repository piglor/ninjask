# SP-C spike: a `no_std`, fixed-capacity battle-turn slice of the Ninjask fork, on x86-64 and on the GPU

Spike only (branch `spike-sp-c`, never merged; Redmine #1512, parent #1505). The fork's own code is untouched: this directory
adds a vertical slice written beside it and compares it with the fork, state for state and PRNG draw for PRNG draw.

- `core/` (`spc-core`, `#![no_std]`, no heap, no `dyn`, no `String`, no `format!`): one doubles turn on plain `repr(C)` data
  (`State`, 1,636 bytes): queue with the fork's priority/speed ordering and tie shuffles, retargeting draws, accuracy, crit
  and damage rolls (`random(16)`), the fork's fixed-point damage arithmetic, STAB/type chart/weather/burn, abilities and
  items dispatched **from flat per-effect tables** (`[event][role] -> priority`, the fork's `EventHandlers`, so the handler
  sorts and their tie draws are table driven), faint/win/switch-request handling and the residual phase (weather, burn,
  Leftovers) with its sorted handlers. Showdown's sodium PRNG is the fork's `rng.rs` ChaCha20 ratchet, unchanged.
- `host/` (`spc-host`): `tables.rs` builds the flat tables from the fork's `Dex` (the pinned Showdown export); `sanitize.rs`
  builds the slice-class states from **real games** (real committed teams, `pools/vgcpastes-regmc.txt`: stats, types, hit
  points, boosts; abilities/items/status/weather/moves put into the supported set from the fork's own registry);
  `harness.rs` runs the fork's real turn once per state for the expected result and the recorded draws.
  Binaries: `twin` (CPU twin), `gpu` (GPU vs x86 vs fork + measurements), `gpu_exp` (JIT register caps, divergence probes).
- `kernel/`: `turn_k` (state copied to local memory) and `turn_k_inplace` (works on the global state), one thread per state.

Slice class (outside it the host does not feed states): four actives, no volatiles, status none/burn, weather
none/rain/sun/sand, single-target data-only damaging moves (fork `MoveKind::Plain`, 34 moves), abilities none/Technician/
Adaptability/Thick Fat, items none/Life Orb/Leftovers/type boost/category boost. It exercises 16 of the fork's 138 PRNG-or-sort
sites, 1 of 201 `MoveKind`s, 3 of 173 `AbilityKind`s, 4 of 38 `ItemKind`s and 3 of 44 residual handler kinds.

## Reproduce

    cd spc
    # data: expects data/derived/format/gen9championsvgc2026regmc.json at the repo root (Showdown export of the pin)
    cargo test --release -p spc-host --test cpu_twin          # CPU twin on 4,000 states + negative controls
    ./target/release/twin 20000                               # bigger twin run with coverage counts
    rustup show && rustup component add llvm-tools --toolchain nightly-2026-07-27
    ./build-ptx.sh                                            # PTX for sm_120 (same toolchain and flags as SP-F)
    KERNEL=turn_k_inplace ./target/release/gpu target/nvptx64-nvidia-cuda/release/spc_kernel.ptx 400000
    ./target/release/gpu_exp target/nvptx64-nvidia-cuda/release/spc_kernel.ptx 30000    # KERNEL=... picks the variant

## Results (RTX 5070 Ti sm_120, WSL2, driver 610.88; machine NOT idle: load 3 to 7, GPU shared with the desktop)

- CPU twin: 15,294 states (20,000 ids), 209,254 draws: 0 mismatches. GPU: 307,345 states, 4,228,963 draws: 0 mismatches against
  the fork and against the x86 slice (whole `State`, every byte, draw log included), both kernels.
- Kernel: 255 registers (the compiler cap), 3,872 B stack frame (`turn_k`) / 2,224 B (`turn_k_inplace`), 0 spills (ptxas 13.5
  `-v` and the driver's attributes agree), no recursion (context stack limit 1,024 B was enough); occupancy at 255 registers:
  block 128 gives 2 resident blocks per SM.
- Throughput, one thread per state, 0.92 to 0.99 M states per launch: `turn_k_inplace` 24 to 26 M states/s;
  `turn_k` 10.8 M states/s; slice on x86-64, one thread, 0.44 M/s; the fork's own turn, one thread, 0.12 M/s (8.2 us per turn;
  the fork on natural random games: 113,000 turns/s per thread, `examples/bench`).
- Divergence (no Nsight installed): a launch with 32 copies of one state per warp costs 24.7 ns per state against 40.9 ns for
  32 unrelated real states (x1.65, cache effects included); 32 copies with different PRNG keys x1.02; sorting the states by
  (draws, first move) makes the launch 1.23x faster.
