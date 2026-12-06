# proper

A tmux workspace for you and your coding agents.

proper runs its own tmux server with one session. Every agent gets a window
made of two panes: a sidebar on the left listing the agents running in each
of your projects, and the agent itself on the right. The sidebar is a real tmux
pane, the agent is a real tmux pane, so scrollback, mouse, colours and resizing
all come from tmux. Quitting proper only detaches; the agents keep running and
`proper` brings you back to them.

## Install

Requires tmux 3.2 or newer and a Rust toolchain.

```bash
cargo install --path .
```

Install to a stable path (`~/.cargo/bin/proper` is fine). Sidebar panes run the
binary that started them, so a binary that moves breaks respawn.

## Use

```bash
proper add ~/Projects/project          # register a project (name = directory name)
proper add . --name api              # or pick the name
proper                               # bring the server up and attach
proper new project                     # start claude in project
proper new project -- npm run dev      # or any command
proper new --name reviewer           # claude in the project containing the cwd
proper ls                            # project, agent, state, command, pane
proper kill project/claude
proper rm project                      # refuses while project has agents
```

Press `q` in the sidebar, or `prefix d`, to leave. The server stays up. To shut
everything down for real: `tmux -L proper kill-server`.

Your `~/.tmux.conf` (and `~/.config/tmux/tmux.conf`) are sourced first, so your
prefix and bindings work. proper then turns the status bar off, enables the
mouse, keeps crashed panes around, draws every pane border in the same grey,
titles each pane on its top border and pins the sidebar at 30 columns.

The title of an agent pane reads `── claude project ────── ● ──`: the agent,
its project and, at the right end, what the agent last reported (green `●`
working, yellow `◌` waiting, red `!` attention) or a red `✗` once it has died.
The name is brighter in the pane that takes your keys.

An agent that exits cleanly closes its window. One that crashes or is killed
stays as a dead pane so you can read what happened (`prefix [` scrolls back)
and press `r` to restart it.

Inside an agent pane `TMUX` is empty, so `tmux` and tools built on it, such as
tmuxinator, talk to your default server exactly as they would from a plain
terminal. A tmuxinator project started from inside proper therefore attaches
nested inside that pane rather than taking over proper's session. Run it from
a separate terminal tab if you want it full size.

## Keys

In the sidebar:

| key       | action                                        |
| --------- | --------------------------------------------- |
| `j` / `k` | move                                          |
| `Enter`   | open the agent under the cursor               |
| `n`       | start claude in the project under the cursor  |
| `s`       | start `$SHELL` in the project under the cursor|
| `w`       | start claude in a new worktree (asks its name)|
| `/`       | find an idle project and start claude in it   |
| `x`       | kill the agent under the cursor (asks first)  |
| `r`       | respawn a dead agent in its pane              |
| `q`       | detach                                        |
| `?`       | help                                          |

The finder lists the registered projects with nothing running. Typing keeps
those whose names hold the letters in order (`tdv` finds `todor.dev`), `↑` /
`↓` pick one, `Enter` starts claude in it and `Esc` closes the finder. `Tab`
asks for a worktree name instead, as `w` does.

`w` asks for a worktree name, then runs `claude -w <name>` in the project
under the cursor, and Claude Code creates that git worktree and works in it.
The agent takes the worktree's name, so its window is `project/<name>`.
`Enter` starts it, `Esc` cancels, and an empty name is refused.

### Your own launchers

`n`, `s` and `w` start what proper knows about. Other programs get a key of
their own in `~/.config/proper/launchers.toml`:

```toml
[[launchers]]
key = "a"
name = "reviewer"
command = ["~/Projects/reviewer/bin/start", "--verbose"]
```

Pressing `a` then runs that command in the directory of the project under the
cursor and names the agent `reviewer` (`reviewer-2` for a second one in the
same project), so its window is `project/reviewer`. `command` is a list of
words run as they are, without a shell; a leading `~/` in a word becomes your
home directory. `key` is one character and cannot be a key proper uses
itself. Launchers are listed in the help (`?`).

