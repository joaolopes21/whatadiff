<img alt="whatadiff: watch a repo change, live" src="assets/banner.svg">

<p align="center">
  <img alt="status: prototype" src="https://img.shields.io/badge/status-prototype-e2c08d?style=flat-square">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-c74e39?logo=rust&logoColor=white&style=flat-square">
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-59a4f9?logo=tauri&logoColor=white&style=flat-square">
  <img alt="Windows and WSL" src="https://img.shields.io/badge/Windows-WSL-0078D4?style=flat-square">
  <img alt="read-only" src="https://img.shields.io/badge/git-read--only-73c991?logo=git&logoColor=white&style=flat-square">
</p>

A viewer for the live git state of a repository: what is staged, what is not, the commit graph and every diff, updating by itself as the repo changes. It looks like VS Code, it never writes to the repo, and it is built in Rust to stay light.

> [!NOTE]
> whatadiff is at the prototype stage and already reads real repos, live. It runs on Windows with the repos inside WSL, and it is installed from source.

<img alt="The Source Control view with Staged Changes, Changes and the Graph on the left, and a side-by-side diff on the right" src="docs/screenshots/source-control.png">

## What v1 does

| Part | What you get |
|---|---|
| Source Control view | Staged Changes and Changes with counters, and the commit Graph below them |
| Explorer | The repo's files as a tree, with the git status letter and color on each changed file |
| Diff | Side-by-side or inline, syntax colors, the changed words highlighted, unchanged regions that fold |
| Images | The old and the new picture side by side, for PNG, JPG, GIF, WebP, AVIF, BMP, ICO and SVG |
| Search | Quick Open with <kbd>Ctrl</kbd>+<kbd>P</kbd>, search across files with <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>, find in the open file with <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Live | Lists, counters and the open diff follow the repo without a refresh |
| Follow mode | A toggle that opens the file that changed last, by itself |
| Themes | Monokai One Dark Vivid and Terminal Pro, with a switch in the status bar |

The full list, with what stays out of v1 and the edge cases, is in [the v1 scope](docs/adr/0004-v1-scope.md).

> [!WARNING]
> whatadiff only reads. It has no commit box and no stage, unstage or discard buttons, and it will not get them in v1.

## How it works

<img alt="The Launcher in a WSL terminal starts the Viewer, a Windows program. The Viewer starts one Agent inside WSL through wsl.exe and talks to it over stdin and stdout. The Agent runs the installed git read-only and watches the files." src="assets/how-it-works.svg">

The repos live inside WSL, and Windows cannot watch files there: a Windows file watcher pointed at a WSL folder reported no events in a test. So the window is a Windows program and a small Agent runs inside WSL, next to the repo, where git and file events work.

## Measured so far

A small demo repo, release build, Windows 11 with WSL2, a Rust diff open.

| | whatadiff | VS Code 1.150 |
|---|---|---|
| Memory of the Viewer, 5 s after launch | 93.0 MB (88.1 to 155.4) | 219.0 MB |
| Memory of the Agent | 2.8 MB | |
| Launch to window painted | 522 ms (497 to 641) | not measured |
| Launch to diff shown | 855 ms (844 to 1036) | not measured |
| Saving a file to the diff showing it | 145 ms (141 to 154) | not measured |
| `.exe` size | 8.8 MB | |

whatadiff's numbers are the median and range of five runs, and of ten for the save. The highest memory readings are the first runs after a build. VS Code is one reading, with a fresh profile that has only the color theme and the icon theme, on the same repo with one file open. Memory is the private working set of all the app's processes, the number Task Manager shows. Of the 145 ms after a save, 120 ms is the Agent waiting for the writes to stop.

> [!NOTE]
> An empty WebView2 window costs 66 MB on this machine. That is the floor for Tauri. The rest is the page, nearly all of it the Monaco editor. An egui build of an earlier look of the same screen used 44.9 MB. Why Tauri was picked anyway, and what the performance pass changed, is in [ADR 0002](docs/adr/0002-tauri-for-the-viewer.md).

## Install

It builds inside WSL and runs on Windows. You need Rust, Node, and [llvm-mingw](https://github.com/mstorsjo/llvm-mingw/releases) unpacked at `.toolchain/llvm-mingw`. The page takes its colors and file icons from two VS Code extensions, which must be installed: Monokai One Dark Vivid and Atom Material Icons.

```bash
rustup target add x86_64-pc-windows-gnullvm
./install.sh
```

The script puts the Viewer in `%LOCALAPPDATA%\whatadiff` and the `whatadiff` command in `~/.local/bin`. Run it again to update.

## Use

```bash
cd ~/repos/some-repo
whatadiff
```

The window opens on that repo. Typing it again for the same repo brings its window to the front. `whatadiff.exe` started by itself lists the repos opened before.

| Keys | What they do |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | Open a file by name. `name:12` goes to a line |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> | Search the text of the repo's files |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Find in the open file or diff |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> | Explorer |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd> | Source Control |

## Layout of the code

| Folder | What is in it |
|---|---|
| `agent/` | The Linux program: the Launcher, and the Agent that runs git and watches the files |
| `viewer/` | The Windows program. `src/` is the window, `web/src/` is the page it shows |
| `tools/` | Scripts that measure the built app |

`cargo test -p whatadiff-agent` runs the Agent against temporary repos. `node viewer/web/dev.mjs <repo>` serves the page in a browser against a real Agent, without building the Viewer.

## Decisions

| Record | Decision |
|---|---|
| [ADR 0001](docs/adr/0001-windows-viewer-with-wsl-agent.md) | A Windows Viewer with an Agent inside WSL |
| [ADR 0002](docs/adr/0002-tauri-for-the-viewer.md) | Tauri for the Viewer, chosen after a prototype against egui |
| [ADR 0003](docs/adr/0003-agent-calls-the-installed-git.md) | The Agent calls the installed git |
| [ADR 0004](docs/adr/0004-v1-scope.md) | What v1 does and does not do |
| [ADR 0005](docs/adr/0005-copy-vscode-with-monaco-not-the-workbench.md) | Copy VS Code with Monaco, without embedding the VS Code workbench |

The words used across the project are defined in [CONTEXT.md](CONTEXT.md).

## Credits

- [VS Code](https://github.com/microsoft/vscode), whose interface this copies, and its [Monaco editor](https://github.com/microsoft/monaco-editor) and [Codicons](https://github.com/microsoft/vscode-codicons).
- [Shiki](https://github.com/shikijs/shiki) for syntax colors and [Tauri](https://github.com/tauri-apps/tauri) for the window.
- [Monokai One Dark Vivid](https://github.com/AshPowell/monokai-one-dark-vivid) by Ash Powell and [Atom Material Icons](https://github.com/mallowigi/a-file-icon-vscode). Neither is stored in this repo.
- [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), under the SIL Open Font License.
