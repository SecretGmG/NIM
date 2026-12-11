//! The board camera: panning, zooming, framing, and what lies under the cursor.

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::input::EguiWantsInput;

use crate::play::CurrentGame;
use crate::render::{LINE_WIDTH, NODE_RADIUS};
use crate::state::{CurrentBoard, FitView, Mode, PanelWidth, Pointer};

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pointer>()
            .init_resource::<FitView>()
            .init_resource::<PanelWidth>()
            .add_systems(Startup, spawn_camera)
            .add_systems(
                PreUpdate,
                (pan_and_zoom, fit_view, update_pointer)
                    .chain()
                    .after(bevy_egui::EguiPreUpdateSet::ProcessInput),
            );
    }
}

fn spawn_camera(mut commands: Commands, mut fit: ResMut<FitView>) {
    commands.spawn(Camera2d);
    fit.0 = true;
}

const MIN_SCALE: f32 = 0.05;
const MAX_SCALE: f32 = 20.0;

fn pan_and_zoom(
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
    window: Single<&Window, With<PrimaryWindow>>,
    buttons: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    egui: Res<EguiWantsInput>,
    mut last_cursor: Local<Option<Vec2>>,
) {
    let (mut transform, mut projection) = camera.into_inner();
    let Projection::Orthographic(ortho) = projection.as_mut() else {
        return;
    };
    let cursor = window.cursor_position();
    let panning = buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle);
    if panning
        && let (Some(now), Some(before)) = (cursor, *last_cursor)
        && !egui.is_using_pointer()
    {
        // Screen y points down, world y up.
        let delta = (now - before) * ortho.scale;
        transform.translation.x -= delta.x;
        transform.translation.y += delta.y;
    }
    *last_cursor = cursor;

    if egui.wants_any_pointer_input() || scroll.delta.y == 0.0 {
        return;
    }
    let steps = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    let old = ortho.scale;
    let new = (old * 0.85f32.powf(steps)).clamp(MIN_SCALE, MAX_SCALE);
    ortho.scale = new;
    // Zoom about the cursor: keep the world point under it fixed.
    if let Some(cursor) = cursor {
        let offset = cursor - window.size() / 2.0;
        let offset = Vec2::new(offset.x, -offset.y);
        let shift = offset * (old - new);
        transform.translation += shift.extend(0.0);
    }
}

fn fit_view(
    mut fit: ResMut<FitView>,
    board: Res<CurrentBoard>,
    panel: Res<PanelWidth>,
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    if !fit.0 {
        return;
    }
    fit.0 = false;
    let (mut transform, mut projection) = camera.into_inner();
    let Projection::Orthographic(ortho) = projection.as_mut() else {
        return;
    };
    let (min, max) = board
        .bounds()
        .unwrap_or((Vec2::splat(-200.0), Vec2::splat(200.0)));
    let margin = Vec2::splat(4.0 * NODE_RADIUS);
    let size = (max - min) + 2.0 * margin;
    let visible = (window.size() - Vec2::new(panel.0, 0.0)).max(Vec2::splat(100.0));
    let scale = (size / visible)
        .max_element()
        .clamp(MIN_SCALE, MAX_SCALE)
        .max(0.5);
    ortho.scale = scale;
    // The board's centre goes to the centre of the area right of the panel.
    let centre = (min + max) / 2.0;
    let offset = panel.0 / 2.0 * scale;
    transform.translation = Vec3::new(centre.x - offset, centre.y, transform.translation.z);
}

fn update_pointer(
    mut pointer: ResMut<Pointer>,
    camera: Single<(&Camera, &GlobalTransform, &Projection), With<Camera2d>>,
    window: Single<&Window, With<PrimaryWindow>>,
    egui: Res<EguiWantsInput>,
    board: Res<CurrentBoard>,
    game: Res<CurrentGame>,
    mode: Res<State<Mode>>,
) {
    let (camera, camera_transform, projection) = *camera;
    let scale = match projection {
        Projection::Orthographic(ortho) => ortho.scale,
        _ => 1.0,
    };
    let world = window
        .cursor_position()
        .filter(|_| !egui.wants_any_pointer_input())
        .and_then(|cursor| camera.viewport_to_world_2d(camera_transform, cursor).ok());
    let playing = *mode.get() == Mode::Play;
    let live = |id| !playing || !game.is_taken(id);
    let node = world.and_then(|pos| {
        board
            .node_at(pos, NODE_RADIUS.max(8.0 * scale))
            .filter(|&id| live(id))
    });
    let line = world
        .filter(|_| node.is_none())
        .and_then(|pos| board.line_at(pos, LINE_WIDTH / 2.0 + 3.0 * scale, live));
    *pointer = Pointer {
        world,
        scale,
        node,
        line,
    };
}
