#!/usr/bin/env bash
# proton-run.sh <windows exe> [args...]: runs a Windows executable under the configured Proton's Wine
# (VKTORY_PROTON, VKTORY_PREFIX from vktory.conf). Creates the prefix on the first run.
#
#   tools/proton-run.sh "$VKTORY_BIN/victory.exe" run "$VKTORY_GAME_DIR/$VKTORY_TITLE_EXE" --execute
#
# As cargo's test runner for the Windows target (the first argument is the test exe):
#   CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER=$PWD/tools/proton-run.sh \
#       cargo xwin test -p victory-shader --target x86_64-pc-windows-msvc
set -euo pipefail
. "$(dirname "$0")/lib.sh"
need "$VKTORY_PROTON/files/bin/wine" "Proton (VKTORY_PROTON)"

if [ ! -f "$VKTORY_PREFIX/pfx/system.reg" ]; then
    mkdir -p "$VKTORY_PREFIX"
    STEAM_COMPAT_DATA_PATH="$VKTORY_PREFIX" \
    STEAM_COMPAT_CLIENT_INSTALL_PATH="${STEAM_COMPAT_CLIENT_INSTALL_PATH:-$VKTORY_DATA}" \
    SteamAppId=0 SteamGameId=0 \
        python3 "$VKTORY_PROTON/proton" run cmd /c exit >/dev/null 2>&1 || true
fi

export WINEPREFIX="$VKTORY_PREFIX/pfx"
export WINEDLLOVERRIDES="d3d12,d3d12core,dxgi,d3d11,d3d10core=n,b;${WINEDLLOVERRIDES:-}"
export WINEDEBUG="${WINEDEBUG:--all}"
export WINEFSYNC=1
exec "$VKTORY_PROTON/files/bin/wine" "$@"
