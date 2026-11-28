//! Local keyboard and mouse → RDP input (pure, unit-tested; the pane calls it).
//!
//! Keyboard. GPUI gives a key *name* and the typed text, not a physical key code (RDP_EMBED_R1 B3, P-12: the
//! physical-code GPUI patch is not done). So:
//! - Text without Ctrl/Alt/Cmd (and AltGr text: Ctrl+Alt with a printable character) goes as **Unicode** key
//!   events: right on every layout, dead keys included, because the local OS has already composed it.
//! - Everything else (Enter, Tab, arrows, F-keys, and every chord with Ctrl, Alt or Cmd) goes as **set-1
//!   scancodes** for the key's US position. On a non-US layout a chord like Ctrl+Z uses the key named "z", which
//!   may sit elsewhere on the physical keyboard: documented limitation until the GPUI patch lands.
//! - Non-modifier keys are sent as press + release at key-down (local auto-repeat sends more key-downs), so a
//!   missed key-up can never leave a key stuck. Modifiers follow the local state and are released on focus loss.
//! - Cmd (macOS) / Windows key → the remote Windows key.
//!
//! Mouse: absolute positions in remote pixels, mapped through the letterboxed fit of the desktop in the pane.

use crate::proto::Command;

/// Local modifier state (from GPUI's `Modifiers`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    /// Cmd on macOS, the Windows/Super key elsewhere.
    pub platform: bool,
}

const LCTRL: u16 = 0x1D;
const LSHIFT: u16 = 0x2A;
const LALT: u16 = 0x38;
const LWIN: u16 = 0xE05B;

/// Set-1 scancode (`0xE0xx` = extended) for a GPUI key name, and whether the name implies Shift (`"!"` is Shift+1).
pub fn scancode(key: &str) -> Option<(u16, bool)> {
    let plain = |c| Some((c, false));
    let shifted = |c| Some((c, true));
    let k = key;
    if k.chars().count() == 1 {
        let ch = k.chars().next()?;
        if ch.is_ascii_uppercase() {
            return scancode(&ch.to_ascii_lowercase().to_string()).map(|(c, _)| (c, true));
        }
        return match ch {
            '1' => plain(0x02),
            '2' => plain(0x03),
            '3' => plain(0x04),
            '4' => plain(0x05),
            '5' => plain(0x06),
            '6' => plain(0x07),
            '7' => plain(0x08),
            '8' => plain(0x09),
            '9' => plain(0x0A),
            '0' => plain(0x0B),
            '-' => plain(0x0C),
            '=' => plain(0x0D),
            'q' => plain(0x10),
            'w' => plain(0x11),
            'e' => plain(0x12),
            'r' => plain(0x13),
            't' => plain(0x14),
            'y' => plain(0x15),
            'u' => plain(0x16),
            'i' => plain(0x17),
            'o' => plain(0x18),
            'p' => plain(0x19),
            '[' => plain(0x1A),
            ']' => plain(0x1B),
            'a' => plain(0x1E),
            's' => plain(0x1F),
            'd' => plain(0x20),
            'f' => plain(0x21),
            'g' => plain(0x22),
            'h' => plain(0x23),
            'j' => plain(0x24),
            'k' => plain(0x25),
            'l' => plain(0x26),
            ';' => plain(0x27),
            '\'' => plain(0x28),
            '`' => plain(0x29),
            '\\' => plain(0x2B),
            'z' => plain(0x2C),
            'x' => plain(0x2D),
            'c' => plain(0x2E),
            'v' => plain(0x2F),
            'b' => plain(0x30),
            'n' => plain(0x31),
            'm' => plain(0x32),
            ',' => plain(0x33),
            '.' => plain(0x34),
            '/' => plain(0x35),
            ' ' => plain(0x39),
            '!' => shifted(0x02),
            '@' => shifted(0x03),
            '#' => shifted(0x04),
            '$' => shifted(0x05),
            '%' => shifted(0x06),
            '^' => shifted(0x07),
            '&' => shifted(0x08),
            '*' => shifted(0x09),
            '(' => shifted(0x0A),
            ')' => shifted(0x0B),
            '_' => shifted(0x0C),
            '+' => shifted(0x0D),
            '{' => shifted(0x1A),
            '}' => shifted(0x1B),
            ':' => shifted(0x27),
            '"' => shifted(0x28),
            '~' => shifted(0x29),
            '|' => shifted(0x2B),
            '<' => shifted(0x33),
            '>' => shifted(0x34),
            '?' => shifted(0x35),
            _ => None,
        };
    }
    match k {
        "escape" => plain(0x01),
        "backspace" => plain(0x0E),
        "tab" => plain(0x0F),
        "enter" => plain(0x1C),
        "space" => plain(0x39),
        "capslock" => plain(0x3A),
        "f1" => plain(0x3B),
        "f2" => plain(0x3C),
        "f3" => plain(0x3D),
        "f4" => plain(0x3E),
        "f5" => plain(0x3F),
        "f6" => plain(0x40),
        "f7" => plain(0x41),
        "f8" => plain(0x42),
        "f9" => plain(0x43),
        "f10" => plain(0x44),
        "f11" => plain(0x57),
        "f12" => plain(0x58),
        "f13" => plain(0x64),
        "f14" => plain(0x65),
        "f15" => plain(0x66),
        "f16" => plain(0x67),
        "f17" => plain(0x68),
        "f18" => plain(0x69),
        "f19" => plain(0x6A),
        "f20" => plain(0x6B),
        "f21" => plain(0x6C),
        "f22" => plain(0x6D),
        "f23" => plain(0x6E),
        "f24" => plain(0x76),
        "home" => plain(0xE047),
        "up" => plain(0xE048),
        "pageup" => plain(0xE049),
        "left" => plain(0xE04B),
        "right" => plain(0xE04D),
        "end" => plain(0xE04F),
        "down" => plain(0xE050),
        "pagedown" => plain(0xE051),
        "insert" => plain(0xE052),
        "delete" => plain(0xE053),
        "menu" => plain(0xE05D),
        _ => None,
    }
}