A running sidebar picks up edits to the file within a second and shows a
mistake in it in the footer. The hint pane lists the launchers it found when
proper started.

With the mouse: click an agent row to open it, click a project row to move the
cursor, and the wheel scrolls the list.

Text you copy in tmux's copy mode, by dragging over an agent pane or with the
copy keys, shows in the sidebar footer as `copied 3 lines` for a moment. A
selection made with the terminal's own mouse (holding Option or Shift in a
program that takes the mouse itself) never reaches tmux and shows nothing.

Anywhere: `M-Tab` or `prefix Tab` toggles focus between sidebar and agent. A
mouse click on the sidebar does the same. The sidebar's cursor row turns grey
while the sidebar has focus and goes plain when the agent does. `M-Tab` needs
your terminal to send Option as Meta (iTerm2: "Esc+", Terminal.app: "Use
Option as Meta key", Ghostty: `macos-option-as-alt`).

A project shows, as a dim heading, only while it has agents. Each agent under
it is a row of `✻ name command ●`. The mark in front tells the program it was
started as: an orange `✻` for claude, a cyan `$` for a shell and a dim `▪` for
anything else. The command shows only when it differs from the name and there
is room for it; a name too long for the row is cut with `…`. The state is
always in the same column at the right: a dim `●` for an agent that has
reported nothing, and a red `✗` after `exit 3` (or `signal kill`) for one that
crashed. Agents that report their state (see below) spin in green while
working, show a yellow `◌` when they have finished and wait for you, and a red
`!` when they need an answer or a permission. In front of that state is how
long they have been in it: `<1m`, `5m`, `3h`, `12d`. The agent whose window is on
screen has its name in bold behind a blue `▎`. A project shown with `*` has
agents but is no longer in `projects.toml`.

## Sounds and agent state

`proper status <working|waiting|attention>` run inside an agent pane marks
that agent in every sidebar and, for `waiting` and `attention`, plays a sound.
The sidebar counts an agent's time in a state from the first report of it, so
a prompt sent to an agent that is already working does not start it over.
Outside a proper pane it does nothing, so it is safe in any Claude Code
session. Wire it to Claude Code hooks in `~/.claude/settings.json`:

```json
"hooks": {
  "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "proper status working" }] }],
  "Stop":             [{ "hooks": [{ "type": "command", "command": "proper status waiting" }] }],
  "Notification":     [{ "matcher": "permission_prompt|elicitation_dialog|agent_needs_input",
                         "hooks": [{ "type": "command", "command": "proper status attention" }] }]
}
```

The sound is `/System/Library/Sounds/Glass.aiff` played with `afplay`. Set
`PROPER_SOUND` to another file to change it, or to an empty string to turn it
off. The variable is read where the hook runs, so put it in your shell
profile.

## How it fits together

- Server socket `proper` (`tmux -L proper`), session `proper`.
- Window `home` holds the sidebar and a hint pane; it anchors the session so
  killing every agent never kills the server.
- Each agent window is named `project/agent`. Panes carry `@proper_role`,
  `@proper_project`, `@proper_agent` and `@proper_kind` options, and
  `@proper_status` with `@proper_status_since` once they report; that is the
  only state besides `projects.toml` and the hand-written `launchers.toml` in
  `~/.config/proper`.
- Every sidebar re-reads `tmux list-panes -a` when a tmux hook signals a
  change (window switch, focus moving between panes, new or dead pane,
  options set, copy mode entered or left) and once a second as a fallback,
  so all of them agree without talking to each other. The hooks signal the
  `proper-changed` wait-for channel; each sidebar blocks on it.
- `proper` heals before attaching: a window that lost its sidebar gets one
  back, a crashed sidebar is respawned, a window left with only a sidebar is
  closed.

Environment: `PROPER_SOCKET` and `PROPER_CONFIG_DIR` override the socket name
and the config directory (`~/.config/proper`).

## Develop

```bash
cargo test                    # unit tests plus integration tests on throwaway tmux servers
cargo clippy --all-targets -- -D warnings
```

Integration tests start real tmux servers on sockets named
`proper-test-<pid>-<n>` and kill them when done. No mocks.
