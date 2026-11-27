//! UI design tokens (UI_SPEC v1.2 §9, dark palette from DES-003 C7). Single source for chrome colours and sizes.

use gpui::{Hsla, rgb};
use std::sync::atomic::{AtomicU8, Ordering};

/// The app theme. `color::*` constants are *roles* (their dark values double as keys); [`c`] maps a role to the
/// active theme's colour, so every view follows a theme switch without touching call sites (Fable UI R2 #2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
    HighContrast,
}

static THEME: AtomicU8 = AtomicU8::new(0);

pub fn set_theme(t: Theme) {
    THEME.store(t as u8, Ordering::Relaxed);
}

pub fn theme() -> Theme {
    match THEME.load(Ordering::Relaxed) {
        1 => Theme::Light,
        2 => Theme::HighContrast,
        _ => Theme::Dark,
    }
}

/// The terminal colour scheme for the active theme (MyXterm Night / Day / High contrast).
pub fn terminal_palette() -> myxterm_terminal::Palette {
    match theme() {
        Theme::Dark => myxterm_terminal::Palette::dark(),
        Theme::Light => myxterm_terminal::Palette::light(),
        Theme::HighContrast => myxterm_terminal::Palette::high_contrast(),
    }
}

/// The active theme's colour for a role (a `color::*` constant).
pub fn c(role: u32) -> Hsla {
    Hsla::from(rgb(resolve(theme(), role)))
}

/// Role → colour for a theme. Dark is the identity; unknown values pass through unchanged.
pub fn resolve(t: Theme, role: u32) -> u32 {
    use color::*;
    match t {
        Theme::Dark => role,
        Theme::Light => match role {
            TERMINAL => 0xF7F8FA,
            APP => 0xE9ECF1,
            SURFACE => 0xF1F3F6,
            RAISED => 0xFFFFFF,
            HOVER => 0xE1E5EB,
            SEPARATOR => 0xD3D9E1,
            SEPARATOR_STRONG => 0x788292,
            CONTROL_BORDER => 0x6E7888,
            TEXT => 0x1B2129,
            TEXT_SECONDARY => 0x434D5B,
            TEXT_TERTIARY => 0x56606E,
            ACCENT => 0x2A58BD,
            OK => 0x1A7036,
            WARN => 0x8A5A00,
            ERROR => 0xB3262E,
            LOCAL => 0x5E6878,
            PROD => 0xC72C33,
            PROD_TEXT => 0xB3262E,
            LAB => 0x0E7368,
            SELECTED => 0xD9E3F8,
            ON_FILL => 0xFFFFFF,
            BROADCAST => 0xA3166F,
            other => other,
        },
        Theme::HighContrast => match role {
            TERMINAL => 0x000000,
            APP => 0x000000,
            SURFACE => 0x0A0A0A,
            RAISED => 0x161616,
            HOVER => 0x262626,
            SEPARATOR => 0x5A5A5A,
            SEPARATOR_STRONG => 0x9A9A9A,
            CONTROL_BORDER => 0xC8C8C8,
            TEXT => 0xFFFFFF,
            TEXT_SECONDARY => 0xEDEDED,
            TEXT_TERTIARY => 0xD6D6D6,
            ACCENT => 0x9CC2FF,
            OK => 0x7CF29A,
            WARN => 0xFFE066,
            ERROR => 0xFF8A80,
            LOCAL => 0xB0B0B0,
            PROD => 0xFF5A5F,
            PROD_TEXT => 0xFF8A80,
            LAB => 0x6FF0F0,
            SELECTED => 0x1F3A70,
            ON_FILL => 0x000000,
            BROADCAST => 0xFF8AD8,
            other => other,
        },
    }
}

pub mod color {
    pub const TERMINAL: u32 = 0x101319; // deepest plane
    pub const APP: u32 = 0x151920; // title row, tab bar, status bar
    pub const SURFACE: u32 = 0x191E26;
    pub const RAISED: u32 = 0x202630;
    pub const HOVER: u32 = 0x272E39;
    pub const SEPARATOR: u32 = 0x2B333F;
    pub const SEPARATOR_STRONG: u32 = 0x6B7688; // control borders: >= 3:1 on every plane (Fable UI R2 F8)
    pub const CONTROL_BORDER: u32 = 0x737F92;
    pub const TEXT: u32 = 0xE5E9F0;
    pub const TEXT_SECONDARY: u32 = 0xAAB4C3;
    pub const TEXT_TERTIARY: u32 = 0x8A96A8;
    pub const ACCENT: u32 = 0x8DAAFF;
    pub const OK: u32 = 0x5DD3A1;
    pub const WARN: u32 = 0xF0BC69;
    pub const ERROR: u32 = 0xF07878;
    pub const LOCAL: u32 = 0x687385; // reserved neutral "local" band colour
    pub const PROD: u32 = 0xE5484D;
    pub const PROD_TEXT: u32 = 0xFF6B70; // PROD as text/outline on dark planes (DES-004 §3.1)
    pub const LAB: u32 = 0x2BB5A0;
    pub const SELECTED: u32 = 0x2A3550; // bg.selected
    pub const ON_FILL: u32 = 0x0B0E13; // dark text on filled chips
    /// Multi-input is on: its own colour, never the staging/warning amber (Fable DES-006, UI R2).
    pub const BROADCAST: u32 = 0xF06FC6;
}

