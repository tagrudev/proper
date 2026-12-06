//! Draws the sidebar from its state. No tmux here.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::sidebar::{Mode, Row, State};
use crate::tmux::{Kind, Status};

/// Background of the row under the cursor, a soft grey that lifts it off a dark theme.
const CURSOR: Color = Color::Indexed(237);
/// The colour of the mark in front of an agent that runs claude.
const CLAUDE: Color = Color::Indexed(173);

const SPINNER: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SPINNER_FRAME: Duration = Duration::from_millis(100);
/// How long the footer keeps saying that something was copied.
const COPY_FLASH: Duration = Duration::from_millis(1500);

/// Launchers from `launchers.toml` are listed between the two halves.
const HELP_STARTING: &[&str] = &[
    " j/k   move",
    " Enter open agent",
    " n     new claude",
    " s     new shell",
    " w     new worktree",
];

const HELP_REST: &[&str] = &[
    " /     find project",
    " x     kill agent",
    " r     respawn dead",
    " q     detach",
    " ?/Esc close help",
];

/// `elapsed` is how long the sidebar has been running; it turns the spinner of working agents
/// and ends the footer's copy flash. `now` is the time in seconds since the Unix epoch, which
/// agents' ages are counted from.
pub fn render(frame: &mut Frame, state: &State, elapsed: Duration, now: u64) {
    let [body, footer] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());

    frame.render_widget(Paragraph::new(body_lines(state, body, elapsed, now)), body);
    frame.render_widget(Paragraph::new(footer_line(state, elapsed)), footer);
}

fn body_lines(state: &State, area: Rect, elapsed: Duration, now: u64) -> Vec<Line<'static>> {
    match state.mode() {
        Mode::Help => {
            let launchers = state
                .launchers()
                .iter()
                .map(|l| Line::from(format!(" {}     new {}", l.key, l.name)));
            let fixed = |lines: &'static [&'static str]| lines.iter().map(|h| Line::from(*h));
            fixed(HELP_STARTING)
                .chain(launchers)
                .chain(fixed(HELP_REST))
                .collect()
        }
        Mode::Worktree => {
            let project = state
                .worktree_project()
                .map(|project| project.name.clone())
                .unwrap_or_default();
            vec![
                Line::from(vec![" worktree in ".dim(), project.into()]),
                Line::from(vec![
                    " name: ".dim(),
                    state.worktree_name().to_string().into(),
                ]),
            ]
        }
        Mode::Find => {
            let query = Line::from(vec![" /".dim(), state.query().to_string().into()]);
            let found = state.found();
            if found.is_empty() {
                return vec![query, Line::from(" no match").dim()];
            }
            let matches = found.into_iter().enumerate().map(|(index, project)| {
                let text = format!(" {}", project.name);
                let line = Line::from(format!("{text:<width$}", width = area.width as usize));
                if index == state.pick() {
                    line.bg(CURSOR)
                } else {
                    line
                }
            });
            std::iter::once(query).chain(matches).collect()
        }
        Mode::Normal | Mode::ConfirmKill if state.rows().is_empty() && state.idle().is_empty() => {
            vec![
                Line::from(" no projects yet").dim(),
                Line::from(" run: proper add <dir>").dim(),
            ]
        }
        Mode::Normal | Mode::ConfirmKill if state.rows().is_empty() => {
            vec![
                Line::from(" nothing running").dim(),
                Line::from(" / finds a project").dim(),
            ]
        }
        Mode::Normal | Mode::ConfirmKill => {
            let rows = state.rows();
            rows.iter()
                .enumerate()
                .map(|(index, row)| {
                    let line = row_line(row, area.width, elapsed, now);
                    if index == state.cursor() && state.focused() {
                        line.bg(CURSOR)
                    } else {
                        line
                    }
                })
                .collect()
        }
    }
}

