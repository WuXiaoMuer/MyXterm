//! Terminal colour scheme (independent of UI chrome tokens, UI_SPEC §9) and colour resolution.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

/// `0xRRGGBB` colours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub foreground: u32,
    pub background: u32,
    pub cursor: u32,
    pub selection: u32,
    /// ANSI 0–15.
    pub ansi: [u32; 16],
}

impl Default for Palette {
    /// "MyXterm Night": the terminal is the deepest plane (#101319); colours tuned for ≥ 4.5:1 on it, so even
    /// "dark" ANSI blue stays readable on network-device output.
    fn default() -> Palette {
        Palette {
            foreground: 0xE5E9F0,
            background: 0x101319,
            cursor: 0x8DAAFF,
            selection: 0x2A3A55,
            ansi: [
                0x2B333F, // black (raised so it's visible on the background)
                0xF07878, // red
                0x5DD3A1, // green
                0xF0BC69, // yellow
                0x7FA2FF, // blue
                0xD08AF0, // magenta
                0x66C2D8, // cyan
                0xC9D1DC, // white
                0x6B7686, // bright black
                0xFF9A9A, // bright red
                0x86E8BE, // bright green
                0xFFD58F, // bright yellow
                0xA8C0FF, // bright blue
                0xE6B0FF, // bright magenta
                0x94DCEB, // bright cyan
                0xF5F7FA, // bright white
            ],
        }
    }
}

fn rgb(c: Rgb) -> u32 {
    (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
}

/// xterm 256-colour table for indices 16–255.
fn indexed_256(i: u8) -> u32 {
    match i {
        16..=231 => {
            let i = u32::from(i - 16);
            let level = |v: u32| if v == 0 { 0 } else { 55 + v * 40 };
            (level(i / 36) << 16) | (level((i / 6) % 6) << 8) | level(i % 6)
        }
        232..=255 => {
            let v = 8 + u32::from(i - 232) * 10;
            (v << 16) | (v << 8) | v
        }
        _ => 0,
    }
}

/// Halves the brightness (SGR 2 / DIM).
pub fn dim(c: u32) -> u32 {
    let ch = |s: u32| ((c >> s) & 0xff) * 2 / 3;
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

impl Palette {
    fn index(&self, i: u8, overrides: &Colors) -> u32 {
        if let Some(c) = overrides[usize::from(i)] {
            return rgb(c);
        }
        if i < 16 {
            self.ansi[usize::from(i)]
        } else {
            indexed_256(i)
        }
    }

    /// Foreground colour. `bold_is_bright` maps normal ANSI 0–7 to 8–15 when bold, as most terminals do.
    pub fn resolve(&self, color: Color, overrides: &Colors, is_fg: bool, bold: bool) -> u32 {
        match color {
            Color::Spec(c) => rgb(c),
            Color::Indexed(i) => {
                let i = if bold && i < 8 { i + 8 } else { i };
                self.index(i, overrides)
            }
            Color::Named(n) => self.named(n, overrides, is_fg, bold),
        }
    }

    /// Background colour; `None` means "the terminal background" (so the UI can skip painting it).
    pub fn resolve_bg(&self, color: Color, overrides: &Colors) -> Option<u32> {
        match color {
            Color::Named(NamedColor::Background) => overrides[NamedColor::Background].map(rgb),
            other => Some(self.resolve(other, overrides, false, false)),
        }
    }

    fn named(&self, n: NamedColor, overrides: &Colors, is_fg: bool, bold: bool) -> u32 {
        if let Some(c) = overrides[n] {
            return rgb(c);
        }
        let idx = n as usize;
        match n {
            NamedColor::Foreground | NamedColor::BrightForeground => self.foreground,
            NamedColor::Background => self.background,
            NamedColor::Cursor => self.cursor,
            NamedColor::DimForeground => dim(self.foreground),
            _ if idx < 8 && bold && is_fg => self.ansi[idx + 8],
            _ if idx < 16 => self.ansi[idx],
            _ => {
                // Dim variants of the 8 base colours.
                let base = idx
                    .checked_sub(NamedColor::DimBlack as usize)
                    .filter(|b| *b < 8);
                base.map_or(self.foreground, |b| dim(self.ansi[b]))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_and_grey_ramp() {
        assert_eq!(indexed_256(16), 0x000000);
        assert_eq!(indexed_256(231), 0xFFFFFF);
        assert_eq!(indexed_256(196), 0xFF0000);
        assert_eq!(indexed_256(232), 0x080808);
        assert_eq!(indexed_256(255), 0xEEEEEE);
    }

    #[test]
    fn dim_reduces_each_channel() {
        assert_eq!(dim(0x969696), 0x646464);
    }
}
