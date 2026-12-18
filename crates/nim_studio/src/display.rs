//! Everything a page shows, as one value: the board in screen pixels, the
//! status line, the panel's values and every sentence on them.
//!
//! The page draws [`Display`] as it is and keeps no state of its own about
//! the game: which dots lie on a line, whose turn it is and what the solver
//! said are all decided here.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::app::{App, SLOW_SECONDS};
use crate::geom::Vec2;
use crate::gesture::Gesture;
use crate::model::{LineShape, MoveError, NodeId, Player};
use crate::presets::Preset;
use crate::query::Query;
use crate::studio::{Hint, Hit, LINE_WIDTH, Mode, NODE_RADIUS, Opponent, Tool, count};

/// Pieces of a sentence: text, or a nimber to show as a badge.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Piece {
    Text(String),
    Nimber { nimber: usize },
}

fn text(s: impl Into<String>) -> Piece {
    Piece::Text(s.into())
}

fn nimber(n: usize) -> Piece {
    Piece::Nimber { nimber: n }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub mode: &'static str,
    pub tool: &'static str,
    pub board: BoardDisplay,
    pub status: Status,
    pub thinking: Option<Thinking>,
    pub notice: Option<NoticeDisplay>,
    pub edit: EditPanel,
    pub presets: PresetPanel,
    pub play: PlayPanel,
    pub analysis: AnalysisPanel,
    /// Seconds until the picture changes on its own, if it will.
    pub wake: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardDisplay {
    /// A dot's radius and a line's width, in pixels.
    pub radius: f32,
    pub line_width: f32,
    /// Larger lines first, so that smaller ones stay visible on top.
    pub lines: Vec<LineDisplay>,
    pub dots: Vec<DotDisplay>,
    /// The line being drawn, through its dots to the pointer.
    pub stroke: Option<Vec<[f32; 2]>>,
    /// What a line through the selected dots would look like.
    pub guide: Option<LineGeometry>,
    /// The selection box: left, top, width, height.
    pub marquee: Option<[f32; 4]>,
    /// The CSS cursor over the board.
    pub cursor: &'static str,
    /// Whether the view or dots are being dragged (drawing can be plainer).
    pub moving: bool,
    /// Whether the keyboard was used last (show the keyboard cursor).
    pub keyboard: bool,
    /// What the board shows, for screen readers.
    pub label: String,
    /// A sentence for an empty board.
    pub empty: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineGeometry {
    /// A path through dots in a row, or a closed hull around dots that are
    /// spread out.
    pub closed: bool,
    pub points: Vec<[f32; 2]>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineDisplay {
    pub index: usize,
    /// Through the dots still in play; `None` when fewer than two are left.
    pub live: Option<LineGeometry>,
    /// Through all its dots, when some are taken (drawn faintly).
    pub full: Option<LineGeometry>,
    pub selected: bool,
    pub hovered: bool,
    /// While a move is being chosen, lines it cannot lie on fade.
    pub faded: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DotDisplay {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub live: bool,
    pub selected: bool,
    /// Could join the move being chosen.
    pub addable: bool,
    /// Cannot join the move being chosen.
    pub blocked: bool,
    pub focus: bool,
    pub flash: bool,
    pub hint: bool,
    pub preview: bool,
    pub hovered: bool,
    /// On the line being drawn.
    pub stroke: bool,
    /// The piece it belongs to under live analysis (0, 1, …).
    pub part: Option<usize>,
    /// Taken in the last move, by "p0", "p1" or "bot".
    pub last: Option<&'static str>,
    pub letter: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// A small tile naming the player: class "p0", "p1" or "bot", and text.
    pub chip: Option<(&'static str, &'static str)>,
    pub text: Vec<Piece>,
    /// "win", "lose" or "" for the colour of the line.
    pub tone: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Thinking {
    pub text: String,
    pub stop: bool,
    pub move_now: bool,
    pub resume: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeDisplay {
    pub text: String,
    pub error: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditPanel {
    pub tool_help: &'static str,
    pub can_make_line: bool,
    pub can_delete: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_clear: bool,
    pub can_select_all: bool,
    pub counts: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetPanel {
    pub kind: &'static str,
    pub kinds: Vec<PresetKind>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetKind {
    pub key: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    /// Each size field: its name and the value last used.
    pub sizes: Vec<(&'static str, String)>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayPanel {
    pub opponent: &'static str,
    pub bot_first: bool,
    pub turn: String,
    pub tone: &'static str,
    pub can_take: bool,
    pub can_unpick: bool,
    pub can_hint: bool,
    pub hinting: bool,
    pub hint: Option<String>,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisPanel {
    pub reveal: bool,
    pub live: bool,
    /// Show the sentence saying that nothing is shown until asked.
    pub quiet: bool,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Block {
    /// A paragraph; `class` is "", "muted", "error" or "good".
    Text {
        class: &'static str,
        text: Vec<Piece>,
    },
    /// The solver was stopped before it finished.
    Stopped { text: String },
    /// The pieces of the board with their nimbers.
    Parts {
        intro: String,
        rows: Vec<PartRow>,
        total: usize,
    },
    /// The winning moves, to point at and pick.
    Moves {
        intro: String,
        moves: Vec<String>,
        note: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartRow {
    pub letter: String,
    pub part: usize,
    pub size: String,
    pub nimber: usize,
}

/// Letters for pieces: A to Z, then numbers.
fn letter(i: usize) -> String {
    match u8::try_from(i) {
        Ok(i) if i < 26 => char::from(b'A' + i).to_string(),
        _ => (i + 1).to_string(),
    }
}

impl App {
    fn mode_key(&self) -> &'static str {
        match self.studio.mode() {
            Mode::Edit => "edit",
            Mode::Play => "play",
        }
    }

    pub fn display(&self) -> Display {
        Display {
            mode: self.mode_key(),
            tool: self.studio.tool.key(),
            board: self.board_display(),
            status: self.status(),
            thinking: self.thinking(),
            notice: self.studio.notice().map(|notice| NoticeDisplay {
                text: notice.text.clone(),
                error: notice.error,
            }),
            edit: self.edit_panel(),
            presets: self.preset_panel(),
            play: self.play_panel(),
            analysis: self.analysis_panel(),
            wake: self.wake(),
        }
    }

    /// The positions of the dots in play in pixels, with their ids.
    pub fn dots_in_play(&self) -> Vec<(Vec2, NodeId)> {
        self.studio
            .board()
            .nodes()
            .iter()
            .filter(|node| self.studio.is_live(node.id))
            .map(|node| (self.view.to_screen(node.pos), node.id))
            .collect()
    }

    fn hovered(&self) -> Option<Hit> {
        let at = self.hover_point()?;
        if !self.studio.can_select() || !self.gesture.is_idle() {
            return None;
        }
        match self.studio.hit(self.view.to_world(at), self.view.scale) {
            Hit::Empty => None,
            hit => Some(hit),
        }
    }

    fn cursor(&self, hover: Option<Hit>) -> &'static str {
        let edit = self.studio.mode() == Mode::Edit;
        match &self.gesture {
            Gesture::Pan { .. } | Gesture::Move { .. } => return "grabbing",
            Gesture::Stroke { .. } | Gesture::Marquee { .. } => return "crosshair",
            _ => {}
        }
        if !self.studio.can_select() {
            return "default";
        }
        match (edit, self.studio.tool, hover) {
            (true, Tool::Erase, Some(_)) => "pointer",
            (true, Tool::Line, Some(Hit::Node(_))) => "crosshair",
            (true, _, Some(Hit::Node(_))) => "grab",
            (_, _, Some(_)) => "pointer",
            (true, Tool::Dot, None) => "crosshair",
            (true, Tool::Move, None) => "grab",
            _ => "default",
        }
    }

    fn geometry(&self, shape: &LineShape) -> LineGeometry {
        let (closed, points) = match shape {
            LineShape::Path(points) => (false, points),
            LineShape::Hull(points) => (true, points),
        };
        LineGeometry {
            closed,
            points: points
                .iter()
                .map(|&p| {
                    let s = self.view.to_screen(p);
                    [s.x, s.y]
                })
                .collect(),
        }
    }

    fn board_display(&self) -> BoardDisplay {
        let studio = &self.studio;
        let board = studio.board();
        let playing = studio.mode() == Mode::Play;
        let selection = studio.selection();
        let choosing = playing && studio.can_select() && !selection.nodes.is_empty();
        let additions = if choosing {
            studio.additions()
        } else {
            HashSet::new()
        };
        let hover = self.hovered();
        let screen = |p: Vec2| {
            let s = self.view.to_screen(p);
            [s.x, s.y]
        };

        let mut order: Vec<usize> = (0..board.lines().len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(board.lines()[i].nodes().len()));
        let lines = order
            .into_iter()
            .map(|index| {
                let line = &board.lines()[index];
                let live_points = board.line_points(line, |id| studio.is_live(id));
                let all_taken = live_points.len() < line.nodes().len();
                LineDisplay {
                    index,
                    live: LineShape::of(&live_points).map(|s| self.geometry(&s)),
                    full: all_taken
                        .then(|| LineShape::of(&board.line_points(line, |_| true)))
                        .flatten()
                        .map(|s| self.geometry(&s)),
                    selected: !playing && selection.line == Some(index),
                    hovered: hover == Some(Hit::Line(index)),
                    faded: choosing && !selection.nodes.iter().all(|&id| line.contains(id)),
                }
            })
            .collect();

        // Marks from the analysis, the hint and the last move.
        let mut part_of: HashMap<NodeId, usize> = HashMap::new();
        if let Some(indexed) = studio.position()
            && studio.analysis
            && let Some(parts) = self.answers.parts(&indexed.position)
            && parts.len() > 1
        {
            for (i, &(nodes, _)) in parts.iter().enumerate() {
                for id in indexed.ids_of(nodes) {
                    part_of.insert(id, i);
                }
            }
        }
        let hint: Vec<NodeId> = match studio.hint(&self.answers) {
            Some(Hint::Move { nodes, .. }) => nodes,
            _ => Vec::new(),
        };
        let preview: Vec<NodeId> = self
            .preview
            .and_then(|i| self.winning_moves().get(i).cloned())
            .unwrap_or_default();
        let history = studio.game().history();
        let last = (playing && !history.is_empty()).then(|| {
            let player = if history.len() % 2 == 1 {
                Player::First
            } else {
                Player::Second
            };
            let (class, letter) = match studio.opponent {
                Opponent::Bot if studio.is_bot(player) => ("bot", "B"),
                Opponent::Bot => ("p0", "Y"),
                Opponent::Human if player == Player::First => ("p0", "1"),
                Opponent::Human => ("p1", "2"),
            };
            (&history[history.len() - 1], class, letter)
        });
        let stroke = self.gesture.stroke();
        let stroke_nodes = stroke.map_or(&[][..], |(nodes, _)| nodes);

        let dots = board
            .nodes()
            .iter()
            .map(|node| {
                let id = node.id;
                let live = studio.is_live(id);
                let selected = selection.contains(id);
                let addable = live && additions.contains(&id);
                let part = part_of.get(&id).copied();
                let last_move = last.filter(|(take, ..)| take.contains(&id));
                let [x, y] = screen(node.pos);
                DotDisplay {
                    id: id.0,
                    x,
                    y,
                    live,
                    selected,
                    addable,
                    blocked: live && choosing && !selected && !addable,
                    focus: self.focus == Some(id),
                    flash: studio.is_flashing(id),
                    hint: hint.contains(&id),
                    preview: preview.contains(&id),
                    hovered: hover == Some(Hit::Node(id)),
                    stroke: stroke_nodes.contains(&id),
                    part,
                    last: last_move.map(|(_, class, _)| class),
                    letter: match (last_move, part) {
                        (Some((_, _, letter)), _) => letter.to_string(),
                        (None, Some(part)) if live => self::letter(part),
                        _ => String::new(),
                    },
                }
            })
            .collect();

        let guide = (!playing && selection.nodes.len() >= 2 && stroke.is_none())
            .then(|| {
                let points: Vec<Vec2> = selection
                    .nodes
                    .iter()
                    .filter_map(|&id| board.pos(id))
                    .collect();
                LineShape::of(&points).map(|s| self.geometry(&s))
            })
            .flatten();
        let marquee = self.gesture.marquee().map(|(a, b)| {
            let (a, b) = (self.view.to_screen(a), self.view.to_screen(b));
            let min = a.min(b);
            let size = a.max(b) - min;
            [min.x, min.y, size.x, size.y]
        });
        let live = board
            .nodes()
            .iter()
            .filter(|n| studio.is_live(n.id))
            .count();
        let label = if playing {
            format!(
                "game board, {live} of {} left, {} picked",
                count(board.nodes().len(), "dot"),
                selection.nodes.len()
            )
        } else {
            format!(
                "drawing board, {} and {}",
                count(board.nodes().len(), "dot"),
                count(board.lines().len(), "line")
            )
        };
        let empty = board.is_empty().then(|| {
            if playing {
                "There is nothing to play on yet. Switch to Edit and add some dots.".to_owned()
            } else if studio.tool == Tool::Dot {
                "Tap or click anywhere to add a dot, or load a preset.".to_owned()
            } else {
                "Choose the Dot tool and tap anywhere to add a dot, or load a preset.".to_owned()
            }
        });
        BoardDisplay {
            radius: (NODE_RADIUS / self.view.scale).max(3.0),
            line_width: (LINE_WIDTH / self.view.scale).clamp(2.0, 16.0),
            lines,
            dots,
            stroke: stroke.map(|(nodes, cursor)| {
                nodes
                    .iter()
                    .filter_map(|&id| board.pos(id))
                    .chain([cursor])
                    .map(screen)
                    .collect()
            }),
            guide,
            marquee,
            cursor: self.cursor(hover),
            moving: matches!(self.gesture, Gesture::Pan { .. } | Gesture::Move { .. }),
            keyboard: self.keyboard,
            label,
            empty,
        }
    }

    /// The nimber of the position, when it is to be shown and known.
    fn shown_nimber(&self) -> Option<Option<usize>> {
        let indexed = self.studio.position()?;
        self.studio
            .shows_nimber()
            .then(|| self.answers.nimber(&indexed.position))
    }

    fn status(&self) -> Status {
        let studio = &self.studio;
        let mut text = Vec::new();
        let mut chip = None;
        let mut tone = "";
        if studio.mode() == Mode::Play {
            if studio.board().is_empty() {
                text.push(self::text("The board is empty. Draw some dots first."));
            } else {
                let winner = studio.winner();
                let player = winner.unwrap_or_else(|| studio.game().to_move());
                chip = Some(self.chip(player));
                text.push(self::text(
                    studio.winner_text().unwrap_or_else(|| studio.turn_text()),
                ));
                tone = match winner {
                    Some(w) if studio.is_bot(w) => "lose",
                    Some(_) => "win",
                    None => "",
                };
            }
        }
        match self.shown_nimber() {
            Some(Some(n)) => {
                if !text.is_empty() {
                    text.push(self::text(" "));
                }
                text.push(self::text("Nimber "));
                text.push(nimber(n));
                text.push(self::text(if n == 0 {
                    " (the player to move loses)."
                } else {
                    " (the player to move can win)."
                }));
            }
            Some(None) => {
                if !text.is_empty() {
                    text.push(self::text(" "));
                }
                text.push(self::text("Working out the nimber."));
            }
            None => {}
        }
        Status { chip, text, tone }
    }

    fn chip(&self, player: Player) -> (&'static str, &'static str) {
        match self.studio.opponent {
            Opponent::Bot if self.studio.is_bot(player) => ("bot", "B"),
            Opponent::Bot => ("p0", "Y"),
            Opponent::Human if player == Player::First => ("p0", "1"),
            Opponent::Human => ("p1", "2"),
        }
    }

    fn thinking(&self) -> Option<Thinking> {
        let studio = &self.studio;
        let now = studio.clock();
        let bot_query = studio
            .position()
            .filter(|_| studio.is_bot_turn())
            .map(|indexed| Query::Winning(indexed.position.clone()));
        let bot_waits = bot_query
            .as_ref()
            .is_some_and(|q| !self.answers.is_answered(q));
        if let Some((id, since)) = self.running
            && let Some((_, query)) = self.issued.iter().find(|(i, _)| *i == id)
            && now - since >= SLOW_SECONDS
        {
            let seconds = now - since;
            let bot = bot_query.as_ref() == Some(query);
            return Some(if bot {
                Thinking {
                    text: format!("The bot is thinking ({seconds:.1} s)."),
                    stop: false,
                    move_now: true,
                    resume: false,
                }
            } else {
                Thinking {
                    text: format!("The solver is {} ({seconds:.1} s).", query.describe()),
                    stop: true,
                    move_now: bot_waits,
                    resume: false,
                }
            });
        }
        if bot_waits && bot_query.as_ref().is_some_and(|q| self.stopped.contains(q)) {
            return Some(Thinking {
                text: "You stopped the bot's search. Move now plays its smallest move.".into(),
                stop: false,
                move_now: true,
                resume: true,
            });
        }
        if self.is_paused() {
            return Some(Thinking {
                text: "You stopped the solver, so some of what you asked for is not worked out."
                    .into(),
                stop: false,
                move_now: false,
                resume: true,
            });
        }
        None
    }

    fn edit_panel(&self) -> EditPanel {
        let studio = &self.studio;
        let board = studio.board();
        let selection = studio.selection();
        let n = board.nodes().len();
        let mut counts = format!(
            "{} and {}.",
            count(n, "dot"),
            count(board.lines().len(), "line")
        );
        if n > taking_game::MAX_NODES {
            counts.push_str(&format!(
                " The solver handles at most {} dots, so this board can be drawn and played but not analysed.",
                taking_game::MAX_NODES
            ));
        }
        EditPanel {
            tool_help: studio.tool.help(),
            can_make_line: selection.nodes.len() >= 2,
            can_delete: !selection.is_empty(),
            can_undo: studio.mode() == Mode::Edit && studio.can_undo(),
            can_redo: studio.mode() == Mode::Edit && studio.can_redo(),
            can_clear: !board.is_empty(),
            can_select_all: !board.is_empty(),
            counts,
        }
    }

    fn preset_panel(&self) -> PresetPanel {
        PresetPanel {
            kind: self.preset,
            kinds: Preset::KINDS
                .iter()
                .map(|kind| PresetKind {
                    key: kind.key,
                    name: kind.name,
                    help: kind.help,
                    sizes: kind
                        .sizes
                        .iter()
                        .zip(&self.sizes[kind.key])
                        .map(|(&(name, _), value)| (name, value.clone()))
                        .collect(),
                })
                .collect(),
        }
    }

    fn play_panel(&self) -> PlayPanel {
        let studio = &self.studio;
        let playing = studio.mode() == Mode::Play;
        let selection = &studio.selection().nodes;
        let turn = if !playing {
            String::new()
        } else if studio.board().is_empty() {
            "The board is empty. Draw some dots first.".into()
        } else {
            studio.winner_text().unwrap_or_else(|| studio.turn_text())
        };
        let tone = match studio.winner() {
            Some(w) if studio.is_bot(w) => "lose",
            Some(_) => "win",
            None => "",
        };
        let legal = matches!(studio.after_selection(), Some(Ok(_)))
            || (studio.position().is_none()
                && studio
                    .board()
                    .check_move(selection, |id| studio.is_live(id))
                    .is_ok());
        let can_select = playing && studio.can_select() && !studio.board().is_empty();
        PlayPanel {
            opponent: match studio.opponent {
                Opponent::Human => "human",
                Opponent::Bot => "bot",
            },
            bot_first: studio.bot_side == Player::First,
            turn,
            tone,
            can_take: can_select && legal,
            can_unpick: !selection.is_empty(),
            can_hint: can_select && studio.position().is_some(),
            hinting: studio.is_hinting(),
            hint: self.hint_text(),
            can_undo: playing && studio.can_undo(),
            can_redo: playing && studio.can_redo(),
        }
    }

    fn hint_text(&self) -> Option<String> {
        let studio = &self.studio;
        let position = &studio.position()?.position;
        let query = Query::Winning(position.clone());
        Some(match studio.hint(&self.answers)? {
            Hint::Searching if self.failed.contains_key(&query) => {
                format!("The solver failed: {}", self.failed[&query])
            }
            Hint::Searching if self.stopped.contains(&query) => {
                "You stopped the search for a winning move.".into()
            }
            Hint::Searching => "Looking for a winning move.".into(),
            Hint::NoWinningMove => "There is no winning move here, because every move loses against best play. Taking a single dot leaves the other player the most room for a mistake.".into(),
            Hint::Move { extends, .. } => {
                if studio.selection().nodes.is_empty() {
                    "The green dots are a winning move. Pick them and press Take.".into()
                } else if extends {
                    "The green dots are a winning move that includes the dots you picked.".into()
                } else {
                    "No winning move includes all of the dots you picked. The green dots are one that keeps as many of them as possible.".into()
                }
            }
        })
    }

    /// A block for something not worked out yet; once stopped, the note
    /// that the reader stopped the solver (said only once per panel).
    fn pending(&self, query: &Query, text: &str, said: &mut bool) -> Option<Block> {
        if let Some(error) = self.failed.get(query) {
            return Some(Block::Text {
                class: "error",
                text: vec![self::text(format!("The solver failed: {error}"))],
            });
        }
        if self.stopped.contains(query) {
            if *said {
                return None;
            }
            *said = true;
            return Some(Block::Stopped {
                text: "You stopped the solver, so the analysis of this position is not finished."
                    .into(),
            });
        }
        Some(Block::Text {
            class: "muted",
            text: vec![self::text(text)],
        })
    }

    fn analysis_panel(&self) -> AnalysisPanel {
        let studio = &self.studio;
        let mut blocks = Vec::new();
        let mut said = false;
        let shows = studio.shows_nimber();
        let indexed = match studio.position() {
            Some(indexed) => indexed,
            None => {
                if shows && let Some(error) = studio.position_error() {
                    blocks.push(Block::Text {
                        class: "error",
                        text: vec![text(format!("{error}."))],
                    });
                }
                return AnalysisPanel {
                    reveal: studio.is_revealing(),
                    live: studio.analysis,
                    quiet: blocks.is_empty(),
                    blocks,
                };
            }
        };
        let position = &indexed.position;
        if shows {
            let query = if studio.analysis {
                Query::Parts(position.clone())
            } else {
                Query::Nimber(position.clone())
            };
            match self.answers.nimber(position) {
                None => blocks.extend(self.pending(
                    &query,
                    "Working out the nimber of this position.",
                    &mut said,
                )),
                Some(n) => {
                    let mut line = vec![text("This position has nimber "), nimber(n), text(". ")];
                    if position.is_empty() {
                        line.push(text("No dots are left."));
                    } else if n == 0 {
                        line.push(text(
                            "Whoever is to move loses if the other player plays well.",
                        ));
                    } else {
                        line.push(text(
                            "Whoever is to move can win by moving to a position with nimber ",
                        ));
                        line.push(nimber(0));
                        line.push(text("."));
                    }
                    blocks.push(Block::Text {
                        class: "",
                        text: line,
                    });
                }
            }
            if studio.analysis
                && let Some(parts) = self.answers.parts(position)
            {
                blocks.push(match parts.len() {
                    0 => Block::Text {
                        class: "muted",
                        text: vec![text("There are no pieces left.")],
                    },
                    1 => Block::Text {
                        class: "",
                        text: vec![text(
                            "The board is one piece, because every dot is linked to every other through lines.",
                        )],
                    },
                    n => Block::Parts {
                        intro: format!(
                            "The board falls into {n} pieces that share no line. The nimber of the whole board is the XOR of theirs."
                        ),
                        rows: parts
                            .iter()
                            .enumerate()
                            .map(|(i, &(nodes, nimber))| PartRow {
                                letter: letter(i),
                                part: i,
                                size: count(nodes.count_ones() as usize, "dot"),
                                nimber,
                            })
                            .collect(),
                        total: parts.iter().fold(0, |x, &(_, n)| x ^ n),
                    },
                });
            }
        }
        if studio.analysis && studio.mode() == Mode::Play {
            if !studio.selection().nodes.is_empty() {
                match studio.after_selection() {
                    Some(Ok(after)) => match self.answers.nimber(&after) {
                        Some(v) => blocks.push(Block::Text {
                            class: if v == 0 { "good" } else { "" },
                            text: vec![
                                text("Taking the picked dots leaves "),
                                nimber(v),
                                text(if v == 0 {
                                    ", so it is a winning move."
                                } else {
                                    ", so the other player could then win."
                                }),
                            ],
                        }),
                        None => blocks.extend(self.pending(
                            &Query::Nimber(after),
                            "Working out what taking the picked dots leaves.",
                            &mut said,
                        )),
                    },
                    Some(Err(MoveError::NotOnOneLine)) | Some(Err(_)) => blocks.push(Block::Text {
                        class: "",
                        text: vec![text(
                            "The picked dots do not lie on one line, so they are not a move yet.",
                        )],
                    }),
                    None => {}
                }
            }
            if !position.is_empty() {
                match self.answers.winning_moves(position) {
                    None => blocks.extend(self.pending(
                        &Query::WinningMoves(position.clone()),
                        "Looking for winning moves.",
                        &mut said,
                    )),
                    Some([]) => blocks.push(Block::Text {
                        class: "muted",
                        text: vec![text(
                            "There is no winning move, because every move leaves a position the other player can win.",
                        )],
                    }),
                    Some(moves) => {
                        const SHOWN: usize = 60;
                        let many = if moves.len() == 1 {
                            "There is one winning move.".to_owned()
                        } else {
                            format!("There are {} winning moves.", moves.len())
                        };
                        let first = if moves.len() > SHOWN {
                            format!(" The first {SHOWN} are listed.")
                        } else {
                            String::new()
                        };
                        blocks.push(Block::Moves {
                            intro: format!(
                                "{many} Point at one to see it on the board, and press it to pick it.{first}"
                            ),
                            moves: moves
                                .iter()
                                .take(SHOWN)
                                .enumerate()
                                .map(|(i, take)| {
                                    format!(
                                        "Move {}: take {}",
                                        i + 1,
                                        count(take.count_ones() as usize, "dot")
                                    )
                                })
                                .collect(),
                            note: "Dots on exactly the same lines are interchangeable, so each move stands for all the moves that swap such dots.".into(),
                        });
                    }
                }
            }
        }
        AnalysisPanel {
            reveal: studio.is_revealing(),
            live: studio.analysis,
            quiet: !shows && !studio.analysis,
            blocks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::Button;
    use crate::query::solve;
    use std::sync::atomic::AtomicBool;
    use taking_game::Evaluator;

    fn answer_everything(app: &mut App) {
        let evaluator = Evaluator::with_threads(1);
        for (id, query) in app.queries() {
            let answer = solve(&evaluator, &query, &AtomicBool::new(false)).unwrap();
            app.answer(id, answer);
        }
    }

    #[test]
    fn the_display_follows_the_game() {
        let mut app = App::new(Preset::Heaps(vec![1, 2]).board());
        app.resize(400.0, 400.0, 0.0, 0.0);
        let shown = app.display();
        assert_eq!(shown.mode, "edit");
        assert_eq!(shown.board.dots.len(), 3);
        assert!(
            shown
                .board
                .dots
                .iter()
                .all(|d| d.live && d.x > 0.0 && d.x < 400.0)
        );
        assert_eq!(shown.edit.counts, "3 dots and 1 line.");
        assert!(shown.analysis.quiet && shown.analysis.blocks.is_empty());

        app.toggle_analysis();
        app.set_mode(Mode::Play);
        answer_everything(&mut app);
        let shown = app.display();
        assert_eq!(shown.status.text[0], text("Player 1 to move."));
        assert!(shown.status.text.contains(&nimber(1 ^ 2)));
        // Two pieces, lettered on the board and listed in the panel.
        assert!(
            shown
                .analysis
                .blocks
                .iter()
                .any(|b| matches!(b, Block::Parts { rows, total: 3, .. } if rows.len() == 2))
        );
        assert_eq!(shown.board.dots[0].letter, "A");
        assert_eq!(shown.board.dots[2].part, Some(1));
        let Some(Block::Moves { moves, .. }) = shown
            .analysis
            .blocks
            .iter()
            .find(|b| matches!(b, Block::Moves { .. }))
        else {
            panic!("winning moves are listed")
        };
        assert_eq!(moves, &["Move 1: take 1 dot"]);

        // Picking the winning move from the list, then taking it.
        app.preview_move(Some(0));
        assert_eq!(
            app.display()
                .board
                .dots
                .iter()
                .filter(|d| d.preview)
                .count(),
            1
        );
        app.pick_move(0);
        answer_everything(&mut app);
        let shown = app.display();
        assert!(shown.play.can_take);
        assert!(
            shown
                .analysis
                .blocks
                .iter()
                .any(|b| matches!(b, Block::Text { class: "good", .. }))
        );
        app.key("Enter", false, false, false, false, false);
        let shown = app.display();
        assert_eq!(shown.status.text[0], text("Player 2 to move."));
        assert_eq!(shown.status.chip, Some(("p1", "2")));
        let taken: Vec<_> = shown.board.dots.iter().filter(|d| !d.live).collect();
        assert_eq!(taken.len(), 1);
        assert_eq!((taken[0].last, taken[0].letter.as_str()), (Some("p0"), "1"));
    }

    #[test]
    fn a_line_through_dots_not_in_a_row_is_a_closed_hull() {
        let mut app = App::new(crate::model::Board::default());
        app.resize(600.0, 600.0, 0.0, 0.0);
        for (x, y) in [(200.0, 200.0), (400.0, 220.0), (300.0, 400.0)] {
            app.pointer_down(Vec2::new(x, y), Button::Primary, true, false);
            app.pointer_up(Vec2::new(x, y), Button::Primary);
        }
        let shown = app.display();
        assert_eq!(shown.board.dots.iter().filter(|d| d.selected).count(), 3);
        assert!(shown.board.guide.as_ref().unwrap().closed);
        app.key("l", false, false, false, true, false);
        let shown = app.display();
        let line = &shown.board.lines[0];
        assert!(line.selected && line.live.as_ref().unwrap().closed);
        assert_eq!(line.live.as_ref().unwrap().points.len(), 3);
        // Box selection draws its box.
        app.pointer_down(Vec2::new(10.0, 10.0), Button::Primary, false, false);
        app.pointer_move(Vec2::new(500.0, 300.0), false, false);
        let shown = app.display();
        assert_eq!(shown.board.marquee, Some([10.0, 10.0, 490.0, 290.0]));
        assert_eq!(shown.board.dots.iter().filter(|d| d.selected).count(), 2);
        app.pointer_up(Vec2::new(500.0, 300.0), Button::Primary);
        assert!(app.display().board.marquee.is_none());
    }

    #[test]
    fn the_display_serialises_to_plain_json() {
        let mut app = App::default();
        app.resize(300.0, 300.0, 20.0, 20.0);
        app.toggle_reveal();
        let json = serde_json::to_string(&app.display()).unwrap();
        assert!(json.contains(r#""mode":"edit""#));
        assert!(json.contains("Working out the nimber"));
        answer_everything(&mut app);
        let json = serde_json::to_string(&app.display()).unwrap();
        assert!(json.contains(r#"{"nimber":"#), "{json}");
    }
}