/// The text a key-down should send as Unicode, if it is text: one or more printable characters.
fn printable(key_char: Option<&str>) -> Option<&str> {
    let t = key_char?;
    (!t.is_empty() && t.chars().all(|c| !c.is_control())).then_some(t)
}

/// Keyboard state for one pane: what the remote believes is held.
#[derive(Debug, Default)]
pub struct Keyboard {
    remote: Mods,
}

impl Keyboard {
    pub fn new() -> Keyboard {
        Keyboard::default()
    }

    fn set(out: &mut Vec<Command>, held: &mut bool, want: bool, code: u16) {
        if *held != want {
            *held = want;
            out.push(Command::Key {
                scancode: code,
                down: want,
            });
        }
    }

    fn sync(&mut self, m: Mods, out: &mut Vec<Command>) {
        Self::set(out, &mut self.remote.control, m.control, LCTRL);
        Self::set(out, &mut self.remote.alt, m.alt, LALT);
        Self::set(out, &mut self.remote.shift, m.shift, LSHIFT);
        Self::set(out, &mut self.remote.platform, m.platform, LWIN);
    }

    /// The local modifiers changed (GPUI `ModifiersChangedEvent`).
    pub fn modifiers_changed(&mut self, m: Mods) -> Vec<Command> {
        let mut out = Vec::new();
        self.sync(m, &mut out);
        out
    }

