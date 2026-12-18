//! The look of the studio in one place: palette, type and motion constants,
//! and the egui style built from them.
//!
//! The palette is small and flat, after Baba Is You: a near-black ground,
//! off-white ink, and a few saturated colours that each mean one thing on
//! the board. The hex values are meant to be shared with other front ends.

use bevy_egui::egui::{self, Color32, FontFamily, FontId};

/// The canvas behind everything; also the window clear colour. `#0c0b10`
pub const GROUND: Color32 = Color32::from_rgb(0x0c, 0x0b, 0x10);
/// The side panel and floating labels. `#16141c`
pub const PANEL: Color32 = Color32::from_rgb(0x16, 0x14, 0x1c);
/// Text fields and other sunken surfaces. `#08070b`
pub const FIELD: Color32 = Color32::from_rgb(0x08, 0x07, 0x0b);
/// Buttons at rest. `#26212f`
pub const RAISED: Color32 = Color32::from_rgb(0x26, 0x21, 0x2f);
/// Hovered buttons, separators and borders. `#3b3448`
pub const EDGE: Color32 = Color32::from_rgb(0x3b, 0x34, 0x48);
/// Live nodes and body text. `#f4efe6`
pub const INK: Color32 = Color32::from_rgb(0xf4, 0xef, 0xe6);
/// Secondary text. `#958da3`
pub const MUTED: Color32 = Color32::from_rgb(0x95, 0x8d, 0xa3);
/// Live nodes that cannot join the current move. `#5a5466`
pub const DIM: Color32 = Color32::from_rgb(0x5a, 0x54, 0x66);
/// Traces of taken nodes. `#3a3542`
pub const FAINT: Color32 = Color32::from_rgb(0x3a, 0x35, 0x42);
/// The selection, a selected line and the line being drawn. `#f6d743`
pub const YELLOW: Color32 = Color32::from_rgb(0xf6, 0xd7, 0x43);
/// Nodes that can still join the move; the nimber. `#4fc8ec`
pub const CYAN: Color32 = Color32::from_rgb(0x4f, 0xc8, 0xec);
/// Hints and winning moves; a win. `#8fd856`
pub const GREEN: Color32 = Color32::from_rgb(0x8f, 0xd8, 0x56);
/// Errors, refused moves; a loss. `#ec553f`
pub const RED: Color32 = Color32::from_rgb(0xec, 0x55, 0x3f);
/// The studio's own accent: title, headings, the first player. `#e8508c`
pub const PINK: Color32 = Color32::from_rgb(0xe8, 0x50, 0x8c);
/// The second player. `#5a8cf0`
pub const BLUE: Color32 = Color32::from_rgb(0x5a, 0x8c, 0xf0);

/// Line colours, cycled; the second round is lighter. Kept clear of the
/// state colours above so a line never reads as a highlight.
pub const LINES: [Color32; 6] = [
    PINK,
    BLUE,
    Color32::from_rgb(0xe8, 0x92, 0x48), // orange #e89248
    Color32::from_rgb(0x9c, 0x6e, 0xe8), // violet #9c6ee8
    Color32::from_rgb(0x3e, 0xb8, 0xa0), // teal   #3eb8a0
    Color32::from_rgb(0xb6, 0x8c, 0x5a), // rock   #b68c5a
];

/// Newton basin tints, in the order the roots are listed. Dark enough that
/// the brightest dithered band stays well below the board's colours.
pub const BASINS: [Color32; 4] = [
    Color32::from_rgb(0x3c, 0x16, 0x3e), // plum  #3c163e
    Color32::from_rgb(0x16, 0x2a, 0x5c), // navy  #162a5c
    Color32::from_rgb(0x10, 0x3c, 0x3a), // pine  #103c3a
    Color32::from_rgb(0x40, 0x2a, 0x14), // umber #402a14
];

