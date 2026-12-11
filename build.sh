#!/bin/sh
# Builds whatadiff from this checkout: the page, the Agent and Launcher, and
# the Viewer. Run it inside WSL or Linux, on x86-64.
#
# It needs Rust (https://rustup.rs), Node (https://nodejs.org) and curl, and
# fetches the rest by itself: the page's packages, Rust's Windows target and
# the linker for it.
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PWD/.toolchain/llvm-mingw/bin:$PATH"
# npm's notice about its own new versions has nothing to do with the build.
export NPM_CONFIG_UPDATE_NOTIFIER=false
# cargo stays quiet. install.sh turns this off to draw cargo's progress.
export CARGO_TERM_QUIET="${CARGO_TERM_QUIET:-true}"
target=x86_64-pc-windows-gnullvm

# install.sh reads these steps from build.sh's output and draws them as its own.
if [ -t 1 ] && [ -t 2 ] && [ "${TERM:-dumb}" != dumb ] && [ -z "${NO_COLOR:-}" ]; then
  bold="$(printf '\033[1m')" dim="$(printf '\033[2m')" reset="$(printf '\033[0m')"
  blue="$(printf '\033[34m')" red="$(printf '\033[31m')"
fi
step() { printf '%s==>%s %s%s%s%s\n' "$blue" "$reset" "$bold" "$1" "$reset" "${2:+ $dim· $2$reset}"; }

for program in cargo rustup node npm curl; do
  command -v "$program" >/dev/null || { printf '%sbuild.sh:%s %s was not found. The build needs Rust (https://rustup.rs), Node (https://nodejs.org) and curl.\n' "$red" "$reset" "$program" >&2; exit 1; }
done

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

step "Building the page"
(
  cd viewer/web
  [ -d node_modules ] || npm ci --silent
  sh build.sh
)
step "Building the Agent and Launcher"
cargo build --release -p whatadiff-agent
step "Building the Viewer"
cargo build --release -p whatadiff-viewer --target "$target"