    /// One key-down. `key` is GPUI's key name, `key_char` the typed text.
    pub fn key_down(&mut self, key: &str, key_char: Option<&str>, m: Mods) -> Vec<Command> {
        let mut out = Vec::new();
        let altgr = m.control && m.alt && !m.platform;
        let text = printable(key_char).filter(|_| altgr || !(m.control || m.alt || m.platform));
        // Space, Enter and Tab keep their key so chords and repeat behave like keys.
        let named = matches!(key, "space" | "enter" | "tab" | "escape" | "backspace");
        if let (Some(text), false) = (text, named) {
            // Text: the remote must see no modifier, or Windows treats it as a chord.
            self.sync(Mods::default(), &mut out);
            for ch in text.chars().take(16) {
                out.push(Command::Unicode { ch, down: true });
                out.push(Command::Unicode { ch, down: false });
            }
            return out;
        }
        if let Some((code, implied_shift)) = scancode(key) {
            let mut want = m;
            want.shift |= implied_shift;
            self.sync(want, &mut out);
            out.push(Command::Key {
                scancode: code,
                down: true,
            });
            out.push(Command::Key {
                scancode: code,
                down: false,
            });
            return out;
        }
        if let Some(text) = printable(key_char) {
            self.sync(Mods::default(), &mut out);
            for ch in text.chars().take(16) {
                out.push(Command::Unicode { ch, down: true });
                out.push(Command::Unicode { ch, down: false });
            }
        }
        out
    }

    /// Focus left the pane (or capture was released): nothing may stay held on the remote.
    pub fn release_all(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        self.sync(Mods::default(), &mut out);
        out.push(Command::ReleaseAll);
        out
    }

    /// Ctrl+Alt+Del, sent from the strip menu (the OS never lets the chord itself through).
    pub fn ctrl_alt_del(&mut self) -> Vec<Command> {
        let mut out = self.release_all();
        for (code, down) in [
            (LCTRL, true),
            (LALT, true),
            (0xE053, true),
            (0xE053, false),
            (LALT, false),
            (LCTRL, false),
        ] {
            out.push(Command::Key {
                scancode: code,
                down,
            });
        }
        out
    }
}

/// Where the remote desktop is drawn inside the pane: fitted, aspect kept, centred. Pane units (logical px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub remote_w: u16,
    pub remote_h: u16,
}

impl Fit {
    /// Fits `remote` into `pane`. A desktop that already matches the pane is drawn 1:1 at the origin.
    pub fn new(pane_w: f32, pane_h: f32, remote_w: u16, remote_h: u16) -> Fit {
        let (rw, rh) = (f32::from(remote_w.max(1)), f32::from(remote_h.max(1)));
        let scale = (pane_w / rw).min(pane_h / rh).max(0.0);
        let (w, h) = (rw * scale, rh * scale);
        Fit {
            x: ((pane_w - w) / 2.0).max(0.0).floor(),
            y: ((pane_h - h) / 2.0).max(0.0).floor(),
            w,
            h,
            remote_w,
            remote_h,
        }
    }

