<img alt="whatadiff: watch a repo change, live" src="assets/banner.svg">

<p align="center">
  <img alt="status: prototype" src="https://img.shields.io/badge/status-prototype-e2c08d?style=flat-square">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-c74e39?logo=rust&logoColor=white&style=flat-square">
  <img alt="GPUI" src="https://img.shields.io/badge/GPUI-Zed-084CCF?style=flat-square">
  <img alt="Windows and WSL" src="https://img.shields.io/badge/Windows-WSL-0078D4?style=flat-square">
  <img alt="macOS" src="https://img.shields.io/badge/macOS-000000?logo=apple&logoColor=white&style=flat-square">
  <img alt="read-only" src="https://img.shields.io/badge/git-read--only-73c991?logo=git&logoColor=white&style=flat-square">
</p>

A diff viewer in the style of VS Code's Source Control tab, only lighter. Written in Rust with GPUI, the UI framework of the Zed editor, to use less memory and CPU.

<img alt="The Source Control view with a side-by-side diff" src="docs/screenshots/source-control.png">

- Staged and unstaged changes, the commit graph and side-by-side or inline diffs, updating live
- <kbd>Ctrl</kbd>+<kbd>P</kbd> to open a file, <kbd>Ctrl</kbd>+<kbd>F</kbd> to find, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> to search the repo, and <kbd>Ctrl</kbd> with the mouse wheel to zoom the code or an image (<kbd>Cmd</kbd> on macOS)
- A Ports panel (<kbd>Ctrl</kbd>+<kbd>J</kbd>) with your dev servers and Docker containers, those of the repo first
- Read-only: you can't edit, stage or commit anything, or stop what the Ports panel lists

On Windows, install it inside WSL, then open a repo:

```bash
curl -fsSL https://github.com/joaolopes21/whatadiff/releases/latest/download/install.sh | sh
cd ~/repos/some-repo && whatadiff
```

To build it yourself, clone the repo and run `./install.sh` inside WSL. That needs Rust.

On macOS, clone the repo and run `./install.sh`. That needs Rust and the Xcode Command Line Tools.
