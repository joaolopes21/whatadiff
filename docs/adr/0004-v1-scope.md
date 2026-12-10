---
status: accepted
---

# v1 is a read-only Viewer for WSL repos, for personal use

whatadiff v1 shows a repo's files, changes and history, and never changes the repo. Staging, committing and discarding stay in the terminal. This keeps the app small and makes it safe to leave open next to any tool that is writing to the repo. The terms below are defined in `CONTEXT.md`.

## In v1

**Opening**
- The Launcher, run anywhere inside a repo in WSL, opens a Viewer on that repo's root. Outside a repo it prints an error and opens nothing.
- If that repo already has a Viewer, the Launcher focuses it. One Viewer and one Agent per repo.
- The Viewer started directly shows Recent repos. Each entry keeps its WSL distro and path.
- One repo per window.

**Layout, copied from VS Code**
- An Activity bar with two icons: Explorer and Source Control view.
- A sidebar that shows the view picked in the Activity bar.
- An editor area with one Preview tab, the breadcrumbs under it, and the editor actions at its right.
- A Status bar with the current branch.

**Explorer**
- The repo's files as a tree, with the status letter and color on files that have a Change, and on the folders that contain them.
- Ignored files are shown dimmed, as VS Code shows them.
- Opening a file shows it read-only in the Preview tab, with syntax colors.

**Source Control view**
- Staged Changes and the Changes group, each with a counter. A file with staged and unstaged edits appears in both. Untracked files are in the Changes group with the letter U.
- List view by default, with a toggle to Tree view.
- The Graph below them: the commits of the current branch with subject, author, relative date, and branch and tag labels, drawn with branch lines. It loads 200 commits at a time as the user scrolls. Selecting a commit lists its Changes under it. A merge commit is compared with its first parent.
- The view has no commit message box, no Commit button and no stage, unstage or discard buttons, because the Viewer never writes to the repo. This is the one visible difference from VS Code.

**Diff**
- Side-by-side by default, a toggle to Inline, and an automatic switch to Inline when the editor area is too narrow for two columns.
- The whole file is shown. Hidden lines is a toggle, off by default.
- Syntax colors by language and Word highlight.
- Select and copy text from the Diff.
- Image preview for PNG, JPG and SVG. Any other binary shows "binary file" and the two sizes.
- An untracked file shows as fully added. A rename shows as one Change, "old → new".
- A file too large to diff quickly shows a notice and loads on click.

**Live**
- The Agent watches the working tree and the git directory. Lists, counters and the open Diff update by themselves, and the open Diff keeps its scroll position.
- If the selected Change moves between groups, the selection follows it. If it disappears, the selection moves to the next Change.
- Follow mode is a toggle, off by default. Selecting a Change by hand turns it off.

**Look**
- The interface copies the user's VS Code (1.150): its layout, its components, its icons and its measurements. ADR 0005 says how.
- The window keeps the native Windows title bar. A title bar drawn in the macOS style was built and the user rejected it.
- The interface uses the system font (Segoe UI on Windows), as VS Code, Claude desktop and Codex desktop do. Code uses JetBrains Mono. JetBrains Mono in the whole interface was built and the user rejected it.
- Two Themes with a switch: "Monokai One Dark Vivid" by default, and "Terminal Pro".
- File icons follow the user's VS Code icon theme, Atom Material Icons.

**Install**
- A script builds both binaries and installs them on this machine: the Viewer under `%LOCALAPPDATA%` and the Launcher in `~/.local/bin` in WSL. The Launcher and the Agent are the same Linux binary.
- The Viewer and the Agent check each other's version on connect. A mismatch shows a message to run the install again.

## Out of v1

- Any write to the repo: stage, unstage, discard, commit, stash, checkout.
- Repos on a Windows drive.
- Viewing or comparing other branches.
- Stashes. VS Code's Source Control view has none, and the user asked for a view identical to it.
- Opening more than one tab.
- Search and filter, an ignore-whitespace toggle, a light theme, blame.
- Opening the file in an editor.
- Tabs for several repos in one window.
- Installer, code signing, CI, public release. The git repo stays local until the user asks to publish.

## Edge cases

- A repo with no commits shows an empty Graph and everything under Staged Changes or the Changes group.
- A detached HEAD shows the short hash where the branch name goes.
- Files in conflict during a merge or rebase appear in their own Merge Changes group, as in VS Code, and the Diff shows the working tree file with its conflict markers.
- A changed submodule is one row with its old and new commit, without a Diff of its content.

## Done check

Measured on the built app against VS Code on the same repo: `.exe` size, memory of Viewer plus Agent with a Diff open, time from launch to first frame, and time from saving a file to the Viewer showing it. The numbers are reported to the user, who set no fixed limit.
