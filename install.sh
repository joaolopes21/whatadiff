#!/bin/sh
# Installs whatadiff on this machine.
#
# On Windows, run it inside WSL:
#   the Viewer        in %LOCALAPPDATA%\whatadiff
#   the Launcher      as ~/.local/bin/whatadiff in WSL (the same program is the Agent)
# On macOS, run it from a checkout of the repo:
#   the Viewer        as ~/.local/bin/whatadiff-viewer
#   the Launcher      as ~/.local/bin/whatadiff (the same program is the Agent)
# A window that is open keeps the version it started with until it is closed.
#
# Run from a checkout, as ./install.sh, it builds what is there. build.sh says
# what that needs.
#
# On Windows, run from anywhere else, it downloads the latest release and needs only curl:
#   curl -fsSL https://github.com/joaolopes21/whatadiff/releases/latest/download/install.sh | sh
#
# On a terminal it draws each step live: a spinner, the time taken, what runs
# now and, for downloads and Rust builds, a progress bar. What a step prints
# goes to a log that is shown only when the step fails. Anywhere else it writes
# plain lines. NO_COLOR=1 turns the colors off.
set -e
# tools/release.sh says how to install a release that is not published yet.
releases="${WHATADIFF_RELEASES:-https://github.com/joaolopes21/whatadiff/releases/latest/download}"
bin="$HOME/.local/bin"
config="${XDG_CONFIG_HOME:-$HOME/.config}/whatadiff"

if [ -t 1 ] && [ -t 2 ] && [ "${TERM:-dumb}" != dumb ]; then
  live=yes
  if [ -z "${NO_COLOR:-}" ]; then
    bold="$(printf '\033[1m')" dim="$(printf '\033[2m')" reset="$(printf '\033[0m')"
    cyan="$(printf '\033[36m')" green="$(printf '\033[32m')" yellow="$(printf '\033[33m')" red="$(printf '\033[31m')"
  fi
  indent='  '
fi
esc="$(printf '\033')" cr="$(printf '\r')"
# A sed expression that takes colors and other terminal codes out of a text.
plain="s/$esc\[[0-9;?]*[A-Za-z]//g"

# A step starts with a line "==> Title" or "==> Title · detail". build.sh
# writes its steps the same way, so run shows them as steps of its own.
step() { printf '==> %s%s\n' "$1" "${2:+ · $2}"; }
note() { printf '%s%s!%s %s\n' "$indent" "$yellow" "$reset" "$1"; }
fail() { printf '%s%sinstall.sh:%s %s\n' "$indent" "$red" "$reset" "$1" >&2; failed=reported; exit 1; }
# The time since a moment taken with date +%s, as "12s" or "1m 04s".
since() {
  seconds=$(($(date +%s) - $1))
  if [ "$seconds" -lt 60 ]; then echo "${seconds}s"; else printf '%dm %02ds\n' $((seconds / 60)) $((seconds % 60)); fi
}

# Kills a process and every process it started, such as cargo's rustc.
kill_tree() {
  for child in $(pgrep -P "$1" 2>/dev/null); do kill_tree "$child"; done
  kill "$1" 2>/dev/null || true
}
trap 'trap "" INT TERM; [ -z "$job" ] || { kill_tree "$job"; rm -f "$log"; [ -z "$title" ] || finish "$red✗$reset"; }; exit 130' INT TERM
# A step that fails stops the install. Its own error is above this line.
trap '
  code=$?
  [ -z "$live" ] || printf "\033[?25h"
  [ -z "$download" ] || rm -rf "$download"
  [ "$code" = 0 ] || [ -n "$failed" ] || printf "%s%sinstall.sh:%s stopped at the step above. Nothing after it was installed.\n" "$indent" "$red" "$reset" >&2
' EXIT

banner() {
  if [ -z "$live" ] || [ "$(terminal_width)" -lt 76 ]; then
    printf '%s%swhatadiff%s %s· watch a repo change, live%s\n\n' "$indent" "$bold" "$reset" "$dim" "$reset"
    return
  fi
  # One color for each letter, from cyan to pink.
  echo
  awk -F'|' -v colors="${reset:+51 45 39 33 63 99 135 171 207}" -v reset="$reset" '{
    n = split(colors, color, " "); line = ""
    for (i = 1; i <= NF; i++) line = line (n ? sprintf("\033[1;38;5;%sm", color[i]) : "") $i
    print "  " line reset
  }' <<'EOF'
