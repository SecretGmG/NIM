//! The board camera: panning, zooming, framing, and what lies under the cursor.

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::input::EguiWantsInput;

use crate::editor::EditAction;
use crate::model::NodeId;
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
                (fit_view, update_pointer, pan_and_zoom)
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

pub const DRAG_THRESHOLD: f32 = 4.0;

struct Pan {
    button: MouseButton,
    origin: Vec2,
    last: Vec2,
    dragged: bool,
    node: Option<NodeId>,
}

impl Pan {
    fn advance(&mut self, cursor: Vec2) -> Vec2 {
        self.dragged |= self.origin.distance(cursor) > DRAG_THRESHOLD;
        if !self.dragged {
            return Vec2::ZERO;
        }
        cursor - std::mem::replace(&mut self.last, cursor)
    }

    fn deletion(&self, hovered: Option<NodeId>) -> Option<NodeId> {
        self.node
            .filter(|&id| self.button == MouseButton::Right && !self.dragged && hovered == Some(id))
    }
}

fn pan_and_zoom(
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
    window: Single<&Window, With<PrimaryWindow>>,
    buttons: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    pointer: Res<Pointer>,
    mode: Res<State<Mode>>,
    mut actions: MessageWriter<EditAction>,
    mut pan: Local<Option<Pan>>,
) {
    let (mut transform, mut projection) = camera.into_inner();
    let Projection::Orthographic(ortho) = projection.as_mut() else {
        return;
    };
    let Some(cursor) = window.cursor_position().filter(|_| pointer.world.is_some()) else {
        *pan = None;
        return;
    };
    if buttons.pressed(MouseButton::Left) {
        *pan = None;
        return;
    }
    for button in [MouseButton::Right, MouseButton::Middle] {
        if buttons.just_pressed(button) {
            *pan = Some(Pan {
                button,
                origin: cursor,
                last: cursor,
                dragged: false,
                node: pointer.node,
            });
        }
    }
    if let Some(gesture) = pan.as_mut() {
        let delta = gesture.advance(cursor) * ortho.scale;
        transform.translation.x -= delta.x;
        transform.translation.y += delta.y;
        if buttons.just_released(gesture.button)
            && *mode.get() == Mode::Edit
            && let Some(id) = gesture.deletion(pointer.node)
        {
            actions.write(EditAction::DeleteNode(id));
        }
        if !buttons.pressed(gesture.button) {
            *pan = None;
        }
        return;
    }
    if scroll.delta.y == 0.0 {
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
    let offset = cursor - window.size() / 2.0;
    let offset = Vec2::new(offset.x, -offset.y);
    let shift = offset * (old - new);
    transform.translation += shift.extend(0.0);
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

fn on_board(x: f32, panel_width: f32, ui_busy: bool) -> bool {
    panel_width > 0. && x >= panel_width && !ui_busy
}

fn update_pointer(
    mut pointer: ResMut<Pointer>,
    camera: Single<(&Camera, &GlobalTransform, &Projection), With<Camera2d>>,
    window: Single<&Window, With<PrimaryWindow>>,
    egui: Res<EguiWantsInput>,
    panel: Res<PanelWidth>,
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
        // The custom egui root uses the background layer. Empty panel
        // space and first-frame clicks may not be claimed by egui.
        .filter(|pos| on_board(pos.x, panel.0, egui.wants_any_pointer_input()))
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
        .and_then(|pos| board.line_at(pos, LINE_WIDTH / 2.0 + 6.0 * scale, live));
    *pointer = Pointer {
        world,
        scale,
        node,
        line,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_blocks_input_even_when_egui_has_not_claimed_it() {
        assert!(!on_board(280., 300., false));
        assert!(!on_board(600., 0., false));
        assert!(!on_board(600., 300., true));
        assert!(on_board(600., 300., false));
    }

    #[test]
    fn only_a_right_click_on_the_same_node_deletes() {
        let node = Some(NodeId(3));
        let mut pan = Pan {
            button: MouseButton::Right,
            origin: Vec2::ZERO,
            last: Vec2::ZERO,
            dragged: false,
            node,
        };
        assert_eq!(pan.advance(Vec2::X), Vec2::ZERO);
        assert_eq!(pan.deletion(node), node);
        assert_eq!(pan.deletion(Some(NodeId(2))), None);
        assert_eq!(pan.deletion(None), None);
        pan.button = MouseButton::Middle;
        assert_eq!(pan.deletion(node), None);
        pan.button = MouseButton::Right;
        assert_eq!(pan.advance(Vec2::X * 10.), Vec2::X * 10.);
        pan.advance(Vec2::ZERO);
        assert_eq!(pan.deletion(node), None);
    }
}
