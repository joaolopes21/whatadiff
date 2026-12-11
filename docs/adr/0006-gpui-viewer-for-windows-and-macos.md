---
status: accepted
---

# The Viewer is rewritten in Rust with GPUI, for Windows and macOS

The user wants a lighter app with no web stack, and wants it on macOS as well as on Windows with WSL. The Viewer drops Tauri, WebView2, Monaco, Shiki and Node. It is rewritten in Rust with GPUI, the UI framework of the Zed editor, and the components of `gpui-component`. The Agent and its protocol stay as they are. This replaces ADR 0002 and ADR 0005, and changes ADR 0001 and ADR 0004 where this record says so.

## Decisions

**Look.** The layout, the views and the labels stay as ADR 0004 and `CONTEXT.md` define them: Activity bar, Explorer, Search view, Source Control view with the Graph, one Preview tab, Status bar. The look follows Zed and `gpui-component`, not VS Code 1.150. No screenshot has to match VS Code. Kept from ADR 0004 because the user asked for them: the colored wash on the Staged Changes and Changes groups, the native title bar, and no fades, slides or easing.

**Components.** `gpui-component` gives the Diff (Side-by-side and Inline, Word highlight, Hidden lines, select and copy), the trees, the virtual lists and the themes. It builds on `gpui-pre`, Longbridge's snapshot of GPUI, not on the `gpui` crate that Zed publishes. Both are pinned to one version and updated on purpose.

**Code colors.** Tree-sitter, one grammar per language compiled into the binary, as in Zed. Colors differ a little from the VS Code colors of the Tauri build.

**Themes.** The themes that `gpui-component` ships, light and dark, plus "Terminal Pro", recreated by hand in its format and kept as the default. The picker in the Status bar with its live preview stays. The thirteen Shiki themes go away. Light themes, out of v1 in ADR 0004, are now in.

**Icons and fonts.** Interface icons are Lucide, which comes with `gpui-component`, in place of Codicons. File icons stay Atom Material Icons. They are kept in the repo, in `viewer/assets/icons`, with `map.txt`, which says which image each name gets. The Node script that copied them from the VS Code extension was removed in commit 55df155; to take newer icons, run it from the commit before. The interface uses the system font (Segoe UI on Windows, San Francisco on macOS) and code uses JetBrains Mono.

**Image preview.** AVIF is dropped, because GPUI does not decode it. An AVIF file shows as "binary file" with the two sizes. PNG, JPG, GIF, WebP, BMP, ICO and SVG stay.

**macOS.** The repo is local. The Viewer starts the Agent as a child process on the same Mac and speaks the same lines of JSON over stdin and stdout, so there is one code path. The Agent's file watcher must work on macOS as well as Linux. The Launcher works as in WSL: `whatadiff` inside a repo opens or focuses its Viewer, and outside a repo it prints an error. There is no `.app`, so Recent repos is reached only on Windows. The user builds the Mac version on their own Mac from a checkout. There is no CI and no signing. On macOS the Agent watches the repo with FSEvents, and a second `whatadiff` for the same repo reaches the open window through a socket in `~/.config/whatadiff/windows` and brings it to the front.

**Linux.** No native Linux Viewer. GPUI supports Linux, so it can be added later the same way as macOS.

**Migration.** The Tauri Viewer and the web page are deleted at the start, and the GPUI Viewer is built in their place. The app does not work between the two.

## Considered Options

- **Keep Tauri.** Rejected by the user. An empty WebView2 window costs 66 MB before the page loads (ADR 0002), so the web stack sets the floor.
- **`gpui` from Zed with our own components.** One less fork, but the Diff, text selection, trees and virtual lists would all be our code.
- **Zed's `editor` crate.** The most Zed-like Diff, but it is GPL-3.0, unpublished, and brings in a large part of Zed.
- **syntect with the current TextMate grammars.** Colors close to today's, but slower on large files and less like Zed.
- **egui, Slint, iced.** ADR 0002 measured or rejected them. GPUI was rejected there for its unstable API and an unproven Windows build from WSL. The API is still pre-1.0. The build is now proven (below).

