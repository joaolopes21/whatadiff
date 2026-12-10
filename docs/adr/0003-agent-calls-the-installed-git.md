---
status: accepted
---

# The Agent calls the installed git instead of a git library

The Agent gets repo state by running the `git` binary found in WSL and parsing its machine-readable output (`status --porcelain=v2 -z`, `log` with a fixed format, `cat-file --batch`, `diff`). The Viewer then shows exactly what the user's own git reports, with their config, `.gitattributes` and filters applied, and the build carries no C dependency.

## Considered Options

- **gix.** Pure Rust and no child process. Rejected: parts the Viewer needs (stash, some filters) are incomplete, so results can differ from real git.
- **libgit2 through git2.** Mature. Rejected: a C library to cross-compile, and it also differs from real git on config and filters.

## Consequences

- git must be installed in the WSL distro. The Agent reports a clear error when it is missing.
- Every git call the Agent makes is a read. The Agent never runs a command that writes to the repo, and runs git with optional locks disabled so it does not touch the index while the user or another tool is working.
