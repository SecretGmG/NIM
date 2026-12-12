//! The side panel and the game-over window.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};

use crate::background::Background;
use crate::editor::{EditAction, EditHistory};
use crate::model::{Board, NodeId, Player};
use crate::play::{Current, CurrentGame, Opponent, PlayAction, PlaySettings};
use crate::presets::Preset;
use crate::solver::{Query, Solver};
use crate::state::{CurrentBoard, Feedback, FitView, Mode, PanelWidth, Selection};

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiState>()
            .add_systems(EguiPrimaryContextPass, panel);
    }
}

/// Values the UI keeps between frames.
#[derive(Resource)]
struct UiState {
    preset: Preset,
    path: String,
    labels: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            preset: Preset::Rect(3, 4),
            path: "board.json".into(),
            labels: true,
        }
    }
}

#[derive(SystemParam)]
struct Panel<'w, 's> {
    camera: Single<
        'w,
        's,
        (
            &'static Camera,
            &'static GlobalTransform,
            &'static Projection,
        ),
        With<Camera2d>,
    >,
    mode: Res<'w, State<Mode>>,
    next_mode: ResMut<'w, NextState<Mode>>,
    board: Res<'w, CurrentBoard>,
    game: Res<'w, CurrentGame>,
    selection: ResMut<'w, Selection>,
    settings: ResMut<'w, PlaySettings>,
    current: Res<'w, Current>,
    solver: ResMut<'w, Solver>,
    history: Res<'w, EditHistory>,
    feedback: Res<'w, Feedback>,
    fit: ResMut<'w, FitView>,
    width: ResMut<'w, PanelWidth>,
    background: ResMut<'w, Background>,
    state: ResMut<'w, UiState>,
    time: Res<'w, Time>,
    edit_actions: MessageWriter<'w, EditAction>,
    play_actions: MessageWriter<'w, PlayAction>,
}

const MINT: egui::Color32 = egui::Color32::from_rgb(118, 224, 202);
const PANEL: egui::Color32 = egui::Color32::from_rgb(19, 26, 39);

fn theme(ctx: &egui::Context) {
    use egui::Color32 as C;
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8., 7.);
        style.spacing.button_padding = egui::vec2(10., 6.);
        style.spacing.interact_size.y = 29.;
        style.spacing.combo_width = 130.;
        style.spacing.text_edit_width = 230.;
        let v = &mut style.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = C::from_rgb(12, 17, 27);
        v.selection.bg_fill = C::from_rgb(32, 76, 77);
        v.selection.stroke = egui::Stroke::new(1., MINT);
        v.widgets.noninteractive.fg_stroke.color = C::from_rgb(177, 192, 212);
        v.widgets.noninteractive.bg_stroke.color = C::from_rgb(42, 53, 71);
        let w = &mut v.widgets;
        for (widget, fill) in [
            (&mut w.inactive, C::from_rgb(32, 43, 61)),
            (&mut w.hovered, C::from_rgb(44, 60, 81)),
            (&mut w.active, C::from_rgb(38, 83, 85)),
            (&mut w.open, C::from_rgb(38, 68, 78)),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = egui::Stroke::NONE;
            widget.fg_stroke.color = C::from_rgb(227, 235, 245);
            widget.corner_radius = 6.into();
        }
    });
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.);
    ui.separator();
    ui.add_space(3.);
    ui.label(egui::RichText::new(title).monospace().size(12.).color(MINT));
}

fn header(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(30., 30.), egui::Sense::hover());
        let points = [
            rect.left_bottom() + egui::vec2(4., -5.),
            rect.center_top() + egui::vec2(0., 5.),
            rect.right_bottom() + egui::vec2(-4., -5.),
        ];
        for i in 0..3 {
            ui.painter()
                .line_segment([points[i], points[(i + 1) % 3]], (1.6, MINT));
        }
        for point in points {
            ui.painter().circle_filled(point, 3.5, MINT);
        }
        ui.label(egui::RichText::new("NIM Studio").strong().size(22.));
    });
    ui.add_space(7.);
}

fn action(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    enabled: bool,
    width: f32,
) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(label).min_size(egui::vec2(width, 31.)),
    )
    .clicked()
}

