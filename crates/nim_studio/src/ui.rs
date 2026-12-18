//! The egui pass: the side panel, the canvas with its input, and overlays.

use bevy::math::{Rect, Vec2};
use bevy::prelude::*;
use bevy_egui::egui::{self, Key, PointerButton};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};

use crate::background::Background;
use crate::canvas::{self, Marks, Motion};
use crate::gesture::{Button, Gesture, Pointer};
use crate::model::Player;
use crate::panel::{self, Panel, Prefs};
use crate::solver::Solver;
use crate::studio::{Hint, Hit, Mode, Opponent, Studio};
use crate::theme::{self, GREEN, GROUND, INK, MUTED, PANEL, RED, YELLOW};
use crate::view::View;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(EguiPrimaryContextPass, frame);
    }
}

#[derive(Default)]
struct UiState {
    grain: Option<egui::TextureHandle>,
    gesture: Gesture,
    prefs: Prefs,
    motion: Motion,
    /// The game moment last shown above the board, and when it began.
    moment: ((Mode, usize, Option<Player>), f64),
}

fn frame(
    mut contexts: EguiContexts,
    mut studio: ResMut<Studio>,
    mut solver: ResMut<Solver>,
    mut view: ResMut<View>,
    mut background: ResMut<Background>,
    mut state: Local<UiState>,
    time: Res<Time>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    let state = &mut *state;
    let now = time.elapsed_secs_f64();
    // Fonts set now are only usable from the next pass, so the first pass
    // only sets up the look.
    let Some(grain) = state.grain.as_ref().map(egui::TextureHandle::id) else {
        theme::apply(&ctx);
        state.grain = Some(grain_texture(&ctx));
        ctx.request_repaint();
        return Ok(());
    };
    // A click that closes a menu must not also act on the board.
    let popup_open = egui::Popup::is_any_open(&ctx);
    let mut marks = Marks::default();

    let mut root = egui::Ui::new(
        ctx.clone(),
        "root".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    egui::Panel::left("panel")
        .exact_size(panel::WIDTH)
        .resizable(false)
        .frame(egui::Frame::new().fill(PANEL).inner_margin(16))
        .show(&mut root, |ui| {
            let rect = ui.max_rect().expand(16.0);
            paint_grain(&ui.painter().with_clip_rect(rect), rect, grain, now);
            Panel {
                studio: &mut studio,
                solver: &mut solver,
                background: &mut background,
                prefs: &mut state.prefs,
                marks: &mut marks,
            }
            .show(ui);
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(&mut root, |ui| {
            let rect = ui.max_rect();
            let response = ui.interact(rect, ui.id().with("canvas"), egui::Sense::click_and_drag());
            view.canvas = Rect::new(rect.min.x, rect.min.y, rect.max.x, rect.max.y);
            if studio.take_fit_request() && !view.fit(studio.board().bounds()) {
                studio.request_fit();
            }
            if !ctx.text_edit_focused() {
                shortcuts(&ctx, &mut studio, &mut state.gesture, &mut state.prefs);
            }
            let hovered = response.hovered() && !popup_open;
            pointer(
                &ctx,
                hovered,
                &mut studio,
                &mut view,
                &mut state.gesture,
                &mut marks,
            );

            if let Some(Hint::Move { nodes, .. }) = studio.hint(&solver) {
                marks.hint = nodes;
            }
            let painter = ui.painter_at(rect);
            paint_grain(&painter, rect, grain, now);
            if state.motion.update(&studio, now) {
                ctx.request_repaint();
            }
            canvas::paint(
                &painter,
                &studio,
                &view,
                &state.gesture,
                &marks,
                &state.motion,
                state.prefs.labels,
                now,
            );
            let moment = (
                studio.mode(),
                studio.game().history().len(),
                studio.winner(),
            );
            if moment != state.moment.0 {
                state.moment = (moment, now);
            }
            let age = (now - state.moment.1) as f32;
            if age < ENTRANCE_SECONDS {
                ctx.request_repaint();
            }
            overlays(&ctx, &painter, rect, &mut studio, age);
        });

    // Buttons keep keyboard focus after a click, which would swallow
    // shortcuts such as Space; only text fields should hold on to it.
    if !ctx.text_edit_focused()
        && let Some(id) = ctx.memory(|memory| memory.focused())
    {
        ctx.memory_mut(|memory| memory.surrender_focus(id));
    }
    Ok(())
}

/// A tile of film grain: sparse light and dark specks.
fn grain_texture(ctx: &egui::Context) -> egui::TextureHandle {
    const SIDE: usize = 96;
    let pixels = (0..SIDE * SIDE)
        .map(|i| match canvas::noise(i as u32, 17, 3) {
            v if v > 0.55 => egui::Color32::from_white_alpha((v * 20.0) as u8),
            v if v < -0.4 => egui::Color32::from_black_alpha((-v * 60.0) as u8),
            _ => egui::Color32::TRANSPARENT,
        })
        .collect();
    let options = egui::TextureOptions {
        magnification: egui::TextureFilter::Nearest,
        minification: egui::TextureFilter::Nearest,
        wrap_mode: egui::TextureWrapMode::Repeat,
        mipmap_mode: None,
    };
    ctx.load_texture(
        "grain",
        egui::ColorImage::new([SIDE, SIDE], pixels),
        options,
    )
}

/// Tiles the grain over `rect`, shifted with each boil frame so it shimmers
/// whenever the window redraws.
fn paint_grain(painter: &egui::Painter, rect: egui::Rect, grain: egui::TextureId, time: f64) {
    let tile = 96.0 * theme::GRAIN_PIXEL;
    let shift = theme::boil(time) as f32 * 0.37;
    let uv = egui::Rect::from_min_size(egui::pos2(shift, shift * 1.7), rect.size() / tile);
    painter.image(grain, rect, uv, egui::Color32::WHITE);
}

/// Seconds the turn banner takes to drop in after a move.
const ENTRANCE_SECONDS: f32 = 0.25;

fn pointer(
    ctx: &egui::Context,
    hovered: bool,
    studio: &mut Studio,
    view: &mut View,
    gesture: &mut Gesture,
    marks: &mut Marks,
) {
    const BUTTONS: [(PointerButton, Button); 3] = [
        (PointerButton::Primary, Button::Primary),
        (PointerButton::Secondary, Button::Secondary),
        (PointerButton::Middle, Button::Middle),
    ];
    let (input, scroll, zoom) = ctx.input(|i| {
        let p = &i.pointer;
        let buttons = |state: fn(&egui::PointerState, PointerButton) -> bool| {
            BUTTONS
                .iter()
                .filter(|&&(egui, _)| state(p, egui))
                .map(|&(_, ours)| ours)
                .collect()
        };
        let input = Pointer {
            pos: p.latest_pos().map(|pos| Vec2::new(pos.x, pos.y)),
            hovered,
            pressed: buttons(egui::PointerState::button_pressed),
            down: buttons(egui::PointerState::button_down),
            shift: i.modifiers.shift,
        };
        (input, i.smooth_scroll_delta.y, i.zoom_delta())
    });
    gesture.update(&input, studio, view);

    let Some(pos) = input.pos.filter(|_| hovered) else {
        return;
    };
    let factor = (scroll * 0.0025).exp() * zoom;
    if factor != 1.0 {
        view.zoom_at(pos, factor);
    }
    let hit = studio.hit(view.to_world(pos), view.scale);
    let actionable = studio.can_select() && gesture.is_idle();
    if actionable && hit != Hit::Empty {
        marks.hover = Some(hit);
    }
    let icon = if gesture.is_panning() || gesture.is_moving() {
        egui::CursorIcon::Grabbing
    } else if gesture.stroke().is_some() || gesture.marquee().is_some() {
        egui::CursorIcon::Crosshair
    } else if !actionable {
        egui::CursorIcon::Default
    } else {
        match (studio.mode(), hit) {
            (Mode::Edit, Hit::Node(_)) => egui::CursorIcon::Grab,
            (_, Hit::Node(_) | Hit::Line(_)) => egui::CursorIcon::PointingHand,
            (Mode::Edit, Hit::Empty) => egui::CursorIcon::Crosshair,
            (Mode::Play, Hit::Empty) => egui::CursorIcon::Default,
        }
    };
    ctx.set_cursor_icon(icon);
}

fn shortcuts(ctx: &egui::Context, studio: &mut Studio, gesture: &mut Gesture, prefs: &mut Prefs) {
    let (command, shift, pressed) = ctx.input(|i| {
        let keys: Vec<Key> = i
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Key {
                    key, pressed: true, ..
                } => Some(*key),
                _ => None,
            })
            .collect();
        (i.modifiers.command, i.modifiers.shift, keys)
    });
    for key in pressed {
        match (command, key) {
            (true, Key::Z) if shift => studio.redo(),
            (true, Key::Z) => studio.undo(),
            (true, Key::Y) => studio.redo(),
            (true, Key::A) => studio.select_all(),
            (true, Key::S) => studio.save(&prefs.path),
            (true, Key::O) => studio.load(&prefs.path),
            (true, _) => {}
            (false, Key::Escape) => {
                if !gesture.cancel(studio) {
                    studio.clear_selection();
                }
            }
            (false, Key::F) => studio.request_fit(),
            (false, Key::G) => studio.toggle_reveal(),
            (false, Key::A) => studio.toggle_analysis(),
            (false, Key::E) => switch(studio, gesture, Mode::Edit),
            (false, Key::P) => switch(studio, gesture, Mode::Play),
            (false, key) => match studio.mode() {
                Mode::Edit => match key {
                    Key::L | Key::Enter => {
                        studio.make_line_from_selection();
                    }
                    Key::Delete | Key::Backspace | Key::X => studio.delete_selection(),
                    _ => {}
                },
                Mode::Play => match key {
                    Key::Enter | Key::Space => {
                        studio.take();
                    }
                    Key::H => studio.toggle_hint(),
                    Key::N => studio.new_game(),
                    _ => {}
                },
            },
        }
    }
}

fn switch(studio: &mut Studio, gesture: &mut Gesture, mode: Mode) {
    if studio.mode() != mode {
        gesture.cancel(studio);
        *gesture = Gesture::Idle;
        studio.set_mode(mode);
    }
}

/// The colour of `player` in turn and result messages.
fn player_colour(studio: &Studio, player: Player) -> egui::Color32 {
    if studio.is_bot(player) {
        MUTED
    } else {
        theme::player_colour(player == Player::First)
    }
}

/// The turn, the result of a game, notices and a line of help. `age` is the
/// time since the last move, to let the turn banner drop in.
fn overlays(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: egui::Rect,
    studio: &mut Studio,
    age: f32,
) {
    let entrance = (age / ENTRANCE_SECONDS).clamp(0.0, 1.0);
    let drop = egui::vec2(0.0, 16.0 - 10.0 * (1.0 - entrance).powi(2));
    // A flat tag with a coloured border and a block in front of the text.
    let tag = |pos: egui::Pos2, anchor: egui::Align2, text: &str, font, colour: egui::Color32| {
        let galley = painter.layout_no_wrap(text.to_owned(), font, INK);
        let size = galley.size() + egui::vec2(48.0, 18.0);
        let frame = anchor.anchor_size(pos, size);
        painter.rect(
            frame,
            0.0,
            PANEL,
            egui::Stroke::new(2.0, colour),
            egui::StrokeKind::Inside,
        );
        let block = egui::Rect::from_center_size(
            frame.left_center() + egui::vec2(15.0, 0.0),
            egui::vec2(8.0, 8.0),
        );
        painter.rect_filled(block, 0.0, colour);
        painter.galley(
            frame.center() + egui::vec2(8.0, 0.0) - galley.size() / 2.0,
            galley,
            INK,
        );
    };

    if studio.mode() == Mode::Play && !studio.board().is_empty() && studio.winner().is_none() {
        let colour = player_colour(studio, studio.game().to_move());
        tag(
            rect.center_top() + drop,
            egui::Align2::CENTER_TOP,
            &studio.turn_text(),
            theme::display(16.0),
            colour,
        );
    }

    if let Some(winner) = studio.winner() {
        let mut headline = studio.winner_text().unwrap_or_default();
        let colour = if studio.opponent == Opponent::Human {
            YELLOW
        } else if studio.is_bot(winner) {
            RED
        } else {
            headline.push('!');
            GREEN
        };
        egui::Area::new("game_over".into())
            .order(egui::Order::Foreground)
            .fixed_pos(rect.center_top() + drop + egui::vec2(0.0, 8.0))
            .pivot(egui::Align2::CENTER_TOP)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(GROUND)
                    .stroke(egui::Stroke::new(3.0, colour))
                    .inner_margin(egui::Margin::symmetric(28, 18))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(headline)
                                    .font(theme::display(32.0))
                                    .color(colour),
                            );
                            ui.label(
                                egui::RichText::new("Whoever takes the last node wins.")
                                    .color(MUTED),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button("New game").on_hover_text("N").clicked() {
                                    studio.new_game();
                                }
                                if ui.button("Undo").on_hover_text("Ctrl+Z").clicked() {
                                    studio.undo();
                                }
                                if ui.button("Edit board").on_hover_text("E").clicked() {
                                    studio.set_mode(Mode::Edit);
                                }
                            });
                        });
                    });
            });
    }

    if let Some(notice) = studio.notice() {
        let colour = if notice.error { RED } else { MUTED };
        tag(
            rect.center_bottom() - egui::vec2(0.0, 40.0),
            egui::Align2::CENTER_BOTTOM,
            &notice.text,
            egui::FontId::proportional(14.0),
            colour,
        );
    }

    let help = match studio.mode() {
        Mode::Edit if studio.selection().nodes.len() >= 2 => {
            "L: make a line through the selection   ·   Del: delete   ·   Esc: deselect"
        }
        Mode::Edit => {
            "Click: add node   ·   Shift-drag through nodes: line   ·   Drag: move or box-select   ·   Right-click: delete"
        }
        Mode::Play if !studio.can_select() => "Right or middle drag: pan   ·   Wheel: zoom",
        Mode::Play => "Click or drag across nodes on one line   ·   Space: take   ·   H: hint",
    };
    painter.text(
        rect.left_bottom() + egui::vec2(14.0, -12.0),
        egui::Align2::LEFT_BOTTOM,
        help,
        egui::FontId::proportional(12.5),
        MUTED,
    );
}
