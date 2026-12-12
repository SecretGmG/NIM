//! Drawing the board: lines and nodes as meshes, highlights as gizmos.

use std::cmp::Reverse;
use std::collections::HashMap;

use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;

use crate::editor::LineStroke;
use crate::model::{LineShape, NodeId};
use crate::play::{Current, CurrentGame, PlaySettings};
use crate::solver::Solver;
use crate::state::{CurrentBoard, Feedback, Mode, Pointer, Selection};

/// The radius of a node, in world units.
pub const NODE_RADIUS: f32 = 14.0;
/// The width of a line's stroke, in world units.
pub const LINE_WIDTH: f32 = 4.0;

const BACKGROUND: Color = Color::srgb(0.047, 0.067, 0.106);
const NODE: Color = Color::srgb(0.88, 0.93, 0.97);
const AVAILABLE: Color = Color::srgb(0.74, 0.91, 1.);
const UNAVAILABLE: Color = Color::srgb(0.60, 0.66, 0.74);
const TAKEN: Color = Color::srgba(0.6, 0.6, 0.65, 0.12);
const SELECTED: Color = Color::srgb(1.0, 0.78, 0.2);
const HINT: Color = Color::srgb(0.3, 0.9, 0.45);
const ILLEGAL: Color = Color::srgb(0.95, 0.25, 0.25);

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(BACKGROUND))
            .add_systems(Startup, create_shapes)
            .add_systems(
                PostUpdate,
                (rebuild_board, colour_nodes, draw_highlights).chain(),
            );
    }
}

/// Unit meshes shared by all board visuals, scaled by their transforms.
#[derive(Resource)]
struct Shapes {
    disc: Handle<Mesh>,
    quad: Handle<Mesh>,
}

fn create_shapes(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(Shapes {
        disc: meshes.add(Circle::new(1.0).mesh().resolution(48)),
        quad: meshes.add(Rectangle::new(1.0, 1.0)),
    });
}

/// Every entity drawn for the board; all are respawned when it changes.
#[derive(Component)]
struct BoardVisual;

/// A node's disc, which has its own material so it can change colour.
#[derive(Component)]
struct NodeVisual(NodeId);

/// The colour of line `index`: hues spread by the golden angle.
fn line_colour(index: usize, selected: bool, fill: bool) -> Color {
    let hue = (166. + index as f32 * 137.508) % 360.0;
    let lightness = if selected { 0.86 } else { 0.65 };
    let alpha = if fill { 0.13 } else { 1.0 };
    Color::hsla(hue, 0.46, lightness, alpha)
}

fn rebuild_board(
    mut commands: Commands,
    board: Res<CurrentBoard>,
    game: Res<CurrentGame>,
    mode: Res<State<Mode>>,
    selection: Res<Selection>,
    shapes: Res<Shapes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    visuals: Query<Entity, With<BoardVisual>>,
    mut line_materials: Local<HashMap<(usize, bool, bool), Handle<ColorMaterial>>>,
    mut drawn_selected_line: Local<Option<usize>>,
) {
    let playing = *mode.get() == Mode::Play;
    let selected_line = selection.line.filter(|_| !playing);
    let changed = board.is_changed()
        || game.is_changed()
        || mode.is_changed()
        || selected_line != *drawn_selected_line;
    if !changed {
        return;
    }
    *drawn_selected_line = selected_line;
    for entity in &visuals {
        commands.entity(entity).despawn();
    }
    let live = |id: NodeId| !playing || !game.is_taken(id);
    let mut material = |index: usize, selected: bool, fill: bool| {
        line_materials
            .entry((index, selected, fill))
            .or_insert_with(|| materials.add(line_colour(index, selected, fill)))
            .clone()
    };

    // Bigger lines go below smaller ones, all below the nodes (z = 1).
    let lines = board.lines();
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|&i| Reverse(lines[i].nodes().len()));
    for (rank, &index) in order.iter().enumerate() {
        let points = board.line_points(&lines[index], live);
        let Some(shape) = LineShape::of(&points) else {
            continue;
        };
        let z = 0.5 * rank as f32 / order.len() as f32;
        let selected = selected_line == Some(index);
        let stroke = material(index, selected, false);
        if let LineShape::Hull(hull) = &shape
            && hull.len() >= 3
        {
            commands.spawn((
                BoardVisual,
                Mesh2d(
                    meshes.add(
                        ConvexPolygon::new_unchecked(hull.iter().copied())
                            .mesh()
                            .build(),
                    ),
                ),
                MeshMaterial2d(material(index, selected, true)),
                Transform::from_xyz(0.0, 0.0, z),
            ));
        }
        for (a, b) in shape.segments() {
            let along = b - a;
            commands.spawn((
                BoardVisual,
                Mesh2d(shapes.quad.clone()),
                MeshMaterial2d(stroke.clone()),
                Transform {
                    translation: ((a + b) / 2.0).extend(z),
                    rotation: Quat::from_rotation_z(along.to_angle()),
                    scale: Vec3::new(along.length(), LINE_WIDTH, 1.0),
                },
            ));
        }
        // Round joints and ends.
        for point in points {
            commands.spawn((
                BoardVisual,
                Mesh2d(shapes.disc.clone()),
                MeshMaterial2d(stroke.clone()),
                Transform::from_translation(point.extend(z))
                    .with_scale(Vec3::splat(LINE_WIDTH / 2.0)),
            ));
        }
    }

    for node in board.nodes() {
        let mut node_material = ColorMaterial::from_color(NODE);
        node_material.alpha_mode = AlphaMode2d::Blend;
        commands.spawn((
            BoardVisual,
            NodeVisual(node.id),
            Mesh2d(shapes.disc.clone()),
            MeshMaterial2d(materials.add(node_material)),
            Transform::from_translation(node.pos.extend(1.0)).with_scale(Vec3::splat(NODE_RADIUS)),
        ));
    }
}