fn panel(mut contexts: EguiContexts, mut p: Panel, mut styled: Local<bool>) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !*styled {
        theme(ctx);
        *styled = true;
    }
    let mut root = egui::Ui::new(
        ctx.clone(),
        "root".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    if p.state.labels {
        node_numbers(ctx, &p);
    }
    let response = egui::Panel::left("side_panel")
        .exact_size(300.)
        .resizable(false)
        .frame(egui::Frame::new().fill(PANEL).inner_margin(18))
        .show(&mut root, |ui| {
            header(ui);
            mode_switch(ui, &mut p);
            feedback(ui, &p);
            egui::ScrollArea::vertical()
                .id_salt(*p.mode.get())
                .show(ui, |ui| {
                    section(ui, "VIEW");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("background")
                            .width(ui.available_width() - 86.)
                            .selected_text(p.background.name())
                            .show_ui(ui, |ui| {
                                for style in Background::ALL {
                                    ui.selectable_value(&mut *p.background, style, style.name());
                                }
                            })
                            .response
                            .on_hover_text("Background");
                        if action(ui, "Fit view", true, ui.available_width()) {
                            p.fit.0 = true;
                        }
                    });
                    ui.checkbox(&mut p.state.labels, "Node numbers");
                    match p.mode.get() {
                        Mode::Edit => editor_section(ui, &mut p),
                        Mode::Play => play_section(ui, &mut p),
                    }
                });
        });
    // The startup camera fit runs before egui has measured the sidebar.
    if p.width.0 == 0. {
        p.fit.0 = true;
    }
    p.width.0 = response.response.rect.right() * ctx.zoom_factor();

    if *p.mode.get() == Mode::Play
        && let Some(winner) = p.game.winner(&p.board)
    {
        game_over_window(ctx, &mut p, winner);
    }
    Ok(())
}

fn mode_switch(ui: &mut egui::Ui, p: &mut Panel) {
    ui.horizontal(|ui| {
        let mode = *p.mode.get();
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
        for (target, label) in [(Mode::Edit, "Edit"), (Mode::Play, "Play")] {
            let button = egui::Button::new(egui::RichText::new(label).size(15.).strong())
                .selected(mode == target);
            if ui.add_sized([width, 36.], button).clicked() && mode != target {
                p.next_mode.set(target);
            }
        }
    });
}

fn editor_section(ui: &mut egui::Ui, p: &mut Panel) {
    let selected = p.selection.nodes.len();
    section(ui, "BOARD");
    ui.label(format!(
        "{} nodes   ·   {} lines   ·   {selected} selected",
        p.board.nodes().len(),
        p.board.lines().len()
    ));
    ui.label("Click to add or select. Drag to move.\nShift-drag across nodes to draw a line.\nRight-click a node to delete it.");
    let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
    ui.horizontal(|ui| {
        if action(ui, "Make line", selected >= 2, width) {
            p.edit_actions.write(EditAction::MakeLine);
        }
        if action(ui, "Delete", !p.selection.is_empty(), width) {
            p.edit_actions.write(EditAction::DeleteSelected);
        }
    });
    ui.horizontal(|ui| {
        if action(ui, "Select all", true, width) {
            p.edit_actions.write(EditAction::SelectAll);
        }
        if action(ui, "Clear board", true, width) {
            p.edit_actions.write(EditAction::Clear);
        }
    });
    ui.horizontal(|ui| {
        if action(ui, "Undo", p.history.can_undo(), width) {
            p.edit_actions.write(EditAction::Undo);
        }
        if action(ui, "Redo", p.history.can_redo(), width) {
            p.edit_actions.write(EditAction::Redo);
        }
    });
    analysis_section(ui, p);
    section(ui, "PRESET");
    let preset = &mut p.state.preset;
    egui::ComboBox::from_id_salt("preset")
        .width(ui.available_width())
        .selected_text(preset.name())
        .show_ui(ui, |ui| {
            for option in Preset::ALL {
                let same = std::mem::discriminant(preset) == std::mem::discriminant(&option);
                if ui.selectable_label(same, option.name()).clicked() && !same {
                    *preset = option;
                }
            }
        });
    ui.horizontal_wrapped(|ui| {
        for (name, value) in preset.params_mut() {
            ui.label(name);
            ui.add(egui::DragValue::new(value).range(1..=16));
        }
    });
    let size = preset.board().nodes().len();
    if action(
        ui,
        format!("Load preset   ·   {size} nodes"),
        true,
        ui.available_width(),
    ) {
        p.edit_actions.write(EditAction::Preset(p.state.preset));
    }

    ui.separator();
    ui.collapsing("Board file", |ui| {
        ui.text_edit_singleline(&mut p.state.path);
        ui.horizontal(|ui| {
            if ui.button("Save").clicked() {
                p.edit_actions.write(EditAction::Save(p.state.path.clone()));
            }
            if ui.button("Load").clicked() {
                p.edit_actions.write(EditAction::Load(p.state.path.clone()));
            }
        });
    });
    egui::CollapsingHeader::new(format!("Lines ({})", p.board.lines().len()))
        .default_open(false)
        .show(ui, |ui| {
            for (i, line) in p.board.lines().iter().enumerate() {
                let label = format!("Line {}: {}", i + 1, node_labels(&p.board, line.nodes()));
                let selected = p.selection.line == Some(i);
                if ui.selectable_label(selected, label).clicked() {
                    p.selection.line = (!selected).then_some(i);
                }
            }
        });
    controls(
        ui,
        &[
            ("Click empty space", "add a node (Shift: and select it)"),
            ("Click a node", "select / deselect it"),
            ("Drag a node", "move it (or the whole selection)"),
            ("Shift-drag", "draw a line through nodes"),
            ("Right-click a node", "delete it"),
            ("Click a line", "select it"),
            ("L or Enter", "make a line through the selection"),
            ("Del / Backspace / X", "delete selected nodes and line"),
            ("Esc", "clear the selection"),
            ("Ctrl+A", "select all nodes"),
            ("Ctrl+Z / Ctrl+Y", "undo / redo"),
            ("Right or middle drag", "pan"),
            ("Mouse wheel", "zoom"),
            ("F", "fit the board into view"),
        ],
    );
}

