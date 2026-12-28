#!/usr/bin/env bash
# Copyright (C) 2026 Koimsurai
# SPDX-License-Identifier: AGPL-3.0-only
# Additional terms under section 7 of the license: see NOTICE.
#
# Build and stage the standalone x64 Windows application from Linux or WSL.
# See docs/windows-single-binary.md for the SDK and shader compiler setup.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$PWD/target"}
# Keep the cross build usable on smaller WSL hosts. Scope these defaults to
# this script so other Cargo builds keep the workspace's release profile.
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-1}
export CARGO_PROFILE_RELEASE_LTO=${CARGO_PROFILE_RELEASE_LTO:-off}
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=${CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-16}
export GPUI_FXC_PATH=${GPUI_FXC_PATH:-"$PWD/tools/fxc-wine.sh"}
target=x86_64-pc-windows-msvc
reader=${LLVM_READOBJ:-llvm-readobj}
command -v "$reader" >/dev/null || { echo "Install llvm-readobj or set LLVM_READOBJ." >&2; exit 1; }

runner=()
if [[ -z ${DISPLAY:-} ]] && command -v xvfb-run >/dev/null; then
    runner=(xvfb-run -a)
fi
"${runner[@]}" cargo xwin build --locked --release --target "$target" -p arke-app --bin arke

# Verify the staged copy before replacing an earlier delivery. The compiler may leave
# debug symbols, import libraries and other build products in its output directory.
mkdir -p dist
filename="Carol's Explorer.exe"
stage=$(mktemp -d dist/.arke-XXXXXXXX)
delivery_stage=
cleanup() {
    for file in "$stage/headers" "$stage/arke.exe"; do
        if [[ -f $file ]]; then unlink "$file"; fi
    done
    rmdir "$stage"
    if [[ -n $delivery_stage ]]; then
        if [[ -f $delivery_stage/$filename ]]; then unlink "$delivery_stage/$filename"; fi
        rmdir "$delivery_stage"
    fi
}
trap cleanup EXIT
cp "$CARGO_TARGET_DIR/$target/release/arke.exe" "$stage/arke.exe"
"$reader" --file-headers --coff-resources --coff-imports "$stage/arke.exe" >"$stage/headers"
for expected in 'Format: COFF-x86-64' 'ICON (ID 3)' 'GROUP_ICON (ID 14)' 'VERSIONINFO (ID 16)'; do
    grep -qF "$expected" "$stage/headers" || { echo "Missing $expected" >&2; exit 1; }
done
if grep -iE 'Name: (VCRUNTIME|MSVCP[0-9]|CONCRT|libgcc|libwinpthread).*\.dll' "$stage/headers" >&2; then
    echo "Unexpected runtime dependency. Check the static CRT configuration." >&2
    exit 1
fi
output="dist/$filename"
mv -fT -- "$stage/arke.exe" "$output"
sha256sum "$output"

# Keep the destination local to this checkout. Stage on its filesystem so a
# failed copy or a locked Windows executable leaves the previous build intact.
if directory=$(git config --local --get arke.windowsOutputDirectory 2>/dev/null) && [[ -n $directory ]]; then
    delivery_stage=$(mktemp -d -- "$directory/.carol-release-XXXXXXXX")
    cp -- "$output" "$delivery_stage/$filename"
    cmp -- "$output" "$delivery_stage/$filename"
    if ! mv -fT -- "$delivery_stage/$filename" "$directory/$filename"; then
        echo "Could not replace $directory/$filename. The verified build is at $output." >&2
        exit 1
    fi
    sha256sum "$directory/$filename"
fi
