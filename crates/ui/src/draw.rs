//! What a frame is made of: rounded rectangles, text, dots and lines in DIPs (1/96 inch),
//! painted in order. A renderer (Direct2D on Windows, CoreGraphics on macOS, SVG here)
//! only has to draw these; text that does not fit its rectangle ends in an ellipsis.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    /// Shrunk by `d` on every side.
    pub fn inset(&self, d: f32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
    /// The part of this rectangle inside `o`, if any.
    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = (self.right().min(o.right()), self.bottom().min(o.bottom()));
        (r > x && b > y).then(|| Rect::new(x, y, r - x, b - y))
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
}

/// 0xRRGGBBAA
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const fn rgb(rgb: u32) -> Color {
        Color((rgb << 8) | 0xFF)
    }
    pub const fn rgba(rgba: u32) -> Color {
        Color(rgba)
    }
    pub fn r(&self) -> u8 {
        (self.0 >> 24) as u8
    }
    pub fn g(&self) -> u8 {
        (self.0 >> 16) as u8
    }
    pub fn b(&self) -> u8 {
        (self.0 >> 8) as u8
    }
    pub fn a(&self) -> u8 {
        self.0 as u8
    }
    pub const fn with_alpha(self, a: u8) -> Color {
        Color((self.0 & 0xFFFF_FF00) | a as u32)
    }
    /// This colour painted over the opaque `under`: what shows, opaque.
    pub fn over(self, under: Color) -> Color {
        let a = self.a() as f32 / 255.0;
        let ch = |x: u8, u: u8| (u as f32 * (1.0 - a) + x as f32 * a).round() as u32;
        Color((ch(self.r(), under.r()) << 24) | (ch(self.g(), under.g()) << 16) | (ch(self.b(), under.b()) << 8) | 0xFF)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    /// Segoe UI on Windows, the system font elsewhere.
    Ui,
    /// Consolas / a monospace face, for the log.
    Mono,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A filled rounded rectangle, with an optional 1 px stroke.
    Box { r: Rect, radius: f32, fill: Color, stroke: Option<Color> },
    /// One line of text, vertically centred in `r`.
    Text { r: Rect, text: String, size: f32, weight: u16, color: Color, align: Align, font: Font },
    /// A filled circle (status dots), with an optional soft glow.
    Dot { cx: f32, cy: f32, radius: f32, color: Color, glow: bool },
    /// A circle's outline, `width` wide (a connected dot's ripple).
    Ring { cx: f32, cy: f32, radius: f32, width: f32, color: Color },
    /// Clip what follows to `r` until the matching `Unclip` (scrolling lists).
    Clip { r: Rect },
    Unclip,
}

/// The palette of docs/settings-onepage.html.
pub mod theme {
    use super::Color;
    pub const BG: Color = Color::rgb(0x16181c);
    pub const PANEL: Color = Color::rgb(0x1f2228);
    pub const PANEL2: Color = Color::rgb(0x262a31);
    pub const PRESSED: Color = Color::rgb(0x30353e);
    pub const LINE: Color = Color::rgb(0x2e333b);
    pub const FG: Color = Color::rgb(0xe8eaed);
    pub const DIM: Color = Color::rgb(0x8d939e);
    pub const FAINT: Color = Color::rgb(0x6c727d);
    pub const ACC: Color = Color::rgb(0x3fb37f);
    pub const ACCD: Color = Color::rgb(0x2b7d59);
    pub const ACC_TINT: Color = Color::rgba(0x2b7d5926);
    pub const OK_TEXT: Color = Color::rgb(0x9fd8bd);
    /// The hero's and the tempo readout's detail line.
    pub const META: Color = Color::rgb(0xb9c0c9);
    pub const WARN: Color = Color::rgb(0xe3a33c);
    pub const WARN_TINT: Color = Color::rgba(0xe3a33c22);
    pub const RCV_TINT: Color = Color::rgba(0x3fb37f1f);
    pub const SHEET: Color = Color::rgb(0x1b1e23);
    pub const SCRIM: Color = Color::rgba(0x000000aa);
    pub const GRAB: Color = Color::rgb(0x444a54);
    pub const IDLE_DOT: Color = Color::rgb(0x59606b);
    /// The black keys in the Apply now sheet's key grid.
    pub const BLACK_KEY: Color = Color::rgb(0x121418);
    /// A forgotten RTP peer's row while it can still be undone.
    pub const FORGOT: Color = Color::rgb(0x2a2f37);
    pub const FORGOT_LINE: Color = Color::rgb(0x3a404a);
}

