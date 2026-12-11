//! Resources shared by the editor, play mode, rendering and the UI.

use bevy::prelude::*;

use crate::model::{Board, NodeId};

#[derive(States, Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    #[default]
    Edit,
    Play,
}

/// The board being edited and played on.
#[derive(Resource, Default, Deref, DerefMut)]
pub struct CurrentBoard(pub Board);

/// Selected nodes (in selection order) and, in the editor, a selected line.
#[derive(Resource, Default, Debug)]
pub struct Selection {
    pub nodes: Vec<NodeId>,
    pub line: Option<usize>,
}

impl Selection {
    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains(&id)
    }

    pub fn toggle(&mut self, id: NodeId) {
        match self.nodes.iter().position(|&other| other == id) {
            Some(i) => {
                self.nodes.remove(i);
            }
            None => self.nodes.push(id),
        }
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.line = None;
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.line.is_none()
    }
}

/// What lies under the mouse cursor this frame.
#[derive(Resource, Default, Debug)]
pub struct Pointer {
    /// The cursor in world coordinates, if it is over the board (not the UI).
    pub world: Option<Vec2>,
    /// World units per logical pixel at the current zoom.
    pub scale: f32,
    pub node: Option<NodeId>,
    pub line: Option<usize>,
}

/// A short message for the user, optionally flashing some nodes.
#[derive(Resource, Default)]
pub struct Feedback {
    pub message: Option<Notice>,
    pub flash: Vec<NodeId>,
    flash_until: f32,
}

pub struct Notice {
    pub text: String,
    pub is_error: bool,
    pub until: f32,
}

impl Feedback {
    pub fn info(&mut self, time: &Time, text: impl Into<String>) {
        self.set(time, text.into(), false, Vec::new());
    }

    pub fn error(&mut self, time: &Time, text: impl Into<String>, flash: Vec<NodeId>) {
        self.set(time, text.into(), true, flash);
    }

    fn set(&mut self, time: &Time, text: String, is_error: bool, flash: Vec<NodeId>) {
        let now = time.elapsed_secs();
        self.message = Some(Notice {
            text,
            is_error,
            until: now + 4.0,
        });
        self.flash = flash;
        self.flash_until = now + 0.8;
    }

    pub fn is_flashing(&self, id: NodeId, time: &Time) -> bool {
        time.elapsed_secs() < self.flash_until && self.flash.contains(&id)
    }

    pub fn current(&self, time: &Time) -> Option<&Notice> {
        self.message
            .as_ref()
            .filter(|message| time.elapsed_secs() < message.until)
    }
}

/// The width of the side panel in logical pixels, so the board view can
/// centre itself on the visible area.
#[derive(Resource, Default)]
pub struct PanelWidth(pub f32);

/// Set to request the camera to frame the whole board.
#[derive(Resource, Default)]
pub struct FitView(pub bool);
