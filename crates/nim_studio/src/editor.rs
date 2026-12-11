//! Drawing boards: adding, moving, connecting and deleting nodes.

use std::path::Path;

use bevy::prelude::*;
use bevy_egui::input::egui_wants_any_keyboard_input;

use crate::model::{Board, BoardFile, NodeId};
use crate::presets::Preset;
use crate::state::{CurrentBoard, Feedback, FitView, Mode, Pointer, Selection};

pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EditHistory>()
            .add_message::<EditAction>()
            .add_systems(OnEnter(Mode::Edit), |mut selection: ResMut<Selection>| {
                selection.clear()
            })
            .add_systems(
                Update,
                (
                    (
                        mouse_input,
                        keyboard_input.run_if(not(egui_wants_any_keyboard_input)),
                    ),
                    apply_actions,
                )
                    .chain()
                    .run_if(in_state(Mode::Edit)),
            );
    }
}

/// Editor commands, sent by shortcuts and by the UI.
#[derive(Message, Clone, Debug)]
pub enum EditAction {
    MakeLine,
    DeleteSelected,
    SelectAll,
    Clear,
    Undo,
    Redo,
    Preset(Preset),
    Save(String),
    Load(String),
}

/// Snapshots of the board for undo and redo.
#[derive(Resource, Default)]
pub struct EditHistory {
    undo: Vec<Board>,
    redo: Vec<Board>,
}

impl EditHistory {
    const LIMIT: usize = 200;

    /// Records `board` before it changes.
    pub fn checkpoint(&mut self, board: &Board) {
        if self.undo.len() == Self::LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(board.clone());
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// A node drag in progress.
#[derive(Default)]
struct Drag {
    node: Option<NodeId>,
    start: Vec2,
    moved: bool,
    origins: Vec<(NodeId, Vec2)>,
}

/// Dragging further than this (in pixels) moves nodes instead of selecting.
const DRAG_THRESHOLD: f32 = 4.0;

fn mouse_input(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    pointer: Res<Pointer>,
    mut board: ResMut<CurrentBoard>,
    mut selection: ResMut<Selection>,
    mut history: ResMut<EditHistory>,
    mut drag: Local<Drag>,
) {
    if buttons.just_released(MouseButton::Left) {
        if let Some(node) = drag.node.take()
            && !drag.moved
        {
            selection.toggle(node);
        }
        return;
    }
    let Some(world) = pointer.world else { return };

    if buttons.just_pressed(MouseButton::Left) {
        if let Some(node) = pointer.node {
            // Dragging a selected node moves the whole selection.
            let moving = if selection.contains(node) {
                selection.nodes.clone()
            } else {
                vec![node]
            };
            *drag = Drag {
                node: Some(node),
                start: world,
                moved: false,
                origins: moving
                    .iter()
                    .filter_map(|&id| Some((id, board.pos(id)?)))
                    .collect(),
            };
        } else if let Some(line) = pointer.line {
            selection.line = (selection.line != Some(line)).then_some(line);
        } else {
            history.checkpoint(&board);
            let id = board.add_node(world);
            if shift(&keys) {
                selection.nodes.push(id);
            }
        }
        return;
    }

    if buttons.pressed(MouseButton::Left) && drag.node.is_some() {
        let offset = world - drag.start;
        if !drag.moved && offset.length() > DRAG_THRESHOLD * pointer.scale {
            drag.moved = true;
            history.checkpoint(&board);
        }
        if drag.moved {
            for &(id, origin) in &drag.origins {
                board.move_node(id, origin + offset);
            }
        }
    }
}

fn shift(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
}

fn ctrl(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ])
}

