//! Pointer gestures on the board, as a small state machine.
//!
//! With the mouse, or a finger and the Dot tool:
//!
//! | Gesture | Edit | Play |
//! | --- | --- | --- |
//! | Click a dot | select / deselect it | select it if it fits the move |
//! | Click a line | select it | select its remaining dots |
//! | Click empty space | add a dot, or clear the selection | clear the selection |
//! | Shift-click empty space | add a dot and select it | |
//! | Drag a dot | move it, or the selection it is in | select the dots crossed |
//! | Drag elsewhere | select the dots in a box | select the dots crossed |
//! | Shift-drag from a dot | draw a line through the dots crossed | add the dots crossed |
//! | Right-click | delete the dot or line | clear the selection |
//! | Right or middle drag | pan | pan |
//!
//! The other [`Tool`]s change what the primary button does in the editor,
//! for screens without Shift or a right button: Line draws a line from a
//! dot (like Shift), Move drags dots and pans elsewhere, Erase deletes what
//! is tapped (like a right click) and pans on a drag.
//!
//! A press only starts a gesture when the pointer is over the board. Once
//! started, a gesture follows the pointer until its button is released.

use crate::geom::Vec2;
use crate::model::{NodeId, segment_distance};
use crate::studio::{Hit, Mode, NODE_RADIUS, Studio, Tool};
use crate::view::View;

/// Screen pixels the pointer must move before a press becomes a drag.
pub const DRAG_THRESHOLD: f32 = 4.0;
/// The same for a finger, which wobbles more.
pub const TOUCH_DRAG_THRESHOLD: f32 = 8.0;
/// How far a dot reaches for the mouse and for a finger, in screen pixels.
pub const MOUSE_REACH: f32 = 8.0;
pub const TOUCH_REACH: f32 = 22.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Primary,
    Secondary,
    Middle,
}

/// The pointer during one frame, in logical screen pixels.
#[derive(Clone, Debug, Default)]
pub struct Pointer {
    pub pos: Option<Vec2>,
    /// Whether the canvas is the topmost thing under the pointer.
    pub hovered: bool,
    pub pressed: Vec<Button>,
    pub down: Vec<Button>,
    pub shift: bool,
    /// Whether the pointer is a finger or a pen rather than a mouse.
    pub touch: bool,
}

