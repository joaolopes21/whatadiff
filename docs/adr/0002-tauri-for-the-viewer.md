---
status: superseded by ADR 0006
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

The first frame is taken before the diff is colored.

## After the performance pass

The user asked for the lightest build that loses no feature and keeps the look. Five alternating runs of the build above and the build after the pass, same machine, read 5 seconds after launch:

| | Before | After |
|---|---|---|
| Memory, median (range) | 137.2 MB (134.3 to 137.8) | 116.9 MB (116.7 to 117.1) |
| Processes | 7 | 6 |
| Launch to window painted, median (range) | nothing before the diff | 467 ms (454 to 478) |
| Launch to diff shown, median (range) | 631 ms (611 to 694) | 677 ms (661 to 690) |
| `.exe` size | 10.7 MB | 8.6 MB |

"Before" reads 137.2 MB here and 141.5 MB in the table above. It is the same build on another day, so compare numbers only inside one table.

A large diff gains more. With a 6,000-line file open and scrolled, three runs each read 229.5 MB before and 172.4 MB after. With 150,000 lines, two runs each read 517 MB without the low-end mode below and 351 MB with it. Frame times while scrolling with wheel input were the same in every build: median 10.7 ms, 95th percentile under 12.3 ms, no frame over 34 ms.

What changed:

- Monaco loads after the window is painted, and each editor is created on first use. This is why the diff shows about 45 ms later than before while the window itself appears 160 ms sooner.
- The network service runs inside the browser process, which removes one process.
- The page no longer loads the icon theme's mapping (459 KB of JSON, about 4 MB in memory). The side that reads the repo resolves the icon of each name.
- Grammars run on the browser's own regex engine instead of Oniguruma in WASM (about 7 MB), but only the grammars that `check-engines.mjs` showed to give the same colors. Markdown and shell differ on a few lines and keep Oniguruma.
- Chromium runs in its low-end device mode, which keeps smaller caches and a smaller JavaScript heap. It is the change that helps large diffs.
- The executable is built for size.
- While minimized, WebView2 is asked for its low memory level, which reads about 85 MB in RAM. Reserved memory does not drop, so this is paging, not a smaller program.

Where the rest is. An empty WebView2 window costs 66 MB on this machine. The browser process takes 30 MB, the GPU process 17 MB, the page process 11 MB and the others 8 MB. That is the floor for this toolkit. The page adds about 50 MB, nearly all of it for Monaco (its code, its two editors and the worker that computes the diff). About 5 MB of that is returned after a minute without input.

For scale, VS Code 1.150 used 219.0 MB in 9 processes on the same repo with one file open. That is one reading, with a fresh profile that has only the color theme and the icon theme installed.

Tried and dropped:

- `--in-process-gpu` saved 5 MB and one process, but a window capture came out blank, so the drawing could not be trusted.
- Giving Monaco its own entry file with `modulepreload` showed the diff 50 ms sooner and cost 9 MB.
- Turning off GPU rasterization cost 7 MB. Turning off V8's code cache, capping its young generation and disabling unused browser features changed nothing.
- V8's lite mode read 97 MB but the diff never appeared.

Every screen of the result was compared with the build from before the pass: all changes, files, both Themes, Side-by-side and Inline. Text and colors match within a rounding error of 2 per color channel. The differences left are scrollbars caught while fading and two defects the comparison found in the old build and this pass fixed: the first file of a language opened in the wrong Theme, and removed lines of the Inline layout could stay without colors.

## Considered Options

- **egui (eframe).** Pure Rust, one process, the lightest. Rejected: every component is redrawn by hand, and text selection, syntax coloring and tree behavior are our own work.
- **GPUI.** Rejected before the prototype: unstable API, thin documentation, and building it for Windows from WSL is unproven.
- **Slint, iced.** Rejected before the prototype: less freedom or more work for a custom virtual-scrolled Diff, without the look advantage of Tauri.

## Consequences

- The Agent, the protocol and the diff model do not depend on this choice. Only the Viewer's drawing layer does.
- The repo holds HTML, CSS and JavaScript next to Rust, and the build needs Node.
- The Viewer needs the WebView2 runtime, which ships with Windows 11.
- The prototype's look (Codex desktop with its "linear" preset) was rejected by the user. ADR 0005 and ADR 0004 hold the look that replaced it.
