//! Painting the board onto the canvas with egui.
//!
//! The board is redrawn from the [`Studio`] every frame: lines below nodes,
//! larger lines below smaller ones, then the rings that show selection,
//! legal additions, hints and the pointer. Outlines are drawn by hand, as
//! it were: every node, ring and line wobbles slightly, and the wobble
//! "boils" through a few frames (see [`theme::boil`]). Colour alone carries
//! the state, so the wobble never changes what the board says.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

use bevy::math::Vec2;
use bevy_egui::egui::{self, Color32, Painter, Pos2, Stroke};

use crate::gesture::Gesture;
use crate::model::{LineShape, NodeId};
use crate::studio::{Hit, LINE_WIDTH, Mode, NODE_RADIUS, Studio};
use crate::theme::{
    self, CYAN, DIM, FAINT, GREEN, GROUND, INK, POP_SECONDS, RED, SETTLE_SECONDS, YELLOW,
};
use crate::view::View;

/// Highlights that come from outside the board, such as hovering a move in
/// the panel.
#[derive(Default)]
pub struct Marks {
    /// What the pointer is over, when it could act on it.
    pub hover: Option<Hit>,
    /// Nodes of a winning move to show.
    pub hint: Vec<NodeId>,
    /// Nodes of a move hovered in the panel.
    pub preview: Vec<NodeId>,
    /// A line hovered in the panel.
    pub line: Option<usize>,
}

/// When each node last became live or was taken, to animate the change.
#[derive(Default)]
pub struct Motion {
    nodes: HashMap<NodeId, (bool, f64)>,
}

impl Motion {
    /// Records changes since the last frame; returns whether an animation
    /// is still running. Nodes seen for the first time settle too.
    pub fn update(&mut self, studio: &Studio, time: f64) -> bool {
        let board = studio.board();
        self.nodes.retain(|&id, _| board.node(id).is_some());
        let mut running = false;
        for node in board.nodes() {
            let live = studio.is_live(node.id);
            let entry = self.nodes.entry(node.id).or_insert((live, time));
            if entry.0 != live {
                *entry = (live, time);
            }
            running |= time - entry.1 < POP_SECONDS.max(SETTLE_SECONDS);
        }
        running
    }

    /// Seconds since `id` changed, if it changed recently.
    fn since(&self, id: NodeId, time: f64) -> Option<f32> {
        let (_, since) = self.nodes.get(&id)?;
        let age = time - since;
        (age < POP_SECONDS.max(SETTLE_SECONDS)).then_some(age as f32)
    }
}

/// A deterministic value in [-1, 1] for some integers.
pub fn noise(a: u32, b: u32, c: u32) -> f32 {
    let mut h =
        a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77) ^ c.wrapping_mul(0xc2b2_ae3d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h & 0xffff) as f32 / 32767.5 - 1.0
}

/// A hand-drawn circle: a polygon whose radius wobbles per boil frame.
fn blob(centre: Pos2, radius: f32, seed: u32, frame: u32) -> Vec<Pos2> {
    let sides = (radius * 1.1).clamp(9.0, 22.0) as u32;
    let wobble = (radius * 0.06).clamp(0.5, 1.6);
    (0..sides)
        .map(|k| {
            let angle = k as f32 / sides as f32 * TAU;
            let r = radius + wobble * noise(seed, k, frame);
            centre + r * egui::vec2(angle.cos(), angle.sin())
        })
        .collect()
}

/// A hand-drawn polyline: long segments get wobbling midpoints.
fn wobbly(points: &[Pos2], closed: bool, amount: f32, seed: u32, frame: u32) -> Vec<Pos2> {
    let mut out = Vec::new();
    let count = if closed {
        points.len()
    } else {
        points.len() - 1
    };
    for i in 0..count {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        let along = b - a;
        let normal = along.rot90().normalized();
        let pieces = (along.length() / 22.0).ceil().max(1.0) as u32;
        out.push(a);
        for k in 1..pieces {
            let t = k as f32 / pieces as f32;
            let offset = amount * noise(seed, i as u32 * 64 + k, frame);
            out.push(a + along * t + normal * offset);
        }
    }
    if !closed {
        out.extend(points.last());
    }
    out
}

