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
target=x86_64-pc-windows-gnullvm

for program in cargo rustup node npm curl; do
  command -v "$program" >/dev/null || { echo "build.sh: $program was not found. The build needs Rust (https://rustup.rs), Node (https://nodejs.org) and curl." >&2; exit 1; }
done

# The linker that makes a Windows program on Linux. .cargo/config.toml points at it.
llvm_mingw=llvm-mingw-20261202-ucrt-ubuntu-22.04-x86_64
llvm_mingw_sha256=a6e2251b0e80035795726afe6b8f5be7c095826ff28434188ce18c4b82f0802b
if [ ! -x .toolchain/llvm-mingw/bin/x86_64-w64-mingw32-clang ]; then
  echo "linker for Windows (84 MB)"
  mkdir -p .toolchain/llvm-mingw
  curl -fsSL -o .toolchain/llvm-mingw.tar.xz "https://github.com/mstorsjo/llvm-mingw/releases/download/20261202/$llvm_mingw.tar.xz"
  echo "$llvm_mingw_sha256  .toolchain/llvm-mingw.tar.xz" | sha256sum -c --quiet
  tar -xJf .toolchain/llvm-mingw.tar.xz -C .toolchain/llvm-mingw --strip-components=1
  rm .toolchain/llvm-mingw.tar.xz
fi
rustup target list --installed | grep -qx "$target" || rustup target add "$target"

echo "page"
(
  cd viewer/web
  [ -d node_modules ] || npm ci --silent
  sh build.sh
)
echo "Agent and Launcher"
cargo build --release --quiet -p whatadiff-agent
echo "Viewer"
cargo build --release --quiet -p whatadiff-viewer --target "$target"
