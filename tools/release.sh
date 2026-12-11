#!/bin/sh
# Makes a release out of the commit that is on GitHub's main.
#   tools/release.sh build     builds a clean copy of that commit into target/dist
#   tools/release.sh publish   publishes target/dist on GitHub as v<version>,
#                              the version in Cargo.toml
# Between the two, target/dist can be installed and tried:
#   WHATADIFF_RELEASES="file://$PWD/target/dist" sh target/dist/install.sh
set -e
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
git fetch --quiet origin main
commit="$(git rev-parse origin/main)"
linux=x86_64-unknown-linux-musl

case "$1" in
build)
  # A clean copy has nothing of this machine in it, so the build shows that a
  # new checkout builds and holds only what the repo holds.
  copy="$(mktemp -d)"
  trap 'rm -rf "$copy"' EXIT
  git clone --quiet --no-local . "$copy"
  git -C "$copy" checkout --quiet --detach "$commit"
  (
    cd "$copy"
    sh build.sh
    # Linked with its C library inside, so it runs on any distro.
    rustup target list --installed | grep -qx "$linux" || rustup target add "$linux"
    cargo build --release --quiet -p whatadiff-agent --target "$linux"
  )
  rm -rf target/dist
  mkdir -p target/dist
  cp "$copy/target/x86_64-pc-windows-gnullvm/release/whatadiff.exe" "$copy/target/x86_64-pc-windows-gnullvm/release/WebView2Loader.dll" "$copy/install.sh" target/dist/
  cp "$copy/target/$linux/release/whatadiff" target/dist/whatadiff-linux-x86_64
  (cd target/dist && sha256sum whatadiff.exe WebView2Loader.dll whatadiff-linux-x86_64 > SHA256SUMS)
  echo "$commit" > target/dist.commit
  echo "Built $version from $commit into target/dist."
  ;;
publish)
  [ "$(cat target/dist.commit 2>/dev/null)" = "$commit" ] || { echo "release.sh: target/dist was not built from origin/main. Run tools/release.sh build." >&2; exit 1; }
  gh release create "v$version" target/dist/* --target "$commit" --title "whatadiff $version" --generate-notes --notes 'Install it inside WSL:

```bash
curl -fsSL https://github.com/joaolopes21/whatadiff/releases/latest/download/install.sh | sh
```

Built for Windows on x86-64, with WSL 2.'
  ;;
*)
  echo "usage: tools/release.sh build|publish" >&2
  exit 1
  ;;
esac