fn pos(point: Vec2) -> Pos2 {
    Pos2::new(point.x, point.y)
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

pub fn paint(
    painter: &Painter,
    studio: &Studio,
    view: &View,
    gesture: &Gesture,
    marks: &Marks,
    motion: &Motion,
    labels: bool,
    time: f64,
) {
    let screen = |world: Vec2| pos(view.to_screen(world));
    let frame = theme::boil(time);
    let playing = studio.mode() == Mode::Play;
    let selection = studio.selection();
    let choosing = playing && studio.can_select() && !selection.nodes.is_empty();
    let additions = if choosing {
        studio.additions()
    } else {
        HashSet::new()
    };
    let radius = (NODE_RADIUS / view.scale).max(3.0);
    let width = (LINE_WIDTH / view.scale).clamp(2.0, 10.0);
    let hovered_line = match marks.hover {
        Some(Hit::Line(line)) => Some(line),
        _ => marks.line,
    };

    // Lines, larger ones first so smaller ones stay visible on top.
    let board = studio.board();
    let mut order: Vec<usize> = (0..board.lines().len()).collect();
    order.sort_by_key(|&i| Reverse(board.lines()[i].nodes().len()));
    for index in order {
        let line = &board.lines()[index];
        let points: Vec<Vec2> = board.line_points(line, |id| studio.is_live(id));
        let Some(shape) = LineShape::of(&points) else {
            continue;
        };
        let selected = !playing && selection.line == Some(index);
        let hovered = hovered_line == Some(index);
        // While choosing a move, the lines it can lie on stand out.
        let relevant = !choosing || selection.nodes.iter().all(|&id| line.contains(id));
        let mut colour = if selected {
            YELLOW
        } else {
            theme::line_colour(index)
        };
        if hovered {
            colour = theme::lerp(colour, Color32::WHITE, 0.4);
        }
        if !relevant {
            colour = theme::lerp(colour, GROUND, 0.72);
        }
        let stroke_width = if selected || hovered {
            width * 1.7
        } else {
            width
        };
        let amount = (stroke_width * 0.3).clamp(0.6, 2.0);
        let seed = index as u32 + 1000;
        match &shape {
            LineShape::Path(path) => {
                let points: Vec<Pos2> = path.iter().map(|&p| screen(p)).collect();
                painter.line(
                    wobbly(&points, false, amount, seed, frame),
                    Stroke::new(stroke_width, colour),
                );
            }
            LineShape::Hull(hull) => {
                let outline: Vec<Pos2> = hull.iter().map(|&p| screen(p)).collect();
                painter.add(egui::Shape::convex_polygon(
                    outline.clone(),
                    colour.gamma_multiply(0.1),
                    Stroke::NONE,
                ));
                painter.add(egui::Shape::closed_line(
                    wobbly(&outline, true, amount, seed, frame),
                    Stroke::new(stroke_width, colour),
                ));
            }
        }
    }

    // What the editor would make of the selection or the stroke.
    let dashed = |points: &[Pos2], colour: Color32| {
        painter.extend(egui::Shape::dashed_line(
            points,
            Stroke::new(2.0, colour),
            8.0,
            6.0,
        ));
    };
    if let Some((nodes, cursor)) = gesture.stroke() {
        let mut points: Vec<Pos2> = nodes
            .iter()
            .filter_map(|&id| board.pos(id))
            .map(screen)
            .collect();
        points.push(screen(cursor));
        dashed(&points, YELLOW);
    } else if !playing && selection.nodes.len() >= 2 {
        let points: Vec<Vec2> = selection
            .nodes
            .iter()
            .filter_map(|&id| board.pos(id))
            .collect();
        if let Some(shape) = LineShape::of(&points) {
            for (a, b) in shape.segments() {
                dashed(&[screen(a), screen(b)], YELLOW.gamma_multiply(0.8));
            }
        }
    }
    if let Some((a, b)) = gesture.marquee() {
        let rect = egui::Rect::from_two_pos(screen(a), screen(b));
        painter.rect(
            rect,
            0.0,
            YELLOW.gamma_multiply(0.06),
            Stroke::new(1.5, YELLOW.gamma_multiply(0.8)),
            egui::StrokeKind::Inside,
        );
    }

    // Nodes.
    let pulse = 0.5 + 0.5 * (time * 5.0).sin() as f32;
    let hovered_node = match marks.hover {
        Some(Hit::Node(id)) => Some(id),
        _ => None,
    };
    let stroke_nodes = gesture.stroke().map_or(&[][..], |(nodes, _)| nodes);
    for (i, node) in board.nodes().iter().enumerate() {
        let id = node.id;
        let seed = id.0;
        let centre = screen(node.pos);
        let ring = |gap: f32, width: f32, colour: Color32| {
            painter.add(egui::Shape::closed_line(
                blob(centre, radius + gap, seed ^ 0x5555, frame),
                Stroke::new(width, colour),
            ));
        };
        if !studio.is_live(id) {
            // A trace of a taken node, for orientation.
            painter.add(egui::Shape::closed_line(
                blob(centre, radius * 0.45, seed, frame),
                Stroke::new(1.5, FAINT),
            ));
            if let Some(age) = motion.since(id, time) {
                pop(painter, centre, radius, seed, age / POP_SECONDS as f32);
            }
            continue;
        }
        let selected = selection.contains(id);
        let dimmed = choosing && !selected && !additions.contains(&id);
        let fill = if studio.is_flashing(id) {
            RED
        } else if selected {
            YELLOW
        } else if dimmed {
            DIM
        } else {
            INK
        };
        // Placed or returned nodes drop in a little large and settle.
        let settle = motion.since(id, time).map_or(1.0, |age| {
            1.0 + 0.3 * (1.0 - ease_out(age / SETTLE_SECONDS as f32))
        });
        let size = radius * settle;
        // The ground-coloured outline cuts nodes out of the lines below.
        painter.add(egui::Shape::convex_polygon(
            blob(centre, size, seed, frame),
            fill,
            Stroke::new((size * 0.2).clamp(1.5, 3.5), GROUND),
        ));
        if additions.contains(&id) {
            ring(3.5, 2.5, CYAN);
        }
        if marks.hint.contains(&id) {
            ring(7.0 + 2.5 * pulse, 3.0, GREEN);
        }
        if marks.preview.contains(&id) {
            ring(7.0, 2.5, GREEN.gamma_multiply(0.85));
        }
        if stroke_nodes.contains(&id) {
            ring(7.0, 2.5, YELLOW);
        }
        if !dimmed && hovered_node == Some(id) {
            ring(3.0, 2.0, Color32::WHITE);
        }
        if labels && radius >= 8.0 {
            let colour = if dimmed {
                INK.gamma_multiply(0.6)
            } else {
                GROUND
            };
            painter.text(
                centre,
                egui::Align2::CENTER_CENTER,
                (i + 1).to_string(),
                egui::FontId::monospace((radius * 0.95).clamp(8.0, 18.0)),
                colour,
            );
        }
    }
}

/// A taken node shrinking into a ring and a few chips flying off; `t` runs
/// from 0 to 1.
fn pop(painter: &Painter, centre: Pos2, radius: f32, seed: u32, t: f32) {
    let e = ease_out(t);
    let fade = INK.gamma_multiply(1.0 - t);
    if t < 0.5 {
        painter.add(egui::Shape::convex_polygon(
            blob(centre, radius * (1.0 - 2.0 * t), seed, 0),
            INK,
            Stroke::NONE,
        ));
    }
    painter.circle_stroke(
        centre,
        radius * (1.0 + 0.9 * e),
        Stroke::new(2.5 * (1.0 - t), fade),
    );
    for k in 0..5 {
        let angle = (k as f32 + 0.5 * noise(seed, k, 7)) / 5.0 * TAU;
        let at = centre + radius * (0.8 + 1.4 * e) * egui::vec2(angle.cos(), angle.sin());
        let side = 4.0 * (1.0 - t);
        painter.rect_filled(
            egui::Rect::from_center_size(at, egui::vec2(side, side)),
            0.0,
            fade,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hand_drawn_shapes_stay_close_to_the_true_shape() {
        let centre = Pos2::new(50.0, 50.0);
        for frame in 0..theme::BOIL_FRAMES {
            for point in blob(centre, 14.0, 7, frame) {
                assert!((point.distance(centre) - 14.0).abs() <= 1.0);
            }
        }
        assert_ne!(blob(centre, 14.0, 7, 0), blob(centre, 14.0, 7, 1));
        let line = [Pos2::new(0.0, 0.0), Pos2::new(100.0, 0.0)];
        let drawn = wobbly(&line, false, 1.5, 3, 0);
        assert_eq!(drawn.first(), line.first());
        assert_eq!(drawn.last(), line.last());
        assert!(drawn.len() > 2 && drawn.iter().all(|p| p.y.abs() <= 1.5));
    }
}