/// Seconds per frame of the boil: outlines are redrawn from a few frames
/// that cycle slowly, like hand-drawn animation.
pub const BOIL_SECONDS: f64 = 0.25;
/// Number of distinct boil frames.
pub const BOIL_FRAMES: u32 = 3;
/// Seconds a taken node takes to pop, and a placed node to settle.
pub const POP_SECONDS: f64 = 0.32;
pub const SETTLE_SECONDS: f64 = 0.22;
/// Logical pixels per texel of the film grain over the canvas and panel.
pub const GRAIN_PIXEL: f32 = 2.0;

/// The colour of line `index`.
pub fn line_colour(index: usize) -> Color32 {
    let base = LINES[index % LINES.len()];
    if (index / LINES.len()) % 2 == 1 {
        lerp(base, INK, 0.4)
    } else {
        base
    }
}

/// The colour of a player in turn and result messages.
pub fn player_colour(first: bool) -> Color32 {
    if first { PINK } else { BLUE }
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// The current boil frame.
pub fn boil(time: f64) -> u32 {
    (time / BOIL_SECONDS) as u32 % BOIL_FRAMES
}

/// The blocky display face (Silkscreen Bold, SIL OFL 1.1) for titles,
/// headings and big moments. Body text keeps egui's default fonts. Sizes
/// that are multiples of 8 land on its pixel grid.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

/// Installs the fonts and the egui style.
pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "silkscreen".into(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/Silkscreen-Bold.ttf")).into(),
    );
    // Fall back to the default fonts for glyphs the display face lacks.
    let mut family = vec!["silkscreen".to_owned()];
    family.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("display".into()), family);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 7.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.combo_width = 120.0;
        style.animation_time = 0.08;
        let v = &mut style.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = egui::Stroke::new(2.0, EDGE);
        v.window_corner_radius = 0.into();
        v.menu_corner_radius = 0.into();
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
        v.extreme_bg_color = FIELD;
        v.faint_bg_color = RAISED;
        v.selection.bg_fill = lerp(GROUND, PINK, 0.45);
        v.selection.stroke = egui::Stroke::new(1.5, INK);
        v.hyperlink_color = CYAN;
        v.text_cursor.stroke = egui::Stroke::new(2.0, YELLOW);
        v.widgets.noninteractive.fg_stroke.color = lerp(MUTED, INK, 0.5);
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(2.0, EDGE);
        v.widgets.noninteractive.corner_radius = 0.into();
        let w = &mut v.widgets;
        for (widget, fill, stroke) in [
            (&mut w.inactive, RAISED, egui::Stroke::NONE),
            (&mut w.hovered, EDGE, egui::Stroke::new(1.5, MUTED)),
            (
                &mut w.active,
                lerp(GROUND, PINK, 0.6),
                egui::Stroke::new(1.5, INK),
            ),
            (&mut w.open, EDGE, egui::Stroke::NONE),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = stroke;
            widget.fg_stroke.color = INK;
            widget.corner_radius = 0.into();
            widget.expansion = 0.0;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(c: Color32) -> f32 {
        0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32
    }

    #[test]
    fn line_colours_are_distinct_and_readable() {
        let colours: Vec<Color32> = (0..12).map(line_colour).collect();
        for (i, a) in colours.iter().enumerate() {
            // Bright enough to read on the dark ground.
            assert!(luma(*a) > 110.0, "line {i} is too dark: {a:?}");
            for b in &colours[i + 1..] {
                let distance: i32 = [(a.r(), b.r()), (a.g(), b.g()), (a.b(), b.b())]
                    .iter()
                    .map(|&(x, y)| (x as i32 - y as i32).abs())
                    .sum();
                assert!(distance > 20, "{a:?} and {b:?} look alike");
            }
        }
    }

    #[test]
    fn the_board_stands_out_from_the_background() {
        // Basins sit well below the dimmest node a player must still see.
        for basin in BASINS {
            assert!(luma(basin) + 30.0 < luma(DIM), "{basin:?}");
        }
        assert!(luma(DIM) + 40.0 < luma(INK));
        assert!(luma(FAINT) < luma(DIM));
    }
}
