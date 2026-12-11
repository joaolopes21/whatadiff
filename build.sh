#!/bin/sh
# Builds whatadiff from this checkout: the Agent and Launcher, and the Viewer.
#
# For Windows, run it inside WSL, on x86-64. It needs Rust (https://rustup.rs)
# and curl, and fetches the rest by itself: Rust's Windows target and the
# linker for it. Windows itself compiles the Viewer's shaders.
#
# On macOS it needs Rust and the Xcode Command Line Tools
# (xcode-select --install).
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
# cargo stays quiet. install.sh turns this off to draw cargo's progress.
export CARGO_TERM_QUIET="${CARGO_TERM_QUIET:-true}"

# install.sh reads these steps from build.sh's output and draws them as its own.
if [ -t 1 ] && [ -t 2 ] && [ "${TERM:-dumb}" != dumb ] && [ -z "${NO_COLOR:-}" ]; then
  bold="$(printf '\033[1m')" dim="$(printf '\033[2m')" reset="$(printf '\033[0m')"
  blue="$(printf '\033[34m')" red="$(printf '\033[31m')"
fi
step() { printf '%s==>%s %s%s%s%s\n' "$blue" "$reset" "$bold" "$1" "$reset" "${2:+ $dim· $2$reset}"; }
fail() { printf '%sbuild.sh:%s %s\n' "$red" "$reset" "$1" >&2; exit 1; }

if [ "$(uname -s)" = Darwin ]; then
  command -v cargo >/dev/null || fail "cargo was not found. The build needs Rust (https://rustup.rs)."
  step "Building the Agent, Launcher and Viewer"
  cargo build --release -p whatadiff-agent -p whatadiff-viewer
  exit 0
fi

export PATH="$PWD/.toolchain/llvm-mingw/bin:$PATH"
target=x86_64-pc-windows-gnullvm

for program in cargo rustup curl; do
  command -v "$program" >/dev/null || fail "$program was not found. The build needs Rust (https://rustup.rs) and curl."
done
command -v powershell.exe >/dev/null || fail "run this inside WSL. The Viewer is built for Windows, and Windows compiles its shaders."

# The linker that makes a Windows program on Linux. .cargo/config.toml points at it.
llvm_mingw=llvm-mingw-20261202-ucrt-ubuntu-22.04-x86_64
llvm_mingw_sha256=a6e2251b0e80035795726afe6b8f5be7c095826ff28434188ce18c4b82f0802b
if [ ! -x .toolchain/llvm-mingw/bin/x86_64-w64-mingw32-clang ]; then
  step "Downloading the linker for Windows" "84 MB"
  mkdir -p .toolchain/llvm-mingw
  # Its bar shows on a terminal and in install.sh's live steps.
  curl -fL --show-error --progress-bar -o .toolchain/llvm-mingw.tar.xz "https://github.com/mstorsjo/llvm-mingw/releases/download/20261202/$llvm_mingw.tar.xz"
  echo "$llvm_mingw_sha256  .toolchain/llvm-mingw.tar.xz" | sha256sum -c --quiet
  tar -xJf .toolchain/llvm-mingw.tar.xz -C .toolchain/llvm-mingw --strip-components=1
  rm .toolchain/llvm-mingw.tar.xz
fi
rustup target list --installed | grep -qx "$target" || {
  step "Adding Rust's Windows target"
  rustup target add "$target"
}

# GPUI draws with Direct3D shaders. Its own build compiles them with fxc.exe
# from the Windows SDK. tools/shaders.ps1 compiles the same source with the
# shader compiler every Windows has, so the SDK is not needed.
step "Downloading the Rust crates"
cargo fetch --target "$target"
d3d11="$(sed -n '/^name = "gpui-pre-d3d11"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)"
shaders="$PWD/.toolchain/shaders-$d3d11"
if [ ! -f "$shaders/polychrome_sprite_ps.cso" ]; then
  step "Compiling the shaders" "on Windows"
  source="$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/gpui-pre-d3d11-"$d3d11" | head -1)/src/shaders.hlsl"
  mkdir -p "$shaders"
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w tools/shaders.ps1)" \
    -Source "$(wslpath -w "$source")" -Out "$(wslpath -w "$shaders")" </dev/null
  [ -f "$shaders/polychrome_sprite_ps.cso" ] || fail "the shaders were not compiled."
fi
export GPUI_SHADERS_DIR="$shaders"

step "Building the Agent and Launcher"
cargo build --release -p whatadiff-agent
step "Building the Viewer"
cargo build --release -p whatadiff-viewer --target "$target"