/// Comfortable density (UI_SPEC §9), in logical pixels.
pub mod size {
    pub const TAB_BAR: f32 = 34.0;
    /// The command bar row (menus + labelled buttons; Fable DES-006: one 34 px row, labels beside icons).
    pub const COMMAND_BAR: f32 = 34.0;
    pub const IDENTITY_STRIP: f32 = 24.0;
    pub const STATUS_BAR: f32 = 24.0;
    pub const BAND: f32 = 3.0;
    pub const UI_TEXT: f32 = 13.0;
    pub const UI_SECONDARY: f32 = 12.0;
    /// Hints, captions, shortcuts in menus (UI_SPEC §9: never below 12 px for tertiary text).
    pub const CAPTION: f32 = 12.0;
    /// Tags, badges, keycaps: 11 px, but 12 px on Windows (RF-2: the floor there is 12 px everywhere).
    pub const TAG: f32 = if cfg!(windows) { 12.0 } else { 11.0 };
    pub const TERMINAL_FONT: f32 = 13.0;
    pub const TERMINAL_FONT_MIN: f32 = 8.0;
    pub const TERMINAL_FONT_MAX: f32 = 32.0;
    pub const LINE_HEIGHT: f32 = 1.2;
    /// Content width of tool tabs (Credentials, Tunnels, Network tools): one value so the pages line up.
    pub const TOOL_PAGE: f32 = 820.0;
}

pub const UI_FONT: &str = ".SystemUIFont";
pub const MONO_FONT: &str = "Menlo";

#[cfg(test)]
mod tests {
    use super::color::*;
    use super::*;

    fn lum(hex: u32) -> f64 {
        let ch = |s: u32| {
            let c = ((hex >> s) & 0xFF) as f64 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }

    fn ratio(a: u32, b: u32) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn every_theme_meets_contrast_on_every_plane() {
        let roles = [
            TERMINAL,
            APP,
            SURFACE,
            RAISED,
            HOVER,
            SEPARATOR,
            SEPARATOR_STRONG,
            CONTROL_BORDER,
            TEXT,
            TEXT_SECONDARY,
            TEXT_TERTIARY,
            ACCENT,
            OK,
            WARN,
            ERROR,
            LOCAL,
            PROD,
            PROD_TEXT,
            LAB,
            SELECTED,
            ON_FILL,
            BROADCAST,
        ];
        let mut sorted = roles.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            roles.len(),
            "role values must be distinct: they are lookup keys"
        );
        for t in [Theme::Dark, Theme::Light, Theme::HighContrast] {
            let r = |role| resolve(t, role);
            let text_min = if t == Theme::HighContrast { 7.0 } else { 4.5 };
            for plane in [TERMINAL, APP, SURFACE, RAISED] {
                for fg in [
                    TEXT,
                    TEXT_SECONDARY,
                    TEXT_TERTIARY,
                    ACCENT,
                    OK,
                    WARN,
                    ERROR,
                    PROD_TEXT,
                    LAB,
                    BROADCAST,
                ] {
                    let v = ratio(r(fg), r(plane));
                    assert!(v >= text_min, "{t:?}: {fg:06X} on {plane:06X} = {v:.2}");
                }
                for border in [SEPARATOR_STRONG, CONTROL_BORDER] {
                    if plane == APP && t != Theme::HighContrast {
                        continue; // controls never sit on the title/status plane
                    }
                    let v = ratio(r(border), r(plane));
                    assert!(
                        v >= 3.0,
                        "{t:?}: border {border:06X} on {plane:06X} = {v:.2}"
                    );
                }
            }
            for fill in [ACCENT, WARN, PROD, BROADCAST] {
                let v = ratio(r(ON_FILL), r(fill));
                assert!(v >= 4.0, "{t:?}: text on {fill:06X} fill = {v:.2}");
            }
            assert!(
                ratio(r(TEXT), r(SELECTED)) >= text_min,
                "{t:?}: text on selection"
            );
        }
    }
}
