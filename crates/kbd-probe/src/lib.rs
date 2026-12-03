//! The active keyboard input source, for the password-field hint ("Keyboard: Русская — passwords usually need a
//! Latin layout"). A password typed on a Cyrillic layout arrives as Cyrillic and the server rejects it.
//!
//! - macOS: Text Input Sources (`TISCopyCurrentKeyboardInputSource`): the localized name, and whether the source is
//!   ASCII-capable (Russian, Greek, Hebrew, Kana... are not; US, ABC, German, French are).
//! - Windows: `GetKeyboardLayout(0)` of the calling (UI) thread: the layout's language decides Latin or not
//!   ([`windows_langid_is_latin`]), `GetLocaleInfoW` gives its native name.
//! - Linux and others: `None` (no portable way without a display-server dependency; the hint is skipped).
//!
//! It also reads which Option key is held on macOS ([`option_keys`], `CGEventSourceFlagsState`) for the terminal's
//! "Option as Meta: Left / Right" setting.
//!
//! This crate exists so that the `unsafe` these OS calls need lives in one small reviewed file and the app stays
//! `#![forbid(unsafe_code)]` (the same arrangement as `myxterm-pty-tap`). Call [`current`] on the UI thread (macOS
//! requires the main thread for Text Input Sources). It reads state only: it never changes the input source.

#![deny(unsafe_code)]

/// The keyboard input source in use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputSource {
    /// Its name as the OS shows it (localized), at most [`MAX_NAME`] characters.
    pub name: String,
    /// Whether it types ASCII letters (a Latin layout).
    pub latin: bool,
}

/// Longest name kept (characters).
pub const MAX_NAME: usize = 64;

/// The active keyboard input source, or `None` when the platform can't tell.
pub fn current() -> Option<InputSource> {
    imp::current()
}

/// Windows: whether a keyboard layout's language (a LANGID) types Latin letters. Non-Latin scripts by primary
/// language, plus the Cyrillic variants of languages that have both scripts. Unknown languages count as Latin, so
/// the hint never appears without a reason.
pub fn windows_langid_is_latin(langid: u16) -> bool {
    let primary = langid & 0x3FF;
    let sub = langid >> 10;
    const NON_LATIN: &[u16] = &[
        0x01, // Arabic
        0x02, // Bulgarian
        0x04, // Chinese
        0x08, // Greek
        0x0D, // Hebrew
        0x11, // Japanese
        0x12, // Korean
        0x19, // Russian
        0x1E, // Thai
        0x20, // Urdu
        0x22, // Ukrainian
        0x23, // Belarusian
        0x28, // Tajik
        0x29, // Persian
        0x2B, // Armenian
        0x2F, // Macedonian
        0x37, // Georgian
        0x39, // Hindi
        0x3F, // Kazakh
        0x40, // Kyrgyz
        0x44, // Tatar
        0x45, // Bengali
        0x46, // Punjabi
        0x47, // Gujarati
        0x48, // Odia
        0x49, // Tamil
        0x4A, // Telugu
        0x4B, // Kannada
        0x4C, // Malayalam
        0x4D, // Assamese
        0x4E, // Marathi
        0x4F, // Sanskrit
        0x50, // Mongolian (Cyrillic and traditional script)
        0x51, // Tibetan
        0x53, // Khmer
        0x54, // Lao
        0x55, // Burmese
        0x5A, // Syriac
        0x5B, // Sinhala
        0x5E, // Amharic
        0x61, // Nepali
        0x63, // Pashto
        0x65, // Divehi
        0x6D, // Bashkir
        0x73, // Tigrinya
        0x78, // Yi
        0x80, // Uyghur
        0x85, // Sakha
        0x92, // Central Kurdish
    ];
    if NON_LATIN.contains(&primary) {
        return false;
    }
    let cyrillic_variant = match primary {
        0x1A => matches!(sub, 0x03 | 0x07 | 0x08 | 0x0A | 0x0C), // Serbian / Bosnian (Cyrillic)
        0x2C => sub == 0x02,                                     // Azerbaijani (Cyrillic)
        0x43 => sub == 0x02,                                     // Uzbek (Cyrillic)
        _ => false,
    };
    !cyrillic_variant
}

/// Windows: the language of the *layout* in an HKL (high word = device / layout id when it is a LANGID; an `0xF…`
/// value is a layout index, then the input language in the low word is the best there is).
pub fn windows_layout_langid(hkl: usize) -> u16 {
    let low = (hkl & 0xFFFF) as u16;
    let device = ((hkl >> 16) & 0xFFFF) as u16;
    if device == 0 || device & 0xF000 == 0xF000 {
        low
    } else {
        device
    }
}

