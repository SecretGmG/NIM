//! Frames and the maze drawing shared by games and the editor.

use std::{
    fmt::Display,
    io::{self, Write},
};

use crossterm::{
    Command,
    cursor::MoveTo,
    queue,
    style::{Color, Print, Stylize, style},
    terminal::{Clear, ClearType},
};

use crate::board::{Axis, Cell, Maze};

/// A screen built in memory and written in one go. Each line clears the rest
/// of its terminal row and the frame clears everything below it, so redraws
/// overwrite in place instead of blanking the screen first, which flickers.
#[derive(Default)]
pub struct Frame {
    buffer: String,
}

impl Frame {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(&mut self, text: impl Display) -> &mut Self {
        self.buffer.push_str(&text.to_string());
        self
    }

    pub fn colored(&mut self, color: Color, text: impl Display) -> &mut Self {
        self.text(style(text).with(color))
    }

    /// Ends the current line.
    pub fn line(&mut self) -> &mut Self {
        Clear(ClearType::UntilNewLine)
            .write_ansi(&mut self.buffer)
            .expect("writing to a string cannot fail");
        self.buffer.push_str("\r\n");
        self
    }

    pub fn present(&self, out: &mut impl Write) -> io::Result<()> {
        queue!(
            out,
            MoveTo(0, 0),
            Print(&self.buffer),
            Clear(ClearType::FromCursorDown)
        )?;
        out.flush()
    }

    /// The text of the frame without escape sequences, for tests.
    #[cfg(test)]
    pub fn plain(&self) -> String {
        let mut plain = String::new();
        let mut chars = self.buffer.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                // A CSI sequence ends with a letter.
                chars.by_ref().find(|c| c.is_ascii_alphabetic());
            } else if c != '\r' {
                plain.push(c);
            }
        }
        plain
    }
}

/// Draws `maze` with box-drawing walls, each cell as given by `glyph`, and
/// highlights the wall position `cursor` after a cell along an axis.
pub fn draw_maze(
    frame: &mut Frame,
    maze: &Maze,
    glyph: impl Fn(Cell) -> (Color, char),
    cursor: Option<(Cell, Axis)>,
) {
    draw_boundary(frame, maze, None, cursor);
    for row in 0..maze.rows() {
        frame.text("│");
        for col in 0..maze.cols() {
            let cell = Cell::new(row, col);
            let (color, glyph) = glyph(cell);
            frame.text(" ").colored(color, glyph).text(" ");
            let wall = !maze.connected(cell, Axis::Horizontal);
            if cursor == Some((cell, Axis::Horizontal)) {
                frame.colored(Color::Yellow, if wall { "┃" } else { "╎" });
            } else {
                frame.text(if wall { "│" } else { " " });
            }
        }
        frame.line();
        draw_boundary(frame, maze, Some(row), cursor);
    }
}

/// The boundary below `row`, or the top border for `None`.
fn draw_boundary(frame: &mut Frame, maze: &Maze, row: Option<usize>, cursor: Option<(Cell, Axis)>) {
    frame.text("+");
    for col in 0..maze.cols() {
        let cell = row.map(|row| (Cell::new(row, col), Axis::Vertical));
        let wall = !cell.is_some_and(|(cell, axis)| maze.connected(cell, axis));
        if cell.is_some() && cell == cursor {
            frame.colored(Color::Yellow, if wall { "━━━" } else { "┄┄┄" });
        } else {
            frame.text(if wall { "───" } else { "   " });
        }
        frame.text("+");
    }
    frame.line();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mazes_draw_like_their_text_format() {
        let mut maze = Maze::demo();
        maze.set_alive(Cell::new(1, 1), false);
        let mut frame = Frame::new();
        let glyph = |cell| (Color::Green, if maze.is_alive(cell) { 'o' } else { 'x' });
        draw_maze(&mut frame, &maze, glyph, None);
        let ascii = frame.plain().replace('│', "|").replace('─', "-");
        assert_eq!(ascii, maze.to_string());
    }

    #[test]
    fn wall_cursors_are_highlighted() {
        let maze = Maze::open(2, 2);
        let mut frame = Frame::new();
        draw_maze(
            &mut frame,
            &maze,
            |_| (Color::Green, 'o'),
            Some((Cell::new(1, 0), Axis::Horizontal)),
        );
        let plain = frame.plain();
        assert_eq!(plain.lines().nth(3), Some("│ o ╎ o │"));
        let mut frame = Frame::new();
        draw_maze(
            &mut frame,
            &maze,
            |_| (Color::Green, 'o'),
            Some((Cell::new(0, 1), Axis::Vertical)),
        );
        assert_eq!(frame.plain().lines().nth(2), Some("+   +┄┄┄+"));
    }
}
