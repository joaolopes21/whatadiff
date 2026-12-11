#!/bin/sh
# Installs whatadiff on this machine:
#   the Viewer        in %LOCALAPPDATA%\whatadiff on Windows
#   the Launcher      as ~/.local/bin/whatadiff in WSL (the same program is the Agent)
# Run it inside WSL. A window that is open keeps the version it started with
# until it is closed.
#
# Run from a checkout, as ./install.sh, it builds what is there. build.sh says
# what that needs.
#
# Run from anywhere else, it downloads the latest release and needs only curl:
#   curl -fsSL https://github.com/joaolopes21/whatadiff/releases/latest/download/install.sh | sh
set -e
# tools/release.sh says how to install a release that is not published yet.
releases="${WHATADIFF_RELEASES:-https://github.com/joaolopes21/whatadiff/releases/latest/download}"

command -v wslpath >/dev/null || { echo "install.sh: run this inside WSL. whatadiff shows repos that live in WSL in a window on Windows." >&2; exit 1; }

here="$(dirname "$0")"
case "$0" in *install.sh) [ -f "$here/build.sh" ] && checkout=yes ;; esac
if [ -n "$checkout" ]; then
  cd "$here"
  sh build.sh
  viewer_from=target/x86_64-pc-windows-gnullvm/release
  launcher=target/release/whatadiff
else
  [ "$(uname -m)" = x86_64 ] || { echo "install.sh: the release is built for x86-64. On $(uname -m), build it from a checkout of the repo." >&2; exit 1; }
  viewer_from="$(mktemp -d)"
  trap 'rm -rf "$viewer_from"' EXIT
  launcher="$viewer_from/whatadiff-linux-x86_64"
  echo "downloading"
  for file in whatadiff.exe WebView2Loader.dll whatadiff-linux-x86_64 SHA256SUMS; do
    curl -fsSL -o "$viewer_from/$file" "$releases/$file"
  done
  (cd "$viewer_from" && sha256sum -c --quiet SHA256SUMS)
fi

windows_folder() { wslpath "$(cd /mnt/c && cmd.exe /c "echo %$1%" | tr -d '\r')"; }
viewer_dir="$(windows_folder LOCALAPPDATA)/whatadiff"

mkdir -p "$viewer_dir" "$HOME/.local/bin" "${XDG_CONFIG_HOME:-$HOME/.config}/whatadiff"
# A window that is open keeps the Viewer's files in use. Windows lets such a
# file be renamed but not replaced, so the old one is moved aside. It goes away
# on a later install, once no window uses it.
for file in whatadiff.exe WebView2Loader.dll; do
  rm -f "$viewer_dir/$file".old.* 2>/dev/null || true
  cmp -s "$viewer_from/$file" "$viewer_dir/$file" && continue
  cp "$viewer_from/$file" "$viewer_dir/$file" 2>/dev/null || {
    mv "$viewer_dir/$file" "$viewer_dir/$file.old.$$"
    cp "$viewer_from/$file" "$viewer_dir/$file"
  }
done
install -m 755 "$launcher" "$HOME/.local/bin/whatadiff"
# The Launcher reads this to find the Viewer.
echo "$viewer_dir/whatadiff.exe" > "${XDG_CONFIG_HOME:-$HOME/.config}/whatadiff/viewer"

echo "Installed. Type whatadiff inside a git repo."
[ -z "$(ls "$viewer_dir"/*.old.* 2>/dev/null)" ] || echo "Windows that are open now still run the old version. Close and open them again."
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) echo "Add ~/.local/bin to your PATH to use it." ;; esac