fn play_section(ui: &mut egui::Ui, p: &mut Panel) {
    section(ui, "MATCH");
    ui.horizontal(|ui| {
        ui.label("Opponent");
        ui.radio_value(&mut p.settings.opponent, Opponent::Human, "Human");
        ui.radio_value(&mut p.settings.opponent, Opponent::Bot, "Bot");
    });
    if p.settings.opponent == Opponent::Bot {
        ui.horizontal(|ui| {
            ui.label("First move");
            ui.radio_value(&mut p.settings.bot_player, Player::Second, "You");
            ui.radio_value(&mut p.settings.bot_player, Player::First, "Bot");
        });
    }

    ui.separator();
    let to_move = p.game.to_move();
    let over = p.game.winner(&p.board).is_some();
    let human_turn = !p.settings.is_bot(to_move);
    if !over {
        let text = match (p.settings.opponent, human_turn) {
            (Opponent::Bot, true) => "Your move".to_owned(),
            (Opponent::Bot, false) => "Bot thinking…".to_owned(),
            (Opponent::Human, _) => format!("{} to move", p.settings.name(to_move)),
        };
        ui.label(egui::RichText::new(text).strong().size(16.0));
    }
    if human_turn && !p.selection.nodes.is_empty() {
        ui.label(if p.current.additions.is_empty() {
            "No more nodes fit this move."
        } else {
            "Blue rings show nodes you can add."
        });
    } else {
        ui.label("Take nodes on one line. Last move wins.");
    }
    let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
    ui.horizontal(|ui| {
        let selected = p.selection.nodes.len();
        let can_take = human_turn && !over && selected > 0;
        let label = if selected == 0 {
            "Take selection".into()
        } else {
            format!("Take ({selected})")
        };
        if action(ui, label, can_take, width) {
            p.play_actions.write(PlayAction::Take);
        }
        if action(ui, "Clear", selected > 0, width) {
            p.selection.clear();
        }
    });
    ui.horizontal(|ui| {
        if action(ui, "Undo", p.game.can_undo(), width) {
            p.play_actions.write(PlayAction::Undo);
        }
        if action(ui, "Redo", p.game.can_redo(), width) {
            p.play_actions.write(PlayAction::Redo);
        }
    });
    ui.horizontal(|ui| {
        let hinting = p.settings.hint_for.is_some();
        if action(
            ui,
            if hinting { "Hide hint" } else { "Hint" },
            !over && human_turn,
            width,
        ) {
            p.play_actions.write(PlayAction::Hint);
        }
        if action(ui, "New game", true, width) {
            p.play_actions.write(PlayAction::NewGame);
        }
    });
    if p.settings.hint_for.is_some() {
        hint_status(ui, p);
    }
    analysis_section(ui, p);

    egui::CollapsingHeader::new(format!("Moves played ({})", p.game.history().len()))
        .default_open(false)
        .show(ui, |ui| {
            for (i, take) in p.game.history().iter().enumerate() {
                let player = if i % 2 == 0 {
                    Player::First
                } else {
                    Player::Second
                };
                ui.label(format!(
                    "{}. {} took {}",
                    i + 1,
                    p.settings.name(player),
                    node_labels(&p.board, take)
                ));
            }
        });
    controls(
        ui,
        &[
            ("Click a node", "select / deselect it"),
            ("Click a line", "select all its remaining nodes"),
            ("Enter / Space", "take the selection"),
            ("Esc", "clear the selection"),
            ("Ctrl+Z / Ctrl+Y", "undo / redo"),
            ("H", "hint: highlight a winning move"),
            ("A", "toggle analysis"),
            ("N", "new game"),
            ("Right or middle drag, wheel", "pan, zoom"),
        ],
    );
}

