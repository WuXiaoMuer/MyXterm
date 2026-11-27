//! About tab (DES-002 §9): program information and the developer credit. Zero network calls;
//! links open in the system browser only on an explicit click.

use crate::theme::{c, color, size};
use gpui::{ClipboardItem, Context, FontWeight, Window, div, prelude::*, px};

pub const NAME: &str = "MyXterm";
pub const DEVELOPER: &str = "Pavel Stegnii";
pub const EMAIL: &str = "p.s.adramelech@gmail.com";
pub const WEBSITE: &str = "https://myxterm.org";
pub const REPOSITORY: &str = "https://github.com/adramelech/MyXterm";
pub const LICENSE: &str = "Apache-2.0";
pub const STATEMENT: &str = "Free and open source forever. No accounts. No telemetry.";

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn commit() -> &'static str {
    option_env!("MYXTERM_COMMIT").unwrap_or("dev")
}

/// Exactly what "Copy version info" puts on the clipboard: no hostnames, usernames or locale.
pub fn version_info() -> String {
    format!(
        "{NAME} {} ({})\nOS: {} {}\nArch: {}\nRenderer: GPUI (Metal, runtime shaders)\nEngine: alacritty_terminal 0.26 (interim, ADR-0002)",
        version(),
        commit(),
        std::env::consts::OS,
        macos_version(),
        std::env::consts::ARCH
    )
}

fn macos_version() -> String {
    std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .env_remove("BW_SESSION")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub struct AboutView {
    copied: bool,
}

impl AboutView {
    pub fn new() -> AboutView {
        AboutView { copied: false }
    }
}

fn row(label: &'static str, value: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .gap_3()
        .child(
            div()
                .w(px(120.0))
                .text_color(c(color::TEXT_TERTIARY))
                .child(label),
        )
        .child(value)
}

fn link(id: &'static str, text: &'static str, url: &'static str) -> impl IntoElement {
    div()
        .id(id)
        .text_color(c(color::ACCENT))
        .cursor_pointer()
        .hover(|s| s.underline())
        .on_click(move |_, _, cx| cx.open_url(url))
        .child(text)
}

impl Render for AboutView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(c(color::SURFACE))
            .p_8()
            .flex()
            .flex_col()
            .gap_3()
            .text_size(px(size::UI_TEXT))
            .text_color(c(color::TEXT))
            .child(div().text_size(px(22.0)).font_weight(FontWeight::SEMIBOLD).child(NAME))
            .child(div().text_color(c(color::TEXT_SECONDARY)).child("Remote infrastructure workstation for macOS, Windows and Linux"))
            .child(div().h(px(8.0)))
            .child(row("Version", div().font_family(crate::theme::MONO_FONT).child(format!("{} ({})", version(), commit()))))
            .child(row("Updates", div().text_color(c(color::TEXT_SECONDARY)).child("Update checks arrive with the first public release (opt-in, signed, no tracking)")))
            .child(row("Developed by", div().child(DEVELOPER)))
            .child(row("Contact", link("about-mail", EMAIL, "mailto:p.s.adramelech@gmail.com")))
            .child(row("Website", link("about-web", WEBSITE, WEBSITE)))
            .child(row("Source code", link("about-repo", REPOSITORY, REPOSITORY)))
            .child(row("License", div().child(LICENSE)))
            .child(div().h(px(8.0)))
            .child(div().text_color(c(color::OK)).child(STATEMENT))
            .child(div().text_color(c(color::TEXT_TERTIARY)).child(
                "Report a bug: GitHub issues · Report a security issue: see SECURITY.md (private advisories). Third-party licences: THIRD_PARTY_LICENSES.md",
            ))
            .child(div().h(px(8.0)))
            .child(
                div()
                    .id("copy-version")
                    .w(px(220.0))
                    .px_3()
                    .py_1()
                    .border_1()
                    .border_color(c(color::CONTROL_BORDER))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(c(color::HOVER)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(version_info()));
                        this.copied = true;
                        cx.notify();
                    }))
                    .child(if self.copied { "Copied ✓" } else { "Copy version info" }),
            )
            .child(div().font_family(crate::theme::MONO_FONT).text_size(px(size::UI_SECONDARY)).text_color(c(color::TEXT_TERTIARY)).child(version_info()))
    }
}
