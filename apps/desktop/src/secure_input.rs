//! A masked field for secrets: passwords, key passphrases, masked keyboard-interactive answers (VAULT_102_R1
//! F3, DES-005 §9.2).
//!
//! Unlike [`crate::text_input::TextInput`]:
//! - the text lives in one fixed-capacity buffer ([`SecretBuf`], [`SecretBuf::CAPACITY`] bytes) that is edited in
//!   place and never reallocated; removed bytes are zeroed at once, the whole buffer on clear, take and drop;
//! - no `String` or `SharedString` ever holds the text; the screen shows only one bullet per character;
//! - no input method or text-input handler: characters come from key events only (so the IME and accessibility
//!   text APIs never see the value), no selection, no copy or cut;
//! - paste takes the first line of the clipboard text, then wipes that copy;
//! - the value leaves only through [`SecureInput::take_secret`], which moves it into an engine [`Secret`] and wipes
//!   the buffer.
//!
//! - while focused, a hint under the field says when the keyboard input source is not a Latin layout or Caps Lock
//!   is on (a password typed in Cyrillic, or in capitals, is rejected by the server); typing is never blocked. The
//!   input source is read through [`KeyboardProbe`] when the field gains focus and on every key; Caps Lock from the
//!   window's modifier state.
//!
//! Not done yet: macOS secure keyboard entry while focused (EnableSecureEventInput), dead keys and IME composition
//! (characters that need composition can't be typed here).

use crate::theme::{self, c, color, size};
use crate::{Copy, Paste};
use gpui::{
    App, Context, FocusHandle, Focusable, KeyDownEvent, ModifiersChangedEvent, Window, div,
    prelude::*, px,
};
use myxterm_kbd_probe::InputSource;
use myxterm_ssh::Secret;
use std::rc::Rc;
use zeroize::Zeroize;

/// The secret bytes of a field. Plain data, so its wiping is unit-tested without a window.
pub struct SecretBuf {
    /// Wiped on every removal, on clear, take and drop (see `Drop`).
    bytes: Box<[u8; SecretBuf::CAPACITY]>,
    len: usize,
    #[cfg(test)]
    on_drop: Option<std::sync::Arc<std::sync::Mutex<Option<bool>>>>,
}

impl SecretBuf {
    /// Largest secret a field holds (the vault's `MAX_SECRET`). Typing beyond it is ignored.
    pub const CAPACITY: usize = 1024;

    pub fn new() -> SecretBuf {
        SecretBuf {
            bytes: Box::new([0u8; SecretBuf::CAPACITY]),
            len: 0,
            #[cfg(test)]
            on_drop: None,
        }
    }

    /// Appends one character; control characters and overflow are refused. Returns whether it was added.
    pub fn push(&mut self, ch: char) -> bool {
        if ch.is_control() {
            return false;
        }
        let n = ch.len_utf8();
        if self.len + n > Self::CAPACITY {
            return false;
        }
        ch.encode_utf8(&mut self.bytes[self.len..self.len + n]);
        self.len += n;
        true
    }

    /// Removes the last character and zeroes its bytes.
    pub fn backspace(&mut self) {
        if self.len == 0 {
            return;
        }
        let mut start = self.len - 1;
        // Walk back to the first byte of the UTF-8 sequence (continuation bytes are 0b10xx_xxxx).
        while start > 0 && self.bytes[start] & 0xC0 == 0x80 {
            start -= 1;
        }
        self.bytes[start..self.len].zeroize();
        self.len = start;
    }

    pub fn clear(&mut self) {
        self.bytes[..].zeroize();
        self.len = 0;
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Number of characters, for the bullets. Never the characters themselves.
    pub fn chars(&self) -> usize {
        self.bytes[..self.len]
            .iter()
            .filter(|b| **b & 0xC0 != 0x80)
            .count()
    }

    /// Hands the value over as an engine secret (copied straight into its zeroizing storage) and wipes the buffer.
    pub fn take(&mut self) -> Secret {
        // Only whole characters are ever pushed, so this is valid UTF-8; an impossible failure yields an empty secret.
        let secret = Secret::new(std::str::from_utf8(&self.bytes[..self.len]).unwrap_or_default());
        self.clear();
        secret
    }

    #[cfg(test)]
    fn raw(&self) -> &[u8] {
        &self.bytes[..]
    }
}

impl Default for SecretBuf {
    fn default() -> Self {
        SecretBuf::new()
    }
}

impl Drop for SecretBuf {
    fn drop(&mut self) {
        self.clear();
        #[cfg(test)]
        if let Some(hook) = &self.on_drop {
            *hook.lock().unwrap() = Some(self.bytes.iter().all(|b| *b == 0));
        }
    }
}

/// Where the field learns the keyboard input source (a trait so the hint logic is tested without an OS).
pub trait KeyboardProbe {
    fn input_source(&self) -> Option<InputSource>;
}

/// The OS input source (`myxterm-kbd-probe`; `None` on Linux).
pub struct SystemKeyboard;

impl KeyboardProbe for SystemKeyboard {
    fn input_source(&self) -> Option<InputSource> {
        myxterm_kbd_probe::current()
    }
}

/// The hint lines under a focused secret field: a non-Latin input source, Caps Lock on. Empty when neither.
pub fn password_hints(source: Option<&InputSource>, caps_lock: bool) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(s) = source.filter(|s| !s.latin) {
        let name = if s.name.trim().is_empty() {
            "not a Latin layout"
        } else {
            s.name.trim()
        };
        out.push(format!(
            "Keyboard: {name} \u{2014} passwords usually need a Latin layout"
        ));
    }
    if caps_lock {
        out.push("Caps Lock is on".to_string());
    }
    out
}

