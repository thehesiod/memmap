#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

install=false
for arg in "$@"; do
  case "$arg" in
    --install) install=true ;;
    *) echo "usage: $0 [--install]" >&2; exit 2 ;;
  esac
done

# A universal app, for Apple silicon and Intel Macs.
export MACOSX_DEPLOYMENT_TARGET=14.0

# The shared Rust core for both architectures, merged into the
# core/target/release/libmemmap_core.a that Package.swift links.
rust_targets=(aarch64-apple-darwin x86_64-apple-darwin)
rustup target add "${rust_targets[@]}"
for target in "${rust_targets[@]}"; do
  cargo build --release --lib --target "$target" --manifest-path core/Cargo.toml
done
mkdir -p core/target/release
lipo -create -output core/target/release/libmemmap_core.a \
  core/target/aarch64-apple-darwin/release/libmemmap_core.a \
  core/target/x86_64-apple-darwin/release/libmemmap_core.a

swift_arch=(--arch arm64 --arch x86_64)
swift build -c release "${swift_arch[@]}"
bin="$(swift build -c release "${swift_arch[@]}" --show-bin-path)/Memmap"
lipo "$bin" -verify_arch arm64 x86_64

app=memmap.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/memmap"
cp Resources/Info.plist "$app/Contents/Info.plist"
codesign --force --sign - "$app"
echo "Built $PWD/$app"

if $install; then
  mkdir -p "$HOME/Applications"
  rm -rf "$HOME/Applications/$app"
  cp -R "$app" "$HOME/Applications/$app"
  echo "Installed $HOME/Applications/$app"
fi
