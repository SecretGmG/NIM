//! NIM Studio: draw taking games, play them against a friend or a bot, and
//! analyse them with the solver from `taking_game`.

// Bevy systems receive everything they touch as parameters.
#![allow(clippy::too_many_arguments)]

mod background;
mod camera;
mod editor;
mod model;
mod play;
mod presets;
mod render;
mod solver;
mod state;
mod ui;

use bevy::prelude::*;
use bevy_egui::EguiPlugin;

use crate::presets::Preset;
use crate::solver::{Demand, Solver};
use crate::state::{CurrentBoard, Feedback, Mode, Selection};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "NIM Studio".into(),
                resolution: (1400, 900).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .init_state::<Mode>()
        .insert_resource(CurrentBoard(Preset::Rect(3, 4).board()))
        .init_resource::<Selection>()
        .init_resource::<Feedback>()
        .init_resource::<Solver>()
        .init_resource::<Demand>()
        .add_plugins((
            camera::CameraPlugin,
            background::BackgroundPlugin,
            editor::EditorPlugin,
            play::PlayPlugin,
            render::RenderPlugin,
            ui::UiPlugin,
        ))
        .add_systems(
            Update,
            (play::demand, solver::run_solver)
                .chain()
                .after(play::PositionSystems),
        )
        .run();
}
