---
status: accepted
---

# Windows Viewer talks to an Agent inside WSL

The repos live in the WSL filesystem and the window must be a native Windows app. The Viewer is a Windows `.exe` that starts one Linux Agent per repo through `wsl.exe` and talks to it over the process's stdin and stdout. The Agent runs git and watches files inside WSL, and the Viewer only draws what the Agent reports.

Measured on the target machine (Windows 11 Pro, WSL2 Ubuntu, 2026-12-10):

- A Windows file watcher on `\\wsl.localhost\Ubuntu\...` starts without error and delivers no events.
- Each `wsl.exe` call from Windows costs 110 to 170 ms. `git status` through it took 123 ms.
- Git for Windows is not installed.

## Considered Options

- **Polling through `wsl.exe`.** One binary, `git status` every second. Rejected: up to 1 s of delay, constant CPU, and it scales badly with repo size.
- **Reading the repo through `\\wsl$` with a Rust git library.** No Agent and no git needed. Rejected: no change events (measured), slow reads over 9p, and file mode and line ending handling can drift from what git inside WSL reports.
- **A terminal UI inside WSL.** Lightest option and no bridge at all. Rejected by the user, who wants a Windows app.

## Consequences

- Two binaries built from one workspace: the Viewer for Windows and the Agent for Linux.
- The messages are lines of JSON, and the page inside the Viewer reads and writes them. The Rust side of the Viewer only passes lines between the page and `wsl.exe`. A shared crate for the message types was planned and dropped, because nothing in the Viewer's Rust code needs to understand a message.
- The Launcher and the Agent are one Linux binary, and the Launcher tells the Viewer its own path, so the Viewer starts the Agent that started it. The two say their version on connect, and a mismatch shows a message to install again.
- v1 opens WSL repos only. A repo on a Windows drive needs the same engine running in-process and Git for Windows; the engine stays behind the Agent protocol so this can be added later.