/// Text measured before it is drawn. Renderers draw one line per item and cut what does not
/// fit with an ellipsis, so wrapping and keeping a name's end happen in layout, from an
/// estimate. For the UI face the estimate can be ~8% short of a real font (SF Pro, Arial
/// metrics), so [`wrap`] and [`keep_end`] fill only [`HEADROOM`] of the box; monospace is
/// counted at its widest and fills it all.
pub mod fit {
    use super::Font;

    /// The share of a box the UI face's text is fitted to.
    pub const HEADROOM: f32 = 0.92;

    pub fn room(w: f32, font: Font) -> f32 {
        if font == Font::Ui {
            w * HEADROOM
        } else {
            w
        }
    }

    /// One character's advance in ems, in the UI face (Segoe UI / the system font).
    fn em(c: char) -> f32 {
        match c {
            'i' | 'l' | 'j' | 't' | 'f' | 'r' | 'I' | '.' | ',' | '\'' | '!' | '|' | ':' | ';' | ' ' => 0.28,
            '(' | ')' | '[' | ']' | '-' | '/' | '·' | '"' => 0.36,
            'M' | 'W' | 'm' | 'w' => 0.87,
            'a'..='z' => 0.52,
            '0'..='9' => 0.55,
            'A'..='Z' => 0.66,
            '=' | '+' | '<' | '>' => 0.6,
            '…' => 0.65,
            '›' => 0.5,
            '♯' | '♭' => 0.6,
            _ => 1.0, // → ✕ and anything wider
        }
    }

    /// The estimated width of `text` in DIPs. Monospace is 0.62 em a character, the wider
    /// of Consolas and Menlo, so it never counts short.
    pub fn width(text: &str, size: f32, weight: u16, font: Font) -> f32 {
        match font {
            Font::Mono => text.chars().count() as f32 * size * 0.62,
            Font::Ui => text.chars().map(em).sum::<f32>() * size * if weight >= 600 { 1.04 } else { 1.0 },
        }
    }

    /// `text`, or as much of it as fits in `w` followed by "…".
    pub fn ellipsize(text: &str, w: f32, size: f32, weight: u16, font: Font) -> String {
        if width(text, size, weight, font) <= w {
            return text.to_string();
        }
        let mut s: String = text.to_string();
        while !s.is_empty() && width(&format!("{}…", s.trim_end()), size, weight, font) > w {
            s.pop();
        }
        format!("{}…", s.trim_end())
    }

