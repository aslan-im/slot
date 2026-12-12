//! A game's page in the RomM library: its cover or a screenshot on the left, with dots for
//! which, and its name, year, genre, size and description on the right.

use crate::draw::{Canvas, Draw, OUT_H};
use crate::network_menu::NetFace;
use crate::plate::UndoFace;
use crate::power_menu::MENU_INK;
use crate::quick_menu::{draw_menu_ground, DIM_INK};
use crate::slot_chrome::MOUTH_H;
use crate::text::{self, Layout};

/// The box a game's picture is made to fit, in pixels.
pub const GAME_ART: (u32, u32) = (300, 300);
pub const GAME_X: f32 = 40.0;
pub const GAME_TOP: f32 = 50.0;
pub const GAME_GAP: f32 = 32.0;
pub const GAME_EDGE: f32 = 20.0;
pub const GAME_TITLE_PX: f32 = 26.0;
pub const GAME_INFO_PX: f32 = 20.0;
pub const GAME_ABOUT_PX: f32 = 18.0;
/// The space between the name, the facts and the description.
pub const GAME_SPACE: f32 = 10.0;
const DOT: f32 = 8.0;
const DOT_PITCH: f32 = 16.0;
const DOT_DROP: f32 = 14.0;
const ELLIPSIS: char = '\u{2026}';

pub fn game_text_width(canvas: Canvas) -> f32 {
    canvas.w - GAME_X - GAME_ART.0 as f32 - GAME_GAP - GAME_EDGE
}

/// Where the text column starts, from the top of the canvas.
pub fn game_text_top(canvas: Canvas) -> f32 {
    GAME_TOP + canvas.inset_y()
}

/// Where the description must end, above the bottom of the screen.
pub fn game_text_bottom(canvas: Canvas) -> f32 {
    canvas.inset_y() + OUT_H as f32 - MOUTH_H - GAME_SPACE
}

fn empty() -> UndoFace {
    UndoFace {
        rgba: Vec::new(),
        w: 0,
        h: 0,
    }
}

fn face(layout: &Layout, max_w: f32, colour: [u8; 3]) -> UndoFace {
    let Some(font) = text::label_font() else {
        return empty();
    };
    let Some(vm) = font.horizontal_line_metrics(layout.px) else {
        return empty();
    };
    let set = layout
        .lines
        .iter()
        .map(|l| text::line_width(font, l, layout.px, layout.tracking))
        .fold(0.0, f32::max)
        .min(max_w);
    let w = (set.ceil() as u32).max(1);
    let h = ((vm.new_line_size * layout.lines.len() as f32).ceil() as u32).max(1);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    text::draw_left(&mut rgba, w, h, layout, 0.0, colour);
    UndoFace { rgba, w, h }
}

/// A game's name, in up to two lines.
pub fn game_title_face(name: &str, max_w: f32) -> UndoFace {
    let Some(font) = text::label_font() else {
        return empty();
    };
    let layout = text::fit(font, name, max_w, 2, GAME_TITLE_PX, 16.0);
    face(&layout, max_w, MENU_INK)
}

/// One fact of a game, such as its year, on one line.
pub fn game_info_face(fact: &str, max_w: f32) -> UndoFace {
    let Some(font) = text::label_font() else {
        return empty();
    };
    let layout = text::fit(font, fact, max_w, 1, GAME_INFO_PX, 14.0);
    face(&layout, max_w, DIM_INK)
}

/// The lines a description takes in `max_w`, no more than fit in `max_h`; when it is cut, the
/// last line ends in an ellipsis.
pub fn about_lines(about: &str, max_w: f32, max_h: f32) -> Vec<String> {
    let Some(font) = text::label_font() else {
        return Vec::new();
    };
    let Some(vm) = font.horizontal_line_metrics(GAME_ABOUT_PX) else {
        return Vec::new();
    };
    let room = (max_h / vm.new_line_size).floor().max(0.0) as usize;
    let mut lines = text::wrap(font, about, GAME_ABOUT_PX, 0.0, max_w, true);
    if lines.len() <= room {
        return lines;
    }
    lines.truncate(room);
    if let Some(last) = lines.last_mut() {
        let mut cut = format!("{last}{ELLIPSIS}");
        while text::line_width(font, &cut, GAME_ABOUT_PX, 0.0) > max_w {
            let mut words: Vec<&str> = last.split(' ').collect();
            if words.len() <= 1 {
                break;
            }
            words.pop();
            *last = words.join(" ");
            cut = format!("{last}{ELLIPSIS}");
        }
        *last = cut;
    }
    lines
}

/// A game's description as written, not in capitals, cut to fit `max_w` by `max_h`.
pub fn game_about_face(about: &str, max_w: f32, max_h: f32) -> UndoFace {
    let lines = about_lines(about, max_w, max_h);
    if lines.is_empty() {
        return empty();
    }
    let layout = Layout {
        lines,
        px: GAME_ABOUT_PX,
        tracking: 0.0,
    };
    face(&layout, max_w, MENU_INK)
}

