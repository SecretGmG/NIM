//! The part of the plane shown on the board: panning, zooming and framing.
//!
//! [`View`] maps between world coordinates (y up) and screen pixels (y down,
//! relative to the top left corner of the board on the page).

use crate::geom::{Rect, Vec2};
use crate::studio::NODE_RADIUS;

const MIN_SCALE: f32 = 0.02;
const MAX_SCALE: f32 = 20.0;
/// Framing never magnifies beyond this many pixels per world unit.
const MAX_FIT_ZOOM: f32 = 1.25;

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The world point at the centre of the canvas.
    pub centre: Vec2,
    /// World units per pixel.
    pub scale: f32,
    /// The canvas in screen pixels.
    pub canvas: Rect,
    /// Pixels at the top and bottom of the canvas covered by other things
    /// (a status line, buttons), which framing keeps the board out of.
    pub insets: (f32, f32),
}

impl Default for View {
    fn default() -> Self {
        Self {
            centre: Vec2::ZERO,
            scale: 1.0,
            canvas: Rect::new(0.0, 0.0, 0.0, 0.0),
            insets: (0.0, 0.0),
        }
    }
}

impl View {
    pub fn to_screen(&self, world: Vec2) -> Vec2 {
        let offset = (world - self.centre) / self.scale;
        self.canvas.center() + Vec2::new(offset.x, -offset.y)
    }

    pub fn to_world(&self, screen: Vec2) -> Vec2 {
        let offset = (screen - self.canvas.center()) * self.scale;
        self.centre + Vec2::new(offset.x, -offset.y)
    }

    /// Moves the content by `delta` screen pixels.
    pub fn pan(&mut self, delta: Vec2) {
        self.centre -= Vec2::new(delta.x, -delta.y) * self.scale;
    }

    /// Magnifies by `factor`, keeping the world point under `screen` fixed.
    pub fn zoom_at(&mut self, screen: Vec2, factor: f32) {
        let anchor = self.to_world(screen);
        self.scale = (self.scale / factor).clamp(MIN_SCALE, MAX_SCALE);
        self.centre += anchor - self.to_world(screen);
    }

    /// The part of the canvas left free by the insets.
    fn frame(&self) -> Rect {
        let (top, bottom) = self.insets;
        let mut frame = self.canvas;
        if frame.size().y - top - bottom >= 100.0 {
            frame.min.y += top;
            frame.max.y -= bottom;
        }
        frame
    }

    /// Frames the box `bounds` with a margin; returns false while the canvas
    /// has no size yet.
    pub fn fit(&mut self, bounds: Option<(Vec2, Vec2)>) -> bool {
        let frame = self.frame();
        let visible = frame.size();
        if visible.min_element() < 50.0 {
            return false;
        }
        let (min, max) = bounds.unwrap_or((Vec2::splat(-150.0), Vec2::splat(150.0)));
        let size = max - min + Vec2::splat(6.0 * NODE_RADIUS);
        self.scale = (size / visible)
            .max_element()
            .max(1.0 / MAX_FIT_ZOOM)
            .clamp(MIN_SCALE, MAX_SCALE);
        // The board's middle goes to the middle of the free part.
        self.centre = (min + max) / 2.0;
        let shift = frame.center() - self.canvas.center();
        self.centre -= Vec2::new(shift.x, -shift.y) * self.scale;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        View {
            centre: Vec2::new(10.0, 20.0),
            scale: 2.0,
            canvas: Rect::new(300.0, 0.0, 1300.0, 800.0),
            insets: (0.0, 0.0),
        }
    }

    #[test]
    fn screen_and_world_round_trip_with_y_flipped() {
        let view = view();
        assert_eq!(view.to_screen(view.centre), Vec2::new(800.0, 400.0));
        assert_eq!(
            view.to_screen(Vec2::new(12.0, 22.0)),
            Vec2::new(801.0, 399.0)
        );
        let point = Vec2::new(-37.5, 101.25);
        assert!(view.to_world(view.to_screen(point)).distance(point) < 1e-4);
    }

    #[test]
    fn zooming_keeps_the_cursor_fixed_and_panning_follows_the_pointer() {
        let mut view = view();
        let cursor = Vec2::new(400.0, 100.0);
        let under = view.to_world(cursor);
        view.zoom_at(cursor, 1.5);
        assert!((view.scale - 2.0 / 1.5).abs() < 1e-6);
        assert!(view.to_world(cursor).distance(under) < 1e-3);
        view.zoom_at(cursor, 1e-9);
        assert_eq!(view.scale, MAX_SCALE);

        let before = view.to_screen(Vec2::ZERO);
        view.pan(Vec2::new(30.0, -12.0));
        assert!(
            view.to_screen(Vec2::ZERO)
                .distance(before + Vec2::new(30.0, -12.0))
                < 1e-3
        );
    }

    #[test]
    fn fitting_frames_the_board_inside_the_canvas() {
        let mut view = view();
        let bounds = (Vec2::new(-400.0, -100.0), Vec2::new(1600.0, 300.0));
        assert!(view.fit(Some(bounds)));
        for corner in [bounds.0, bounds.1] {
            assert!(view.canvas.contains(view.to_screen(corner)));
        }
        // Small boards are not blown up.
        assert!(view.fit(Some((Vec2::ZERO, Vec2::ZERO))));
        assert_eq!(view.scale, 1.0 / MAX_FIT_ZOOM);
        // Before the canvas is laid out, fitting waits.
        view.canvas = Rect::new(0.0, 0.0, 0.0, 0.0);
        assert!(!view.fit(None));
    }

    #[test]
    fn fitting_keeps_the_board_clear_of_the_insets() {
        let mut view = View {
            canvas: Rect::new(0.0, 0.0, 400.0, 600.0),
            insets: (100.0, 50.0),
            ..View::default()
        };
        let bounds = (Vec2::new(-200.0, -300.0), Vec2::new(200.0, 300.0));
        assert!(view.fit(Some(bounds)));
        let (top, bottom) = (view.to_screen(bounds.1), view.to_screen(bounds.0));
        assert!(top.y >= 100.0 && bottom.y <= 550.0, "{top:?} {bottom:?}");
        assert!((top.y - 100.0 - (550.0 - bottom.y)).abs() < 1e-3);
    }
}
