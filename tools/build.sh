#!/usr/bin/env bash
# build.sh [bin dir]: builds everything a run needs and copies it into one folder
# (default VKTORY_BIN from vktory.conf):
#   victory.exe          the PE side (loader, HLE), cargo xwin, profile diag, feature diagnostics
#   libvkback_unix.so    the Unix side (vkback + umem), loaded by the PE side through Wine's unixlib
#   vk-store             the shader store tool (tools/store-warm.sh)
#   translate-dir        the shader translator CLI (console ISA -> DXIL)
#   rect-gs              the rectangle-list geometry stage helper
# dxil-probe (DXIL -> SPIR-V through dxil-spirv) is built once with tools/build-dxil-probe.sh.
#
# Needs: the pinned Rust toolchain (rust-toolchain.toml, with the x86_64-pc-windows-msvc target),
# cargo-xwin, glslc (shaderc) for vkback's helper shaders, a C toolchain.
set -euo pipefail
. "$(dirname "$0")/lib.sh"
O=$(realpath -m "${1:-$VKTORY_BIN}")
R=$VKTORY_ROOT
J=$VKTORY_JOBS
LOG=$O/build-logs
mkdir -p "$O" "$LOG"

step() { # step <name> <dir> <cargo args...>
    local name=$1 dir=$2; shift 2
    echo "build: $name"
    if ! ( cd "$dir" && heavy "vktory-$name" cargo "$@" -j "$J" ) > "$LOG/$name.log" 2>&1; then
        tail -n 30 "$LOG/$name.log" >&2
        echo "build: $name failed (log: $LOG/$name.log)" >&2
        exit 1
    fi
}

step pe "$R" xwin build --profile diag -p victory --target x86_64-pc-windows-msvc --features diagnostics
step so "$R/greenfield/wine" build --release -p vkback-unix
step vk-store "$R/greenfield/vkback" build --release --bin vk-store
step translate "$R/greenfield/vkback/translate" build --release --bins

cp "$R/target/x86_64-pc-windows-msvc/diag/victory.exe" \
   "$R/greenfield/wine/target/release/libvkback_unix.so" \
   "$R/greenfield/target/release/vk-store" \
   "$R/greenfield/vkback/translate/target/release/translate-dir" \
   "$R/greenfield/vkback/translate/target/release/rect-gs" \
   "$O/"
git -C "$R" log --oneline -1 > "$O/commit.txt" 2>/dev/null || echo unknown > "$O/commit.txt"
echo "built into $O ($(cat "$O/commit.txt"))"
