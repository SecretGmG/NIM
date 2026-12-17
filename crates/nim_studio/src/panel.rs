//! The side panel: mode, board or game controls, analysis and view.

use bevy_egui::egui::{self, Color32, RichText};

use crate::background::Background;
use crate::canvas::{AMBER, GREEN, INK, MINT, MUTED, Marks, RED};
use crate::model::{MoveError, Player};
use crate::presets::Preset;
use crate::solver::{Query, Solver};
use crate::studio::{Hint, Mode, Opponent, Studio};

pub const WIDTH: f32 = 292.0;
pub const PANEL: Color32 = Color32::from_rgb(17, 23, 35);
const FIELD: Color32 = Color32::from_rgb(10, 14, 22);

/// Panel settings that are not part of the studio state.
pub struct Prefs {
    pub preset: Preset,
    pub path: String,
    pub labels: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            preset: Preset::Rect(3, 4),
            path: "board.json".into(),
            labels: true,
        }
    }
}

pub struct Panel<'a> {
    pub studio: &'a mut Studio,
    pub solver: &'a mut Solver,
    pub background: &'a mut Background,
    pub prefs: &'a mut Prefs,
    pub marks: &'a mut Marks,
}

pub fn theme(ctx: &egui::Context) {
    use egui::Color32 as C;
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.combo_width = 120.0;
        let v = &mut style.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = egui::Stroke::new(1.0, C::from_rgb(44, 56, 76));
        v.extreme_bg_color = FIELD;
        v.selection.bg_fill = C::from_rgb(30, 72, 74);
        v.selection.stroke = egui::Stroke::new(1.0, MINT);
        v.hyperlink_color = MINT;
        v.widgets.noninteractive.fg_stroke.color = C::from_rgb(178, 192, 211);
        v.widgets.noninteractive.bg_stroke.color = C::from_rgb(36, 46, 63);
        let w = &mut v.widgets;
        for (widget, fill) in [
            (&mut w.inactive, C::from_rgb(29, 39, 56)),
            (&mut w.hovered, C::from_rgb(40, 55, 76)),
            (&mut w.active, C::from_rgb(36, 80, 82)),
            (&mut w.open, C::from_rgb(36, 64, 74)),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = egui::Stroke::NONE;
            widget.fg_stroke.color = C::from_rgb(226, 234, 244);
            widget.corner_radius = 5.into();
        }
    });
}

/// A nimber in the usual star notation. (The default fonts have no U+2217.)
pub fn star(nimber: usize) -> String {
    format!("*{nimber}")
}

