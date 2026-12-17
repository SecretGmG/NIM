//! Painting the board onto the canvas with egui.
//!
//! The board is redrawn from the [`Studio`] every frame: lines below nodes,
//! larger lines below smaller ones, then the rings that show selection,
//! legal additions, hints and the pointer. Painting immediately keeps the
//! picture in step with the state, crisp at any zoom, and anti-aliased.

use std::cmp::Reverse;
use std::collections::HashSet;

use bevy::math::Vec2;
use bevy_egui::egui::{self, Color32, Painter, Pos2, Stroke};

use crate::gesture::Gesture;
use crate::model::{LineShape, NodeId};
use crate::studio::{Hit, LINE_WIDTH, Mode, NODE_RADIUS, Studio};
use crate::view::View;

pub const BACKDROP: Color32 = Color32::from_rgb(12, 17, 27);
pub const INK: Color32 = Color32::from_rgb(226, 233, 242);
pub const MUTED: Color32 = Color32::from_rgb(140, 156, 178);
pub const AMBER: Color32 = Color32::from_rgb(255, 196, 61);
pub const MINT: Color32 = Color32::from_rgb(118, 224, 202);
pub const GREEN: Color32 = Color32::from_rgb(98, 232, 140);
pub const RED: Color32 = Color32::from_rgb(242, 92, 92);
const LABEL: Color32 = Color32::from_rgb(22, 28, 40);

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

/// The colour of line `index`: hues spread by the golden angle.
fn line_colour(index: usize) -> Color32 {
    hsl((166.0 + index as f32 * 137.508) % 360.0, 0.5, 0.64)
}

fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color32 {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let h = hue / 60.0;
    let x = chroma * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let byte = |c: f32| ((c + m) * 255.0).round() as u8;
    Color32::from_rgb(byte(r), byte(g), byte(b))
}

fn pos(point: Vec2) -> Pos2 {
    Pos2::new(point.x, point.y)
}

pub fn paint(
    painter: &Painter,
    studio: &Studio,
    view: &View,
    gesture: &Gesture,
    marks: &Marks,
    labels: bool,
    time: f64,
) {
    let screen = |world: Vec2| pos(view.to_screen(world));
    let playing = studio.mode() == Mode::Play;
    let selection = studio.selection();
    let choosing = playing && studio.can_select() && !selection.nodes.is_empty();
    let additions = if choosing {
        studio.additions()
    } else {
        HashSet::new()
    };
    let radius = (NODE_RADIUS / view.scale).max(3.0);
    let width = (LINE_WIDTH / view.scale).clamp(1.5, 10.0);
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
        let mut colour = if selected { AMBER } else { line_colour(index) };
        if hovered {
            colour = lerp(colour, Color32::WHITE, 0.45);
        }
        if !relevant {
            colour = colour.gamma_multiply(0.3);
        }
        let stroke_width = if selected || hovered {
            width * 1.7
        } else {
            width
        };
        match &shape {
            LineShape::Path(path) => {
                painter.line(
                    path.iter().map(|&p| screen(p)).collect(),
                    Stroke::new(stroke_width, colour),
                );
            }
            LineShape::Hull(hull) => {
                let outline: Vec<Pos2> = hull.iter().map(|&p| screen(p)).collect();
                painter.add(egui::Shape::convex_polygon(
                    outline.clone(),
                    colour.gamma_multiply(0.12),
                    Stroke::NONE,
                ));
                painter.add(egui::Shape::closed_line(
                    outline,
                    Stroke::new(stroke_width, colour),
                ));
            }
        }
    }

    // What the editor would make of the selection or the stroke.
    let dashed = |points: &[Pos2], colour: Color32| {
        painter.extend(egui::Shape::dashed_line(
            points,
            Stroke::new(1.5, colour),
            6.0,
            5.0,
        ));
    };
    if let Some((nodes, cursor)) = gesture.stroke() {
        let mut points: Vec<Pos2> = nodes
            .iter()
            .filter_map(|&id| board.pos(id))
            .map(screen)
            .collect();
        points.push(screen(cursor));
        dashed(&points, AMBER);
    } else if !playing && selection.nodes.len() >= 2 {
        let points: Vec<Vec2> = selection
            .nodes
            .iter()
            .filter_map(|&id| board.pos(id))
            .collect();
        if let Some(shape) = LineShape::of(&points) {
            for (a, b) in shape.segments() {
                dashed(&[screen(a), screen(b)], AMBER.gamma_multiply(0.8));
            }
        }
    }
    if let Some((a, b)) = gesture.marquee() {
        let rect = egui::Rect::from_two_pos(screen(a), screen(b));
        painter.rect(
            rect,
            2.0,
            AMBER.gamma_multiply(0.06),
            Stroke::new(1.0, AMBER.gamma_multiply(0.8)),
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
    let ring = |centre: Pos2, gap: f32, width: f32, colour: Color32| {
        painter.circle_stroke(centre, radius + gap, Stroke::new(width, colour));
    };
    for (i, node) in board.nodes().iter().enumerate() {
        let id = node.id;
        let centre = screen(node.pos);
        if !studio.is_live(id) {
            // A ghost of a taken node, for orientation.
            painter.circle_stroke(
                centre,
                radius * 0.55,
                Stroke::new(1.0, INK.gamma_multiply(0.16)),
            );
            continue;
        }
        let selected = selection.contains(id);
        let dimmed = choosing && !selected && !additions.contains(&id);
        let fill = if studio.is_flashing(id) {
            RED
        } else if selected {
            AMBER
        } else if dimmed {
            INK.gamma_multiply(0.32)
        } else {
            INK
        };
        painter.circle(
            centre,
            radius,
            fill,
            Stroke::new(1.5, BACKDROP.gamma_multiply(0.9)),
        );
        if additions.contains(&id) {
            ring(centre, 3.0, 2.0, MINT);
        }
        if marks.hint.contains(&id) {
            ring(centre, 4.0 + 3.0 * pulse, 2.5, GREEN);
        }
        if marks.preview.contains(&id) {
            ring(centre, 4.0, 2.0, GREEN.gamma_multiply(0.8));
        }
        if stroke_nodes.contains(&id) {
            ring(centre, 5.0, 2.0, AMBER);
        }
        if !dimmed && hovered_node == Some(id) {
            ring(centre, 2.5, 1.5, Color32::WHITE.gamma_multiply(0.9));
        }
        if labels && radius >= 8.0 {
            let colour = if dimmed {
                INK.gamma_multiply(0.5)
            } else {
                LABEL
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

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_colours_are_distinct_and_readable() {
        let colours: Vec<Color32> = (0..12).map(line_colour).collect();
        for (i, a) in colours.iter().enumerate() {
            // Bright enough to read on the dark backdrop.
            let luma = 0.2126 * a.r() as f32 + 0.7152 * a.g() as f32 + 0.0722 * a.b() as f32;
            assert!(luma > 110.0, "line {i} is too dark: {a:?}");
            for b in &colours[i + 1..] {
                let distance: i32 = [(a.r(), b.r()), (a.g(), b.g()), (a.b(), b.b())]
                    .iter()
                    .map(|&(x, y)| (x as i32 - y as i32).abs())
                    .sum();
                assert!(distance > 20, "{a:?} and {b:?} look alike");
            }
        }
        assert_eq!(hsl(0.0, 1.0, 0.5), Color32::from_rgb(255, 0, 0));
        assert_eq!(hsl(240.0, 1.0, 0.5), Color32::from_rgb(0, 0, 255));
    }
}
