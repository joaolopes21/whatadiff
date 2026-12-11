---
status: superseded by ADR 0006
---

# The Viewer copies VS Code with Monaco and its own chrome, not by embedding the VS Code workbench

The user wants the interface to be identical to VS Code. The Viewer uses Monaco, the editor inside VS Code, for the Diff and for file contents, and draws the rest (Activity bar, Explorer, Source Control view, Graph, Preview tab, Status bar) as its own HTML that reuses VS Code's styles, icon font and theme files. The values are read from the user's installed VS Code, not estimated from screenshots.

## Considered Options

- **Embed the real VS Code workbench** (through `monaco-vscode-api` or a Code-OSS web build), with an extension that feeds it files and git data from the Agent. Every pixel would be VS Code's own. Rejected: it ships most of VS Code, so memory and startup approach VS Code's, which is what this project exists to avoid. It also brings the commit box and every write action, which a read-only Viewer must then hide one by one.
- **Keep `@pierre/diffs` and `@pierre/trees` and restyle them.** Rejected: the user saw them and asked for VS Code's components instead.

## Consequences

- The Graph, the trees and the tab strip are our code. Their fidelity to VS Code is checked by comparing screenshots with the real app, not assumed.
- VS Code's styles and Codicons come from the open-source project (MIT and CC-BY-4.0). The app is published, so everything in it must come with a license to pass it on. The file icons, Atom Material Icons, are MIT and are kept in the repo with their license. The user's own VS Code theme, "Monokai One Dark Vivid", was the first default Theme and was taken out, because its author gave it no license.
- A new VS Code release can change the look. The Viewer follows the version it was copied from (1.150) until someone copies again.