## The Windows build from WSL

On Windows, GPUI draws with Direct3D 11. Its build script compiles the shaders with `fxc.exe` from the Windows SDK, and a release build on another host needs the compiled `.cso` files in `GPUI_SHADERS_DIR`. The Windows SDK is not installed, and no NuGet package ships `fxc.exe`. `fxc.exe` is a front end to `d3dcompiler_47.dll`, which every Windows has, so `tools/shaders.ps1` calls `D3DCompile` with the same entry points, profiles and `/O3`, run from WSL through `powershell.exe`. The target stays `x86_64-pc-windows-gnullvm` with llvm-mingw.

`build.sh` compiles the shaders once per version of `gpui-pre-d3d11`, into `.toolchain/shaders-<version>`. The app icon goes into the `.exe` as icon 1, where GPUI looks for it, through `windres` from llvm-mingw.

The Viewer's program is `whatadiff-viewer`, not `whatadiff`, the name of the Agent's program, so a macOS build of both into one folder does not write one over the other. `install.sh` still installs it as `whatadiff.exe` on Windows. On macOS, `gpui-kit` compiles the Metal shaders when the app starts, so the build needs the Xcode Command Line Tools and not Xcode.

Checked on 2026-12-11 with a window of `gpui-kit` 0.13.0 holding a label and a button, built this way: it draws on Windows 11 with text, icons and rounded corners. Three runs, read 5 s after launch, private working set: 13.7 to 14.4 MB, against 66 MB for an empty WebView2 window (ADR 0002). The `.exe` is 10.0 MB.

## Measured

On 2026-12-11, the Tauri build of commit 3acddbe against this Viewer, five alternating runs each on this repo with 2,220 Changes and a Diff open, read 5 seconds after launch. Memory is the private working set of the Viewer's Windows processes. The Agent runs inside WSL for both, so it is not in the number. The GPUI build measured is the one before the review fixes of v0.2.0. Of those, only the Diff changed in a way that touches these numbers: it is now computed once instead of twice.

| | Tauri | GPUI |
|---|---|---|
| Memory, median (range) | 207.0 MB (204.8 to 233.9) | 30.9 MB (30.7 to 35.0) |
| Processes | 11 | 6 |
| Launch to first frame, median (range) | 464 ms (444 to 708) | 307 ms (292 to 379) |
| Launch to Diff shown, median (range) | 1,311 ms (1,276 to 1,536) | 417 ms (397 to 492) |
| `.exe` size | 8.4 MB, plus `WebView2Loader.dll` | 60.0 MB |

The Tauri build reads more here than the 116.9 MB of ADR 0002 because the repo now has 2,220 Changes in its lists. Compare numbers only inside one table.

From saving a file to the Viewer showing it as a Change: 147 to 153 ms over five runs on a small repo. 120 ms of that is the Agent waiting for the repo to go quiet.

Most of the `.exe` is the tree-sitter grammars. As compiled objects, SQL is 13.5 MB, Kotlin 5.8 MB, C# 5.4 MB, Swift 4.2 MB and C++ 3.5 MB. Windows reads the pages of an `.exe` only when they are used, so the size counts on disk and in the download, not in memory.

## Consequences

- On Windows the build needs Rust and curl, run inside WSL, and Windows compiles the shaders. On macOS it needs Rust and the Xcode Command Line Tools. Node and npm go away.
- The Viewer now reads the Agent's messages in Rust, so the message types are shared between the two crates. ADR 0001 dropped a shared crate because nothing in the Viewer's Rust code read a message. That reason no longer holds.
- A `gpui-component` release can change its look or API. The Viewer follows the pinned version until someone updates it.
- Done check, as in ADR 0004: on the built app, measure memory of Viewer plus Agent with a Diff open, launch to first frame, `.exe` size and time from saving a file to the Viewer showing it. Compare with the Tauri build (116.9 MB median) and report the numbers. The user set no fixed limit.