    /// A pane-local point → remote pixel, clamped to the desktop (a drag that leaves keeps its edge).
    pub fn to_remote(&self, px: f32, py: f32) -> (u16, u16) {
        let map = |v: f32, origin: f32, len: f32, max: u16| -> u16 {
            if len <= 0.0 || max == 0 {
                return 0;
            }
            let r = ((v - origin) / len * f32::from(max)).floor();
            r.clamp(0.0, f32::from(max - 1)) as u16
        };
        (
            map(px, self.x, self.w, self.remote_w),
            map(py, self.y, self.h, self.remote_h),
        )
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

/// Scroll deltas → RDP wheel units (120 per notch, at most 255 per event).
#[derive(Debug, Default)]
pub struct Wheel {
    acc_x: f32,
    acc_y: f32,
}

/// Pixels of precise (trackpad) scrolling per notch.
const PX_PER_NOTCH: f32 = 40.0;

impl Wheel {
    /// `lines`: true for a notched wheel (delta in lines), false for pixels. Positive y = content moves down
    /// (wheel towards the user), as GPUI reports it.
    pub fn scroll(&mut self, dx: f32, dy: f32, lines: bool) -> Vec<Command> {
        let per = if lines { 120.0 } else { 120.0 / PX_PER_NOTCH };
        self.acc_x += dx * per;
        self.acc_y += dy * per;
        let mut out = Vec::new();
        for (vertical, acc) in [(true, &mut self.acc_y), (false, &mut self.acc_x)] {
            while acc.abs() >= 1.0 {
                let step = acc.clamp(-255.0, 255.0).trunc();
                *acc -= step;
                // RDP: positive = away from the user (scroll up) for the vertical wheel; horizontal positive =
                // right. GPUI y is positive when content should move down, which is the same direction as "up".
                let units = if vertical {
                    step as i16
                } else {
                    -(step as i16)
                };
                out.push(Command::Wheel { vertical, units });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(cmds: &[Command]) -> Vec<(u16, bool)> {
        cmds.iter()
            .filter_map(|c| match c {
                Command::Key { scancode, down } => Some((*scancode, *down)),
                _ => None,
            })
            .collect()
    }

    fn chars(cmds: &[Command]) -> String {
        cmds.iter()
            .filter_map(|c| match c {
                Command::Unicode { ch, down: true } => Some(*ch),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn scancode_table() {
        assert_eq!(scancode("a"), Some((0x1E, false)));
        assert_eq!(scancode("A"), Some((0x1E, true)));
        assert_eq!(scancode("!"), Some((0x02, true)));
        assert_eq!(scancode("enter"), Some((0x1C, false)));
        assert_eq!(scancode("left"), Some((0xE04B, false)));
        assert_eq!(scancode("delete"), Some((0xE053, false)));
        assert_eq!(scancode("f12"), Some((0x58, false)));
        assert_eq!(scancode("ж"), None);
        assert_eq!(scancode("nonsense"), None);
    }

    #[test]
    fn plain_text_goes_as_unicode_on_any_layout() {
        let mut k = Keyboard::new();
        let out = k.key_down("a", Some("a"), Mods::default());
        assert_eq!(chars(&out), "a");
        assert!(keys(&out).is_empty());
        // Shift+a: the remote must not see Shift held while it gets 'A'.
        let shift = Mods {
            shift: true,
            ..Mods::default()
        };
        let out = k.modifiers_changed(shift);
        assert_eq!(keys(&out), vec![(LSHIFT, true)]);
        let out = k.key_down("a", Some("A"), shift);
        assert_eq!(keys(&out), vec![(LSHIFT, false)]);
        assert_eq!(chars(&out), "A");
        // Cyrillic and a composed dead-key character.
        assert_eq!(chars(&k.key_down("ф", Some("ф"), Mods::default())), "ф");
        assert_eq!(chars(&k.key_down("e", Some("é"), Mods::default())), "é");
    }

    #[test]
    fn chords_go_as_scancodes_with_modifiers() {
        let mut k = Keyboard::new();
        let ctrl = Mods {
            control: true,
            ..Mods::default()
        };
        let out = k.key_down("c", Some("c"), ctrl);
        assert_eq!(keys(&out), vec![(LCTRL, true), (0x2E, true), (0x2E, false)]);
        assert!(chars(&out).is_empty());
        // Ctrl released locally → released remotely.
        assert_eq!(
            keys(&k.modifiers_changed(Mods::default())),
            vec![(LCTRL, false)]
        );
        // Cmd maps to the Windows key.
        let cmd = Mods {
            platform: true,
            ..Mods::default()
        };
        assert_eq!(
            keys(&k.key_down("r", Some("r"), cmd)),
            vec![(LWIN, true), (0x13, true), (0x13, false)]
        );
    }

    #[test]
    fn altgr_text_is_unicode_and_releases_ctrl_alt() {
        let mut k = Keyboard::new();
        let altgr = Mods {
            control: true,
            alt: true,
            ..Mods::default()
        };
        let _ = k.modifiers_changed(altgr);
        let out = k.key_down("q", Some("@"), altgr);
        assert_eq!(chars(&out), "@");
        assert_eq!(keys(&out), vec![(LCTRL, false), (LALT, false)]);
    }

    #[test]
    fn named_keys_and_shift_arrows_are_scancodes() {
        let mut k = Keyboard::new();
        assert_eq!(
            keys(&k.key_down("enter", Some("\n"), Mods::default())),
            vec![(0x1C, true), (0x1C, false)]
        );
        assert_eq!(
            keys(&k.key_down("space", Some(" "), Mods::default())),
            vec![(0x39, true), (0x39, false)]
        );
        let shift = Mods {
            shift: true,
            ..Mods::default()
        };
        assert_eq!(
            keys(&k.key_down("right", None, shift)),
            vec![(LSHIFT, true), (0xE04D, true), (0xE04D, false)]
        );
    }

    #[test]
    fn release_all_lets_go_of_every_modifier() {
        let mut k = Keyboard::new();
        let all = Mods {
            control: true,
            alt: true,
            shift: true,
            platform: true,
        };
        let _ = k.modifiers_changed(all);
        let out = k.release_all();
        let mut ups = keys(&out);
        ups.sort();
        assert_eq!(
            ups,
            vec![
                (LCTRL, false),
                (LSHIFT, false),
                (LALT, false),
                (LWIN, false)
            ]
        );
        assert!(matches!(out.last(), Some(Command::ReleaseAll)));
        // Nothing left to release.
        assert_eq!(keys(&k.release_all()), vec![]);
    }

    #[test]
    fn ctrl_alt_del_is_a_balanced_sequence() {
        let mut k = Keyboard::new();
        let seq = keys(&k.ctrl_alt_del());
        assert_eq!(
            seq,
            vec![
                (LCTRL, true),
                (LALT, true),
                (0xE053, true),
                (0xE053, false),
                (LALT, false),
                (LCTRL, false)
            ]
        );
    }

    #[test]
    fn fit_letterboxes_and_maps_points() {
        // 1000x500 pane, 1000x1000 desktop: drawn 500x500 centred.
        let f = Fit::new(1000.0, 500.0, 1000, 1000);
        assert_eq!((f.x, f.y, f.w, f.h), (250.0, 0.0, 500.0, 500.0));
        assert_eq!(f.to_remote(250.0, 0.0), (0, 0));
        assert_eq!(f.to_remote(500.0, 250.0), (500, 500));
        // Outside the picture: clamped to the edge.
        assert_eq!(f.to_remote(0.0, 0.0), (0, 0));
        assert_eq!(f.to_remote(2000.0, 2000.0), (999, 999));
        assert!(f.contains(300.0, 10.0) && !f.contains(100.0, 10.0));
        // Matching size: 1:1.
        let f = Fit::new(800.0, 600.0, 800, 600);
        assert_eq!((f.x, f.y, f.w, f.h), (0.0, 0.0, 800.0, 600.0));
        assert_eq!(f.to_remote(799.5, 0.0), (799, 0));
    }

    #[test]
    fn wheel_notches_and_pixels() {
        let mut w = Wheel::default();
        let out = w.scroll(0.0, 1.0, true);
        assert!(matches!(
            out.as_slice(),
            [Command::Wheel {
                vertical: true,
                units: 120
            }]
        ));
        // Three notches at once are split into ≤255 steps.
        let total: i32 = w
            .scroll(0.0, -3.0, true)
            .iter()
            .map(|c| match c {
                Command::Wheel { units, .. } => i32::from(*units),
                _ => 0,
            })
            .sum();
        assert_eq!(total, -360);
        // Tiny trackpad deltas accumulate.
        assert!(w.scroll(0.0, 0.2, false).is_empty());
        let out = w.scroll(0.0, 40.0, false);
        let total: i32 = out
            .iter()
            .map(|c| match c {
                Command::Wheel { units, .. } => i32::from(*units),
                _ => 0,
            })
            .sum();
        assert_eq!(total, 120);
    }
}
