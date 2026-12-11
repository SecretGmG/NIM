//! The side panel and the game-over window.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};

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
    state: ResMut<'w, UiState>,
    time: Res<'w, Time>,
    edit_actions: MessageWriter<'w, EditAction>,
    play_actions: MessageWriter<'w, PlayAction>,
}

fn panel(mut contexts: EguiContexts, mut p: Panel) -> Result {
    let ctx = contexts.ctx_mut()?;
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
        .default_size(310.0)
        .resizable(true)
        .show(&mut root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("NIM Studio");
                mode_switch(ui, &mut p);
                ui.separator();
                match p.mode.get() {
                    Mode::Edit => editor_section(ui, &mut p),
                    Mode::Play => play_section(ui, &mut p),
                }
                ui.separator();
                ui.checkbox(&mut p.state.labels, "Show node numbers");
                feedback(ui, &p);
            });
        });
    p.width.0 = response.response.rect.width();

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
        for (target, label) in [(Mode::Edit, "✏ Edit"), (Mode::Play, "▶ Play")] {
            if ui.selectable_label(mode == target, label).clicked() && mode != target {
                p.next_mode.set(target);
            }
        }
    });
}

fn editor_section(ui: &mut egui::Ui, p: &mut Panel) {
    let selected = p.selection.nodes.len();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(selected >= 2, egui::Button::new("Make line (L)"))
            .clicked()
        {
            p.edit_actions.write(EditAction::MakeLine);
        }
        if ui
            .add_enabled(!p.selection.is_empty(), egui::Button::new("Delete (Del)"))
            .clicked()
        {
            p.edit_actions.write(EditAction::DeleteSelected);
        }
        if ui.button("Select all").clicked() {
            p.edit_actions.write(EditAction::SelectAll);
        }
        if ui.button("Clear board").clicked() {
            p.edit_actions.write(EditAction::Clear);
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(p.history.can_undo(), egui::Button::new("⟲ Undo"))
            .clicked()
        {
            p.edit_actions.write(EditAction::Undo);
        }
        if ui
            .add_enabled(p.history.can_redo(), egui::Button::new("⟳ Redo"))
            .clicked()
        {
            p.edit_actions.write(EditAction::Redo);
        }
        if ui.button("Fit view (F)").clicked() {
            p.fit.0 = true;
        }
    });
    ui.label(format!(
        "{} nodes, {} lines, {selected} selected",
        p.board.nodes().len(),
        p.board.lines().len()
    ));

    ui.separator();
    ui.strong("Presets");
    let preset = &mut p.state.preset;
    egui::ComboBox::from_id_salt("preset")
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
    if ui.button(format!("Load preset ({size} nodes)")).clicked() {
        p.edit_actions.write(EditAction::Preset(p.state.preset));
    }

    ui.separator();
    ui.strong("File");
    ui.text_edit_singleline(&mut p.state.path);
    ui.horizontal(|ui| {
        if ui.button("💾 Save").clicked() {
            p.edit_actions.write(EditAction::Save(p.state.path.clone()));
        }
        if ui.button("📂 Load").clicked() {
            p.edit_actions.write(EditAction::Load(p.state.path.clone()));
        }
    });

    ui.separator();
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
    ui.horizontal(|ui| {
        ui.label("Opponent:");
        ui.radio_value(&mut p.settings.opponent, Opponent::Human, "Human");
        ui.radio_value(&mut p.settings.opponent, Opponent::Bot, "Bot");
    });
    if p.settings.opponent == Opponent::Bot {
        ui.horizontal(|ui| {
            ui.label("First move:");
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
            (Opponent::Bot, false) => "The bot is to move…".to_owned(),
            (Opponent::Human, _) => format!("{} to move", p.settings.name(to_move)),
        };
        ui.label(egui::RichText::new(text).strong().size(16.0));
    }
    ui.horizontal_wrapped(|ui| {
        let can_take = human_turn && !over && !p.selection.nodes.is_empty();
        if ui
            .add_enabled(can_take, egui::Button::new("✔ Take selection (Enter)"))
            .clicked()
        {
            p.play_actions.write(PlayAction::Take);
        }
        if ui
            .add_enabled(!p.selection.nodes.is_empty(), egui::Button::new("Clear"))
            .clicked()
        {
            p.selection.clear();
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(p.game.can_undo(), egui::Button::new("⟲ Undo"))
            .clicked()
        {
            p.play_actions.write(PlayAction::Undo);
        }
        if ui
            .add_enabled(p.game.can_redo(), egui::Button::new("⟳ Redo"))
            .clicked()
        {
            p.play_actions.write(PlayAction::Redo);
        }
        if ui
            .add_enabled(!over, egui::Button::new("💡 Hint (H)"))
            .clicked()
        {
            p.play_actions.write(PlayAction::Hint);
        }
        if ui.button("New game (N)").clicked() {
            p.play_actions.write(PlayAction::NewGame);
        }
    });

    ui.separator();
    ui.checkbox(&mut p.settings.analysis, "Analysis (A)");
    if p.settings.analysis {
        analysis_section(ui, p);
    } else if let Some(indexed) = p.current.position()
        && p.settings.hint_for.as_ref() == Some(&indexed.position)
    {
        hint_status(ui, p);
    }
    solver_status(ui, p);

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
    let indexed = match &p.current.indexed {
        Some(Ok(indexed)) => indexed,
        Some(Err(error)) => {
            ui.colored_label(egui::Color32::LIGHT_RED, error.to_string());
            return;
        }
        None => return,
    };
    let to_move = p.settings.name(p.game.to_move());
    match p.solver.nimber(&indexed.position) {
        Some(0) if indexed.position.is_empty() => {
            ui.label("Nimber 0: the game is over.");
            return;
        }
        Some(nimber) => {
            ui.label(
                egui::RichText::new(format!("Nimber {nimber}"))
                    .size(20.0)
                    .strong(),
            );
            if nimber == 0 {
                ui.colored_label(
                    egui::Color32::LIGHT_RED,
                    format!("{to_move} (to move) loses against perfect play."),
                );
            } else {
                ui.colored_label(
                    egui::Color32::LIGHT_GREEN,
                    format!("{to_move} (to move) can force a win."),
                );
            }
        }
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Computing the nimber…");
            });
        }
    }

    match &p.current.after_selection {
        None => {
            ui.label("Select nodes to see the nimber they leave.");
        }
        Some(Err(error)) => {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("Selection: {error}"));
        }
        Some(Ok(after)) => match p.solver.nimber(after) {
            Some(0) => {
                ui.colored_label(
                    egui::Color32::LIGHT_GREEN,
                    "Selection leaves nimber 0: a winning move ✔",
                );
            }
            Some(nimber) => {
                ui.colored_label(
                    egui::Color32::from_rgb(255, 190, 90),
                    format!("Selection leaves nimber {nimber}: not winning"),
                );
            }
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Evaluating the selection…");
                });
            }
        },
    }

    if let Some(analysis) = p.solver.analysis(&indexed.position) {
        let winning: Vec<_> = analysis.winning_moves().collect();
        ui.label(format!(
            "{} winning of {} distinct moves",
            winning.len(),
            analysis.moves.len()
        ));
        ui.checkbox(&mut p.settings.list_moves, "List winning moves");
        if p.settings.list_moves && !winning.is_empty() {
            let mut chosen = None;
            egui::ScrollArea::vertical()
                .id_salt("winning")
                .max_height(160.0)
                .show(ui, |ui| {
                    for &take in winning.iter().take(200) {
                        let ids = indexed.ids_of(take);
                        if ui
                            .button(format!("Take {}", node_labels(&p.board, &ids)))
                            .clicked()
                        {
                            chosen = Some(ids);
                        }
                    }
                });
            if let Some(ids) = chosen {
                p.play_actions.write(PlayAction::Select(ids));
            }
        }
    }
}

