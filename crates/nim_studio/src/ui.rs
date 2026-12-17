//! The egui pass: the side panel, the canvas with its input, and overlays.

use bevy::math::{Rect, Vec2};
use bevy::prelude::*;
use bevy_egui::egui::{self, Key, PointerButton};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};

use crate::background::Background;
use crate::canvas::{self, AMBER, INK, MUTED, Marks, RED};
use crate::gesture::{Button, Gesture, Pointer};
use crate::panel::{self, Panel, Prefs};
use crate::solver::Solver;
use crate::studio::{Hint, Hit, Mode, Studio};
use crate::view::View;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(EguiPrimaryContextPass, frame);
    }
}

#[derive(Default)]
struct UiState {
    styled: bool,
    gesture: Gesture,
    prefs: Prefs,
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
    if !state.styled {
        panel::theme(&ctx);
        state.styled = true;
    }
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
        .frame(egui::Frame::new().fill(panel::PANEL).inner_margin(16))
        .show(&mut root, |ui| {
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
            canvas::paint(
                &painter,
                &studio,
                &view,
                &state.gesture,
                &marks,
                state.prefs.labels,
                time.elapsed_secs_f64(),
            );
            overlays(&ctx, &painter, rect, &mut studio);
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

/// The turn, the result of a game, notices and a line of help.
fn overlays(ctx: &egui::Context, painter: &egui::Painter, rect: egui::Rect, studio: &mut Studio) {
    let pill = |pos: egui::Pos2, anchor: egui::Align2, text: &str, colour: egui::Color32| {
        let galley =
            painter.layout_no_wrap(text.to_owned(), egui::FontId::proportional(14.0), colour);
        let size = galley.size() + egui::vec2(24.0, 12.0);
        let frame = anchor.anchor_size(pos, size);
        painter.rect_filled(frame, 14.0, panel::PANEL.gamma_multiply(0.92));
        painter.galley(frame.center() - galley.size() / 2.0, galley, colour);
    };

    if studio.mode() == Mode::Play && !studio.board().is_empty() && studio.winner().is_none() {
        let colour = if studio.is_bot_turn() { MUTED } else { INK };
        pill(
            rect.center_top() + egui::vec2(0.0, 16.0),
            egui::Align2::CENTER_TOP,
            &studio.turn_text(),
            colour,
        );
    }

    if let Some(mut headline) = studio.winner_text() {
        if studio.winner().is_some_and(|winner| !studio.is_bot(winner)) {
            headline.push('!');
        }
        egui::Area::new("game_over".into())
            .order(egui::Order::Foreground)
            .fixed_pos(rect.center_top() + egui::vec2(0.0, 16.0))
            .pivot(egui::Align2::CENTER_TOP)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(16)
                    .corner_radius(10)
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(headline)
                                    .size(22.0)
                                    .strong()
                                    .color(AMBER),
                            );
                            ui.label(
                                egui::RichText::new("Whoever takes the last node wins.")
                                    .color(MUTED),
                            );
                            ui.add_space(6.0);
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
        let colour = if notice.error { RED } else { INK };
        pill(
            rect.center_bottom() - egui::vec2(0.0, 40.0),
            egui::Align2::CENTER_BOTTOM,
            &notice.text,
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
        MUTED.gamma_multiply(0.85),
    );
}
