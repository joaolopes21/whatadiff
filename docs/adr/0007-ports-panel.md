---
status: accepted
---

# A Ports panel shows the dev servers and containers of the machine

The user wants to see, without leaving the window, which dev servers and containers are running and on which ports. This goes past "one repo per window" of ADR 0004, because the panel also lists what runs outside the repo. The repo stays first: its Listeners have the top group, "This repo". The rest of ADR 0004 holds, and the app still changes nothing.

## Decisions

**Place.** A panel under the editor area, where VS Code has its terminal and its own Ports view. A fourth view in the Activity bar was built first. The user rejected it, because it hid the Explorer. The panel opens from the Status bar and with VS Code's Toggle Panel shortcut (Ctrl+J, Cmd+J on macOS). Its top edge can be dragged. The Viewer remembers whether it was open and how high.

**What is listed.** Every TCP port a program of the user listens on, not a list of common ports, because a dev server moves to the next port when its own is taken. The system's programs stay out, since `/proc` does not say whose their sockets are. Containers are listed with or without a published port, running or stopped.

**Whose it is.** A program belongs to the repo its working folder is in. A container belongs to the repo of the folder Compose wrote in its `com.docker.compose.project.working_dir` label. One started without Compose has no repo, and is listed under Others.

**Stopped containers** have a group of their own, folded when the window opens. Mixed with the ones that run, they were taken for deleted containers that still used resources.

**Icons** tell three kinds apart by shape and color: a program, a container and a database. A database is known by the name of its image or by its port. A stopped container shows the same color, fainter.

**Clicking** a port a browser can open opens `http://localhost:<port>`. The ports of databases, SSH, DNS and queues do nothing. Nothing in the panel stops or starts a program or a container.

**Docker** is asked through the installed `docker` command, for the reason ADR 0003 gives for git: it follows the user's own context and settings. When it is not installed, the panel lists only programs. When it answers with an error, the panel shows the error.

## How often it looks

Nothing announces that a port opened, so the Viewer asks again every 2 seconds, and only while the panel is open. Measured on 2026-12-28 inside WSL, one look at `/proc` costs 1 to 2 ms of CPU, and one `docker ps` about 75 ms, the Docker daemon included. So the Agent keeps Docker's answer for 15 seconds, and asks sooner when a port of the machine opens or closes. That puts the cost under 1% of one core, where asking Docker every 2 seconds would cost about 4%.

A container that publishes a port was listed about 2 seconds after it started. One that publishes none can take 15 seconds.

## Consequences

- Programs that run on Windows itself, outside WSL, are not listed.
- macOS has no `/proc`, so the panel lists only containers there, up to 15 seconds late. Listing programs would take `lsof`.
- Opening `localhost` from Windows relies on WSL forwarding the port, which it does in its default and in its mirrored network modes.
