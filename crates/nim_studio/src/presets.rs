//! Well-known games from [`taking_game::Builder`], laid out for drawing.

use std::collections::{BTreeSet, HashMap};
use std::f32::consts::TAU;

use taking_game::Builder;

use crate::geom::Vec2;
use crate::model::Board;

/// The distance between neighbouring dots of a preset, in world units.
pub const SPACING: f32 = 80.0;
/// The largest size a preset parameter may take.
pub const MAX_SIZE: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Nim heaps, one row each.
    Heaps(Vec<usize>),
    Kayles(usize),
    Rect(usize, usize),
    Triangle(usize),
    Complete(usize),
    Cuboid(usize, usize, usize),
}

/// What the panel needs to offer a kind of preset.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// The name used in settings and by the page.
    pub key: &'static str,
    pub name: &'static str,
    /// The names of the size fields, with their default values.
    pub sizes: &'static [(&'static str, &'static str)],
    pub help: &'static str,
}

impl Preset {
    pub const KINDS: [Kind; 6] = [
        Kind {
            key: "heaps",
            name: "Nim heaps",
            sizes: &[("heaps", "3 4 5")],
            help: "One row per heap. A move takes any number of dots from one row.",
        },
        Kind {
            key: "rect",
            name: "Rectangle",
            sizes: &[("rows", "3"), ("columns", "4")],
            help: "Every row and every column is a line.",
        },
        Kind {
            key: "triangle",
            name: "Triangle",
            sizes: &[("side", "4")],
            help: "Lines run in three directions.",
        },
        Kind {
            key: "kayles",
            name: "Kayles row",
            sizes: &[("pins", "8")],
            help: "A move takes one pin or two neighbouring pins.",
        },
        Kind {
            key: "complete",
            name: "Complete graph",
            sizes: &[("dots", "5")],
            help: "Every pair of dots is a line.",
        },
        Kind {
            key: "cuboid",
            name: "Box",
            sizes: &[("x", "2"), ("y", "2"), ("z", "2")],
            help: "A box of dots with lines along its three axes.",
        },
    ];

    /// Every kind once, at its default size.
    pub fn all() -> Vec<Preset> {
        Self::KINDS
            .iter()
            .map(|kind| {
                let sizes: Vec<String> = kind.sizes.iter().map(|(_, v)| v.to_string()).collect();
                Preset::parse(kind.key, &sizes).expect("defaults are valid")
            })
            .collect()
    }

    /// The preset of kind `key` with sizes typed by the reader. Heaps are
    /// one field of numbers separated by spaces or commas.
    pub fn parse(key: &str, sizes: &[String]) -> Result<Preset, String> {
        let kind = Self::KINDS
            .iter()
            .find(|kind| kind.key == key)
            .ok_or_else(|| format!("There is no preset called {key}."))?;
        let numbers: Vec<&str> = if key == "heaps" {
            sizes
                .first()
                .map(|text| text.split([' ', ',']).filter(|s| !s.is_empty()).collect())
                .unwrap_or_default()
        } else {
            sizes.iter().map(|s| s.trim()).collect()
        };
        let wanted = if key == "heaps" {
            numbers.len().max(1)
        } else {
            kind.sizes.len()
        };
        let numbers: Vec<usize> = numbers
            .iter()
            .map(|s| s.parse::<usize>().ok().filter(|n| (1..=MAX_SIZE).contains(n)))
            .collect::<Option<_>>()
            .filter(|numbers: &Vec<usize>| numbers.len() == wanted && numbers.len() <= MAX_SIZE)
            .ok_or_else(|| {
                if key == "heaps" {
                    format!(
                        "Give the heaps as up to {MAX_SIZE} whole numbers from 1 to {MAX_SIZE}, separated by spaces."
                    )
                } else {
                    format!("Every size must be a whole number from 1 to {MAX_SIZE}.")
                }
            })?;
        Ok(match (key, &numbers[..]) {
            ("heaps", _) => Preset::Heaps(numbers),
            ("kayles", &[n]) => Preset::Kayles(n),
            ("rect", &[rows, cols]) => Preset::Rect(rows, cols),
            ("triangle", &[side]) => Preset::Triangle(side),
            ("complete", &[n]) => Preset::Complete(n),
            ("cuboid", &[a, b, c]) => Preset::Cuboid(a, b, c),
            _ => unreachable!("sizes were counted above"),
        })
    }

    pub fn name(&self) -> &'static str {
        match self {
            Preset::Heaps(_) => "Nim heaps",
            Preset::Kayles(_) => "Kayles row",
            Preset::Rect(..) => "Rectangle",
            Preset::Triangle(_) => "Triangle",
            Preset::Complete(_) => "Complete graph",
            Preset::Cuboid(..) => "Box",
        }
    }

    pub fn builder(&self) -> Builder {
        match *self {
            Preset::Heaps(ref sizes) => sizes
                .iter()
                .map(|&n| Builder::heap(n))
                .reduce(|all, heap| all.sum(&heap))
                .unwrap_or_else(|| Builder::from_lines(Vec::new())),
            Preset::Kayles(n) => Builder::kayles(n),
            Preset::Rect(rows, cols) => Builder::rect(rows, cols),
            Preset::Triangle(side) => Builder::triangle(side),
            Preset::Complete(n) => Builder::complete_graph(n),
            Preset::Cuboid(a, b, c) => Builder::hyper_cuboid(&[a, b, c]),
        }
    }

    /// Where the dot with builder label `label` is drawn (before centring).
    fn layout(&self, label: usize) -> Vec2 {
        let grid = |x: usize, y: usize| Vec2::new(x as f32, -(y as f32)) * SPACING;
        match *self {
            Preset::Heaps(ref sizes) => {
                // Builder::sum numbers the heaps one after the other.
                let mut first = 0;
                for (row, &size) in sizes.iter().enumerate() {
                    if label < first + size {
                        return grid(label - first, row);
                    }
                    first += size;
                }
                grid(label, 0)
            }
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
            Preset::Heaps(vec![1]),
            Preset::Heaps(vec![4]),
            Preset::Heaps(vec![3, 4, 5]),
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
        for preset in Preset::all()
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
        for preset in Preset::all() {
            let board = preset.board();
            for (i, a) in board.nodes().iter().enumerate() {
                for b in &board.nodes()[i + 1..] {
                    assert!(a.pos.distance(b.pos) > SPACING / 3.0, "{preset:?}");
                }
            }
        }
    }

    #[test]
    fn sizes_are_parsed_and_checked() {
        let sizes = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            Preset::parse("heaps", &sizes(&["3, 4  5"])),
            Ok(Preset::Heaps(vec![3, 4, 5]))
        );
        assert_eq!(
            Preset::parse("rect", &sizes(&["10", " 10"])),
            Ok(Preset::Rect(10, 10))
        );
        assert!(Preset::parse("rect", &sizes(&["3"])).is_err());
        assert!(Preset::parse("triangle", &sizes(&["0"])).is_err());
        assert!(Preset::parse("kayles", &sizes(&["17"])).is_err());
        assert!(Preset::parse("heaps", &sizes(&[""])).is_err());
        assert!(Preset::parse("heaps", &sizes(&["2 x"])).is_err());
        assert!(Preset::parse("dodecahedron", &[]).is_err());
        // A triangle of side 12 has labels beyond 127 but still draws.
        let big = Preset::parse("triangle", &sizes(&["12"])).unwrap().board();
        assert_eq!(big.nodes().len(), 78);
    }
}
