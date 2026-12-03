#!/usr/bin/env bash
# Build the sm_120 PTX from the fork's own src/moves/damage_pure.rs (spike SP-F, #1512). Needs the pinned nightly with
# rust-src, llvm-bitcode-linker, llvm-tools and the nvptx64 target (spf/rust-toolchain.toml); the llvm-tools `llvm-link`
# must come first on PATH (the distribution's older llvm-link lacks --ignore-non-bitcode, which the bitcode linker passes).
set -euo pipefail
cd "$(dirname "$0")/kernel"
TC=$(rustc -vV >/dev/null; rustup which rustc | sed 's#/bin/rustc##')
export PATH="$TC/lib/rustlib/x86_64-unknown-linux-gnu/bin:$PATH"
# panic=immediate-abort: no panic_fmt/ .noreturn forward declarations in the PTX (the driver's JIT rejected those).
RUSTFLAGS="-Ctarget-cpu=sm_120 -Zunstable-options -Cpanic=immediate-abort" \
  cargo build --release --target nvptx64-nvidia-cuda -Zbuild-std=core
sha256sum ../target/nvptx64-nvidia-cuda/release/spc_kernel.ptx