impl Panel<'_> {
    pub fn show(&mut self, ui: &mut egui::Ui) {
        header(ui);
        self.mode_switch(ui);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                match self.studio.mode() {
                    Mode::Edit => self.board_section(ui),
                    Mode::Play => self.game_section(ui),
                }
                self.analysis_section(ui);
                self.view_section(ui);
                ui.add_space(6.0);
                match self.studio.mode() {
                    Mode::Edit => self.lines_list(ui),
                    Mode::Play => self.moves_list(ui),
                }
                self.solver_details(ui);
                shortcuts(ui, self.studio.mode());
            });
    }

    fn mode_switch(&mut self, ui: &mut egui::Ui) {
        let label = |text: &str| RichText::new(text).size(15.0).strong();
        let options = [
            (Mode::Edit, label("Edit"), "E"),
            (Mode::Play, label("Play"), "P"),
        ];
        if let Some(mode) = choice(ui, self.studio.mode(), 34.0, options) {
            self.studio.set_mode(mode);
        }
    }

    fn board_section(&mut self, ui: &mut egui::Ui) {
        let board = self.studio.board();
        let counts = format!(
            "{} nodes · {} lines",
            board.nodes().len(),
            board.lines().len()
        );
        section(ui, "BOARD", &counts);
        let selected = self.studio.selection().nodes.len();
        ui.horizontal(|ui| {
            let width = split(ui, 3);
            if button(ui, "Make line", selected >= 2, width, "L or Enter") {
                self.studio.make_line_from_selection();
            }
            let deletable = !self.studio.selection().is_empty();
            if button(ui, "Delete", deletable, width, "Delete") {
                self.studio.delete_selection();
            }
            let empty = self.studio.board().is_empty();
            if button(ui, "Clear", !empty, width, "Remove everything (undoable)") {
                self.studio.clear_board();
            }
        });
        ui.horizontal(|ui| {
            let width = split(ui, 2);
            self.undo_redo(ui, width);
        });

        ui.add_space(4.0);
        let preset = &mut self.prefs.preset;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("preset")
                .width(ui.available_width() - 64.0)
                .selected_text(preset.name())
                .show_ui(ui, |ui| {
                    for option in Preset::ALL {
                        let same =
                            std::mem::discriminant(preset) == std::mem::discriminant(&option);
                        if ui.selectable_label(same, option.name()).clicked() && !same {
                            *preset = option;
                        }
                    }
                });
            if button(
                ui,
                "Load",
                true,
                ui.available_width(),
                "Replace the board (undoable)",
            ) {
                self.studio.load_preset(*preset);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (name, value) in preset.params_mut() {
                ui.label(RichText::new(name).color(MUTED));
                ui.add(egui::DragValue::new(value).range(1..=16));
            }
            let nodes = preset.board().nodes().len();
            ui.label(RichText::new(format!("{nodes} nodes")).color(MUTED).small());
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.prefs.path)
                    .desired_width(ui.available_width() - 110.0)
                    .hint_text("board.json"),
            );
            if button(ui, "Open", true, 48.0, "Ctrl+O") {
                self.studio.load(&self.prefs.path);
            }
            if button(ui, "Save", true, ui.available_width(), "Ctrl+S") {
                self.studio.save(&self.prefs.path);
            }
        });
    }

    fn game_section(&mut self, ui: &mut egui::Ui) {
        section(ui, "GAME", "last to move wins");
        let options = [
            (Opponent::Bot, "vs Bot".into(), "Play against the solver"),
            (Opponent::Human, "vs Human".into(), "Two players take turns"),
        ];
        if let Some(opponent) = choice(ui, self.studio.opponent, 26.0, options) {
            self.studio.opponent = opponent;
        }
        if self.studio.opponent == Opponent::Bot {
            let mut bot_first = self.studio.bot_side == Player::First;
            if ui.checkbox(&mut bot_first, "Bot moves first").changed() {
                self.studio.bot_side = if bot_first {
                    Player::First
                } else {
                    Player::Second
                };
            }
        }

        ui.add_space(4.0);
        self.status(ui);
        ui.horizontal(|ui| {
            let width = split(ui, 3);
            let selected = self.studio.selection().nodes.len();
            let label = if selected == 0 {
                "Take".to_owned()
            } else {
                format!("Take {selected}")
            };
            let can_take = self.studio.can_select() && selected > 0;
            if button(ui, label, can_take, width, "Enter or Space") {
                self.studio.take();
            }
            self.undo_redo(ui, width);
        });
        ui.horizontal(|ui| {
            let width = split(ui, 2);
            let solvable = self.studio.position().is_some();
            let hinting = self.studio.is_hinting();
            let label = if hinting { "Hide hint" } else { "Hint" };
            let can_hint = solvable && self.studio.can_select() && !self.studio.board().is_empty();
            if button(ui, label, can_hint, width, "H: show a winning move") {
                self.studio.toggle_hint();
            }
            if button(ui, "New game", true, width, "N") {
                self.studio.new_game();
            }
        });
        self.hint_status(ui);
    }

    fn status(&mut self, ui: &mut egui::Ui) {
        let studio = &*self.studio;
        let (headline, colour) = if let Some(text) = studio.winner_text() {
            (text, AMBER)
        } else if studio.board().is_empty() {
            ("Draw a board first".to_owned(), MUTED)
        } else {
            let colour = if studio.is_bot_turn() { MUTED } else { INK };
            (studio.turn_text(), colour)
        };
        ui.label(RichText::new(headline).size(17.0).strong().color(colour));
        let detail = if studio.winner().is_some() {
            "Whoever takes the last node wins.".to_owned()
        } else if !studio.can_select() {
            String::new()
        } else {
            match studio.after_selection() {
                None => "Pick nodes that lie on one line.".to_owned(),
                Some(Err(MoveError::NotOnOneLine)) => "These nodes share no line.".to_owned(),
                Some(Err(error)) => error.to_string(),
                Some(Ok(_)) => match studio.additions().len() {
                    0 => "Ready to take.".to_owned(),
                    1 => "Ready to take; 1 more node fits.".to_owned(),
                    n => format!("Ready to take; {n} more nodes fit."),
                },
            }
        };
        if !detail.is_empty() {
            ui.label(RichText::new(detail).color(MUTED));
        }
    }

    fn hint_status(&mut self, ui: &mut egui::Ui) {
        let text = match self.studio.hint(self.solver) {
            None => return,
            Some(Hint::Searching) => RichText::new("Looking for a winning move…").color(MUTED),
            Some(Hint::NoWinningMove) => {
                RichText::new("No winning move: every move loses against perfect play.").color(RED)
            }
            Some(Hint::Move { nodes, extends }) => {
                let selected = self.studio.selection().nodes.len();
                let text = if !extends {
                    "Your selection cannot win; the green move does.".to_owned()
                } else if nodes.len() == selected {
                    "Your selection wins: take it.".to_owned()
                } else {
                    format!("Take {} to win.", self.studio.labels(&nodes))
                };
                RichText::new(text).color(GREEN)
            }
        };
        ui.label(text);
    }

    fn undo_redo(&mut self, ui: &mut egui::Ui, width: f32) {
        if button(ui, "Undo", self.studio.can_undo(), width, "Ctrl+Z") {
            self.studio.undo();
        }
        let help = "Ctrl+Y or Ctrl+Shift+Z";
        if button(ui, "Redo", self.studio.can_redo(), width, help) {
            self.studio.redo();
        }
    }

    fn analysis_section(&mut self, ui: &mut egui::Ui) {
        section(ui, "ANALYSIS", "");
        let Some(indexed) = self.studio.position() else {
            if let Some(error) = self.studio.position_error() {
                ui.label(RichText::new(error.to_string()).color(RED));
            }
            return;
        };
        let position = indexed.position.clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Nimber").color(MUTED));
            if self.studio.shows_nimber() {
                match self.solver.nimber(&position) {
                    Some(nimber) => {
                        ui.label(RichText::new(star(nimber)).size(20.0).strong().color(MINT));
                    }
                    None => {
                        ui.spinner();
                    }
                }
                if !self.studio.analysis {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Hide").on_hover_text("G").clicked() {
                            self.studio.toggle_reveal();
                        }
                    });
                }
            } else if ui
                .button("Reveal")
                .on_hover_text("G: compute the nimber of this position only")
                .clicked()
            {
                self.studio.toggle_reveal();
            }
        });
        let mut analysis = self.studio.analysis;
        let help = match self.studio.mode() {
            Mode::Edit => "A: keep the nimber up to date while you draw",
            Mode::Play => "A: evaluate the selection and list the winning moves",
        };
        if ui
            .checkbox(&mut analysis, "Live analysis")
            .on_hover_text(help)
            .changed()
        {
            self.studio.toggle_analysis();
        }
        if self.studio.mode() == Mode::Play && self.studio.analysis {
            self.move_analysis(ui, &position);
        }
        self.solver_status(ui);
    }

    fn move_analysis(&mut self, ui: &mut egui::Ui, position: &taking_game::Position) {
        if let Some(Ok(after)) = self.studio.after_selection() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("After taking").color(MUTED));
                match self.solver.nimber(&after) {
                    Some(0) => {
                        ui.label(RichText::new(star(0)).strong().color(GREEN));
                        ui.label(RichText::new("a winning move").color(GREEN).small());
                    }
                    Some(nimber) => {
                        ui.label(RichText::new(star(nimber)).strong().color(INK));
                        ui.label(RichText::new("lets the opponent win").color(MUTED).small());
                    }
                    None => {
                        ui.spinner();
                    }
                }
            });
        }
        let Some(analysis) = self.solver.analysis(position) else {
            return;
        };
        let Some(indexed) = self.studio.position() else {
            return;
        };
        let wins: Vec<_> = analysis.winning_moves().collect();
        let title = format!("Winning moves  {} of {}", wins.len(), analysis.moves.len());
        if wins.is_empty() {
            ui.label(RichText::new(title).color(MUTED))
                .on_hover_text("Counted up to swapping interchangeable nodes");
            return;
        }
        let moves: Vec<_> = wins.iter().map(|&take| indexed.ids_of(take)).collect();
        egui::CollapsingHeader::new(title)
            .id_salt("winning")
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("winning_list")
                    .max_height(160.0)
                    .show(ui, |ui| {
                        let can_select = self.studio.can_select();
                        for ids in moves.iter().take(200) {
                            let label = format!("Take {}", self.studio.labels(ids));
                            let response = ui.add_enabled(
                                can_select,
                                egui::Button::new(label)
                                    .min_size(egui::vec2(ui.available_width(), 24.0)),
                            );
                            if response.hovered() {
                                self.marks.preview.clone_from(ids);
                            }
                            if response.clicked() {
                                self.studio.select_move(ids.clone());
                            }
                        }
                        if moves.len() > 200 {
                            ui.small("Showing the first 200 moves");
                        }
                    });
            });
    }

    fn solver_status(&mut self, ui: &mut egui::Ui) {
        if let Some((query, elapsed)) = self.solver.running() {
            let bot = matches!(query, Query::Winning(_)) && self.studio.is_bot_turn();
            let description = if bot {
                "The bot is thinking"
            } else {
                query.describe()
            };
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(format!("{description}… {:.1} s", elapsed.as_secs_f32()))
                        .color(MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (label, help) = if bot {
                        (
                            "Move now",
                            "The bot plays at once, with what it knows so far",
                        )
                    } else {
                        ("Stop", "Pause solving until you resume")
                    };
                    if ui.button(label).on_hover_text(help).clicked() {
                        self.solver.stop();
                    }
                });
            });
        } else if self.solver.is_paused() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Solving paused").color(MUTED));
                if ui.button("Resume").clicked() {
                    self.solver.resume();
                }
            });
        }
    }

    fn view_section(&mut self, ui: &mut egui::Ui) {
        section(ui, "VIEW", "");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("background")
                .width(ui.available_width() - 64.0)
                .selected_text(self.background.name())
                .show_ui(ui, |ui| {
                    for style in Background::ALL {
                        ui.selectable_value(&mut *self.background, style, style.name());
                    }
                });
            if button(ui, "Fit", true, ui.available_width(), "F: frame the board") {
                self.studio.request_fit();
            }
        });
        ui.checkbox(&mut self.prefs.labels, "Node numbers");
    }

    fn lines_list(&mut self, ui: &mut egui::Ui) {
        let count = self.studio.board().lines().len();
        egui::CollapsingHeader::new(format!("Lines ({count})"))
            .id_salt("lines")
            .show(ui, |ui| {
                for i in 0..count {
                    let nodes = self.studio.board().lines()[i].nodes().to_vec();
                    let label = format!("{}.  {}", i + 1, self.studio.labels(&nodes));
                    let selected = self.studio.selection().line == Some(i);
                    let response = ui.selectable_label(selected, label);
                    if response.hovered() {
                        self.marks.line = Some(i);
                    }
                    if response.clicked() {
                        self.studio.toggle_line(i);
                    }
                }
            });
    }

    fn moves_list(&mut self, ui: &mut egui::Ui) {
        let history = self.studio.game().history();
        egui::CollapsingHeader::new(format!("Moves ({})", history.len()))
            .id_salt("moves")
            .show(ui, |ui| {
                for (i, take) in history.iter().enumerate() {
                    let player = if i % 2 == 0 {
                        Player::First
                    } else {
                        Player::Second
                    };
                    let text = format!(
                        "{}.  {} took {}",
                        i + 1,
                        self.studio.player_name(player),
                        self.studio.labels(take)
                    );
                    ui.label(RichText::new(text).color(MUTED));
                }
            });
    }

    fn solver_details(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Solver")
            .id_salt("solver")
            .show(ui, |ui| {
                let stats = self.solver.stats();
                ui.label(
                    RichText::new(format!(
                        "{} positions cached · {} expanded",
                        stats.cached, stats.expanded
                    ))
                    .color(MUTED)
                    .small(),
                );
                if let Some((what, took)) = self.solver.last {
                    ui.label(
                        RichText::new(format!("Last: {what}, {:.2} s", took.as_secs_f32()))
                            .color(MUTED)
                            .small(),
                    );
                }
                if ui.small_button("Clear cache").clicked() {
                    self.solver.clear_cache();
                }
            });
    }
}