    /// `text` broken into lines no wider than `w`, at spaces (a word longer than a line is
    /// split where it must). Past `max_lines`, the last line ends in "…".
    pub fn wrap(text: &str, w: f32, size: f32, weight: u16, font: Font, max_lines: usize) -> Vec<String> {
        let w = room(w, font);
        let fits = |s: &str| width(s, size, weight, font) <= w;
        let mut lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        for word in text.split_whitespace() {
            let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if fits(&cand) {
                cur = cand;
                continue;
            }
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            // a word wider than the line: as many characters as fit, line after line
            for c in word.chars() {
                cur.push(c);
                if !fits(&cur) && cur.chars().count() > 1 {
                    cur.pop();
                    lines.push(std::mem::take(&mut cur));
                    cur.push(c);
                }
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        let max = max_lines.max(1);
        if lines.len() > max {
            let rest = lines[max - 1..].join(" ");
            lines.truncate(max - 1);
            lines.push(ellipsize(&rest, w, size, weight, font));
        }
        lines
    }

    /// `text` unchanged when it fits; else its start, "…" and its last `end_words` words,
    /// so "MIDISPORT 4x4 Anniversary Edition In A" keeps the "In A" that tells it from In B.
    pub fn keep_end(text: &str, w: f32, size: f32, weight: u16, font: Font, end_words: usize) -> String {
        let w = room(w, font);
        if width(text, size, weight, font) <= w {
            return text.to_string();
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.len() <= end_words {
            return ellipsize(text, w, size, weight, font);
        }
        let tail = format!("…{}", words[words.len() - end_words..].join(" "));
        if width(&tail, size, weight, font) > w {
            return ellipsize(text, w, size, weight, font);
        }
        let start = words[..words.len() - end_words].join(" ");
        let mut prefix = String::new();
        for c in start.chars() {
            prefix.push(c);
            if width(&format!("{}{tail}", prefix.trim_end()), size, weight, font) > w {
                prefix.pop();
                break;
            }
        }
        format!("{}{tail}", prefix.trim_end())
    }
}

#[cfg(test)]
mod fit_tests {
    use super::fit::{keep_end, width, wrap};
    use super::{theme, Color, Font};

    const SUMMARY: &str = "A Natural Minor: set 3 (Ch 43 Vox 1, Ch 44 Vox 2, Ch 45 BV 1), skipped 1 locked (Ch 46 BV 2)";

    /// A see-through colour over an opaque one gives what shows: ACCD at 25% over the page.
    #[test]
    fn over_mixes_onto_the_colour_under() {
        assert_eq!(Color::rgba(0x2b7d5940).over(theme::BG), Color::rgba(0x1b312bff));
        assert_eq!(theme::ACC.over(theme::BG), theme::ACC);
    }

    #[test]
    fn fit_estimates() {
        let w = width("MIDISPORT 2x2 In A", 16.0, 600, Font::Ui);
        assert!((135.0..=160.0).contains(&w), "{w}");
        assert_eq!(width("abcd", 12.0, 400, Font::Mono), 4.0 * 12.0 * 0.62);
        assert!(width("Mmmm", 14.0, 400, Font::Ui) > width("iiii", 14.0, 400, Font::Ui));
        assert!(width("Ab", 14.0, 700, Font::Ui) > width("Ab", 14.0, 400, Font::Ui), "bold is wider");
        assert!(width("E♭", 18.0, 700, Font::Ui) <= 30.0, "a flat key fits the Tunes' key column");
        assert!(width("›", 18.0, 400, Font::Ui) <= 16.0, "a chevron fits its column");
    }

    #[test]
    fn fit_wraps_whole_words() {
        let lines = wrap(SUMMARY, 386.0, 12.0, 400, Font::Mono, 2);
        assert_eq!(lines.len(), 2, "{lines:?}");
        for l in &lines {
            assert!(width(l, 12.0, 400, Font::Mono) <= 386.0, "{l}");
        }
        assert_eq!(lines.join(" "), SUMMARY, "nothing lost, nothing added");
        assert_eq!(wrap("short", 386.0, 12.0, 400, Font::Mono, 2), vec!["short".to_string()]);
        assert!(wrap("", 386.0, 12.0, 400, Font::Mono, 2).is_empty());
    }

    #[test]
    fn fit_cuts_the_last_line_with_an_ellipsis() {
        let lines = wrap(SUMMARY, 200.0, 12.0, 400, Font::Mono, 1);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].ends_with('…'), "{}", lines[0]);
        assert!(width(&lines[0], 12.0, 400, Font::Mono) <= 200.0);
        let two = wrap(SUMMARY, 200.0, 12.0, 400, Font::Mono, 2);
        assert_eq!(two.len(), 2);
        assert!(two[1].ends_with('…') && !two[0].ends_with('…'), "{two:?}");
    }

    #[test]
    fn fit_splits_a_word_longer_than_the_line() {
        let lines = wrap("abcdefghijklmnopqrstuvwxyz", 60.0, 12.0, 400, Font::Mono, 5);
        assert!(lines.len() > 1);
        for l in &lines {
            assert!(width(l, 12.0, 400, Font::Mono) <= 60.0, "{l}");
        }
        assert_eq!(lines.concat(), "abcdefghijklmnopqrstuvwxyz");
    }

    #[test]
    fn fit_keeps_a_names_end() {
        let long = "MIDISPORT 4x4 Anniversary Edition In A";
        let k = keep_end(long, 160.0, 16.0, 600, Font::Ui, 2);
        assert!(k.ends_with("…In A"), "{k}");
        assert!(k.starts_with("MIDISPORT"), "{k}");
        assert!(width(&k, 16.0, 600, Font::Ui) <= 160.0, "{k}");
        assert_eq!(keep_end("MIDISPORT 2x2 In A", 171.0, 16.0, 600, Font::Ui, 2), "MIDISPORT 2x2 In A", "fits: unchanged");
        // the end alone does not fit: it is cut at its end like any text
        let tiny = keep_end(long, 30.0, 16.0, 600, Font::Ui, 2);
        assert!(width(&tiny, 16.0, 600, Font::Ui) <= 30.0, "{tiny}");
    }

    /// Real fonts run up to ~8% wider than the estimate (SF Pro, Arial metrics): what
    /// layout fits leaves that much room, so the renderer never cuts the end it kept.
    #[test]
    fn fit_leaves_headroom() {
        let long = "MIDISPORT 4x4 Anniversary Edition In A";
        let k = keep_end(long, 160.0, 16.0, 600, Font::Ui, 2);
        assert!(width(&k, 16.0, 600, Font::Ui) <= 160.0 * 0.92, "{k}");
        for l in wrap(SUMMARY, 300.0, 13.0, 400, Font::Ui, 3) {
            assert!(width(&l, 13.0, 400, Font::Ui) <= 300.0 * 0.92, "{l}");
        }
    }
}