██╗    ██╗|██╗  ██╗| █████╗ |████████╗| █████╗ |██████╗ |██╗|███████╗|███████╗
██║    ██║|██║  ██║|██╔══██╗|╚══██╔══╝|██╔══██╗|██╔══██╗|██║|██╔════╝|██╔════╝
██║ █╗ ██║|███████║|███████║|   ██║   |███████║|██║  ██║|██║|█████╗  |█████╗
██║███╗██║|██╔══██║|██╔══██║|   ██║   |██╔══██║|██║  ██║|██║|██╔══╝  |██╔══╝
╚███╔███╔╝|██║  ██║|██║  ██║|   ██║   |██║  ██║|██████╔╝|██║|██║     |██║
 ╚══╝╚══╝ |╚═╝  ╚═╝|╚═╝  ╚═╝|   ╚═╝   |╚═╝  ╚═╝|╚═════╝ |╚═╝|╚═╝     |╚═╝
EOF
  printf '\n  %swatch a repo change, live%s\n\n' "$dim" "$reset"
}

# run COMMAND...: on a terminal, runs it with its output in a log and draws
# each step it starts. Elsewhere it only runs it.
run() {
  [ -n "$live" ] || { "$@"; return; }
  log="$(mktemp)"
  "$@" >"$log" 2>&1 &
  job=$!
  shown=0 title= frame=0
  printf '\033[?25l'
  while kill -0 "$job" 2>/dev/null; do
    draw
    sleep 0.1
  done
  if wait "$job"; then result=0; else result=$?; fi
  job=
  draw
  if [ "$result" = 0 ]; then
    [ -z "$title" ] || finish "$green✓$reset"
    rm -f "$log"
  else
    [ -z "$title" ] || finish "$red✗$reset"
    # What the failed step printed, with each progress line at its last state.
    sed "s/.*$cr//; $plain" "$log" |
      awk '/^==> / { n = 0; next } /[^[:space:]]/ { line[++n] = $0 } END { for (i = (n > 30 ? n - 29 : 1); i <= n; i++) print "    " line[i] }'
    printf '\n    %sThe whole log is in %s%s\n' "$dim" "$log" "$reset"
  fi
  printf '\033[?25h'
  return "$result"
}