impl Pointer {
    fn reach(&self) -> f32 {
        if self.touch { TOUCH_REACH } else { MOUSE_REACH }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Gesture {
    #[default]
    Idle,
    /// Pressed, not yet dragged.
    Press {
        button: Button,
        origin: Vec2,
        hit: Hit,
        shift: bool,
        touch: bool,
    },
    /// Moving nodes from their original positions.
    Move {
        anchor: Vec2,
        origins: Vec<(NodeId, Vec2)>,
    },
    /// Drawing a line through the nodes crossed.
    Stroke {
        nodes: Vec<NodeId>,
        cursor: Vec2,
        reach: f32,
    },
    /// Selecting the nodes crossed, in play.
    Sweep {
        cursor: Vec2,
        reach: f32,
    },
    /// Selecting the nodes in a box.
    Marquee {
        anchor: Vec2,
        cursor: Vec2,
        base: Vec<NodeId>,
    },
    Pan {
        button: Button,
        last: Vec2,
    },
    /// A drag that does nothing, kept until its button is released.
    Inert {
        button: Button,
    },
}

impl Gesture {
    pub fn is_idle(&self) -> bool {
        *self == Gesture::Idle
    }

    /// Advances the gesture by one frame of pointer input.
    pub fn update(&mut self, pointer: &Pointer, studio: &mut Studio, view: &mut View) {
        let Some(pos) = pointer.pos else {
            return;
        };
        let world = view.to_world(pos);
        let released = |button: &Button| !pointer.down.contains(button);
        // Drags that simply end when their button is released say which.
        let ends_with = match self {
            Gesture::Idle => {
                if pointer.hovered
                    && let Some(&button) = pointer.pressed.first()
                {
                    *self = Self::press(button, pos, pointer, studio, view);
                }
                None
            }
            Gesture::Press {
                button,
                origin,
                hit,
                shift,
                touch,
            } => {
                let (button, origin, hit, shift) = (*button, *origin, *hit, *shift);
                let threshold = if *touch {
                    TOUCH_DRAG_THRESHOLD
                } else {
                    DRAG_THRESHOLD
                };
                if pos.distance(origin) > threshold {
                    *self = Self::drag(button, origin, hit, shift, pointer.reach(), studio, view);
                    self.update(pointer, studio, view);
                } else if released(&button) {
                    *self = Gesture::Idle;
                    if pointer.hovered {
                        click(button, hit, shift, view.to_world(origin), studio);
                    }
                }
                None
            }
            Gesture::Move { anchor, origins } => {
                let offset = world - *anchor;
                studio.move_nodes(origins.iter().map(|&(id, origin)| (id, origin + offset)));
                Some(Button::Primary)
            }
            Gesture::Stroke {
                nodes,
                cursor,
                reach,
            } => {
                for id in crossed(studio, *cursor, world, view.scale, *reach) {
                    if !nodes.contains(&id) {
                        nodes.push(id);
                    }
                }
                *cursor = world;
                if released(&Button::Primary) {
                    let nodes = std::mem::take(nodes);
                    *self = Gesture::Idle;
                    match nodes[..] {
                        [] => {}
                        // A Shift-click on a node.
                        [id] => studio.toggle_node(id),
                        _ => {
                            studio.make_line(&nodes);
                        }
                    }
                }
                None
            }
            Gesture::Sweep { cursor, reach } => {
                for id in crossed(studio, *cursor, world, view.scale, *reach) {
                    studio.sweep_node(id);
                }
                *cursor = world;
                Some(Button::Primary)
            }
            Gesture::Marquee {
                anchor,
                cursor,
                base,
            } => {
                *cursor = world;
                let mut nodes = base.clone();
                for id in studio
                    .board()
                    .nodes_in_rect(*anchor, world, |id| studio.is_live(id))
                {
                    if !nodes.contains(&id) {
                        nodes.push(id);
                    }
                }
                studio.select_nodes(nodes);
                Some(Button::Primary)
            }
            Gesture::Pan { button, last } => {
                view.pan(pos - *last);
                *last = pos;
                Some(*button)
            }
            Gesture::Inert { button } => Some(*button),
        };
        if ends_with.is_some_and(|button| released(&button)) {
            *self = Gesture::Idle;
        }
    }

    fn press(button: Button, pos: Vec2, pointer: &Pointer, studio: &Studio, view: &View) -> Self {
        let world = view.to_world(pos);
        let hit = studio.hit_within(world, view.scale, pointer.reach());
        let shift = pointer.shift;
        let line = shift || studio.tool == Tool::Line;
        match (button, hit) {
            // Shift-drag from a node draws a line, previewed from the start.
            (Button::Primary, Hit::Node(id)) if line && studio.mode() == Mode::Edit => {
                Gesture::Stroke {
                    nodes: vec![id],
                    cursor: world,
                    reach: pointer.reach(),
                }
            }
            _ => Gesture::Press {
                button,
                origin: pos,
                hit,
                shift,
                touch: pointer.touch,
            },
        }
    }

    fn drag(
        button: Button,
        origin: Vec2,
        hit: Hit,
        shift: bool,
        reach: f32,
        studio: &mut Studio,
        view: &View,
    ) -> Self {
        let start = view.to_world(origin);
        let tool = studio.tool;
        match (button, studio.mode(), hit) {
            (Button::Secondary | Button::Middle, _, _) => Gesture::Pan {
                button,
                last: origin,
            },
            (Button::Primary, Mode::Edit, _) if tool == Tool::Erase => Gesture::Pan {
                button,
                last: origin,
            },
            (Button::Primary, Mode::Edit, Hit::Node(id)) => {
                // Dragging a selected node moves the whole selection.
                let moving = if studio.selection().contains(id) {
                    studio.selection().nodes.clone()
                } else {
                    vec![id]
                };
                studio.begin_move();
                let origins = moving
                    .into_iter()
                    .filter_map(|id| Some((id, studio.board().pos(id)?)))
                    .collect();
                Gesture::Move {
                    anchor: start,
                    origins,
                }
            }
            (Button::Primary, Mode::Edit, _) if tool == Tool::Move => Gesture::Pan {
                button,
                last: origin,
            },
            (Button::Primary, Mode::Edit, _) => {
                // Without Shift the box replaces the whole selection, a
                // picked line included.
                if !shift {
                    studio.clear_selection();
                }
                Gesture::Marquee {
                    anchor: start,
                    cursor: start,
                    base: studio.selection().nodes.clone(),
                }
            }
            (Button::Primary, Mode::Play, _) if studio.can_select() => {
                if !shift {
                    studio.clear_selection();
                }
                if let Hit::Node(id) = hit {
                    studio.sweep_node(id);
                }
                Gesture::Sweep {
                    cursor: start,
                    reach,
                }
            }
            (Button::Primary, Mode::Play, _) => Gesture::Inert { button },
        }
    }

    /// Abandons the gesture, undoing its effect where that makes sense.
    /// Returns whether there was anything to cancel.
    pub fn cancel(&mut self, studio: &mut Studio) -> bool {
        match std::mem::take(self) {
            Gesture::Idle => false,
            Gesture::Move { .. } => {
                studio.cancel_move();
                true
            }
            Gesture::Marquee { base, .. } => {
                studio.select_nodes(base);
                true
            }
            // Keep panning until the button is released.
            pan @ Gesture::Pan { .. } => {
                *self = pan;
                true
            }
            _ => true,
        }
    }

    /// The line being drawn and the cursor, for a preview.
    pub fn stroke(&self) -> Option<(&[NodeId], Vec2)> {
        match self {
            Gesture::Stroke { nodes, cursor, .. } => Some((nodes, *cursor)),
            _ => None,
        }
    }

    /// The corners of the selection box, in world coordinates.
    pub fn marquee(&self) -> Option<(Vec2, Vec2)> {
        match self {
            Gesture::Marquee { anchor, cursor, .. } => Some((*anchor, *cursor)),
            _ => None,
        }
    }

    pub fn is_panning(&self) -> bool {
        matches!(self, Gesture::Pan { .. })
    }

    pub fn is_moving(&self) -> bool {
        matches!(self, Gesture::Move { .. })
    }
}

fn click(button: Button, hit: Hit, shift: bool, world: Vec2, studio: &mut Studio) {
    // The Erase tool turns taps into right clicks.
    let button = match (button, studio.mode(), studio.tool) {
        (Button::Primary, Mode::Edit, Tool::Erase) => {
            if hit == Hit::Empty {
                studio.info("Tap a dot or a line to delete it.");
                return;
            }
            Button::Secondary
        }
        _ => button,
    };
    match (button, studio.mode(), hit) {
        (Button::Primary, Mode::Edit, Hit::Node(id)) => studio.toggle_node(id),
        (Button::Primary, Mode::Edit, Hit::Line(line)) => studio.toggle_line(line),
        (Button::Primary, Mode::Edit, Hit::Empty) => {
            let adds = studio.tool == Tool::Dot;
            if adds && (shift || studio.selection().is_empty()) {
                studio.add_node(world, shift);
            } else {
                studio.clear_selection();
            }
        }
        (Button::Primary, Mode::Play, Hit::Node(id)) => studio.click_node(id),
        (Button::Primary, Mode::Play, Hit::Line(line)) => studio.select_line_nodes(line),
        (Button::Secondary, Mode::Edit, Hit::Node(id)) => studio.delete_node(id),
        (Button::Secondary, Mode::Edit, Hit::Line(line)) => studio.delete_line(line),
        (Button::Primary | Button::Secondary, _, _) => studio.clear_selection(),
        (Button::Middle, _, _) => {}
    }
}

/// The live nodes near the segment from `from` to `to`, nearest to `from`
/// first. Sampling whole segments means fast strokes cannot skip nodes.
fn crossed(studio: &Studio, from: Vec2, to: Vec2, scale: f32, reach: f32) -> Vec<NodeId> {
    let radius = NODE_RADIUS.max(reach * scale);
    let mut nodes: Vec<_> = studio
        .board()
        .nodes()
        .iter()
        .filter(|node| studio.is_live(node.id) && segment_distance(node.pos, from, to) <= radius)
        .collect();
    nodes.sort_by(|a, b| {
        a.pos
            .distance_squared(from)
            .total_cmp(&b.pos.distance_squared(from))
    });
    nodes.into_iter().map(|node| node.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;
    use crate::model::Board;
    use crate::studio::Opponent;

    /// A board of nodes 80 apart along y = 0, shown at scale 1 with the
    /// world origin at screen (500, 500).
    struct Rig {
        studio: Studio,
        view: View,
        gesture: Gesture,
        ids: Vec<NodeId>,
        touch: bool,
    }

    impl Rig {
        fn new(n: usize) -> Self {
            let mut board = Board::default();
            let ids = (0..n)
                .map(|i| board.add_node(Vec2::new(80.0 * i as f32, 0.0)))
                .collect();
            let view = View {
                centre: Vec2::ZERO,
                scale: 1.0,
                canvas: Rect::new(0.0, 0.0, 1000.0, 1000.0),
                insets: (0.0, 0.0),
            };
            Self {
                studio: Studio::new(board),
                view,
                gesture: Gesture::Idle,
                ids,
                touch: false,
            }
        }

        fn screen(&self, world: Vec2) -> Vec2 {
            self.view.to_screen(world)
        }

        fn frame(&mut self, world: Vec2, pressed: &[Button], down: &[Button], shift: bool) {
            let screen = self.screen(world);
            self.frame_at(screen, pressed, down, shift);
        }

        fn frame_at(&mut self, screen: Vec2, pressed: &[Button], down: &[Button], shift: bool) {
            let pointer = Pointer {
                pos: Some(screen),
                hovered: true,
                pressed: pressed.to_vec(),
                down: down.to_vec(),
                shift,
                touch: self.touch,
            };
            self.gesture
                .update(&pointer, &mut self.studio, &mut self.view);
        }

        /// Presses at the first point, drags through the others, releases.
        /// The path is given in world coordinates before the drag, so pans
        /// follow the pointer on screen.
        fn drag(&mut self, button: Button, path: &[Vec2], shift: bool) {
            let path: Vec<Vec2> = path.iter().map(|&world| self.screen(world)).collect();
            self.frame_at(path[0], &[button], &[button], shift);
            for &point in &path[1..] {
                self.frame_at(point, &[], &[button], shift);
            }
            self.frame_at(*path.last().unwrap(), &[], &[], shift);
        }

        fn click(&mut self, button: Button, world: Vec2, shift: bool) {
            self.drag(button, &[world], shift);
        }

        fn node(&self, i: usize) -> Vec2 {
            self.studio.board().pos(self.ids[i]).unwrap()
        }
    }

    #[test]
    fn shift_drag_draws_a_line_through_crossed_nodes_without_moving_them() {
        let mut rig = Rig::new(4);
        let before = rig.studio.board().clone();
        // Jump straight to the third node, then back across the second.
        rig.drag(
            Button::Primary,
            &[rig.node(0), rig.node(2), rig.node(1)],
            true,
        );
        let board = rig.studio.board();
        assert_eq!(board.nodes(), before.nodes());
        assert_eq!(board.lines().len(), 1);
        assert_eq!(board.lines()[0].nodes(), &rig.ids[..3]);
        assert_eq!(rig.studio.selection().line, Some(0));
        rig.studio.undo();
        assert!(rig.studio.board().lines().is_empty());
        assert!(!rig.studio.can_undo());
    }

    #[test]
    fn shift_click_toggles_and_plain_clicks_add_or_deselect() {
        let mut rig = Rig::new(2);
        rig.click(Button::Primary, rig.node(0), true);
        assert_eq!(rig.studio.selection().nodes, [rig.ids[0]]);
        // With a selection, clicking empty space only clears it.
        let empty = Vec2::new(40.0, 300.0);
        rig.click(Button::Primary, empty, false);
        assert!(rig.studio.selection().is_empty());
        assert_eq!(rig.studio.board().nodes().len(), 2);
        rig.click(Button::Primary, empty, false);
        assert_eq!(rig.studio.board().nodes().len(), 3);
        assert_eq!(rig.studio.board().nodes()[2].pos, empty);
        // Shift adds and selects, to build a line node by node.
        rig.click(Button::Primary, Vec2::new(40.0, -300.0), true);
        rig.click(Button::Primary, Vec2::new(140.0, -300.0), true);
        assert_eq!(rig.studio.selection().nodes.len(), 2);
        assert!(rig.studio.make_line_from_selection());
    }

    #[test]
    fn a_box_replaces_the_selection_a_picked_line_included() {
        let mut rig = Rig::new(4);
        rig.drag(Button::Primary, &[rig.node(0), rig.node(1)], true);
        assert_eq!(rig.studio.selection().line, Some(0));
        // A box around the last two nodes, from empty space.
        let corner = Vec2::new(rig.node(2).x - 30.0, -60.0);
        rig.drag(
            Button::Primary,
            &[corner, rig.node(3) + Vec2::new(30.0, 60.0)],
            false,
        );
        assert_eq!(rig.studio.selection().line, None);
        assert_eq!(rig.studio.selection().nodes, &rig.ids[2..]);
        rig.studio.delete_selection();
        assert_eq!(rig.studio.board().lines().len(), 1, "the line stays");
    }

    #[test]
    fn dragging_moves_a_node_or_the_selection_it_belongs_to() {
        let mut rig = Rig::new(3);
        let (a, b) = (rig.node(0), rig.node(1));
        rig.drag(Button::Primary, &[a, a + Vec2::new(0.0, 50.0)], false);
        assert_eq!(rig.node(0), a + Vec2::new(0.0, 50.0));
        assert_eq!(rig.node(1), b);
        assert!(rig.studio.selection().is_empty(), "a drag is not a click");

        rig.studio.select_nodes(vec![rig.ids[0], rig.ids[1]]);
        let a = rig.node(0);
        rig.drag(Button::Primary, &[b, b + Vec2::new(10.0, 0.0)], false);
        assert_eq!(rig.node(0), a + Vec2::new(10.0, 0.0));
        assert_eq!(rig.node(1), b + Vec2::new(10.0, 0.0));
        // One undo step per drag.
        rig.studio.undo();
        assert_eq!(rig.node(1), b);
    }

    #[test]
    fn escape_puts_dragged_nodes_back() {
        let mut rig = Rig::new(2);
        let a = rig.node(0);
        rig.frame(a, &[Button::Primary], &[Button::Primary], false);
        rig.frame(a + Vec2::new(60.0, 60.0), &[], &[Button::Primary], false);
        assert!(rig.gesture.is_moving());
        assert!(rig.gesture.cancel(&mut rig.studio));
        assert_eq!(rig.node(0), a);
        assert!(!rig.studio.can_undo());
        // The rest of the drag does nothing.
        rig.frame(a + Vec2::new(90.0, 0.0), &[], &[], false);
        assert_eq!(rig.node(0), a);
    }

    #[test]
    fn box_selection_replaces_or_extends() {
        let mut rig = Rig::new(4);
        let path = [Vec2::new(-20.0, -50.0), Vec2::new(100.0, 50.0)];
        rig.drag(Button::Primary, &path, false);
        assert_eq!(rig.studio.selection().nodes, &rig.ids[..2]);
        let path = [Vec2::new(220.0, -50.0), Vec2::new(260.0, 50.0)];
        rig.drag(Button::Primary, &path, true);
        assert_eq!(
            rig.studio.selection().nodes,
            [rig.ids[0], rig.ids[1], rig.ids[3]]
        );
        assert_eq!(rig.studio.board().nodes().len(), 4, "no node added");
    }

    #[test]
    fn right_click_deletes_and_right_drag_pans() {
        let mut rig = Rig::new(3);
        rig.studio.make_line(&rig.ids[1..]);
        rig.click(Button::Secondary, Vec2::new(120.0, 0.0), false);
        assert!(rig.studio.board().lines().is_empty());
        rig.click(Button::Secondary, rig.node(0), false);
        assert_eq!(rig.studio.board().nodes().len(), 2);

        let centre = rig.view.centre;
        let nodes = rig.studio.board().clone();
        let start = rig.node(1);
        rig.drag(
            Button::Secondary,
            &[start, start + Vec2::new(100.0, 0.0)],
            false,
        );
        assert_eq!(rig.studio.board(), &nodes, "panning deletes nothing");
        assert_eq!(rig.view.centre, centre - Vec2::new(100.0, 0.0));
        rig.drag(Button::Middle, &[Vec2::ZERO, Vec2::new(0.0, 30.0)], false);
        assert_eq!(rig.view.centre, centre - Vec2::new(100.0, 30.0));
    }

    #[test]
    fn a_fast_pan_released_in_the_next_frame_never_deletes() {
        let mut rig = Rig::new(1);
        let right = Button::Secondary;
        rig.frame(rig.node(0), &[right], &[right], false);
        rig.frame(Vec2::new(70., 30.), &[], &[], false);
        assert!(rig.gesture.is_idle());
        assert_eq!(rig.studio.board().nodes().len(), 1);
        assert_ne!(rig.view.centre, Vec2::ZERO);
    }

    #[test]
    fn presses_off_the_canvas_never_reach_the_board() {
        let mut rig = Rig::new(1);
        let pointer = Pointer {
            pos: Some(rig.screen(Vec2::new(0.0, 200.0))),
            hovered: false,
            pressed: vec![Button::Primary],
            down: vec![Button::Primary],
            shift: false,
            touch: false,
        };
        rig.gesture.update(&pointer, &mut rig.studio, &mut rig.view);
        assert!(rig.gesture.is_idle());
        rig.frame(Vec2::new(0.0, 200.0), &[], &[], false);
        assert_eq!(rig.studio.board().nodes().len(), 1);
    }

    #[test]
    fn dragging_in_play_selects_what_fits_and_nothing_else() {
        let mut rig = Rig::new(4);
        rig.studio.make_line(&rig.ids[..3]);
        rig.studio.opponent = Opponent::Human;
        rig.studio.set_mode(Mode::Play);
        // Sweep from the first node across the whole row: the fourth node is
        // on another line and stays out.
        rig.drag(Button::Primary, &[rig.node(0), rig.node(3)], false);
        assert_eq!(rig.studio.selection().nodes, &rig.ids[..3]);
        // Starting a new sweep replaces the selection.
        rig.drag(
            Button::Primary,
            &[rig.node(3), rig.node(3) + Vec2::Y * 30.0],
            false,
        );
        assert_eq!(rig.studio.selection().nodes, [rig.ids[3]]);
        // Clicking a line selects its remaining nodes; empty space clears.
        rig.click(Button::Primary, Vec2::new(40.0, 0.0), false);
        assert_eq!(rig.studio.selection().nodes, &rig.ids[..3]);
        rig.click(Button::Primary, Vec2::new(40.0, 300.0), false);
        assert!(rig.studio.selection().is_empty());
        assert_eq!(rig.studio.board().nodes().len(), 4);
    }

    #[test]
    fn touch_tools_stand_in_for_shift_and_the_right_button() {
        let mut rig = Rig::new(4);
        rig.touch = true;
        // Line: a drag from a dot draws a line; taps on empty space add nothing.
        rig.studio.tool = Tool::Line;
        rig.drag(Button::Primary, &[rig.node(0), rig.node(2)], false);
        assert_eq!(rig.studio.board().lines()[0].nodes(), &rig.ids[..3]);
        rig.click(Button::Primary, Vec2::new(40.0, 300.0), false);
        rig.click(Button::Primary, Vec2::new(40.0, 300.0), false);
        assert_eq!(rig.studio.board().nodes().len(), 4);
        // A finger reaches further than the mouse: a tap 20 px off still hits.
        rig.click(Button::Primary, rig.node(3) + Vec2::new(0.0, 20.0), false);
        assert_eq!(rig.studio.selection().nodes, [rig.ids[3]]);

        // Move: dots move, empty space pans instead of picking.
        rig.studio.tool = Tool::Move;
        rig.studio.clear_selection();
        let a = rig.node(0);
        rig.drag(Button::Primary, &[a, a + Vec2::new(0.0, 60.0)], false);
        assert_eq!(rig.node(0), a + Vec2::new(0.0, 60.0));
        let centre = rig.view.centre;
        rig.drag(
            Button::Primary,
            &[Vec2::new(40.0, 300.0), Vec2::new(90.0, 300.0)],
            false,
        );
        assert_eq!(rig.view.centre, centre - Vec2::new(50.0, 0.0));
        assert!(rig.studio.selection().is_empty());

        // Erase: taps delete; a tap on empty space explains itself.
        rig.studio.tool = Tool::Erase;
        rig.click(Button::Primary, Vec2::new(120.0, 0.0), false);
        assert!(rig.studio.board().lines().is_empty());
        rig.click(Button::Primary, rig.node(3), false);
        assert_eq!(rig.studio.board().nodes().len(), 3);
        rig.click(Button::Primary, Vec2::new(500.0, -400.0), false);
        assert_eq!(rig.studio.board().nodes().len(), 3);
        assert!(!rig.studio.notice().unwrap().error);

        // Dot: the studio's own mouse, so a tap on empty space adds a dot,
        // and the tools change nothing in play.
        rig.studio.tool = Tool::Dot;
        rig.click(Button::Primary, Vec2::new(500.0, -400.0), false);
        assert_eq!(rig.studio.board().nodes().len(), 4);
        rig.studio.tool = Tool::Erase;
        rig.studio.opponent = Opponent::Human;
        rig.studio.set_mode(Mode::Play);
        rig.click(Button::Primary, rig.node(1), false);
        assert_eq!(rig.studio.selection().nodes, [rig.ids[1]]);
        assert_eq!(rig.studio.board().nodes().len(), 4);
    }
}
