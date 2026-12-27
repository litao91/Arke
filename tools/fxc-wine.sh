#!/usr/bin/env bash
# Copyright (C) 2026 Koimsurai
# SPDX-License-Identifier: AGPL-3.0-only
# Additional terms under section 7 of the license: see NOTICE.
#
# GPUI_FXC_PATH for a Linux -> Windows release build. The compiler and Wine
# remain on the build host. Both paths passed by GPUI are absolute.
set -eu
if [[ $# != 10 || $1 != /T || $3 != /E || $5 != /Fh || $7 != /Vn || $9 != /O3 ]]; then
    echo 'Expected fxc /T target /E entry /Fh header /Vn symbol /O3 shader' >&2
    exit 2
fi
wine=$(command -v wine64 || command -v wine) || { echo 'Wine is required for fxc-wine.sh' >&2; exit 1; }
here=$(cd "$(dirname "$0")" && pwd)
export WINEPREFIX=${WINEPREFIX:-"$here/../target/arke-shader-wine"}
export WINEDEBUG=${WINEDEBUG:--all}
export WINEDLLOVERRIDES='mscoree,mshtml=;d3dcompiler_47=n'
args=("$1" "$2" "$3" "$4" "$5" "Z:${6//\//\\}" "$7" "$8" "$9" "Z:${10//\//\\}")

if [[ -n ${FXC_EXE:-} ]]; then
    compiler=$FXC_EXE
else
    dll=${ARKE_D3DCOMPILER_DLL:-/mnt/c/Windows/System32/d3dcompiler_47.dll}
    if [[ ! -r $dll ]]; then
        echo 'Set FXC_EXE or ARKE_D3DCOMPILER_DLL to a local x64 Windows SDK compiler or DLL.' >&2
        exit 1
    fi
    dll=$(realpath "$dll")
    args+=("Z:${dll//\//\\}")
    out=$(dirname "$6")
    compiler="$out/compile-shader.exe"
    if [[ ! -x $compiler || $here/compile-shader.cpp -nt $compiler ]]; then
        sdk="${XWIN_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/cargo-xwin}/xwin"
        clang-cl --target=x86_64-pc-windows-msvc -fuse-ld=lld /nologo /O1 /MT /D_CRT_SECURE_NO_WARNINGS \
            -imsvc "$sdk/crt/include" -imsvc "$sdk/sdk/include/um" \
            -imsvc "$sdk/sdk/include/shared" -imsvc "$sdk/sdk/include/ucrt" \
            /Fo"$out/compile-shader.obj" /Fe"$compiler" "$here/compile-shader.cpp" \
            /link /libpath:"$sdk/crt/lib/x86_64" /libpath:"$sdk/sdk/lib/um/x86_64" \
            /libpath:"$sdk/sdk/lib/ucrt/x86_64"
    fi
fi
# Wine's background services may inherit a pipe to the Rust build script.
# Give them a regular file so the build can finish as soon as the compiler exits.
"$wine" "$compiler" "${args[@]}" >"$6.log" 2>&1 </dev/null || { cat "$6.log" >&2; exit 1; }
