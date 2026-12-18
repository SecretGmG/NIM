//! A development aid: set up a scene, save a screenshot and quit.
//!
//! `NIM_STUDIO_SHOT=out.png` saves the window two seconds after start and
//! exits. `NIM_STUDIO_SCENE` lists comma-separated steps applied first, in
//! order: `play` starts a two-player game on the default board; `take`
//! takes the first line; `pick` selects the first live node; `hint` asks
//! for a hint; `over` takes line after line until the game ends; `edit`
//! selects three nodes in the editor; `none` hides the background. Try
//! `NIM_STUDIO_SCENE=play,take,pick NIM_STUDIO_SHOT=play.png cargo run -p nim_studio`.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

use crate::background::Background;
use crate::studio::{Mode, Opponent, Studio};

pub struct ShotPlugin;

impl Plugin for ShotPlugin {
    fn build(&self, app: &mut App) {
        if let Ok(path) = std::env::var("NIM_STUDIO_SHOT") {
            let scene = std::env::var("NIM_STUDIO_SCENE").unwrap_or_default();
            app.insert_resource(Shot {
                path,
                scene,
                stage: 0,
            })
            .add_systems(Update, shoot);
        }
    }
}

#[derive(Resource)]
struct Shot {
    path: String,
    scene: String,
    stage: u8,
}

fn shoot(
    mut commands: Commands,
    mut shot: ResMut<Shot>,
    mut studio: ResMut<Studio>,
    mut background: ResMut<Background>,
    mut exit: MessageWriter<AppExit>,
    time: Res<Time>,
) {
    let seconds = time.elapsed_secs();
    match shot.stage {
        0 if seconds > 0.5 => {
            for step in shot.scene.split(',') {
                apply(step.trim(), &mut studio, &mut background);
            }
            shot.stage = 1;
        }
        1 if seconds > 2.0 => {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(shot.path.clone()));
            shot.stage = 2;
        }
        2 if seconds > 3.0 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

fn apply(step: &str, studio: &mut Studio, background: &mut Background) {
    let first_live = |studio: &Studio| {
        let mut ids = studio.board().nodes().iter().map(|node| node.id);
        ids.find(|&id| studio.is_live(id))
    };
    match step {
        "play" => {
            studio.opponent = Opponent::Human;
            studio.set_mode(Mode::Play);
        }
        "take" => {
            studio.select_line_nodes(0);
            studio.take();
        }
        "pick" => {
            if let Some(id) = first_live(studio) {
                studio.click_node(id);
            }
        }
        "over" => {
            for line in 0..studio.board().lines().len() {
                studio.select_line_nodes(line);
                studio.take();
            }
        }
        "hint" => studio.toggle_hint(),
        "edit" => {
            let ids: Vec<_> = studio.board().nodes().iter().map(|n| n.id).collect();
            studio.select_nodes(ids.into_iter().take(3).collect());
        }
        "none" => *background = Background::Plain,
        _ => {}
    }
}
