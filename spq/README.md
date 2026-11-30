# SP-Q spike (M0): the declared `damage` query on the GPU

Spike only (branch `spike-sp-q`, never merged). Single-source Rust: `src/declared/device_core.rs` (no_std, pure function of flat
tables) is compiled into `ninjask` (CPU twin), into `spq-core` (x86-64 check) and by `spq-kernel` to PTX for sm_120.
`src/declared/device.rs` builds the tables from the dex and packs/unpacks queries. `spq-host` (cudarc) runs the differential
GPU vs twin vs the CPU declared layer (byte equality of the serialised `Outcome`) and the throughput measurement.

Reproduce (toolchain as `spf/`):

    cd spq && ./build-ptx.sh && cargo build --release -p spq-host -j8
    ./target/release/spq-host target/nvptx64-nvidia-cuda/release/spq_kernel.ptx FORMAT_EXPORT.json \
        ../tests/fixtures/declared/blockers.json ../tests/fixtures/declared/cases.jsonl N_EVAL SEED N_ADMIT \
        ADMISSION_TEAMS.jsonl,... EVAL_TEAMS.jsonl,... [--sort]

Results (logs `results-run*.log`, N_EVAL 1,000,000, N_ADMIT 1.5M random + 1.67M entity-sweep queries): 0 differences GPU vs
twin vs CPU layer on 279,018 answered queries (1,000,881 submitted); 27.9% answered; see the Redmine journal for the numbers
and the GO/NO-GO reading. The cargo test `declared_device` holds the twin equal to the CPU layer on the committed cases under
the committed admission (`tests/fixtures/declared/spq-admission.json`).