/// Rows are padded to `width` so the cursor background spans the pane, and an agent's
/// state sits in the same column on every row: a long name is cut short and the command
/// gives way before the state does. In front of the state goes how long a live agent has
/// been in it, counted in the largest unit that fits: `<1m`, `5m`, `3h`, `12d`.
fn row_line(row: &Row, width: u16, elapsed: Duration, now: u64) -> Line<'static> {
    let width = width as usize;
    match row {
        Row::Project(project) => {
            let mark = if project.registered { "" } else { "*" };
            let text = format!(" {}{mark}", project.name);
            Line::from(format!("{text:<width$}")).dim()
        }
        Row::Agent(agent) => {
            let bar = if agent.current {
                "▎".blue()
            } else {
                " ".into()
            };
            let kind = match agent.kind {
                Some(Kind::Claude) => "✻".fg(CLAUDE),
                Some(Kind::Shell) => "$".cyan(),
                None => "▪".dim(),
            };
            let command = if agent.command == agent.name {
                Span::default()
            } else {
                agent.command.clone().dim()
            };
            let (state, detail) = match (&agent.dead, agent.status) {
                (Some(death), _) => ("✗".red(), death.to_string().red()),
                (None, Some(Status::Working)) => {
                    let frame = elapsed.as_millis() / SPINNER_FRAME.as_millis();
                    (SPINNER[frame as usize % SPINNER.len()].green(), command)
                }
                (None, Some(Status::Waiting)) => ("◌".yellow(), command),
                (None, Some(Status::Attention)) => ("!".red().bold(), command),
                (None, None) => ("●".dim(), command),
            };
            let age = match (&agent.dead, agent.status, agent.status_since) {
                (None, Some(_), Some(since)) => {
                    let text = match now.saturating_sub(since) {
                        seconds if seconds < 60 => "<1m".to_string(),
                        seconds if seconds < 60 * 60 => format!("{}m", seconds / 60),
                        seconds if seconds < 24 * 60 * 60 => format!("{}h", seconds / (60 * 60)),
                        seconds => format!("{}d", seconds / (24 * 60 * 60)),
                    };
                    format!(" {text}").dim()
                }
                _ => Span::default(),
            };
            let room = width.saturating_sub(bar.width() + kind.width() + age.width() + 4);
            let name = if agent.name.chars().count() > room {
                let kept: String = agent.name.chars().take(room.saturating_sub(1)).collect();
                format!("{kept}…")
            } else {
                agent.name.clone()
            };
            let detail = if name.chars().count() + 1 + detail.width() > room {
                Span::default()
            } else {
                detail
            };
            let name = if agent.current {
                name.bold()
            } else {
                name.into()
            };
            let head = [bar, kind, " ".into(), name];
            let tail = [detail, age, " ".into(), state, " ".into()];
            let used: usize = head.iter().chain(&tail).map(Span::width).sum();
            let fill = Span::raw(" ".repeat(width.saturating_sub(used)));
            Line::from_iter(head.into_iter().chain([fill]).chain(tail))
        }
    }
}

