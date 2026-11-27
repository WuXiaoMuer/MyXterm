//! UI design tokens (UI_SPEC v1.2 §9, dark palette from DES-003 C7). Single source for chrome colours and sizes.

use gpui::{Hsla, rgb};

pub fn c(hex: u32) -> Hsla {
    Hsla::from(rgb(hex))
}

pub mod color {
    pub const TERMINAL: u32 = 0x101319; // deepest plane
    pub const APP: u32 = 0x151920; // title row, tab bar, status bar
    pub const SURFACE: u32 = 0x191E26;
    pub const RAISED: u32 = 0x202630;
    pub const HOVER: u32 = 0x272E39;
    pub const SEPARATOR: u32 = 0x2B333F;
    pub const SEPARATOR_STRONG: u32 = 0x3A4452;
    pub const CONTROL_BORDER: u32 = 0x737F92;
    pub const TEXT: u32 = 0xE5E9F0;
    pub const TEXT_SECONDARY: u32 = 0xAAB4C3;
    pub const TEXT_TERTIARY: u32 = 0x8A96A8;
    pub const ACCENT: u32 = 0x8DAAFF;
    pub const OK: u32 = 0x5DD3A1;
    pub const WARN: u32 = 0xF0BC69;
    pub const ERROR: u32 = 0xF07878;
    pub const LOCAL: u32 = 0x5A6474; // reserved neutral "local" band colour
    pub const PROD: u32 = 0xE5484D;
    pub const PROD_TEXT: u32 = 0xFF6B70; // PROD as text/outline on dark planes (DES-004 §3.1)
    pub const LAB: u32 = 0x2BB5A0;
    pub const SELECTED: u32 = 0x2A3550; // bg.selected
    pub const ON_FILL: u32 = 0x0B0E13; // dark text on filled chips
}

/// Comfortable density (UI_SPEC §9), in logical pixels.
pub mod size {
    pub const TAB_BAR: f32 = 34.0;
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
    pub const TOOL_PAGE: f32 = 880.0;
}

pub const UI_FONT: &str = ".SystemUIFont";
pub const MONO_FONT: &str = "Menlo";
