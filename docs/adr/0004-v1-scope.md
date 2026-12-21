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
- An Activity bar with three icons: Explorer, Search view and Source Control view. It started with two. The third came with the Search view, which VS Code also opens from there.
- A sidebar that shows the view picked in the Activity bar.
- An editor area with one Preview tab, the breadcrumbs under it, and the editor actions at its right.
- A Status bar with the current branch.

**Explorer**
- The repo's files as a tree, with the status letter and color on files that have a Change, and on the folders that contain them.
- Ignored files are shown dimmed, as VS Code shows them.
- Opening a file shows it read-only in the Preview tab, with syntax colors.

**Source Control view**
- Staged Changes and the Changes group, each with a counter. A file with staged and unstaged edits appears in both. Untracked files are in the Changes group with the letter U.
- Each group sits on a light wash of its own color, green for Staged Changes and amber for the Changes group, with an icon beside its title and the counter as a plain white number. VS Code draws both groups alike. The user asked for a stronger separation and picked this from four prototypes.
- List view by default, with a toggle to Tree view at the right of the Changes header. In Tree view the folders start open, and a folder whose only child is a folder shares its row, as in VS Code. The window remembers the choice.
- The Graph below them: the commits of the current branch with subject, author, how long ago it was made (in VS Code's short words, "2 days", at the right end of the row), and branch and tag labels, drawn with branch lines. It loads 200 commits at a time as the user scrolls. Selecting a commit lists its Changes under it. A merge commit is compared with its first parent.
- The view has no commit message box, no Commit button and no stage, unstage or discard buttons, because the Viewer never writes to the repo. This is the one visible difference from VS Code.

**Diff**
- Side-by-side by default, a toggle to Inline, and an automatic switch to Inline when the editor area is too narrow for two columns.
- The whole file is shown. Hidden lines is a toggle, off by default.
- Syntax colors by language and Word highlight.
- A document is drawn with its colors already on. Monaco alone draws the text plain and colors it some frames later, so the lines that fit the window are colored before the first draw. A grammar is slow the first time it meets a construct, so while the page is idle it is run over a few files of the languages of the Changes and of the three most common languages of the repo.
- Select and copy text from the Diff.
- Image preview for PNG, JPG, GIF, WebP, AVIF, BMP, ICO and SVG, in a Diff and for a file opened from the Explorer. Under each picture are its version, its dimensions and its size. A version that does not exist shows as a striped area. An SVG can switch to its source, which is then a text Diff. VS Code opens an SVG as text, and the user asked for the picture. Any other binary shows "binary file" and the two sizes.
- An untracked file shows as fully added. A rename shows as one Change, "old → new".
- A file too large to diff quickly shows a notice and loads on click.

**Search, with VS Code's shortcuts**
- Quick Open (Ctrl+P) finds a file by name with fuzzy matching, lists the files opened last when empty, and accepts `name:line:column`.
- The Search view (Ctrl+Shift+F) searches the text of the repo's tracked and untracked files, never the ignored ones, with the match case, whole word and regular expression toggles. Results are grouped by file with a count, and picking one opens the file at the match.
- Find (Ctrl+F) searches inside the open file or Diff.

**Live**
- The Agent watches the working tree and the git directory. Lists, counters and the open Diff update by themselves, and the open Diff keeps its scroll position.
- If the selected Change moves between groups, the selection follows it. If it disappears, the selection moves to the next Change.
- Follow mode is a toggle, off by default: the eye at the right corner of the tab bar, there even with no tab open. Turned on, it opens the Change modified last, and then each Change as the repo changes, scrolled to the line that changed. Opening a document by hand turns it off. Folding a group or a folder does not.

**Look**
- The interface copies the user's VS Code (1.150): its layout, its components, its icons and its measurements. ADR 0005 says how.
- The window keeps the native Windows title bar. A title bar drawn in the macOS style was built and the user rejected it.
- The interface uses the system font (Segoe UI on Windows), as VS Code, Claude desktop and Codex desktop do. Code uses JetBrains Mono. JetBrains Mono in the whole interface was built and the user rejected it.
- Fourteen Themes, all dark, picked from a list in the Status bar that previews each one as VS Code's "Select Color Theme" does. The window remembers the choice. "Terminal Pro" is the default, with its window colors written by hand. The other thirteen are theme files of Shiki's collection, and the window colors a file does not set are worked out of its text and background colors.
- Nothing in the window fades, slides or eases, and the browser's smooth scrolling is off. The user asked for the least delay between a hand and the screen.
- File icons are those of the VS Code icon theme Atom Material Icons (MIT), kept in the repo so that a build needs no VS Code.

**Install**
- A script builds both binaries and installs them on this machine: the Viewer under `%LOCALAPPDATA%` and the Launcher in `~/.local/bin` in WSL. The Launcher and the Agent are the same Linux binary.
- The Viewer and the Agent check each other's version on connect. A mismatch shows a message to run the install again.

## Out of v1

- Any write to the repo: stage, unstage, discard, commit, stash, checkout.
- Repos on a Windows drive.
- Viewing or comparing other branches.
- Stashes. VS Code's Source Control view has none, and the user asked for a view identical to it.
- Opening more than one tab.
- Replace, and the files to include and exclude rows of the Search view.
- A filter box for the Changes, an ignore-whitespace toggle, light themes, blame.
- Zoom and other ways to compare two pictures, such as a swipe or an overlay.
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