fn footer_line(state: &State, elapsed: Duration) -> Line<'static> {
    if state.mode() == Mode::ConfirmKill
        && let Some(agent) = state.agent_at_cursor()
    {
        return Line::from(format!(" kill {}/{}? y/n", agent.project, agent.name)).yellow();
    }
    let copied = state
        .copied()
        .filter(|copied| elapsed.saturating_sub(copied.at) < COPY_FLASH);
    match (state.error(), copied) {
        (Some(error), _) => Line::from(format!(" {error}")).red(),
        (None, Some(copied)) => {
            let unit = if copied.lines == 1 { "line" } else { "lines" };
            Line::from(format!(" copied {} {unit}", copied.lines)).green()
        }
        (None, None) if state.mode() == Mode::Find => Line::from(vec![
            " enter".into(),
            " claude  ".dim(),
            "tab".into(),
            " worktree".dim(),
        ]),
        (None, None) if state.mode() == Mode::Worktree => Line::from(vec![
            " enter".into(),
            " start  ".dim(),
            "esc".into(),
            " cancel".dim(),
        ]),
        (None, None) => {
            let leave = if state.in_tmux() { " detach" } else { " quit" };
            Line::from(vec![
                " ?".into(),
                " help  ".dim(),
                "/".into(),
                " find  ".dim(),
                "q".into(),
                leave.dim(),
            ])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{Agent, ProjectEntry, Tree};
    use crate::sidebar::{Input, State, reduce};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::style::Modifier;
    use std::path::PathBuf;

    /// Each project runs one claude, so each gets a row.
    fn tree(names: &[&str]) -> Tree {
        Tree {
            projects: names
                .iter()
                .enumerate()
                .map(|(index, n)| ProjectEntry {
                    name: n.to_string(),
                    path: PathBuf::from(format!("/p/{n}")),
                    registered: true,
                    agents: vec![Agent {
                        name: "claude".into(),
                        project: n.to_string(),
                        pane_id: format!("%{}", index + 2),
                        window_id: format!("@{}", index + 2),
                        current: false,
                        dead: None,
                        command: "claude".into(),
                        status: None,
                        kind: None,
                        status_since: None,
                    }],
                })
                .collect(),
        }
    }

    fn lines(state: &State) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(30, 12)).unwrap();
        terminal
            .draw(|frame| render(frame, state, Duration::ZERO, 0))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol().to_string())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn lists_projects_from_the_first_row_with_a_key_hint_footer() {
        let state = State::new(tree(&["project", "znaiko"]), Some("%1".into()));
        let out = lines(&state);
        assert_eq!(out[0], " project");
        assert_eq!(out[1], " ▪ claude                   ●");
        assert_eq!(out[2], " znaiko");
        assert_eq!(out[3], " ▪ claude                   ●");
        assert_eq!(out[10], "");
        assert_eq!(out[11], " ? help  / find  q detach");
    }

    #[test]
    fn footer_says_quit_outside_tmux() {
        let state = State::new(tree(&["project"]), None);
        assert_eq!(lines(&state)[11], " ? help  / find  q quit");
    }

    #[test]
    fn the_cursor_row_has_a_soft_background_across_the_whole_width() {
        let j = || Input::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        let state = State::new(tree(&["project", "znaiko"]), Some("%1".into()));
        let (state, _) = reduce(state, j());
        let (state, _) = reduce(state, j());
        let mut terminal = Terminal::new(TestBackend::new(30, 12)).unwrap();
        terminal
            .draw(|frame| render(frame, &state, Duration::ZERO, 0))
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(3, 2)].bg, CURSOR, "znaiko row");
        assert_eq!(buffer[(29, 2)].bg, CURSOR, "znaiko row, right edge");
        assert_ne!(buffer[(3, 0)].bg, CURSOR, "project row");
        assert!(!buffer[(3, 2)].modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn the_cursor_row_is_plain_while_the_sidebar_is_not_focused() {
        let state = State::new(tree(&["project", "znaiko"]), Some("%1".into()));
        let (state, _) = reduce(state, Input::Focus(false));
        let mut terminal = Terminal::new(TestBackend::new(30, 12)).unwrap();
        terminal
            .draw(|frame| render(frame, &state, Duration::ZERO, 0))
            .unwrap();
        assert_ne!(terminal.backend().buffer()[(3, 0)].bg, CURSOR);
    }

    #[test]
    fn help_overlay_lists_the_keys() {
        let state = State::new(tree(&["project"]), Some("%1".into()));
        let (state, _) = reduce(
            state,
            Input::Key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE)),
        );
        let text = lines(&state).join("\n");
        for key in [
            "j/k", "Enter", "n ", "s ", " w ", "/ ", "x ", "r ", "q ", "Esc",
        ] {
            assert!(text.contains(key), "missing {key:?} in\n{text}");
        }
        assert!(
            !text.contains(" a "),
            "no launchers, so no launcher keys\n{text}"
        );
    }

    #[test]
    fn help_overlay_lists_launchers_after_the_built_in_programs() {
        let state = State::new(tree(&["project"]), Some("%1".into())).with_launchers(vec![
            crate::config::Launcher {
                key: 'a',
                name: "reviewer".into(),
                command: vec!["reviewer".into()],
            },
        ]);
        let (state, _) = reduce(
            state,
            Input::Key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE)),
        );
        let lines = lines(&state);
        assert_eq!(lines[4], " w     new worktree");
        assert_eq!(lines[5], " a     new reviewer");
        assert_eq!(lines[6], " /     find project");
    }

    /// The finder opened on idle projects named `names`, with `text` typed.
    fn find(names: &[&str], text: &str) -> State {
        let key = |c| Input::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        let idle = Tree {
            projects: tree(names)
                .projects
                .into_iter()
                .map(|project| ProjectEntry {
                    agents: vec![],
                    ..project
                })
                .collect(),
        };
        let state = State::new(idle, Some("%1".into()));
        let (state, _) = reduce(state, key('/'));
        text.chars().fold(state, |state, c| reduce(state, key(c)).0)
    }

    #[test]
    fn the_finder_shows_the_query_then_the_matches_and_how_to_use_them() {
        let out = lines(&find(&["proper", "znaiko", "api"], "o"));
        assert_eq!(out[0], " /o");
        assert_eq!(out[1], " proper");
        assert_eq!(out[2], " znaiko");
        assert_eq!(out[3], "");
        assert_eq!(out[11], " enter claude  tab worktree");
    }

    /// The worktree prompt opened on `project` with `keys` pressed.
    fn worktree(keys: &[KeyCode]) -> State {
        let key = |code| Input::Key(KeyEvent::new(code, KeyModifiers::NONE));
        let state = State::new(tree(&["project"]), Some("%1".into()));
        let (state, _) = reduce(state, key(KeyCode::Char('w')));
        keys.iter()
            .fold(state, |state, code| reduce(state, key(*code)).0)
    }

    #[test]
    fn the_worktree_prompt_names_the_project_then_the_name_typed_so_far() {
        let out = lines(&worktree(&[KeyCode::Char('a'), KeyCode::Char('b')]));
        assert_eq!(out[0], " worktree in project");
        assert_eq!(out[1], " name: ab");
        assert_eq!(out[2], "");
        assert_eq!(out[11], " enter start  esc cancel");
    }

    #[test]
    fn the_worktree_prompt_says_when_it_needs_a_name() {
        let out = lines(&worktree(&[KeyCode::Enter]));
        assert_eq!(out[0], " worktree in project");
        assert_eq!(out[11], " name the worktree");
    }

    #[test]
    fn the_pick_has_the_cursor_background_across_the_whole_width() {
        let state = find(&["proper", "znaiko"], "");
        let (state, _) = reduce(
            state,
            Input::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)),
        );
        let mut terminal = Terminal::new(TestBackend::new(30, 12)).unwrap();
        terminal
            .draw(|frame| render(frame, &state, Duration::ZERO, 0))
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(3, 2)].bg, CURSOR, "znaiko row");
        assert_eq!(buffer[(29, 2)].bg, CURSOR, "znaiko row, right edge");
        assert_ne!(buffer[(3, 1)].bg, CURSOR, "proper row");
        assert_ne!(buffer[(3, 0)].bg, CURSOR, "query row");
    }

    #[test]
    fn the_finder_says_when_nothing_matches() {
        let out = lines(&find(&["proper"], "zzz"));
        assert_eq!(out[0], " /zzz");
        assert_eq!(out[1], " no match");
    }

    fn footer(state: &State, elapsed: Duration) -> String {
        let mut terminal = Terminal::new(TestBackend::new(30, 12)).unwrap();
        terminal
            .draw(|frame| render(frame, state, elapsed, 0))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..30)
            .map(|x| buffer[(x, 11)].symbol().to_string())
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    #[test]
    fn a_copy_shows_in_the_footer_for_a_moment() {
        let copied = |lines| {
            let state = State::new(tree(&["project"]), Some("%1".into()));
            let at = Duration::from_secs(10);
            reduce(state, Input::Copied { lines, at }).0
        };
        let state = copied(3);
        assert_eq!(footer(&state, Duration::from_secs(10)), " copied 3 lines");
        assert_eq!(
            footer(&state, Duration::from_millis(11_400)),
            " copied 3 lines"
        );
        assert_eq!(
            footer(&state, Duration::from_millis(11_600)),
            " ? help  / find  q detach"
        );
        assert_eq!(
            footer(&copied(1), Duration::from_secs(10)),
            " copied 1 line"
        );
    }

    #[test]
    fn an_error_outranks_a_copy_in_the_footer() {
        let state = State::new(tree(&["project"]), Some("%1".into()));
        let at = Duration::ZERO;
        let (state, _) = reduce(state, Input::Copied { lines: 3, at });
        assert_eq!(footer(&state.with_error("boom"), Duration::ZERO), " boom");
    }

    #[test]
    fn errors_replace_the_footer() {
        let state = State::new(tree(&["project"]), None).with_error("boom");
        assert_eq!(lines(&state)[11], " boom");
    }

    #[test]
    fn with_nothing_running_the_sidebar_points_at_the_finder() {
        let tree = Tree {
            projects: vec![ProjectEntry {
                name: "project".into(),
                path: PathBuf::from("/p/project"),
                registered: true,
                agents: vec![],
            }],
        };
        let out = lines(&State::new(tree, Some("%1".into())));
        assert_eq!(out[0], " nothing running");
        assert_eq!(out[1], " / finds a project");
    }

    #[test]
    fn empty_registry_explains_how_to_add_a_project() {
        let state = State::new(tree(&[]), None);
        assert!(lines(&state).join("\n").contains("proper add"));
    }
}