pub struct GamePage<'a> {
    /// The picture shown: the cover or a screenshot.
    pub art: Option<NetFace>,
    pub title: Option<NetFace>,
    pub info: &'a [NetFace],
    pub about: Option<NetFace>,
    /// Which picture is shown, and how many there are.
    pub dots: (usize, usize),
    pub ground: Option<crate::MenuGround>,
    pub canvas: Canvas,
}

fn push(out: &mut Vec<Draw>, (tex, w, h): NetFace, x: f32, y: f32) {
    if w == 0 || h == 0 {
        return;
    }
    out.push(Draw::Tex {
        x: x.round(),
        y: y.round(),
        w: w as f32,
        h: h as f32,
        tex,
        alpha: 1.0,
    });
}

impl GamePage<'_> {
    pub fn draw(&self, out: &mut Vec<Draw>) {
        draw_menu_ground(self.canvas, self.ground, out);
        let top = game_text_top(self.canvas);
        let (bw, bh) = (GAME_ART.0 as f32, GAME_ART.1 as f32);
        match self.art {
            Some(art) => push(
                out,
                art,
                GAME_X + (bw - art.1 as f32) / 2.0,
                top + (bh - art.2 as f32) / 2.0,
            ),
            None => out.push(Draw::Rect {
                x: GAME_X,
                y: top,
                w: bw,
                h: bh,
                colour: [1.0, 1.0, 1.0, 0.06],
            }),
        }
        let (shown, count) = self.dots;
        if count > 1 {
            let row = DOT_PITCH * (count - 1) as f32 + DOT;
            let x0 = GAME_X + (bw - row) / 2.0;
            for n in 0..count {
                let alpha = if n == shown { 0.9 } else { 0.3 };
                out.push(Draw::Rect {
                    x: (x0 + DOT_PITCH * n as f32).round(),
                    y: (top + bh + DOT_DROP).round(),
                    w: DOT,
                    h: DOT,
                    colour: [1.0, 1.0, 1.0, alpha],
                });
            }
        }
        let x = GAME_X + bw + GAME_GAP;
        let mut y = top;
        if let Some(title) = self.title {
            push(out, title, x, y);
            y += title.2 as f32 + GAME_SPACE;
        }
        for fact in self.info {
            push(out, *fact, x, y);
            y += fact.2 as f32;
        }
        if let Some(about) = self.about {
            push(out, about, x, y + GAME_SPACE);
        }
    }
}

/// Where the description starts below a name `title_h` tall and `facts` facts each `fact_h`
/// tall, as [`GamePage::draw`] lays them out.
pub fn game_about_top(canvas: Canvas, title_h: Option<u32>, facts: &[u32]) -> f32 {
    let mut y = game_text_top(canvas);
    if let Some(h) = title_h {
        y += h as f32 + GAME_SPACE;
    }
    y + facts.iter().map(|&h| h as f32).sum::<f32>() + GAME_SPACE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_font_has_small_letters_for_a_description() {
        let font = text::label_font().unwrap();
        for ch in ['a', 'q', 'z'] {
            assert_ne!(font.lookup_glyph_index(ch), 0, "{ch}");
        }
    }

    #[test]
    fn a_short_description_keeps_its_case_and_all_its_words() {
        let lines = about_lines("Guide the mice to the rockets.", 300.0, 200.0);
        assert_eq!(lines.join(" "), "Guide the mice to the rockets.");
    }

    #[test]
    fn a_long_description_is_cut_with_an_ellipsis_to_its_box() {
        let long = "word ".repeat(400);
        let font = text::label_font().unwrap();
        let line_h = font
            .horizontal_line_metrics(GAME_ABOUT_PX)
            .unwrap()
            .new_line_size;
        let lines = about_lines(&long, 300.0, line_h * 4.5);
        assert_eq!(lines.len(), 4);
        let last = lines.last().unwrap();
        assert!(last.ends_with(ELLIPSIS), "{last}");
        for line in &lines {
            assert!(
                text::line_width(font, line, GAME_ABOUT_PX, 0.0) <= 300.0,
                "{line}"
            );
        }
        assert!(about_lines(&long, 300.0, 1.0).is_empty());
    }

    #[test]
    fn the_page_fits_the_framed_screen() {
        let canvas = Canvas {
            w: crate::OUT_W as f32,
            h: OUT_H as f32,
        };
        assert!(game_text_width(canvas) > 250.0);
        let top = game_about_top(canvas, Some(60), &[28, 28, 28]);
        assert!(
            game_text_bottom(canvas) - top > 100.0,
            "room for a description"
        );
        assert!(GAME_TOP + GAME_ART.1 as f32 + DOT_DROP + DOT < game_text_bottom(canvas));
    }
}