pub struct SecureInput {
    buf: SecretBuf,
    focus: FocusHandle,
    placeholder: &'static str,
    probe: Rc<dyn KeyboardProbe>,
    /// The input source as last read (on focus and on every key), for the hint.
    source: Option<InputSource>,
    was_focused: bool,
}

impl Focusable for SecureInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SecureInput {
    pub fn new(placeholder: &'static str, cx: &mut Context<Self>) -> SecureInput {
        SecureInput {
            buf: SecretBuf::new(),
            focus: cx.focus_handle(),
            placeholder,
            probe: Rc::new(SystemKeyboard),
            source: None,
            was_focused: false,
        }
    }

    fn probe_source(&mut self) {
        self.source = self.probe.input_source();
    }

    fn modifiers_changed(
        &mut self,
        _: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Caps Lock (read at render) or a layout switch bound to a modifier.
        self.probe_source();
        cx.notify();
    }

    /// Whether nothing was typed (the only thing the field tells about its value besides the bullet count).
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Moves the value out as a [`Secret`] and wipes the field.
    pub fn take_secret(&mut self, cx: &mut Context<Self>) -> Secret {
        cx.notify();
        self.buf.take()
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(mut text) = cx.read_from_clipboard().and_then(|i| i.text()) else {
            return;
        };
        for ch in text.lines().next().unwrap_or("").chars() {
            if !self.buf.push(ch) {
                break;
            }
        }
        // The clipboard keeps its own copy; ours is wiped.
        text.zeroize();
        cx.notify();
    }

