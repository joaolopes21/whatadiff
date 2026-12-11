#!/bin/sh
# Builds whatadiff and installs it on this machine:
#   the Viewer        in %LOCALAPPDATA%\whatadiff on Windows
#   the Launcher      as ~/.local/bin/whatadiff in WSL (the same program is the Agent)
# Run it inside WSL, from anywhere. A window that is open keeps the version it
# started with until it is closed.
#
# usage: ./install.sh [vscode-extensions-dir]
#   The folder is where VS Code keeps its extensions. The colors and the file
#   icons are copied from it the first time. It defaults to the one of the
#   Windows user.
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PWD/.toolchain/llvm-mingw/bin:$PATH"
target=x86_64-pc-windows-gnullvm

windows_folder() { wslpath "$(cd /mnt/c && cmd.exe /c "echo %$1%" | tr -d '\r')"; }
viewer_dir="$(windows_folder LOCALAPPDATA)/whatadiff"

echo "page"
(
  cd viewer/web
  [ -d node_modules ] || npm ci --silent
  [ -f ../ui/icons/map.txt ] || node collect.mjs "${1:-$(windows_folder USERPROFILE)/.vscode/extensions}"
  sh build.sh
)

echo "Agent and Launcher"
cargo build --release --quiet -p whatadiff-agent
echo "Viewer"
cargo build --release --quiet -p whatadiff-viewer --target "$target"

mkdir -p "$viewer_dir" "$HOME/.local/bin" "${XDG_CONFIG_HOME:-$HOME/.config}/whatadiff"
# A window that is open keeps the Viewer's files in use. Windows lets such a
# file be renamed but not replaced, so the old one is moved aside. It goes away
# on a later install, once no window uses it.
for file in whatadiff.exe WebView2Loader.dll; do
  rm -f "$viewer_dir/$file".old.* 2>/dev/null || true
  cmp -s "target/$target/release/$file" "$viewer_dir/$file" && continue
  cp "target/$target/release/$file" "$viewer_dir/$file" 2>/dev/null || {
    mv "$viewer_dir/$file" "$viewer_dir/$file.old.$$"
    cp "target/$target/release/$file" "$viewer_dir/$file"
  }
done
install -m 755 target/release/whatadiff "$HOME/.local/bin/whatadiff"
# The Launcher reads this to find the Viewer.
echo "$viewer_dir/whatadiff.exe" > "${XDG_CONFIG_HOME:-$HOME/.config}/whatadiff/viewer"

echo "Installed. Type whatadiff inside a git repo."
[ -z "$(ls "$viewer_dir"/*.old.* 2>/dev/null)" ] || echo "Windows that are open now still run the old version. Close and open them again."
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) echo "Add ~/.local/bin to your PATH to use it." ;; esac