#[cfg(test)]
mod agent_tests {
    use super::*;
    use crate::agents::{Agent, ProjectEntry, Tree};
    use crate::sidebar::State;
    use crate::tmux::{Death, Kind, Status};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::style::Modifier;
    use std::path::PathBuf;

    fn agent(name: &str, current: bool, dead: Option<Death>) -> Agent {
        Agent {
            name: name.into(),
            project: "project".into(),
            pane_id: "%2".into(),
            window_id: "@1".into(),
            current,
            dead,
            command: "node".into(),
            status: None,
            kind: None,
            status_since: None,
        }
    }

    fn buffer(state: &State, elapsed: Duration) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(30, 8)).unwrap();
        terminal
            .draw(|frame| render(frame, state, elapsed, 0))
            .unwrap();
        terminal.backend().buffer().clone()
    }

    fn lines(state: &State) -> Vec<String> {
        let buffer = buffer(state, Duration::ZERO);
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol().to_string())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    fn one_project(agents: Vec<Agent>) -> State {
        let tree = Tree {
            projects: vec![ProjectEntry {
                name: "project".into(),
                path: PathBuf::from("/p/project"),
                registered: true,
                agents,
            }],
        };
        State::new(tree, Some("%1".into()))
    }

    fn with(status: Option<Status>) -> Agent {
        Agent {
            status,
            ..agent("claude", false, None)
        }
    }

    #[test]
    fn agent_rows_show_working_waiting_and_attention_glyphs() {
        let out = lines(&one_project(vec![
            with(Some(Status::Working)),
            with(Some(Status::Waiting)),
            with(Some(Status::Attention)),
            with(None),
        ]));
        assert_eq!(out[1], " ▪ claude              node ⠋");
        assert_eq!(out[2], " ▪ claude              node ◌");
        assert_eq!(out[3], " ▪ claude              node !");
        assert_eq!(out[4], " ▪ claude              node ●");
    }

    #[test]
    fn state_glyphs_are_coloured_by_how_much_they_need_you() {
        let state = one_project(vec![
            with(Some(Status::Working)),
            with(Some(Status::Waiting)),
            with(Some(Status::Attention)),
            with(None),
            agent("zsh", false, Some(Death::Exit(3))),
        ]);
        let buffer = buffer(&state, Duration::ZERO);
        assert_eq!(buffer[(28, 1)].fg, Color::Green, "working");
        assert_eq!(buffer[(28, 2)].fg, Color::Yellow, "waiting");
        assert_eq!(buffer[(28, 3)].fg, Color::Red, "attention");
        assert!(
            buffer[(28, 3)].modifier.contains(Modifier::BOLD),
            "attention"
        );
        assert!(buffer[(28, 4)].modifier.contains(Modifier::DIM), "no state");
        assert_eq!(buffer[(28, 5)].fg, Color::Red, "dead");
        assert_eq!(buffer[(24, 5)].fg, Color::Red, "exit status");
    }

    #[test]
    fn an_agent_shows_how_long_it_has_been_in_its_state() {
        let now = 10_000_000;
        let since = |ago: u64| Agent {
            status_since: Some(now - ago),
            ..with(Some(Status::Waiting))
        };
        let state = one_project(vec![
            since(0),
            since(59),
            since(60),
            since(59 * 60 + 59),
            since(60 * 60),
            since(23 * 60 * 60),
            since(24 * 60 * 60),
            since(12 * 24 * 60 * 60),
        ]);
        let mut terminal = Terminal::new(TestBackend::new(30, 12)).unwrap();
        terminal
            .draw(|frame| render(frame, &state, Duration::ZERO, now))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row = |y| -> String {
            (0..30)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
                .trim_end()
                .to_string()
        };
        assert_eq!(row(1), " ▪ claude          node <1m ◌");
        assert_eq!(row(2), " ▪ claude          node <1m ◌");
        assert_eq!(row(3), " ▪ claude           node 1m ◌");
        assert_eq!(row(4), " ▪ claude          node 59m ◌");
        assert_eq!(row(5), " ▪ claude           node 1h ◌");
        assert_eq!(row(6), " ▪ claude          node 23h ◌");
        assert_eq!(row(7), " ▪ claude           node 1d ◌");
        assert_eq!(row(8), " ▪ claude          node 12d ◌");
        assert!(buffer[(25, 1)].modifier.contains(Modifier::DIM), "age");
    }

    #[test]
    fn only_a_live_agent_that_reported_a_state_has_an_age() {
        let out = lines(&one_project(vec![
            Agent {
                status_since: Some(0),
                ..with(None)
            },
            Agent {
                status_since: Some(0),
                ..agent("zsh", false, Some(Death::Exit(3)))
            },
            Agent {
                status_since: Some(5),
                ..with(Some(Status::Working))
            },
        ]));
        assert_eq!(out[1], " ▪ claude              node ●");
        assert_eq!(out[2], " ▪ zsh               exit 3 ✗");
        assert_eq!(
            out[3], " ▪ claude          node <1m ⠋",
            "a clock behind the agent's"
        );
    }

    #[test]
    fn the_age_stays_when_the_command_has_no_room() {
        let out = lines(&one_project(vec![Agent {
            status_since: Some(0),
            ..Agent {
                status: Some(Status::Waiting),
                ..agent("a-long-worktree-name", false, None)
            }
        }]));
        assert_eq!(out[1], " ▪ a-long-worktree-name <1m ◌");
    }

    #[test]
    fn a_working_agent_spins() {
        let state = one_project(vec![with(Some(Status::Working))]);
        let glyph = |millis| {
            buffer(&state, Duration::from_millis(millis))[(28, 1)]
                .symbol()
                .to_string()
        };
        assert_eq!(glyph(0), "⠋");
        assert_eq!(glyph(150), "⠙");
        assert_eq!(glyph(1000), "⠋", "ten frames to a second, then round again");
    }

    #[test]
    fn the_command_shows_only_when_it_differs_from_the_name() {
        let out = lines(&one_project(vec![
            Agent {
                command: "claude".into(),
                ..agent("claude", false, None)
            },
            Agent {
                command: "bash".into(),
                ..agent("zsh", false, None)
            },
        ]));
        assert_eq!(out[1], " ▪ claude                   ●");
        assert_eq!(out[2], " ▪ zsh                 bash ●");
    }

    #[test]
    fn each_kind_of_program_has_its_own_mark() {
        let of = |kind| Agent {
            kind,
            ..agent("claude", false, None)
        };
        let state = one_project(vec![
            of(Some(Kind::Claude)),
            of(Some(Kind::Shell)),
            of(None),
        ]);
        let out = lines(&state);
        assert_eq!(out[1], " ✻ claude              node ●");
        assert_eq!(out[2], " $ claude              node ●");
        assert_eq!(out[3], " ▪ claude              node ●");
        let buffer = buffer(&state, Duration::ZERO);
        assert_eq!(buffer[(1, 1)].fg, CLAUDE, "claude");
        assert_eq!(buffer[(1, 2)].fg, Color::Cyan, "shell");
        assert!(buffer[(1, 3)].modifier.contains(Modifier::DIM), "other");
    }

    #[test]
    fn the_state_keeps_its_place_whatever_the_length_of_the_name() {
        let out = lines(&one_project(vec![
            agent("a-very-long-worktree-name-indeed", false, None),
            agent("a-very-long-worktree-", false, None),
            agent("a-very-long-worktre", false, None),
        ]));
        assert_eq!(out[1], " ▪ a-very-long-worktree-na… ●", "cut short");
        assert_eq!(
            out[2], " ▪ a-very-long-worktree-    ●",
            "no room for the command"
        );
        assert_eq!(out[3], " ▪ a-very-long-worktre node ●");
    }

    #[test]
    fn projects_without_agents_are_left_out_and_the_rest_are_dim_headings() {
        let tree = Tree {
            projects: vec![
                ProjectEntry {
                    name: "busy".into(),
                    path: PathBuf::from("/p/busy"),
                    registered: true,
                    agents: vec![agent("claude", false, None)],
                },
                ProjectEntry {
                    name: "idle".into(),
                    path: PathBuf::from("/p/idle"),
                    registered: true,
                    agents: vec![],
                },
            ],
        };
        let state = State::new(tree, Some("%1".into()));
        let out = lines(&state);
        assert_eq!(out[0], " busy");
        assert_eq!(out[1], " ▪ claude              node ●");
        assert_eq!(out[2], "");
        let buffer = buffer(&state, Duration::ZERO);
        assert!(buffer[(1, 0)].modifier.contains(Modifier::DIM), "busy");
    }

    #[test]
    fn the_footer_asks_before_a_kill() {
        use crate::sidebar::{Input, reduce};
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let tree = Tree {
            projects: vec![ProjectEntry {
                name: "project".into(),
                path: PathBuf::from("/p/project"),
                registered: true,
                agents: vec![agent("zsh", false, None)],
            }],
        };
        let state = State::new(tree, Some("%1".into()));
        let (state, _) = reduce(
            state,
            Input::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE)),
        );
        let (state, _) = reduce(
            state,
            Input::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)),
        );
        assert_eq!(lines(&state)[7], " kill project/zsh? y/n");
    }

    #[test]
    fn agent_rows_show_name_command_or_exit_status_and_state() {
        let tree = Tree {
            projects: vec![
                ProjectEntry {
                    name: "project".into(),
                    path: PathBuf::from("/p/project"),
                    registered: true,
                    agents: vec![
                        agent("claude", true, None),
                        agent("zsh", false, Some(Death::Exit(3))),
                        agent("gone", false, Some(Death::Signal("kill".into()))),
                    ],
                },
                ProjectEntry {
                    name: "old".into(),
                    path: PathBuf::from("/p/old"),
                    registered: false,
                    agents: vec![agent("claude", false, None)],
                },
            ],
        };
        let state = State::new(tree, Some("%1".into()));
        let out = lines(&state);
        assert_eq!(out[0], " project");
        assert_eq!(out[1], "▎▪ claude              node ●");
        assert_eq!(out[2], " ▪ zsh               exit 3 ✗");
        assert_eq!(out[3], " ▪ gone         signal kill ✗");
        assert_eq!(out[4], " old*");
        assert_eq!(out[5], " ▪ claude              node ●");
        let buffer = buffer(&state, Duration::ZERO);
        assert_eq!(buffer[(0, 1)].fg, Color::Blue, "on-screen bar");
        assert!(
            buffer[(3, 1)].modifier.contains(Modifier::BOLD),
            "on screen"
        );
        assert!(
            !buffer[(3, 2)].modifier.contains(Modifier::BOLD),
            "elsewhere"
        );
        assert!(buffer[(1, 4)].modifier.contains(Modifier::DIM), "old*");
    }
}
