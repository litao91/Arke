# Build a standalone Windows executable

The x64 Windows distribution consists of `Carol's Explorer.exe`. It contains the application icon,
SVG controls, interface translations, onboarding images, license text, audit folder
template and compiled Direct3D shaders. The MSVC target links the C runtime statically.
The index service can start from the same executable. Settings, caches and indexes are
created as user data when the program runs.

Copy just **Carol's Explorer.exe** to a new folder. It uses `%APPDATA%\Carol's Explorer`
and `%LOCALAPPDATA%\Carol's Explorer` by default. Automatic updates from upstream are
disabled for this modified build. The internal Cargo target remains `arke`. For settings that travel with the application, create an empty folder named
`data` beside the executable before the first launch. This is optional and requires
write access to that location.

## What takes up space

The executable includes native code for the GPUI interface, file operations, search index,
previews and remote connections, along with the resources above. TSQDir 3.0 uses Windows
Forms and loads much of its framework from the system. Comparing the sizes of the two EXEs
alone leaves out those shared libraries. The file size also tells you little about how much
memory a running window needs.

For a smaller download, put the single EXE in a ZIP. Extract it before running it. The ZIP
changes the download size and leaves the program and its embedded resources intact.

## On Windows

With the MSVC build tools, Windows SDK including `fxc.exe`, and the repository's Rust
toolchain installed, run the following in the repository root.

```powershell
cargo build --locked --release -j 1 -p arke-app --bin arke
Copy-Item -LiteralPath .\target\release\arke.exe -Destination ".\Carol's Explorer.exe"
```

The release executable already includes the Windows icon and version resources.

## From Linux or WSL

The build uses the MSVC target, cargo-xwin, LLVM (clang-cl, lld-link, llvm-rc and llvm-readobj) and
Wine. The Windows SDK and shader compiler are build tools. Obtain them under their
respective licenses.

1. Set up the target with `rustup target add x86_64-pc-windows-msvc` and install
   cargo-xwin if needed. Populate its MSVC and SDK cache following the tool's license
   prompts. The commands below assume the default cargo-xwin cache layout.
2. Set `FXC_EXE` to the absolute Linux path of the SDK's x64 `fxc.exe`. The adapter
   can also build a small host tool with the cached SDK and use a locally installed
   x64 `d3dcompiler_47.dll`. For that option leave `FXC_EXE` unset and set
   `ARKE_D3DCOMPILER_DLL` to the DLL's Linux path. The WSL default is
   `/mnt/c/Windows/System32/d3dcompiler_47.dll`.
3. From the repository root, run the standalone build. On a headless host, install
   `xvfb-run` if Wine needs a display. The script will use it automatically when available.

```bash
./tools/build-windows-single.sh
```

The script runs `cargo xwin build` for the release binary, checks the architecture,
icon, version information and runtime imports, then writes **dist/Carol's Explorer.exe** and
prints its SHA-256 digest. It leaves unrelated files in `dist` alone.

To also replace **D:\Carol's Explorer.exe** after each successful WSL build, set the
destination once in this checkout. The directory must already exist.

```bash
git config --local arke.windowsOutputDirectory /mnt/d
```

The script verifies the copy before replacing the previous EXE. If Windows has
the file locked, the new build is still available in `dist`. To stop the extra
copy, run `git config --local --unset arke.windowsOutputDirectory`.

To limit memory use, the script defaults to one Cargo job, disables link-time
optimization and uses 16 code generation units. It retains release optimization
and embedded resources. It respects existing values of `CARGO_BUILD_JOBS`,
`CARGO_PROFILE_RELEASE_LTO` and `CARGO_PROFILE_RELEASE_CODEGEN_UNITS`.

The Linux adapter does not need to be shipped with the application. A quick check
from Windows PowerShell in the folder with the executable is

```powershell
$process = Start-Process -FilePath ".\Carol's Explorer.exe" -ArgumentList '--version' -PassThru -Wait
$process.ExitCode
```

An exit code of zero confirms that Windows loaded the application.
Check the resulting file with `llvm-readobj --coff-resources --coff-imports "dist/Carol's Explorer.exe"`.
Look for icon, group icon and version resources and Windows system imports. Copy just
`Carol's Explorer.exe` to an empty directory on Windows and start it from there. Switch between
**Four panes in a grid** and **Four panes side by side**. Select a file, press Space to preview
it and press Esc to return to the same folders. The layout icons and preview should work with
just the EXE.