# Draws the step that runs now, and closes the ones that ended since.
draw() {
  titles="$(sed -n "$plain; s/^==> //p" "$log")"
  total="$(printf '%s' "$titles" | awk 'END { print NR }')"
  while [ "$shown" -lt "$total" ]; do
    [ -z "$title" ] || finish "$green✓$reset"
    shown=$((shown + 1))
    title="$(printf '%s\n' "$titles" | sed -n "${shown}p")"
    name="${title%% · *}" detail=
    [ "$name" = "$title" ] || detail="${title#* · }"
    began="$(date +%s)" count= whole= label= status=
  done
  [ -n "$title" ] || return 0

  last="$(tail -c 2000 "$log" | tr '\r' '\n' | sed "$plain" | grep -av '^[[:space:]]*$' | tail -n 1)"
  case "$last" in
  '==> '*) ;;
  *'Building ['*'] '[0-9]*/[0-9]*)
    # cargo: "Building [=====>    ] 29/32: serde_derive, tokio"
    label="$(printf '%s' "$last" | sed 's/.*\] \([0-9]*\/[0-9]*\).*/\1/')"
    count="${label%/*}" whole="${label#*/}" status=
    case "$last" in *': '*) status="${last#*: }" ;; esac
    ;;
  *'#'*[0-9]%)
    # curl: "########            45.2%"
    count="${last##* }" count="${count%%.*}" count="${count%\%}" whole=100 label="$count%" status=
    ;;
  *)
    status="$(printf '%s' "$last" | sed 's/^[[:space:]]*//')"
    # curl's "#=#=#" while it waits for the size of the file.
    [ -n "$(printf '%s' "$status" | tr -d '#=O -')" ] || count= whole= label= status=
    ;;
  esac

  case "$count$whole" in *[!0-9]*) count= whole= label= ;; esac

  frame=$(((frame + 1) % 10))
  set -- ⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏
  shift "$frame"
  # The line must fit the terminal: one that wraps is drawn again below
  # itself on every frame. What fits is kept, in this order: the name, the
  # time, the bar, the detail, what runs now.
  width="$(terminal_width)" took="$(since "$began")" shown_name="$name"
  room=$((width - 7 - ${#took}))
  [ "${#name}" -le "$room" ] || shown_name="$(printf '%s' "$name" | cut -c "1-$((room > 1 ? room : 1))")"
  room=$((room - ${#shown_name}))
  line="  $cyan$1$reset $bold$shown_name$reset"
  bar=
  if [ -n "$whole" ] && [ "$whole" -gt 0 ] && [ "$count" -le "$whole" ] && [ "$room" -ge $((27 + ${#label})) ]; then
    filled=$((count * 24 / whole)) i=0 full= empty=
    while [ "$i" -lt 24 ]; do
      if [ "$i" -lt "$filled" ]; then full="$full█"; else empty="$empty░"; fi
      i=$((i + 1))
    done
    bar="  $cyan$full$reset$dim$empty$reset $label"
    room=$((room - 27 - ${#label}))
  fi
  if [ -n "$detail" ] && [ "$room" -ge $((1 + ${#detail})) ]; then
    line="$line $dim$detail$reset"
    room=$((room - 1 - ${#detail}))
  fi
  line="$line  $dim$took$reset$bar"
  if [ "$room" -ge 12 ] && [ -n "$status" ]; then
    line="$line  $dim$(printf '%s' "$status" | LC_ALL=C tr -cd '[:print:]' | cut -c "1-$((room - 2))")$reset"
  fi
  printf '\r\033[K%s' "$line"
}

# Closes the step with a mark: the name, its detail if it fits, the time.
finish() {
  took="$(since "$began")" shown_detail="$detail"
  [ $((7 + ${#name} + ${#detail} + ${#took})) -lt "$(terminal_width)" ] || shown_detail=
  printf '\r\033[K  %s %s%s%s%s  %s%s%s\n' "$1" "$bold" "$name" "$reset" "${shown_detail:+ $dim$shown_detail$reset}" "$dim" "$took" "$reset"
}

# Read again on every frame, so the line follows a window that is resized.
terminal_width() {
  width="$({ stty size </dev/tty; } 2>/dev/null | cut -d' ' -f2)" || true
  [ "${width:-0}" -gt 0 ] 2>/dev/null || width=80
  echo "$width"
}
started="$(date +%s)"

# Asked before the build or the download, which take a while.
windows_folder() {
  # cmd.exe reads all of its input. Under curl | sh that is the rest of this
  # script, so it gets none.
  folder="$(cd /mnt/c && cmd.exe /c "echo %$1%" </dev/null 2>/dev/null | tr -d '\r')"
  [ -n "$folder" ] && wslpath "$folder"
}

download_release() {
  progress=-s
  [ -z "$live" ] || progress=-#
  step "Downloading the Viewer" "whatadiff.exe"
  curl -fL --show-error "$progress" -o "$download/whatadiff.exe" "$releases/whatadiff.exe"
  step "Downloading the Launcher" "whatadiff-linux-x86_64"
  curl -fL --show-error "$progress" -o "$download/whatadiff-linux-x86_64" "$releases/whatadiff-linux-x86_64"
  step "Checking the download" "SHA256SUMS"
  curl -fsSL --show-error -o "$download/SHA256SUMS" "$releases/SHA256SUMS"
  (cd "$download" && sha256sum -c --quiet SHA256SUMS)
}

install_on_windows() {
  step "Installing the Viewer" "$(wslpath -w "$viewer_dir")"
  mkdir -p "$viewer_dir" "$bin" "$config"
  # A window that is open keeps the Viewer's file in use. Windows lets such a
  # file be renamed but not replaced, so the old one is moved aside. It goes away
  # on a later install, once no window uses it.
  rm -f "$viewer_dir"/*.old.* 2>/dev/null || true
  if ! cmp -s "$viewer_from" "$viewer_dir/whatadiff.exe"; then
    cp "$viewer_from" "$viewer_dir/whatadiff.exe" 2>/dev/null || {
      mv "$viewer_dir/whatadiff.exe" "$viewer_dir/whatadiff.exe.old.$$"
      cp "$viewer_from" "$viewer_dir/whatadiff.exe"
    }
  fi
  # Left by the versions that drew the window with WebView2. Removed only once
  # the new Viewer is in place, so a failed install leaves the old one working.
  rm -f "$viewer_dir/WebView2Loader.dll" 2>/dev/null || true
  step "Installing the Launcher" "~/.local/bin/whatadiff"
  install -m 755 "$launcher" "$bin/whatadiff"
  # The Launcher reads this to find the Viewer.
  echo "$viewer_dir/whatadiff.exe" > "$config/viewer"
}

install_on_macos() {
  step "Installing the Viewer" "~/.local/bin/whatadiff-viewer"
  mkdir -p "$bin" "$config"
  install -m 755 "$built/release/whatadiff-viewer" "$bin/whatadiff-viewer"
  step "Installing the Launcher" "~/.local/bin/whatadiff"
  install -m 755 "$built/release/whatadiff" "$bin/whatadiff"
  # The Launcher reads this to find the Viewer.
  echo "$bin/whatadiff-viewer" > "$config/viewer"
}

# Builds this checkout. cargo draws its progress bar into the log, where run reads it.
build() {
  banner
  printf '%s%sInstalling from this checkout%s\n' "$indent" "$bold" "$reset"
  cd "$here"
  [ -z "$live" ] || export CARGO_TERM_QUIET=false CARGO_TERM_PROGRESS_WHEN=always CARGO_TERM_PROGRESS_WIDTH=200
  run sh build.sh
}

here="$(dirname "$0")"
# Where cargo puts what it builds, relative to the checkout.
built="${CARGO_TARGET_DIR:-target}"
case "$0" in *install.sh) [ -f "$here/build.sh" ] && checkout=yes ;; esac
if [ "$(uname -s)" = Darwin ]; then
  [ -n "$checkout" ] || fail "on macOS, run ./install.sh from a checkout of the repo. Releases are built for Windows only."
  build
  run install_on_macos
else
  command -v wslpath >/dev/null || fail "run this inside WSL, or on macOS. whatadiff shows repos that live in WSL in a window on Windows."
  viewer_dir="$(windows_folder LOCALAPPDATA)/whatadiff" || fail "Windows did not say where %LOCALAPPDATA% is. Check that WSL can run cmd.exe."
  if [ -n "$checkout" ]; then
    build
    viewer_from="$built/x86_64-pc-windows-gnullvm/release/whatadiff-viewer.exe"
    launcher="$built/release/whatadiff"
  else
    [ "$(uname -m)" = x86_64 ] || fail "the release is built for x86-64. On $(uname -m), build it from a checkout of the repo."
    banner
    printf '%s%sInstalling the latest release%s %s%s%s\n' "$indent" "$bold" "$reset" "$dim" "$releases" "$reset"
    download="$(mktemp -d)"
    viewer_from="$download/whatadiff.exe"
    launcher="$download/whatadiff-linux-x86_64"
    run download_release
  fi
  run install_on_windows
fi

echo
printf '%s%s%s is installed.%s Type %swhatadiff%s inside a git repo. %s%s%s\n' "$indent" "$green$bold" "$("$bin/whatadiff" --version)" "$reset" "$bold" "$reset" "$dim" "$(since "$started")" "$reset"
[ -z "$viewer_dir" ] || [ -z "$(ls "$viewer_dir"/*.old.* 2>/dev/null)" ] || note "Windows that are open now still run the old version. Close and open them again."
case ":$PATH:" in *":$bin:"*) ;; *) note "Add ~/.local/bin to your PATH to use it." ;; esac
