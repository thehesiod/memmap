# Contributing

## Layout

| Path | Contents |
|-|-|
| `core/` | The shared Rust core (`memmap-core`): process collection for macOS and Windows, memory accounting, grouping, treemap layout, navigation, and the toolbar and details text. It has no UI code and is unit-tested. Apps call it through the C interface in `core/src/ffi.rs`, passing JSON. |
| `core/src/bin/memmap-cli.rs` | A command-line tool that prints the tree, for checking the collectors. |
| `Sources/CMemmapCore` | The C header and module map that let Swift call the core. |
| `Sources/MemmapKit` | Swift wrappers for the core. |
| `Sources/Memmap` | The SwiftUI app for macOS. |
| `Tests/MemmapKitTests` | Swift tests that call the core. |
| `windows/Memmap.Windows` | The WinUI 3 app for Windows, in C#. Building it also builds the core. |
| `scripts/bundle.sh` | Builds and signs `memmap.app`. |
| `scripts/bundle.ps1` | Builds the Windows app folder and zip. |
| `collector.py`, `memmap.py`, `index.html` | The original Python and browser version. |
| `docs/` | The app's design and implementation plan. |

## Build and test

The core, on either platform:

```sh
cd core
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --bin memmap-cli -- --split --top 20
```

The Mac app links `core/target/release/libmemmap_core.a`, so build the core first:

```sh
cargo build --release --lib --manifest-path core/Cargo.toml
swift build
swift test
```

The Windows app:

```powershell
dotnet build windows\Memmap.Windows\Memmap.Windows.csproj -p:Platform=x64
```

Test fixtures use placeholder names such as `Example.app` and `/Users/example/project`. Never put real usernames, paths, or process data in the repository.

## Screenshot

The README screenshot uses made-up data. To regenerate it, build with `scripts/bundle.sh` and run `MEMMAP_DEMO=1 ./memmap.app/Contents/MacOS/memmap`, which shows the fixed snapshot from `core/src/demo.rs` instead of the real processes.

## Pull requests

`main` accepts changes only through pull requests:

- The `python`, `swift`, `rust (macos-latest)`, `rust (windows-latest)` and `windows-app` CI checks must pass.
- Every commit must be signed, and the signing key must be registered on your GitHub account.
- Pull requests are squash-merged, so the PR title and description become the commit on `main`.

## Releasing

Pushing a tag that starts with `v` runs the release workflow. It runs the tests, builds both apps, and attaches `memmap-<tag>-macos.zip` and `memmap-<tag>-windows-x64.zip` to a new GitHub release with generated notes. Tag a commit that is already on `main`:

```sh
git switch main
git pull --ff-only
git tag -s v0.1.0 -m "memmap 0.1.0"
git push origin v0.1.0
```
