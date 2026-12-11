# Flux Uninstall — Rust + GPUI Kit rewrite

A clean-room reimplementation of **Flux Uninstall** / **Uninstall Tool**
(CrystalIdea), built with **Rust** and **gpui-kit**, targeting **Windows,
macOS and Linux** from one codebase.

The original is a 32-bit Delphi/FMX application wrapping a C++ core. This
rewrite separates the same concerns into three crates, so the platform-specific
code stays small and the shared logic is testable.

```
geek-rs/                       (repository container)
├── crates/
│   ├── flux_uninstall-core/      platform-agnostic logic (no OS calls)
│   ├── flux_uninstall-platform/  the Windows / macOS / Linux backends
│   └── flux_uninstall-app/       the GPUI Kit user interface
└── tools/                       the analysis tooling (separate directory)
```

---

## What it does

* **Lists the programs installed on the machine** — the Windows uninstall
  registry keys, macOS `.app` bundles, and the Linux package databases
  (`dpkg`, `rpm`, `pacman`) plus `.desktop` entries.
* **Runs their uninstallers** and waits for the whole process tree, the way
  the original does.
* **Finds and removes the leftovers** — the install folder, Start-Menu and
  Desktop shortcuts, per-user AppData folders, hidden dot-folders directly
  under the user's home directory, vendor registry keys, MSI product keys and
  the program's own uninstall key. Config folders are matched generically from
  the display name, publisher, install folder, tokens and acronym, so AI/CLI
  tools (Qoder, Trae, VS Code, ...) and their variants (`.qoder-cn`,
  `.qodersec`, `.trae-cn`, ...) are found for any program, not just a
  hard-coded list. macOS/Linux scan their equivalent config roots too.
* **Manages start-up programs** (Pro tier).
* **Watches for new installations** in real time (Pro tier).
* **Exports the program list as an HTML report**, using the original's own
  template byte-for-byte.
* **Speaks the original's 43 languages** — the localisation files use exactly
  the XML format the original embeds, so they load unchanged.

---

## Feature tiers

The original ships as a free build with a paid "Uninstall Tool" tier. The
free build contains **no licence-check code at all** — the split is a
compile-time UI mask — so the rewrite models it explicitly:

| Capability | Free | Pro |
|---|---|---|
| List programs, run uninstallers | ✔ | ✔ |
| Force removal, remove entry | ✔ | ✔ |
| Export to HTML | ✔ | ✔ |
| Open in Microsoft Store | ✔ | ✔ |
| Batch force removal / batch entry removal | — | ✔ |
| Real-time installation monitor | — | ✔ |
| Thorough and complete removal | limited | ✔ |
| Start-up programs management | — | ✔ |

See `crates/geek-core/src/features.rs` for the `Feature` / `Tier` /
`Entitlement` model and its tests.

---

## Building

### Prerequisites

* **Rust 1.100 or newer** — `gpui-pre-macros` uses `str::trim_prefix`, which
  is unstable before 1.100. The workspace pins `stable` in
  `rust-toolchain.toml`.
* **Windows:** the MSVC toolchain (`x86_64-pc-windows-msvc`) with the Visual
  Studio Build Tools.
* **macOS:** Xcode command-line tools.
* **Linux:** `libxkbcommon-dev`, `libwayland-dev`, `libfontconfig-dev`,
  `libssl-dev` and a working OpenGL/Vulkan driver.

### Commands

```bash
# Development build
cargo build

# Release build
cargo build --release

# Run
cargo run -p flux_uninstall-app

# Tests
cargo test

# Lints
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
```

### Per-platform notes

All three platforms build from the same source with a plain `cargo build`:
the correct GPUI platform backend is selected automatically from the target
triple. The business logic (`flux_uninstall-core` and `flux_uninstall-platform`) has no desktop
framework dependency and cross-compiles with just the Rust toolchain:

```bash
cargo check -p flux_uninstall-platform --target x86_64-unknown-linux-gnu
cargo check -p flux_uninstall-platform --target x86_64-apple-darwin
```

The full GUI links system libraries and must normally be built on the target
OS:

* **Linux** — install the dependencies above, then `cargo build --release`.
  Wayland and X11 are both supported by the GPUI backend.
* **macOS** — install Xcode command-line tools, then
  `cargo build --release`. Produces a normal `.app`-style binary.
* **Windows** — MSVC build tools, then `cargo build --release`.

Cross-compiling the GUI needs a C cross-compiler and SDK for the target (for
Linux, `x86_64-linux-gnu-gcc` and the `*-dev` packages; for macOS, an Apple
SDK via `cargo-zigbuild`). Without those, cross-compile only the platform
crates as shown above.

---

## Command line

```
geek [OPTIONS]

  --uninstall-app-id=<ID>   Uninstall the program with the given id and exit
  --list                    List the installed programs and exit
  --export-html=<PATH>      Write the HTML report to PATH and exit
  --refresh                 Refresh the program list on start
  -h, --help                Show the help
  -V, --version             Show the version
```

`--uninstall-app-id=` is the switch the original uses; the shell extension
passes it.

---

## Platform mapping

| Original (Windows) | Windows backend | macOS backend | Linux backend |
|---|---|---|---|
| Uninstall registry key | `SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` | `.app` bundle `Info.plist` | `dpkg` / `rpm` / `pacman` |
| `UninstallString` | the vendor's command | the bundle's uninstaller | `apt remove --purge` |
| `EstimatedSize` | `EstimatedSize` (KB) | bundle size | `dpkg` `Installed-Size` |
| Program Files | `%ProgramFiles%` | `/Applications` | `/usr/bin`, `/opt` |
| AppData | `%LOCALAPPDATA%`, `%APPDATA%` | `~/Library/Application Support` | `~/.config`, `~/.local/share` |
| Start Menu | `%ProgramData%\…\Start Menu\Programs` | `/Applications` | `/usr/share/applications` |
| Startup programs (Run key) | `Run` / `RunOnce` + Startup folders | LaunchAgents | XDG autostart |
| Store apps | WinRT `PackageManager` | — | Flatpak / Snap |
| `WOW6432Node` | separate 32-bit view | — | — |

---

## Testing

```
flux_uninstall-core      27 tests   model, features, i18n, report, config, scan heuristics
flux_uninstall-platform  22 tests   date parsing, path handling, registry, desktop entries, name needles
```

The scan heuristics are the interesting part: `geek_core::scan::score_candidate`
implements the "is this leftover really mine?" decision with the same
confidence tiers the original uses (Certain / High / Medium / Low), and the
tests pin the behaviour.

---

## Analysis artefacts

The reverse-engineering output lives in `../analysis/`:

| File | Content |
|---|---|
| `REVERSE_ENGINEERING_REPORT.md` | the full report |
| `strings.txt` | every string with its file offset (5.3 MB) |
| `res_tree.txt` | the PE resource tree |
| `res/` | all 216 extracted resources |
| `lang_keys.json` | the localisation key inventory |

The tooling that produced them is in `../tools/pe-analyzer` — a small Rust PE
parser (sections, imports, resources, strings, entropy).

---

## Licence

MIT OR Apache-2.0.

Flux Uninstall and Uninstall Tool are the property of CrystalIdea; this
project is an independent reimplementation and contains none of their code.