fn hint_status(ui: &mut egui::Ui, p: &Panel) {
    let Some(indexed) = p.current.position() else {
        return;
    };
    match p.solver.analysis(&indexed.position) {
        Some(analysis) if analysis.winning_moves().next().is_some() => {
            ui.colored_label(
                egui::Color32::LIGHT_GREEN,
                "Hint: the green nodes are a winning move.",
            );
        }
        Some(_) => {
            ui.colored_label(
                egui::Color32::LIGHT_RED,
                "No winning move: every move loses against perfect play.",
            );
        }
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Looking for a winning move…");
            });
        }
    }
}

fn solver_status(ui: &mut egui::Ui, p: &mut Panel) {
    let stats = p.solver.stats();
    if let Some((query, elapsed)) = p.solver.running() {
        let description = query.describe();
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(format!("{description}… {:.1} s", elapsed.as_secs_f32()));
        });
        ui.small(format!(
            "{} positions cached, {} expanded",
            stats.cached, stats.expanded
        ));
        if ui.button("⏹ Cancel").clicked() {
            p.solver.stop();
        }
        // Keep the spinner and counters moving.
        ui.ctx().request_repaint();
    } else if p.solver.has_stopped() {
        ui.colored_label(
            egui::Color32::from_rgb(255, 190, 90),
            "Computation cancelled.",
        );
        ui.horizontal(|ui| {
            if ui.button("▶ Resume").clicked() {
                p.solver.resume();
            }
            let bot_stopped = p.current.position().is_some_and(|indexed| {
                p.solver
                    .is_stopped(&Query::BotMove(indexed.position.clone()))
            });
            if bot_stopped && ui.button("Let the bot play a quick move").clicked() {
                p.play_actions.write(PlayAction::QuickBotMove);
            }
        });
    }
    ui.horizontal(|ui| {
        let last = p
            .solver
            .last
            .map(|(what, took)| {
                format!(
                    " Last: {} in {:.2} s.",
                    what.to_lowercase(),
                    took.as_secs_f32()
                )
            })
            .unwrap_or_default();
        ui.small(format!("Cache: {} positions.{last}", stats.cached));
        if ui
            .small_button("Clear")
            .on_hover_text("Forget all cached nimbers")
            .clicked()
        {
            p.solver.clear_cache();
        }
    });
}

fn game_over_window(ctx: &egui::Context, p: &mut Panel, winner: Player) {
    let text = match (p.settings.opponent, p.settings.is_bot(winner)) {
        (Opponent::Bot, true) => "The bot wins!".to_owned(),
        (Opponent::Bot, false) => "You win! 🎉".to_owned(),
        (Opponent::Human, _) => format!("{} wins! 🎉", p.settings.name(winner)),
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
                if ui.button("⟲ Undo").clicked() {
                    p.play_actions.write(PlayAction::Undo);
                }
                if ui.button("✏ Edit board").clicked() {
                    p.next_mode.set(Mode::Edit);
                }
            });
        });
}

/// Paints each node's number onto it.
fn node_numbers(ctx: &egui::Context, p: &Panel) {
    let (camera, transform, projection) = *p.camera;
    if let Projection::Orthographic(ortho) = projection
        && ortho.scale > 1.6
    {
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
                egui::FontId::proportional(12.0),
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
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("controls")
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
