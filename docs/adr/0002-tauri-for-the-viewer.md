---
status: accepted
---

# The Viewer is built with Tauri

The Viewer must copy the look of a reference app closely and also weigh far less than VS Code. Those goals pull toward different toolkits, so the same main screen was built with fake data in egui and in Tauri. The user saw both and picked Tauri: the interface is HTML and CSS in the WebView2 that Windows already has, so a reference built with web technology can be copied with its own components and styles. egui used 2.5 times less memory, and the user accepted that cost.

## Measured

Windows 11 Pro, 2026-12-10, release builds, fake data, five alternating runs, read 5 s after launch. Memory is the private working set (what Task Manager shows), summed over the app's processes.

| | egui (OpenGL) | Tauri (WebView2) |
|---|---|---|
| Memory, median (range) | 44.9 MB (44.7 to 45.7) | 112.2 MB (110.7 to 115.3) |
| Processes | 1 | 7 |
| Launch to first frame, median (range) | 246 ms (239 to 700) | 524 ms (511 to 547) |
| `.exe` size | 6.3 MB | 8.2 MB plus a 0.16 MB loader DLL |
| Diff and file tree | Drawn by hand from the reference's measured values | The reference's own components |

Limits of these numbers:

- The egui side has a toy tokenizer, not a real syntax highlighter. The Tauri side loads Shiki. A real highlighter adds memory to egui that was not measured.
- Tauri's first frame is taken before Shiki finishes coloring the code.
- Two earlier single launches of the egui build showed 131 and 138 MB of working set. The cause was not found.
- egui on wgpu instead of OpenGL measured 172 MB of working set in three runs, so OpenGL is the tuned choice.
- The Agent is not part of either number.
- Selecting and copying Diff text was not driven by hand in either prototype.

## After the look changed

The user then asked for the look of VS Code (ADR 0005), which replaced the prototype's diff component with Monaco. The same script on the same machine, five runs of the Tauri build alone:

| | Tauri with Monaco |
|---|---|
| Memory, median (range) | 141.5 MB (135.3 to 155.9) |
| Processes | 7 |
| Launch to first frame, median (range) | 680 ms (657 to 1067) |
| `.exe` size | 10.7 MB, with the interface files and a full icon theme inside |

The first frame is taken before the diff is colored. VS Code on the same repo was not measured yet.

## Considered Options

- **egui (eframe).** Pure Rust, one process, the lightest. Rejected: every component is redrawn by hand, and text selection, syntax coloring and tree behavior are our own work.
- **GPUI.** Rejected before the prototype: unstable API, thin documentation, and building it for Windows from WSL is unproven.
- **Slint, iced.** Rejected before the prototype: less freedom or more work for a custom virtual-scrolled Diff, without the look advantage of Tauri.

## Consequences

- The Agent, the protocol and the diff model do not depend on this choice. Only the Viewer's drawing layer does.
- The repo holds HTML, CSS and JavaScript next to Rust, and the build needs Node.
- The Viewer needs the WebView2 runtime, which ships with Windows 11.
- The prototype's look (Codex desktop with its "linear" preset) was rejected by the user. ADR 0005 and ADR 0004 hold the look that replaced it.