fn keyboard_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut selection: ResMut<Selection>,
    mut fit: ResMut<FitView>,
    mut actions: MessageWriter<EditAction>,
) {
    let pressed = |key| keys.just_pressed(key);
    if ctrl(&keys) {
        if pressed(KeyCode::KeyZ) {
            actions.write(if shift(&keys) {
                EditAction::Redo
            } else {
                EditAction::Undo
            });
        } else if pressed(KeyCode::KeyY) {
            actions.write(EditAction::Redo);
        } else if pressed(KeyCode::KeyA) {
            actions.write(EditAction::SelectAll);
        }
        return;
    }
    if pressed(KeyCode::KeyL) || pressed(KeyCode::Enter) || pressed(KeyCode::NumpadEnter) {
        actions.write(EditAction::MakeLine);
    }
    if pressed(KeyCode::Delete) || pressed(KeyCode::Backspace) || pressed(KeyCode::KeyX) {
        actions.write(EditAction::DeleteSelected);
    }
    if pressed(KeyCode::Escape) && !selection.is_empty() {
        selection.clear();
    }
    if pressed(KeyCode::KeyF) {
        fit.0 = true;
    }
}

fn apply_actions(
    mut actions: MessageReader<EditAction>,
    mut board: ResMut<CurrentBoard>,
    mut selection: ResMut<Selection>,
    mut history: ResMut<EditHistory>,
    mut feedback: ResMut<Feedback>,
    mut fit: ResMut<FitView>,
    time: Res<Time>,
) {
    for action in actions.read() {
        match action {
            EditAction::MakeLine => {
                let mut next = board.0.clone();
                match next.add_line(selection.nodes.iter().copied()) {
                    Ok(line) => {
                        history.checkpoint(&board);
                        board.0 = next;
                        selection.nodes.clear();
                        selection.line = Some(line);
                    }
                    Err(error) => feedback.error(
                        &time,
                        format!("Cannot make a line: {error}"),
                        selection.nodes.clone(),
                    ),
                }
            }
            EditAction::DeleteSelected => {
                if selection.is_empty() {
                    feedback.info(&time, "Select nodes or a line to delete");
                    continue;
                }
                history.checkpoint(&board);
                // Delete the line first: removing nodes renumbers lines.
                if let Some(line) = selection.line {
                    board.remove_line(line);
                }
                board.remove_nodes(&selection.nodes);
                selection.clear();
            }
            EditAction::SelectAll => {
                selection.nodes = board.nodes().iter().map(|node| node.id).collect();
            }
            EditAction::Clear => {
                history.checkpoint(&board);
                board.0 = Board::default();
                selection.clear();
            }
            EditAction::Undo | EditAction::Redo => {
                let undo = matches!(action, EditAction::Undo);
                let history = &mut *history;
                let (from, to) = if undo {
                    (&mut history.undo, &mut history.redo)
                } else {
                    (&mut history.redo, &mut history.undo)
                };
                match from.pop() {
                    Some(previous) => {
                        to.push(std::mem::replace(&mut board.0, previous));
                        selection.clear();
                    }
                    None => feedback.info(
                        &time,
                        if undo {
                            "Nothing to undo"
                        } else {
                            "Nothing to redo"
                        },
                    ),
                }
            }
            EditAction::Preset(preset) => {
                history.checkpoint(&board);
                board.0 = preset.board();
                selection.clear();
                fit.0 = true;
            }
            EditAction::Save(path) => match save(&board, Path::new(path)) {
                Ok(()) => feedback.info(&time, format!("Saved {path}")),
                Err(error) => {
                    feedback.error(&time, format!("Could not save {path}: {error}"), Vec::new())
                }
            },
            EditAction::Load(path) => match load(Path::new(path)) {
                Ok(loaded) => {
                    history.checkpoint(&board);
                    board.0 = loaded;
                    selection.clear();
                    fit.0 = true;
                    feedback.info(&time, format!("Loaded {path}"));
                }
                Err(error) => {
                    feedback.error(&time, format!("Could not load {path}: {error}"), Vec::new())
                }
            },
        }
    }
}

fn save(board: &Board, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let json = serde_json::to_string_pretty(&board.to_file())?;
    std::fs::write(path, json)?;
    Ok(())
}

fn load(path: &Path) -> Result<Board, Box<dyn std::error::Error>> {
    let file: BoardFile = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    Ok(Board::from_file(&file))
}