fn header(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
        let points = [
            rect.left_bottom() + egui::vec2(4.0, -5.0),
            rect.center_top() + egui::vec2(0.0, 5.0),
            rect.right_bottom() + egui::vec2(-4.0, -5.0),
        ];
        for i in 0..3 {
            ui.painter()
                .line_segment([points[i], points[(i + 1) % 3]], (1.6, MINT));
        }
        for point in points {
            ui.painter().circle_filled(point, 3.4, MINT);
        }
        ui.label(RichText::new("NIM Studio").strong().size(21.0).color(INK));
    });
    ui.add_space(6.0);
}

fn section(ui: &mut egui::Ui, title: &str, note: &str) {
    ui.add_space(8.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).monospace().size(11.5).color(MINT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(note).color(MUTED).small());
        });
    });
}

/// The width of each of `n` controls sharing the row.
fn split(ui: &egui::Ui, n: usize) -> f32 {
    let n = n as f32;
    (ui.available_width() - (n - 1.0) * ui.spacing().item_spacing.x) / n
}

/// A row of equal buttons choosing one of `options`; returns the one clicked.
fn choice<T: Copy + PartialEq, const N: usize>(
    ui: &mut egui::Ui,
    current: T,
    height: f32,
    options: [(T, RichText, &str); N],
) -> Option<T> {
    let mut chosen = None;
    ui.horizontal(|ui| {
        let width = split(ui, N);
        for (value, label, help) in options {
            let button = egui::Button::new(label).selected(value == current);
            let response = ui.add_sized([width, height], button).on_hover_text(help);
            if response.clicked() {
                chosen = Some(value);
            }
        }
    });
    chosen
}

