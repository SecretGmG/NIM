//! Well-known games from [`taking_game::Builder`], laid out for drawing.

use std::collections::{BTreeSet, HashMap};
use std::f32::consts::TAU;

use bevy::math::Vec2;
use taking_game::Builder;

use crate::model::Board;

/// The distance between neighbouring nodes of a preset, in world units.
pub const SPACING: f32 = 80.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Heap(usize),
    Kayles(usize),
    Rect(usize, usize),
    Triangle(usize),
    Complete(usize),
    Cuboid(usize, usize, usize),
}

impl Preset {
    pub const ALL: [Preset; 6] = [
        Preset::Heap(5),
        Preset::Kayles(8),
        Preset::Rect(3, 4),
        Preset::Triangle(4),
        Preset::Complete(5),
        Preset::Cuboid(2, 2, 2),
    ];

    pub fn name(&self) -> &'static str {
        match self {
            Preset::Heap(_) => "Nim heap",
            Preset::Kayles(_) => "Kayles row",
            Preset::Rect(..) => "Rectangle",
            Preset::Triangle(_) => "Triangle",
            Preset::Complete(_) => "Complete graph",
            Preset::Cuboid(..) => "Cuboid",
        }
    }

    /// The preset's size parameters, for editing in the UI.
    pub fn params_mut(&mut self) -> Vec<(&'static str, &mut usize)> {
        match self {
            Preset::Heap(n) | Preset::Kayles(n) | Preset::Complete(n) => vec![("nodes", n)],
            Preset::Triangle(side) => vec![("side", side)],
            Preset::Rect(rows, cols) => vec![("rows", rows), ("columns", cols)],
            Preset::Cuboid(a, b, c) => vec![("x", a), ("y", b), ("z", c)],
        }
    }

    pub fn builder(&self) -> Builder {
        match *self {
            Preset::Heap(n) => Builder::heap(n),
            Preset::Kayles(n) => Builder::kayles(n),
            Preset::Rect(rows, cols) => Builder::rect(rows, cols),
            Preset::Triangle(side) => Builder::triangle(side),
            Preset::Complete(n) => Builder::complete_graph(n),
            Preset::Cuboid(a, b, c) => Builder::hyper_cuboid(&[a, b, c]),
        }
    }

    /// Where the node with builder label `label` is drawn (before centring).
    fn layout(&self, label: usize) -> Vec2 {
        let grid = |x: usize, y: usize| Vec2::new(x as f32, -(y as f32)) * SPACING;
        match *self {
            Preset::Heap(_) => grid(label, 0),
            // Alternate heights so adjacent pairs read as distinct segments.
            Preset::Kayles(_) => grid(label, label % 2) * Vec2::new(0.8, 0.6),
            // Builder::rect extrudes rows first: node (row, col) is row + rows * col.
            Preset::Rect(rows, _) => grid(label / rows.max(1), label % rows.max(1)),
            Preset::Triangle(side) => {
                let (x, y) = (label % side, label / side);
                Vec2::new(x as f32 + 0.5 * y as f32, -(y as f32) * 3f32.sqrt() / 2.0) * SPACING
            }
            Preset::Complete(n) => {
                let radius = (SPACING * n as f32 / TAU).max(SPACING);
                let angle = TAU * label as f32 / n.max(1) as f32 + TAU / 4.0;
                Vec2::from_angle(angle) * radius
            }
            Preset::Cuboid(a, b, _) => {
                // Builder::hyper_cuboid labels node (x, y, z) as x + a * (y + b * z).
                let (a, b) = (a.max(1), b.max(1));
                let (x, y, z) = (label % a, label / a % b, label / (a * b));
                grid(x, y) + Vec2::new(0.45, 0.3) * SPACING * z as f32
            }
        }
    }

    /// The preset as a board centred on the origin.
    pub fn board(&self) -> Board {
        let builder = self.builder();
        let labels: BTreeSet<usize> = builder.lines().iter().flatten().copied().collect();
        let centre =
            labels.iter().map(|&l| self.layout(l)).sum::<Vec2>() / labels.len().max(1) as f32;
        let mut board = Board::default();
        let ids: HashMap<usize, _> = labels
            .iter()
            .map(|&label| (label, board.add_node(self.layout(label) - centre)))
            .collect();
        for line in builder.lines() {
            // Single-node lines are implicit, and duplicates harmless to skip.
            let _ = board.add_line(line.iter().map(|label| ids[label]));
        }
        board
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LineShape;

    #[test]
    fn presets_match_the_builder() {
        for preset in [
            Preset::Heap(1),
            Preset::Heap(4),
            Preset::Kayles(6),
            Preset::Rect(3, 4),
            Preset::Complete(5),
            Preset::Cuboid(2, 3, 2),
        ] {
            // Labels are contiguous, so the positions agree exactly.
            let board = preset.board();
            assert_eq!(
                board.indexed(|_| true).unwrap().position,
                preset.builder().build(),
                "{preset:?}"
            );
        }
        let triangle = Preset::Triangle(4);
        let board = triangle.board();
        let position = board.indexed(|_| true).unwrap().position;
        let expected = triangle.builder().build();
        assert_eq!(position.nodes().count_ones(), 10);
        assert_eq!(position.lines().len(), expected.lines().len());
    }

    #[test]
    fn kayles_alternates_height_and_preserves_spacing() {
        let board = Preset::Kayles(8).board();
        for (i, pair) in board.nodes().windows(2).enumerate() {
            let step = pair[1].pos - pair[0].pos;
            assert!(step.x > 0.);
            assert_eq!(step.y < 0., i % 2 == 0);
            assert!((step.length() - SPACING).abs() < 1e-4);
        }
    }

    #[test]
    fn preset_lines_are_drawn_straight() {
        for preset in Preset::ALL
            .into_iter()
            .chain([Preset::Rect(2, 5), Preset::Cuboid(3, 2, 4)])
        {
            let board = preset.board();
            for line in board.lines() {
                let points = board.line_points(line, |_| true);
                assert!(
                    matches!(LineShape::of(&points), Some(LineShape::Path(_))),
                    "{preset:?}: {line:?}"
                );
            }
        }
    }

    #[test]
    fn preset_nodes_do_not_overlap() {
        for preset in Preset::ALL {
            let board = preset.board();
            for (i, a) in board.nodes().iter().enumerate() {
                for b in &board.nodes()[i + 1..] {
                    assert!(a.pos.distance(b.pos) > SPACING / 3.0, "{preset:?}");
                }
            }
        }
    }
}