fn analysis_section(ui: &mut egui::Ui, p: &mut Panel) {
    section(ui, "ANALYSIS");
    let playing = *p.mode.get() == Mode::Play;
    let indexed = match &p.current.indexed {
        Some(Ok(indexed)) => indexed,
        Some(Err(error)) => {
            ui.colored_label(egui::Color32::LIGHT_RED, error.to_string());
            return;
        }
        None => return,
    };
    let position = &indexed.position;
    let requested = p.settings.nimber_for.as_ref() == Some(position);
    let detailed = playing && p.settings.analysis;
    if requested || detailed {
        ui.horizontal(|ui| {
            ui.label("Nimber");
            let value = p
                .solver
                .nimber(position)
                .map_or_else(|| "…".into(), |n| n.to_string());
            ui.label(egui::RichText::new(value).monospace().size(21.).color(MINT));
            if !detailed && ui.small_button("Hide").clicked() {
                p.settings.nimber_for = None;
            }
        });
    } else if action(ui, "Compute nimber", true, ui.available_width()) {
        p.settings.nimber_for = Some(position.clone());
    }

    if playing {
        ui.checkbox(&mut p.settings.analysis, "Move analysis  (A)")
            .on_hover_text("Evaluate the selection and reveal winning move counts");
        if p.settings.analysis {
            if let Some(Ok(after)) = &p.current.after_selection {
                let value = p
                    .solver
                    .nimber(after)
                    .map_or_else(|| "…".into(), |n| n.to_string());
                ui.label(format!("After selection   {value}"));
            }
            if let Some(analysis) = p.solver.analysis(position) {
                let wins = analysis.winning_moves().count();
                let summary = format!("Winning moves   {wins} / {}", analysis.moves.len());
                if wins == 0 {
                    ui.label(summary);
                } else {
                    egui::CollapsingHeader::new(summary)
                        .id_salt(("winning", position))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("winning_list")
                                .max_height(145.)
                                .show(ui, |ui| {
                                    for take in analysis.winning_moves().take(200) {
                                        let ids = indexed.ids_of(take);
                                        let label =
                                            format!("Select {}", node_labels(&p.board, &ids));
                                        if action(
                                            ui,
                                            label,
                                            !p.settings.is_bot(p.game.to_move()),
                                            ui.available_width(),
                                        ) {
                                            p.play_actions.write(PlayAction::Select(ids));
                                        }
                                    }
                                    if wins > 200 {
                                        ui.small("Showing the first 200 moves");
                                    }
                                });
                        });
                }
            }
        }
    }
    solver_status(ui, p);
}

fn hint_status(ui: &mut egui::Ui, p: &Panel) {
    let Some(indexed) = p.current.position() else {
        return;
    };
    match p.solver.analysis(&indexed.position) {
        Some(analysis) if analysis.winning_moves().next().is_some() => {
            let hint = crate::render::hinted_nodes(
                p.mode.get(),
                &p.settings,
                &p.current,
                &p.solver,
                &p.selection,
            );
            if hint.is_empty() {
                ui.label("Clear the selection to see a winning move.");
            } else if hint.len() == p.selection.nodes.len() {
                ui.colored_label(egui::Color32::LIGHT_GREEN, "This selection wins.");
            } else {
                ui.colored_label(
                    egui::Color32::LIGHT_GREEN,
                    "Add the green nodes for a winning move.",
                );
            }
        }
        Some(_) => {
            ui.colored_label(
                egui::Color32::LIGHT_RED,
                "No winning move: every move loses against perfect play.",
            );
        }
        None => {}
    }
}

