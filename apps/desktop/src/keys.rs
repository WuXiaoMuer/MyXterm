//! Keystroke → bytes for the PTY (xterm conventions). Pure and unit-tested; the view calls it.
//! App shortcuts (Cmd on macOS) never reach this function: the terminal owns every Ctrl/Alt key (UI_SPEC §6).

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Mods {
    /// xterm modifier parameter: 1 + shift + 2·alt + 4·ctrl (only used when > 1).
    fn param(self) -> u8 {
        1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl)
    }
}

/// `key` is GPUI's key name ("a", "enter", "up", "f5"…), `key_char` the typed text if any.
/// `option_as_meta`: when true, Alt/Option sends ESC + key instead of the composed character.
pub fn to_bytes(
    key: &str,
    key_char: Option<&str>,
    m: Mods,
    app_cursor: bool,
    option_as_meta: bool,
) -> Option<Vec<u8>> {
    let csi = |final_: &str, m: Mods| -> Vec<u8> {
        if m.param() > 1 {
            format!("\x1b[1;{}{final_}", m.param()).into_bytes()
        } else {
            format!("\x1b[{final_}").into_bytes()
        }
    };
    let ss3_or_csi = |final_: &str, m: Mods| -> Vec<u8> {
        if m.param() == 1 && app_cursor {
            format!("\x1bO{final_}").into_bytes()
        } else {
            csi(final_, m)
        }
    };
    let tilde = |n: u8, m: Mods| -> Vec<u8> {
        if m.param() > 1 {
            format!("\x1b[{n};{}~", m.param()).into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };
    let bytes = match key {
        "enter" => {
            if m.alt {
                b"\x1b\r".to_vec()
            } else {
                b"\r".to_vec()
            }
        }
        "backspace" => {
            if m.ctrl {
                vec![0x08]
            } else if m.alt {
                b"\x1b\x7f".to_vec()
            } else {
                vec![0x7f]
            }
        }
        "tab" => {
            if m.shift {
                b"\x1b[Z".to_vec()
            } else {
                b"\t".to_vec()
            }
        }
        "escape" => vec![0x1b],
        "space" if m.ctrl => vec![0x00],
        "up" => ss3_or_csi("A", m),
        "down" => ss3_or_csi("B", m),
        "right" => ss3_or_csi("C", m),
        "left" => ss3_or_csi("D", m),
        "home" => ss3_or_csi("H", m),
        "end" => ss3_or_csi("F", m),
        "pageup" => tilde(5, m),
        "pagedown" => tilde(6, m),
        "insert" => tilde(2, m),
        "delete" => tilde(3, m),
        "f1" => ss3_or_fkey("P", m),
        "f2" => ss3_or_fkey("Q", m),
        "f3" => ss3_or_fkey("R", m),
        "f4" => ss3_or_fkey("S", m),
        "f5" => tilde(15, m),
        "f6" => tilde(17, m),
        "f7" => tilde(18, m),
        "f8" => tilde(19, m),
        "f9" => tilde(20, m),
        "f10" => tilde(21, m),
        "f11" => tilde(23, m),
        "f12" => tilde(24, m),
        _ => {
            if m.ctrl
                && let Some(b) = ctrl_byte(key)
            {
                return Some(if m.alt { vec![0x1b, b] } else { vec![b] });
            }
            if m.alt && option_as_meta && key.chars().count() == 1 {
                let mut v = vec![0x1b];
                let c = if m.shift {
                    key.to_uppercase()
                } else {
                    key.to_string()
                };
                v.extend_from_slice(c.as_bytes());
                return Some(v);
            }
            return key_char
                .filter(|s| !s.is_empty())
                .map(|s| s.as_bytes().to_vec());
        }
    };
    Some(bytes)
}

/// True when the key should be left to the OS text-input system (it produces ordinary text):
/// no Ctrl, no Meta-mode Alt, and not one of the control/navigation keys handled by [`to_bytes`].
pub fn is_plain_text(key: &str, m: Mods, option_as_meta: bool) -> bool {
    const SPECIAL: &[&str] = &[
        "enter",
        "backspace",
        "tab",
        "escape",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "pageup",
        "pagedown",
        "insert",
        "delete",
        "f1",
        "f2",
        "f3",
        "f4",
        "f5",
        "f6",
        "f7",
        "f8",
        "f9",
        "f10",
        "f11",
        "f12",
    ];
    !m.ctrl && !(m.alt && option_as_meta) && !SPECIAL.contains(&key)
}

fn ss3_or_fkey(final_: &str, m: Mods) -> Vec<u8> {
    if m.param() > 1 {
        format!("\x1b[1;{}{final_}", m.param()).into_bytes()
    } else {
        format!("\x1bO{final_}").into_bytes()
    }
}

/// Ctrl + key → C0 control byte (Ctrl-A = 0x01 … Ctrl-Z = 0x1a, Ctrl-[ = ESC, Ctrl-\ ] ^ _ ?).
fn ctrl_byte(key: &str) -> Option<u8> {
    let mut chars = key.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    match c {
        'a'..='z' => Some(c as u8 - b'a' + 1),
        '@' | '2' => Some(0x00),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

/// Whether this Alt/Option press is Meta under the "Option as Meta" setting (S14.02). `sides` is which Option keys the
/// OS says are held (macOS); where it can't tell (`None`), Left and Right count as Both.
pub fn meta_applies(
    setting: crate::app_settings::OptionAsMeta,
    sides: Option<myxterm_kbd_probe::OptionKeys>,
) -> bool {
    use crate::app_settings::OptionAsMeta as O;
    match (setting, sides) {
        (O::Off, _) => false,
        (O::Both, _) | (O::Left | O::Right, None) => true,
        (O::Left, Some(k)) => k.left,
        (O::Right, Some(k)) => k.right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(key: &str, ch: Option<&str>, m: Mods) -> Vec<u8> {
        to_bytes(key, ch, m, false, false).expect("mapped")
    }
    const NONE: Mods = Mods {
        ctrl: false,
        alt: false,
        shift: false,
    };

    #[test]
    fn printable_and_basic_keys() {
        assert_eq!(b("a", Some("a"), NONE), b"a");
        assert_eq!(b("enter", None, NONE), b"\r");
        assert_eq!(b("backspace", None, NONE), vec![0x7f]);
        assert_eq!(
            b(
                "tab",
                None,
                Mods {
                    shift: true,
                    ..NONE
                }
            ),
            b"\x1b[Z"
        );
        assert_eq!(b("escape", None, NONE), vec![0x1b]);
        assert_eq!(b("é", Some("é"), NONE), "é".as_bytes());
    }

    #[test]
    fn control_keys() {
        let c = Mods { ctrl: true, ..NONE };
        assert_eq!(b("c", Some("c"), c), vec![0x03]);
        assert_eq!(b("d", None, c), vec![0x04]);
        assert_eq!(b("[", None, c), vec![0x1b]);
        assert_eq!(b("space", None, c), vec![0x00]);
        assert_eq!(
            b(
                "r",
                None,
                Mods {
                    ctrl: true,
                    alt: true,
                    shift: false
                }
            ),
            vec![0x1b, 0x12]
        );
    }

    #[test]
    fn cursor_keys_normal_app_and_modified() {
        assert_eq!(b("up", None, NONE), b"\x1b[A");
        assert_eq!(
            to_bytes("up", None, NONE, true, false).expect("mapped"),
            b"\x1bOA"
        );
        assert_eq!(b("right", None, Mods { ctrl: true, ..NONE }), b"\x1b[1;5C");
        assert_eq!(
            b(
                "left",
                None,
                Mods {
                    shift: true,
                    ..NONE
                }
            ),
            b"\x1b[1;2D"
        );
        assert_eq!(b("pageup", None, NONE), b"\x1b[5~");
        assert_eq!(b("delete", None, NONE), b"\x1b[3~");
    }

    #[test]
    fn function_keys() {
        assert_eq!(b("f1", None, NONE), b"\x1bOP");
        assert_eq!(b("f5", None, NONE), b"\x1b[15~");
        assert_eq!(b("f12", None, NONE), b"\x1b[24~");
        assert_eq!(
            b(
                "f1",
                None,
                Mods {
                    shift: true,
                    ..NONE
                }
            ),
            b"\x1b[1;2P"
        );
    }

    #[test]
    fn option_as_meta_vs_composed_characters() {
        let alt = Mods { alt: true, ..NONE };
        // macOS default: Option composes characters.
        assert_eq!(
            to_bytes("s", Some("ß"), alt, false, false).expect("mapped"),
            "ß".as_bytes()
        );
        // Option-as-Meta: ESC prefix.
        assert_eq!(
            to_bytes("b", Some("∫"), alt, false, true).expect("mapped"),
            b"\x1bb"
        );
    }

    /// S14.02: Option+B / Option+F give ESC b / ESC f under "Option as Meta", only for the chosen side; Off keeps the
    /// composed character. Shift+F10 is ESC [21;2~ like any modified F-key.
    #[test]
    fn option_as_meta_follows_the_setting_and_the_side() {
        use crate::app_settings::OptionAsMeta as O;
        use myxterm_kbd_probe::OptionKeys;
        let left = Some(OptionKeys {
            left: true,
            right: false,
        });
        let right = Some(OptionKeys {
            left: false,
            right: true,
        });
        assert!(!meta_applies(O::Off, left));
        assert!(meta_applies(O::Both, right));
        assert!(meta_applies(O::Left, left));
        assert!(!meta_applies(O::Left, right));
        assert!(meta_applies(O::Right, right));
        assert!(!meta_applies(O::Right, left));
        assert!(meta_applies(O::Left, None), "can't tell the side: as Both");
        let alt = Mods { alt: true, ..NONE };
        for (key, ch, want) in [("b", "∫", b"\x1bb"), ("f", "ƒ", b"\x1bf")] {
            let meta = meta_applies(O::Left, left);
            assert!(!is_plain_text(key, alt, meta));
            assert_eq!(
                to_bytes(key, Some(ch), alt, false, meta).expect("mapped"),
                want
            );
            let meta = meta_applies(O::Off, left);
            assert!(
                is_plain_text(key, alt, meta),
                "Off: the input system types {ch}"
            );
        }
        let shift = Mods {
            shift: true,
            ..NONE
        };
        assert!(!is_plain_text("f10", shift, false));
        assert_eq!(
            to_bytes("f10", None, shift, false, false).expect("mapped"),
            b"\x1b[21;2~"
        );
    }

    #[test]
    fn plain_text_goes_to_the_input_system() {
        assert!(is_plain_text("a", NONE, false));
        assert!(is_plain_text("space", NONE, false));
        assert!(
            is_plain_text("s", Mods { alt: true, ..NONE }, false),
            "Option composes text by default"
        );
        assert!(
            !is_plain_text("s", Mods { alt: true, ..NONE }, true),
            "Option-as-Meta is a chord"
        );
        assert!(!is_plain_text("c", Mods { ctrl: true, ..NONE }, false));
        assert!(!is_plain_text("enter", NONE, false));
        assert!(!is_plain_text("up", NONE, false));
    }

    #[test]
    fn unknown_keys_without_text_send_nothing() {
        assert_eq!(to_bytes("shift", None, NONE, false, false), None);
    }
}