    fn key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        // A layout switch is seen by the next key (the OS keeps its switch shortcut to itself).
        let before = self.source.clone();
        self.probe_source();
        if self.source != before {
            cx.notify();
        }
        let k = &ev.keystroke;
        let m = &k.modifiers;
        let mac = cfg!(target_os = "macos");
        match k.key.as_str() {
            // Enter, Escape and Tab belong to the card around the field (submit, cancel, next field).
            "enter" | "escape" | "tab" => return,
            "backspace" => {
                if m.alt || m.platform || m.control {
                    self.buf.clear(); // word / line delete: the whole secret
                } else {
                    self.buf.backspace();
                }
            }
            "v" if !mac && m.control && !m.alt => self.paste(cx),
            _ => {
                // Chords (app shortcuts) are not text, except AltGr on Windows/Linux (reported as Ctrl+Alt), which
                // types characters such as @ or € on many layouts.
                let altgr = !mac && m.control && m.alt;
                if m.platform || (m.control && !altgr) {
                    return;
                }
                match k.key_char.as_deref() {
                    Some(text) => {
                        for ch in text.chars() {
                            self.buf.push(ch);
                        }
                    }
                    None => return,
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for SecureInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        if focused && !self.was_focused {
            self.probe_source();
        }
        self.was_focused = focused;
        let hints = if focused {
            password_hints(self.source.as_ref(), window.capslock().on)
        } else {
            Vec::new()
        };
        let n = self.buf.chars();
        let shown: String = if self.buf.is_empty() {
            String::new()
        } else {
            "•".repeat(n.min(64))
        };
        let field = div()
            .id("secure-input")
            .key_context("SecureInput")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_action(cx.listener(|this, _: &Paste, _, cx| this.paste(cx)))
            .on_action(cx.listener(|_, _: &Copy, _, _| {})) // never copies
            // Focus on press, like the text field (a click that ends outside the field still focuses it).
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus, cx);
                    // Keep the press: a pane around the field must not take the focus back (see TextInput).
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .text_size(px(size::UI_TEXT))
            .font_family(theme::MONO_FONT)
            .cursor(gpui::CursorStyle::IBeam)
            .child(if n == 0 {
                div()
                    .text_color(c(color::TEXT_TERTIARY))
                    .child(self.placeholder)
            } else {
                div().text_color(c(color::TEXT)).child(shown)
            })
            .when(focused, |d| {
                d.child(div().w(px(1.5)).h(px(16.0)).bg(c(color::ACCENT)))
            });
        // The same enabled-input box as the text field above it (fill, border, focus ring): never "disabled" grey.
        let field = crate::text_input::field_box(field, focused, focused);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(field)
            .children(hints.into_iter().enumerate().map(|(i, h)| {
                div()
                    .id(("secure-input-hint", i))
                    .role(gpui::Role::Status)
                    .aria_label(h.clone())
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(size::UI_SECONDARY))
                    .text_color(c(color::WARN))
                    .child(crate::assets::icon("warning", 12.0, color::WARN).flex_none())
                    .child(div().flex_1().min_w_0().child(h))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const CANARY: &str = "CANARY-ü€-pass";

    fn filled() -> SecretBuf {
        let mut b = SecretBuf::new();
        for ch in CANARY.chars() {
            assert!(b.push(ch));
        }
        b
    }

    #[test]
    fn the_secret_field_has_the_enabled_input_fill_in_every_theme() {
        use crate::text_input::field_fill;
        use crate::theme::{Theme, color};
        // The owner's Windows light-theme report: the password field was the grey inset (the "disabled" look)
        // while the user-name field above it was white. Both now draw `field_box` with this fill.
        assert_eq!(field_fill(Theme::Light), color::RAISED);
        assert_ne!(field_fill(Theme::Light), color::APP);
        assert_eq!(field_fill(Theme::Dark), color::APP);
        assert_eq!(field_fill(Theme::HighContrast), color::APP);
        // And SecureInput draws that box (not a fill of its own).
        let src = include_str!("secure_input.rs");
        let start = src.find("impl Render for SecureInput").unwrap();
        let end = start + src[start..].find("#[cfg(test)]").unwrap();
        let render = &src[start..end];
        assert!(render.contains("text_input::field_box(field, focused, focused)"));
        assert!(
            !render.contains(&format!("bg(c(color::{}))", "APP")),
            "no fill of its own in SecureInput's render"
        );
    }

    struct Fake(Option<InputSource>);

    impl KeyboardProbe for Fake {
        fn input_source(&self) -> Option<InputSource> {
            self.0.clone()
        }
    }

    fn src(name: &str, latin: bool) -> Option<InputSource> {
        Some(InputSource {
            name: name.into(),
            latin,
        })
    }

    #[test]
    fn hints_name_a_non_latin_layout_and_caps_lock() {
        let russian = Fake(src("Русская", false));
        assert_eq!(
            password_hints(russian.input_source().as_ref(), false),
            vec!["Keyboard: Русская \u{2014} passwords usually need a Latin layout".to_string()]
        );
        assert_eq!(
            password_hints(russian.input_source().as_ref(), true),
            vec![
                "Keyboard: Русская \u{2014} passwords usually need a Latin layout".to_string(),
                "Caps Lock is on".to_string()
            ]
        );
        // Latin layouts (US, German, French...) and an unknown source: no layout hint.
        for probe in [
            Fake(src("U.S.", true)),
            Fake(src("German", true)),
            Fake(None),
        ] {
            assert!(password_hints(probe.input_source().as_ref(), false).is_empty());
            assert_eq!(
                password_hints(probe.input_source().as_ref(), true),
                vec!["Caps Lock is on".to_string()]
            );
        }
        // A nameless non-Latin source still says why.
        assert_eq!(
            password_hints(src(" ", false).as_ref(), false),
            vec![
                "Keyboard: not a Latin layout \u{2014} passwords usually need a Latin layout"
                    .to_string()
            ]
        );
    }

    #[test]
    fn take_moves_the_value_out_and_wipes_the_buffer() {
        let mut b = filled();
        assert_eq!(b.chars(), CANARY.chars().count());
        let s = b.take();
        assert_eq!(s.expose(), CANARY);
        assert!(b.is_empty());
        assert!(b.raw().iter().all(|x| *x == 0), "wiped after take");
        assert_eq!(format!("{s:?}"), "Secret(<redacted>)");
    }

    #[test]
    fn backspace_zeroes_whole_characters_in_place() {
        let mut b = filled();
        b.backspace(); // "s"
        b.backspace();
        b.backspace();
        b.backspace();
        b.backspace(); // "-"
        b.backspace(); // "€" (3 bytes)
        let kept = "CANARY-ü".len();
        assert_eq!(&b.raw()[..kept], "CANARY-ü".as_bytes());
        assert!(b.raw()[kept..].iter().all(|x| *x == 0));
        assert_eq!(b.take().expose(), "CANARY-ü");
    }

    #[test]
    fn wiped_on_drop() {
        let hook = Arc::new(Mutex::new(None));
        let mut b = filled();
        b.on_drop = Some(hook.clone());
        drop(b);
        assert_eq!(*hook.lock().unwrap(), Some(true));
    }

    #[test]
    fn capacity_is_fixed_and_controls_are_refused() {
        let mut b = SecretBuf::new();
        assert!(!b.push('\n'));
        assert!(!b.push('\u{7}'));
        for _ in 0..SecretBuf::CAPACITY {
            assert!(b.push('x'));
        }
        assert!(!b.push('x'), "full: refused, never reallocated");
        assert_eq!(b.chars(), SecretBuf::CAPACITY);
        b.clear();
        assert!(b.raw().iter().all(|x| *x == 0));
    }
}