fn solver_status(ui: &mut egui::Ui, p: &mut Panel) {
    if let Some((query, elapsed)) = p.solver.running() {
        let description = query.describe();
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(format!("{description}… {:.1} s", elapsed.as_secs_f32()));
        });
        if ui.small_button("Cancel").clicked() {
            p.solver.stop();
        }
        ui.ctx().request_repaint();
    } else if p.solver.has_stopped() {
        ui.horizontal(|ui| {
            ui.label("Computation paused");
            if ui.button("Resume").clicked() {
                p.solver.resume();
            }
        });
        let bot_stopped = *p.mode.get() == Mode::Play
            && p.current.position().is_some_and(|indexed| {
                p.solver
                    .is_stopped(&Query::BotMove(indexed.position.clone()))
            });
        if bot_stopped && ui.button("Let the bot play a quick move").clicked() {
            p.play_actions.write(PlayAction::QuickBotMove);
        }
    }
    if p.solver.last.is_some() || p.solver.running().is_some() || p.solver.has_stopped() {
        ui.collapsing("Solver details", |ui| {
            let stats = p.solver.stats();
            ui.small(format!(
                "{} cached   ·   {} expanded",
                stats.cached, stats.expanded
            ));
            if let Some((what, took)) = p.solver.last {
                ui.small(format!("{what}   ·   {:.2} s", took.as_secs_f32()));
            }
            if ui.small_button("Clear cache").clicked() {
                p.solver.clear_cache();
            }
        });
    }
}

fn game_over_window(ctx: &egui::Context, p: &mut Panel, winner: Player) {
    let text = match (p.settings.opponent, p.settings.is_bot(winner)) {
        (Opponent::Bot, true) => "The bot wins!".to_owned(),
        (Opponent::Bot, false) => "You win!".to_owned(),
        (Opponent::Human, _) => format!("{} wins!", p.settings.name(winner)),
    };
    egui::Window::new("Game over")
        .anchor(egui::Align2::CENTER_TOP, [p.width.0 / 2.0, 24.0])
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(egui::RichText::new(text).size(24.0).strong());
            ui.label("Whoever takes the last node wins.");
            ui.horizontal(|ui| {
                if ui.button("New game").clicked() {
                    p.play_actions.write(PlayAction::NewGame);
                }
                if ui.button("Undo").clicked() {
                    p.play_actions.write(PlayAction::Undo);
                }
                if ui.button("Edit board").clicked() {
                    p.next_mode.set(Mode::Edit);
                }
            });
        });
}

/// Paints each node's number onto it.
fn node_numbers(ctx: &egui::Context, p: &Panel) {
    let (camera, transform, projection) = *p.camera;
    let Projection::Orthographic(ortho) = projection else {
        return;
    };
    if ortho.scale > 1.6 {
        return; // Too small to read.
    }
    let playing = *p.mode.get() == Mode::Play;
    let painter = ctx.layer_painter(egui::LayerId::background());
    for (i, node) in p.board.nodes().iter().enumerate() {
        if playing && p.game.is_taken(node.id) {
            continue;
        }
        if let Ok(screen) = camera.world_to_viewport(transform, node.pos.extend(0.0)) {
            painter.text(
                egui::pos2(screen.x, screen.y),
                egui::Align2::CENTER_CENTER,
                (i + 1).to_string(),
                egui::FontId::monospace((10. / ortho.scale).clamp(10., 22.)),
                egui::Color32::from_gray(35),
            );
        }
    }
}

fn feedback(ui: &mut egui::Ui, p: &Panel) {
    if let Some(message) = p.feedback.current(&p.time) {
        let colour = if message.is_error {
            egui::Color32::LIGHT_RED
        } else {
            egui::Color32::LIGHT_BLUE
        };
        ui.colored_label(colour, &message.text);
        ui.ctx().request_repaint();
    }
}

fn controls(ui: &mut egui::Ui, rows: &[(&str, &str)]) {
    egui::CollapsingHeader::new("Controls")
        .default_open(false)
        .show(ui, |ui| {
            egui::Grid::new("controls")
                .max_col_width((ui.available_width() - 12.) / 2.)
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for (keys, action) in rows {
                        ui.strong(*keys);
                        ui.label(*action);
                        ui.end_row();
                    }
                });
        });
}

/// Nodes as "#k", numbered by their position on the board (from 1).
fn node_labels(board: &Board, ids: &[NodeId]) -> String {
    let mut numbers: Vec<usize> = ids
        .iter()
        .filter_map(|&id| board.nodes().iter().position(|node| node.id == id))
        .map(|i| i + 1)
        .collect();
    numbers.sort_unstable();
    numbers
        .iter()
        .map(|n| format!("#{n}"))
        .collect::<Vec<_>>()
        .join(" ")
}
