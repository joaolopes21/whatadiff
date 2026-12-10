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
> whatadiff is at the prototype stage. What runs today is one screen that reads a snapshot of a demo repo. The Agent, the Launcher and the live updates are designed and not built yet.

<img alt="The Source Control view with Staged Changes, Changes and the Graph on the left, and a side-by-side diff on the right" src="docs/screenshots/source-control.png">

## What v1 does

| Part | What you get |
|---|---|
| Source Control view | Staged Changes and Changes with counters, and the commit Graph below them |
| Explorer | The repo's files as a tree, with the git status letter and color on each changed file |
| Diff | Side-by-side or inline, syntax colors, the changed words highlighted, unchanged regions that fold |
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

One screen, a demo repo, release build, Windows 11, read 5 seconds after launch.

| | whatadiff prototype | VS Code 1.150 |
|---|---|---|
| Memory | 116.9 MB (116.7 to 117.1) | 219.0 MB |
| Processes | 6 | 9 |
| Launch to window painted | 467 ms (454 to 478) | not measured |
| Launch to diff shown | 677 ms (661 to 690) | not measured |
| `.exe` size | 8.6 MB | |

The prototype's numbers are the median and range of five runs. VS Code is one reading, with a fresh profile that has only the color theme and the icon theme, on the same repo with one file open. Memory is the private working set of all the app's processes, the number Task Manager shows. The Agent is not part of it.

> [!NOTE]
> An empty WebView2 window costs 66 MB on this machine. That is the floor for Tauri, and the page adds about 50 MB on top, nearly all of it the Monaco editor. An egui build of an earlier look of the same screen used 44.9 MB. Why Tauri was picked anyway, and what the performance pass changed, is in [ADR 0002](docs/adr/0002-tauri-for-the-viewer.md).

## Try the prototype

It builds inside WSL and runs on Windows. You need Rust, Node, and [llvm-mingw](https://github.com/mstorsjo/llvm-mingw/releases) unpacked at `.toolchain/llvm-mingw`. The page takes its colors and file icons from two VS Code extensions, which must be installed: Monokai One Dark Vivid and Atom Material Icons.

```bash
rustup target add x86_64-pc-windows-gnullvm

cd prototypes/tauri-proto/web
npm install
node collect.mjs <a git repo> /mnt/c/Users/<you>/.vscode/extensions
./build.sh

cd ../..
PATH="$PWD/../.toolchain/llvm-mingw/bin:$PATH" cargo build --release -p tauri-proto --target x86_64-pc-windows-gnullvm
```

The result is `prototypes/target/x86_64-pc-windows-gnullvm/release/tauri-proto.exe`, with `WebView2Loader.dll` next to it. Copy both to a Windows folder and run the `.exe`.

> [!TIP]
> `collect.mjs` reads the repo once and writes a snapshot. Run it again to see other changes.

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