fn button(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    enabled: bool,
    width: f32,
    help: &str,
) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(label).min_size(egui::vec2(width, 28.0)),
    )
    .on_hover_text(help)
    .clicked()
}

fn shortcuts(ui: &mut egui::Ui, mode: Mode) {
    let rows: &[(&str, &str)] = match mode {
        Mode::Edit => &[
            ("Click", "add a node, select, or clear"),
            ("Shift-click", "add and select a node"),
            ("Shift-drag", "draw a line through nodes"),
            ("Drag", "move nodes, or box-select"),
            ("Right-click", "delete a node or line"),
            ("L / Enter", "line through the selection"),
            ("Del / X", "delete the selection"),
            ("Ctrl+A", "select all"),
            ("Ctrl+S / O", "save / open the file"),
        ],
        Mode::Play => &[
            ("Click", "select nodes or a line"),
            ("Drag", "select the nodes crossed"),
            ("Enter / Space", "take the selection"),
            ("H", "hint a winning move"),
            ("N", "new game"),
        ],
    };
    let common: &[(&str, &str)] = &[
        ("G", "reveal the nimber"),
        ("A", "live analysis"),
        ("Ctrl+Z / Y", "undo / redo"),
        ("Esc", "cancel or clear the selection"),
        ("Right/middle drag", "pan"),
        ("Wheel, F", "zoom, fit the board"),
        ("E / P", "edit / play"),
    ];
    egui::CollapsingHeader::new("Shortcuts")
        .id_salt("shortcuts")
        .show(ui, |ui| {
            egui::Grid::new("shortcut_grid")
                .num_columns(2)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    for (keys, action) in rows.iter().chain(common) {
                        ui.label(RichText::new(*keys).monospace().size(11.5).color(INK));
                        ui.label(RichText::new(*action).color(MUTED).small());
                        ui.end_row();
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_fonts_have_the_symbols_used() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        let has = ctx.fonts_mut(|fonts| {
            ['*', '…', '·']
                .into_iter()
                .all(|c| fonts.has_glyph(&egui::FontId::proportional(14.0), c))
        });
        assert!(has);
    }
}
