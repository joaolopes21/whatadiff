# whatadiff

A read-only viewer that shows the files, the live git state and the history of a repository. It exists to watch a repo change without opening an editor. Its layout and labels come from VS Code, and its look from Zed.

## Language

### Parts of the app

**Viewer**:
The window the user looks at, on Windows or macOS. It only displays; it never changes a repo.
_Avoid_: Client, GUI, frontend

**Agent**:
The process that runs next to a repo and reports its state to the Viewer: inside WSL when the Viewer is on Windows, on the same Mac when it is on macOS. It is a plain program, with no AI in it.
_Avoid_: Server, daemon, backend, helper

**Launcher**:
The `whatadiff` command typed in a terminal (a WSL one on Windows) that opens a Viewer on the repo of the current folder, or focuses the Viewer that repo already has.
_Avoid_: CLI, wrapper

**Recent repos**:
The list of repos opened before, shown when the Viewer starts without a repo.

### Layout

**Activity bar**:
The narrow column at the left edge with three icons, for the Explorer, the Search view and the Source Control view. It picks what the sidebar shows.
_Avoid_: Menu bar, nav, toolbar

**Explorer**:
The sidebar view that lists the repo's files as a tree. Opening a file shows it read-only.
_Avoid_: File browser, files tab

**Search view**:
The sidebar view that searches the text of the repo's files and lists the matches under each file.
_Avoid_: Find in files, grep, global search

**Quick Open**:
The box at the top of the window that opens a file by typing part of its name.
_Avoid_: File finder, command palette, go to file

**Find**:
The box that searches inside the file or the Diff that is open.
_Avoid_: Search (the Search view covers the whole repo)

**Source Control view**:
The sidebar view with the Staged Changes group, the Changes group and the Graph, laid out as in VS Code.
_Avoid_: Git view, changes tab, SCM

**Preview tab**:
The one tab of the editor area. It shows the file or the Diff opened last, and opening another replaces it.
_Avoid_: Editor, document

**Ports panel**:
The strip under the editor area, where VS Code has its terminal, that lists the Listeners and the containers. It opens from the Status bar and beside any sidebar view.
_Avoid_: Terminal, Docker view, services, processes

**Status bar**:
The strip at the bottom of the window that shows the current branch and the state of the connection to the Agent, and opens the Ports panel.

### Git state

**Change**:
One file that differs between two states of the repo, with its status letter (M, A, D, R, U).
_Avoid_: Diff (a Diff is the content comparison, not the file entry)

**Staged Changes**:
The group of Changes between the last commit and the index.
_Avoid_: Staged, index changes, cached

**Changes group**:
The group VS Code labels "Changes": every Change between the index and the working tree. An untracked file belongs here, with the letter U.
_Avoid_: Unstaged, Untracked group, working tree changes

**Graph**:
The section of the Source Control view that lists commits, newest first, with the lines that show how branches fork and merge.
_Avoid_: Commit log, history, timeline

**List view**, **Tree view**:
The two ways a group lists Changes: one row per file with its folder dimmed beside the name, or files nested under their folders.

### The Diff

**Diff**:
The line-by-line comparison of the two versions of one Change.

**Side-by-side**:
The Diff layout with the old version on the left and the new version on the right.
_Avoid_: Split

**Inline**:
The Diff layout with one column where removed and added lines alternate.
_Avoid_: Unified

**Hidden lines**:
A run of lines equal on both sides that the Diff folds into one clickable bar. Off by default, as in VS Code, where the toggle is called "Collapse Unchanged Regions".
_Avoid_: Fold, context

**Word highlight**:
The stronger background on the words that changed inside a changed line.
_Avoid_: Intra-line diff, inline diff (clashes with Inline)

**Image preview**:
An image shown as a picture in place of text. For an image Change it is the old and the new picture next to each other.

### The Ports panel

**Listener**:
One row of the Ports panel: a program of the user that listens on a TCP port, or a container, with the folder or repo it runs from.
_Avoid_: Service, server, process

**This repo**, **Others**, **Stopped**:
The three groups of the Ports panel. The first two hold the Listeners that run, by whether they run from this repo. Stopped holds the containers that do not run, whatever their repo, and starts folded.

### Behavior

**Live**:
The Viewer reflects a change to the repo without the user asking for a refresh.
_Avoid_: Realtime, auto-refresh

**Follow mode**:
A toggle that makes the Viewer open the Change that was modified last, by itself, as the repo changes, scrolled to the line that changed.
_Avoid_: Auto-jump, tail, watch mode

**Theme**:
One of the color sets of the Viewer, light or dark. "Terminal Pro" is the default.