/// The nodes of the hinted winning move, if a hint is showing.
pub fn hinted_nodes(
    mode: &Mode,
    settings: &PlaySettings,
    current: &Current,
    solver: &Solver,
    selection: &Selection,
) -> Vec<NodeId> {
    if *mode != Mode::Play {
        return Vec::new();
    }
    let Some(indexed) = current.position() else {
        return Vec::new();
    };
    if settings.hint_for.as_ref() != Some(&indexed.position) {
        return Vec::new();
    }
    let selected = indexed.nodes_of(selection.nodes.iter().copied());
    let take = solver.analysis(&indexed.position).and_then(|analysis| {
        analysis
            .winning_moves()
            .find(|take| take & selected == selected)
    });
    take.map(|take| indexed.ids_of(take)).unwrap_or_default()
}

fn colour_nodes(
    nodes: Query<(&NodeVisual, &MeshMaterial2d<ColorMaterial>)>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mode: Res<State<Mode>>,
    game: Res<CurrentGame>,
    selection: Res<Selection>,
    feedback: Res<Feedback>,
    settings: Res<PlaySettings>,
    current: Res<Current>,
    solver: Res<Solver>,
    time: Res<Time>,
) {
    let playing = *mode.get() == Mode::Play;
    let hint = hinted_nodes(mode.get(), &settings, &current, &solver, &selection);
    for (node, handle) in &nodes {
        let id = node.0;
        let colour = if playing && game.is_taken(id) {
            TAKEN
        } else if feedback.is_flashing(id, &time) {
            ILLEGAL
        } else if selection.contains(id) {
            SELECTED
        } else if hint.contains(&id) {
            HINT
        } else if playing && !selection.nodes.is_empty() && !settings.is_bot(game.to_move()) {
            if current.additions.contains(&id) {
                AVAILABLE
            } else {
                UNAVAILABLE
            }
        } else {
            NODE
        };
        if materials
            .get(&handle.0)
            .is_some_and(|material| material.color != colour)
            && let Some(mut material) = materials.get_mut(&handle.0)
        {
            material.color = colour;
        }
    }
}

fn draw_highlights(
    mut gizmos: Gizmos,
    board: Res<CurrentBoard>,
    game: Res<CurrentGame>,
    mode: Res<State<Mode>>,
    selection: Res<Selection>,
    pointer: Res<Pointer>,
    stroke: Res<LineStroke>,
    settings: Res<PlaySettings>,
    current: Res<Current>,
    solver: Res<Solver>,
    time: Res<Time>,
) {
    let playing = *mode.get() == Mode::Play;
    let live = |id: NodeId| !playing || !game.is_taken(id);
    let ring = |gizmos: &mut Gizmos, id: NodeId, extra: f32, colour: Color| {
        if let Some(pos) = board.pos(id) {
            gizmos
                .circle_2d(pos, NODE_RADIUS + extra, colour)
                .resolution(48);
        }
    };

    if playing && !selection.nodes.is_empty() && !settings.is_bot(game.to_move()) {
        for &id in &current.additions {
            ring(&mut gizmos, id, 3., AVAILABLE.with_alpha(0.5));
        }
    }
    if let Some(id) = pointer.node
        && (!playing || (!settings.is_bot(game.to_move()) && current.can_toggle(&selection, id)))
    {
        ring(&mut gizmos, id, 4.0, Color::WHITE);
    }
    let drawing = !playing && !stroke.nodes.is_empty();
    let preview = if drawing {
        &stroke.nodes
    } else {
        &selection.nodes
    };
    if drawing
        && pointer.node.is_none()
        && let Some(&last) = preview.last()
        && let (Some(start), Some(cursor)) = (board.pos(last), pointer.world)
    {
        gizmos.line_2d(start, cursor, SELECTED);
    }
    for &id in preview {
        ring(&mut gizmos, id, 7.0, SELECTED);
    }
    let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 5.0).sin();
    for id in hinted_nodes(mode.get(), &settings, &current, &solver, &selection) {
        ring(&mut gizmos, id, 5.0 + 4.0 * pulse, HINT);
    }

    // The line under the cursor, outlined.
    if !drawing
        && let Some(line) = pointer.line.and_then(|line| board.lines().get(line))
        && let Some(shape) = LineShape::of(&board.line_points(line, live))
    {
        for (a, b) in shape.segments() {
            gizmos.line_2d(a, b, Color::WHITE.with_alpha(0.8));
        }
    }

    // In the editor, preview the line the selection would make.
    if !playing && preview.len() >= 2 {
        let points: Vec<Vec2> = preview.iter().filter_map(|&id| board.pos(id)).collect();
        if let Some(shape) = LineShape::of(&points) {
            for (a, b) in shape.segments() {
                gizmos.line_2d(a, b, SELECTED.with_alpha(0.7));
            }
        }
    }
}
