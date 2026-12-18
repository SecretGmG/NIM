//! NIM Studio: draw taking games, play them against a friend or a bot, and
//! analyse them with the solver from `taking_game`.
//!
//! The app state lives in one [`Studio`] resource of plain data. Each frame,
//! the egui pass ([`ui`]) draws the side panel and the board and turns input
//! into commands on it; [`tick`] lets the bot move and hands the solver what
//! to work on; the camera follows the [`View`] so the GPU background lines up
//! with the board.

// Bevy systems receive everything they touch as parameters.
#![allow(clippy::too_many_arguments)]

mod background;
mod canvas;
mod gesture;
mod model;
mod panel;
mod presets;
mod shot;
mod solver;
mod studio;
mod theme;
mod ui;
mod view;

use std::time::Duration;

use bevy::prelude::*;
use bevy::winit::{UpdateMode, WinitSettings};
use bevy_egui::{EguiPlugin, EguiPostUpdateSet};

use crate::background::Background;
use crate::solver::Solver;
use crate::studio::Studio;
use crate::view::View;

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
        .insert_resource(ClearColor(Color::srgb_u8(
            theme::GROUND.r(),
            theme::GROUND.g(),
            theme::GROUND.b(),
        )))
        .init_resource::<Studio>()
        .init_resource::<Solver>()
        .init_resource::<View>()
        .add_plugins((background::BackgroundPlugin, ui::UiPlugin, shot::ShotPlugin))
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Camera2d);
        })
        .add_systems(Update, (tick, pace).chain())
        .add_systems(
            PostUpdate,
            view::sync_camera
                .after(EguiPostUpdateSet::EndPass)
                .before(TransformSystems::Propagate),
        )
        .run();
}

/// Lets the bot move and keeps the solver on what is wanted now.
fn tick(mut studio: ResMut<Studio>, mut solver: ResMut<Solver>, time: Res<Time>) {
    studio.set_clock(time.elapsed_secs_f64());
    studio.bot_step(&solver);
    solver.update(studio.demand());
}

/// Redraws continuously only while something moves on its own; the Newton
/// background alone needs only its own frame rate. Otherwise waits for
/// input, so an idle studio costs next to nothing. Short board animations
/// (a pop, a settle) ask egui for the frames they need; the boil of the
/// outlines just steps whenever a frame is drawn, at least twice a second.
fn pace(
    mut winit: ResMut<WinitSettings>,
    studio: Res<Studio>,
    solver: Res<Solver>,
    background: Res<Background>,
) {
    let active = solver.running().is_some()
        || studio.is_bot_turn()
        || studio.notice().is_some()
        || studio.is_hinting();
    let settings = if active {
        WinitSettings {
            focused_mode: UpdateMode::Continuous,
            unfocused_mode: UpdateMode::reactive(Duration::from_millis(33)),
        }
    } else if *background == Background::Newton {
        let frame = UpdateMode::reactive(Duration::from_secs_f32(1.0 / background::FPS));
        WinitSettings {
            focused_mode: frame,
            unfocused_mode: frame,
        }
    } else {
        WinitSettings {
            focused_mode: UpdateMode::reactive(Duration::from_millis(500)),
            unfocused_mode: UpdateMode::reactive_low_power(Duration::from_secs(1)),
        }
    };
    if winit.focused_mode != settings.focused_mode
        || winit.unfocused_mode != settings.unfocused_mode
    {
        *winit = settings;
    }
}
