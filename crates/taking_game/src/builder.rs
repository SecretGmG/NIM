use crate::Position;

/// Constructs well-known families of taking games as lines of node indices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Builder {
    lines: Vec<Vec<usize>>,
}

impl Builder {
    pub fn from_lines(lines: Vec<Vec<usize>>) -> Self {
        Self { lines }
    }

    pub fn lines(&self) -> &[Vec<usize>] {
        &self.lines
    }

    pub fn build(&self) -> Position {
        Position::from_lines(self.lines.iter().map(|line| line.iter().copied()))
    }

    /// The number of node labels in use (one more than the largest label).
    fn label_count(&self) -> usize {
        self.lines.iter().flatten().max().map_or(0, |&max| max + 1)
    }

    /// A single node.
    pub fn unit() -> Self {
        Self::heap(1)
    }

    /// A Nim heap: one line of `size` nodes.
    pub fn heap(size: usize) -> Self {
        Self::from_lines(vec![(0..size).collect()])
    }

    /// Kayles: a row of `size` pins; take one pin or two adjacent pins.
    pub fn kayles(size: usize) -> Self {
        match size {
            0 | 1 => Self::heap(size),
            _ => Self::from_lines((1..size).map(|i| vec![i - 1, i]).collect()),
        }
    }

    /// A `rows × cols` grid whose rows and columns are lines (Nim21).
    pub fn rect(rows: usize, cols: usize) -> Self {
        Self::hyper_cuboid(&[rows, cols])
    }

    /// A `length^dimension` grid with axis-parallel lines.
    pub fn hyper_cube(dimension: usize, length: usize) -> Self {
        Self::hyper_cuboid(&vec![length; dimension])
    }

    /// A grid with the given side lengths and axis-parallel lines.
    pub fn hyper_cuboid(lengths: &[usize]) -> Self {
        if lengths.contains(&0) {
            return Self::default();
        }
        lengths
            .iter()
            .fold(Self::unit(), |grid, &length| grid.extrude(length))
    }

    /// A triangular grid of side `side` with lines in all three directions.
    pub fn triangle(side: usize) -> Self {
        // Node (x, y) with x + y < side is labelled y * side + x.
        let mut lines = Vec::new();
        for i in 0..side {
            lines.push((0..side - i).map(|j| i * side + j).collect()); // rows
            lines.push((0..side - i).map(|j| j * side + i).collect()); // columns
            lines.push((0..=i).map(|j| j * side + i - j).collect()); // diagonals
        }
        Self::from_lines(lines)
    }

    /// The complete graph on `nodes` nodes: every pair of nodes is a line.
    pub fn complete_graph(nodes: usize) -> Self {
        if nodes < 2 {
            return Self::heap(nodes);
        }
        let mut lines = Vec::new();
        for i in 0..nodes {
            lines.extend((i + 1..nodes).map(|j| vec![i, j]));
        }
        Self::from_lines(lines)
    }

    /// The complete graph on `dimension + 1` nodes (a simplex's edges).
    pub fn hyper_tetrahedron(dimension: usize) -> Self {
        Self::complete_graph(dimension + 1)
    }

    /// `length` copies of this game stacked along a new axis, with a new line
    /// through each node's copies.
    pub fn extrude(&self, length: usize) -> Self {
        let shift = self.label_count();
        let mut lines: Vec<Vec<usize>> = (0..length)
            .flat_map(|layer| {
                self.lines
                    .iter()
                    .map(move |line| line.iter().map(|&n| n + layer * shift).collect())
            })
            .collect();
        lines.extend((0..shift).map(|n| (0..length).map(|layer| n + layer * shift).collect()));
        Self::from_lines(lines)
    }

    /// The disjoint sum of two games.
    pub fn sum(mut self, other: &Self) -> Self {
        let shift = self.label_count();
        self.lines.extend(
            other
                .lines
                .iter()
                .map(|line| line.iter().map(|&n| n + shift).collect()),
        );
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes() {
        assert_eq!(Builder::heap(3).lines(), &[vec![0, 1, 2]]);
        assert_eq!(Builder::kayles(3).lines(), &[vec![0, 1], vec![1, 2]]);
        let rect = Builder::rect(2, 3).build();
        assert_eq!(rect.nodes().count_ones(), 6);
        assert_eq!(rect.lines().len(), 5);
        let triangle = Builder::triangle(3).build();
        assert_eq!(triangle.nodes().count_ones(), 6);
        assert_eq!(triangle.lines().len(), 9 - 3); // single-node lines are contained
        assert_eq!(Builder::complete_graph(5).build().lines().len(), 10);
        assert_eq!(Builder::hyper_cube(3, 3).build().lines().len(), 27);
        let sum = Builder::heap(2).sum(&Builder::kayles(3)).build();
        assert_eq!(sum.parts().len(), 2);
        // Heaps merge into one heap of their nim-sum.
        let heaps = Builder::heap(2).sum(&Builder::heap(3)).build();
        assert_eq!(heaps.parts(), vec![crate::Part::heap(1)]);
    }
}