/// Which Option keys are held right now (macOS), for "Option as Meta: Left / Right" in the terminal: the app's key
/// event says only "Alt", not which side. `None` off macOS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptionKeys {
    pub left: bool,
    pub right: bool,
}

/// The Option keys held now, from the HID system's modifier state (`CGEventSourceFlagsState`), or `None` where the
/// platform can't tell (everything but macOS).
pub fn option_keys() -> Option<OptionKeys> {
    meta::flags().map(option_keys_from_flags)
}

/// The device-dependent bits of a `CGEventFlags` value (IOKit `NX_DEVICELALTKEYMASK` = 0x20,
/// `NX_DEVICERALTKEYMASK` = 0x40).
pub fn option_keys_from_flags(flags: u64) -> OptionKeys {
    OptionKeys {
        left: flags & 0x20 != 0,
        right: flags & 0x40 != 0,
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod meta {
    /// `kCGEventSourceStateHIDSystemState`: the hardware's view, which keeps the left/right device bits.
    const HID_SYSTEM_STATE: i32 = 1;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceFlagsState(state_id: i32) -> u64;
    }

    pub fn flags() -> Option<u64> {
        // SAFETY: a pure query with a valid constant; no pointers cross the boundary.
        Some(unsafe { CGEventSourceFlagsState(HID_SYSTEM_STATE) })
    }
}

#[cfg(not(target_os = "macos"))]
mod meta {
    pub fn flags() -> Option<u64> {
        None
    }
}

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
fn clip(name: String) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect()
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod imp {
    use super::{InputSource, MAX_NAME, clip};
    use std::ffi::c_void;

    type CFTypeRef = *const c_void;
    type CFIndex = isize;
    type CFTypeID = usize;

    #[repr(C)]
    struct CFRange {
        location: CFIndex,
        length: CFIndex,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: CFTypeRef);
        fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
        fn CFStringGetTypeID() -> CFTypeID;
        fn CFBooleanGetTypeID() -> CFTypeID;
        fn CFBooleanGetValue(boolean: CFTypeRef) -> u8;
        fn CFStringGetLength(s: CFTypeRef) -> CFIndex;
        fn CFStringGetCharacters(s: CFTypeRef, range: CFRange, buffer: *mut u16);
    }

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        /// Create rule: the caller releases the result.
        fn TISCopyCurrentKeyboardInputSource() -> CFTypeRef;
        /// Get rule: the result belongs to the source (not released here).
        fn TISGetInputSourceProperty(source: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        static kTISPropertyLocalizedName: CFTypeRef;
        static kTISPropertyInputSourceIsASCIICapable: CFTypeRef;
    }

    /// A CFString property → Rust string (UTF-16 copied out, at most MAX_NAME units). `s` must be a valid CF object.
    unsafe fn string(s: CFTypeRef) -> Option<String> {
        // SAFETY: `s` is a live CF object owned by the input source; its type is checked before string calls.
        unsafe {
            if s.is_null() || CFGetTypeID(s) != CFStringGetTypeID() {
                return None;
            }
            let len = CFStringGetLength(s).clamp(0, (MAX_NAME * 2) as CFIndex);
            let mut buf = vec![0u16; len as usize];
            CFStringGetCharacters(
                s,
                CFRange {
                    location: 0,
                    length: len,
                },
                buf.as_mut_ptr(),
            );
            Some(String::from_utf16_lossy(&buf))
        }
    }

    pub fn current() -> Option<InputSource> {
        // SAFETY: TIS returns a +1 reference (released below on every path) or null; property values follow the get
        // rule and are only used while the source is alive; each value's CF type is checked before it is read.
        unsafe {
            let src = TISCopyCurrentKeyboardInputSource();
            if src.is_null() {
                return None;
            }
            let name = string(TISGetInputSourceProperty(src, kTISPropertyLocalizedName));
            let ascii = TISGetInputSourceProperty(src, kTISPropertyInputSourceIsASCIICapable);
            let latin = if !ascii.is_null() && CFGetTypeID(ascii) == CFBooleanGetTypeID() {
                Some(CFBooleanGetValue(ascii) != 0)
            } else {
                None
            };
            CFRelease(src);
            Some(InputSource {
                name: clip(name.unwrap_or_default()),
                latin: latin?,
            })
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use super::{InputSource, MAX_NAME, clip, windows_langid_is_latin, windows_layout_langid};

    #[link(name = "user32")]
    unsafe extern "system" {
        /// The active layout (HKL) of a thread; 0 = the calling thread.
        fn GetKeyboardLayout(thread_id: u32) -> usize;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocaleInfoW(locale: u32, lc_type: u32, data: *mut u16, cch_data: i32) -> i32;
    }

    /// The language's name in that language ("русский").
    const LOCALE_SNATIVELANGNAME: u32 = 0x0004;

    pub fn current() -> Option<InputSource> {
        // SAFETY: GetKeyboardLayout takes a thread id and returns a handle value (no pointer is dereferenced).
        let hkl = unsafe { GetKeyboardLayout(0) };
        if hkl == 0 {
            return None;
        }
        let langid = windows_layout_langid(hkl);
        let mut buf = [0u16; MAX_NAME + 1];
        // SAFETY: the buffer and its length in UTF-16 units match; the call writes at most that many, NUL included.
        let n = unsafe {
            GetLocaleInfoW(
                u32::from(langid),
                LOCALE_SNATIVELANGNAME,
                buf.as_mut_ptr(),
                buf.len() as i32,
            )
        };
        let len = usize::try_from(n)
            .unwrap_or(0)
            .saturating_sub(1)
            .min(MAX_NAME);
        let name = String::from_utf16_lossy(&buf[..len]);
        Some(InputSource {
            name: clip(if name.is_empty() {
                format!("layout {langid:04X}")
            } else {
                name
            }),
            latin: windows_langid_is_latin(langid),
        })
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::InputSource;

    pub fn current() -> Option<InputSource> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_languages_by_script() {
        assert!(windows_langid_is_latin(0x0409)); // en-US
        assert!(windows_langid_is_latin(0x0407)); // de-DE
        assert!(windows_langid_is_latin(0x040C)); // fr-FR
        assert!(windows_langid_is_latin(0x0415)); // pl-PL
        assert!(!windows_langid_is_latin(0x0419)); // ru-RU
        assert!(!windows_langid_is_latin(0x0422)); // uk-UA
        assert!(!windows_langid_is_latin(0x0408)); // el-GR
        assert!(!windows_langid_is_latin(0x040D)); // he-IL
        assert!(!windows_langid_is_latin(0x0411)); // ja-JP
        // Two scripts: Serbian Latin vs Cyrillic, Uzbek Latin vs Cyrillic.
        assert!(windows_langid_is_latin(0x241A)); // sr-Latn-RS
        assert!(!windows_langid_is_latin(0x281A)); // sr-Cyrl-RS
        assert!(windows_langid_is_latin(0x0443)); // uz-Latn
        assert!(!windows_langid_is_latin(0x0843)); // uz-Cyrl
        assert!(windows_langid_is_latin(0x041A)); // hr-HR
        // Unknown: Latin (no hint without a reason).
        assert!(windows_langid_is_latin(0x03FF));
    }

    #[test]
    fn the_layout_language_wins_over_the_input_language() {
        // Russian input language with the US layout: types Latin.
        assert_eq!(windows_layout_langid(0x0409_0419), 0x0409);
        // Plain Russian.
        assert_eq!(windows_layout_langid(0x0419_0419), 0x0419);
        // A layout index (0xF…): fall back to the input language.
        assert_eq!(windows_layout_langid(0xF002_0409), 0x0409);
        assert_eq!(windows_layout_langid(0x0000_0419), 0x0419);
    }

    #[test]
    fn option_sides_come_from_the_device_bits() {
        // 0x80000 = the device-independent "Alternate" flag; only the 0x20 / 0x40 bits say which side.
        assert_eq!(option_keys_from_flags(0x8_0000), OptionKeys::default());
        assert_eq!(
            option_keys_from_flags(0x8_0020),
            OptionKeys {
                left: true,
                right: false
            }
        );
        assert_eq!(
            option_keys_from_flags(0x8_0040),
            OptionKeys {
                left: false,
                right: true
            }
        );
        assert_eq!(
            option_keys_from_flags(0x8_0060),
            OptionKeys {
                left: true,
                right: true
            }
        );
    }

    #[test]
    fn names_are_clipped_and_clean() {
        assert_eq!(clip("Русская\n".into()), "Русская");
        assert_eq!(clip("x".repeat(MAX_NAME + 9)).chars().count(), MAX_NAME);
    }

    // `current()` itself is not called here: macOS requires the main thread for Text Input Sources and tests run
    // on worker threads.
}
