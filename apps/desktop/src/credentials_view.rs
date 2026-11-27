//! Credentials tool tab: MyXterm's answer to MobaXterm's password manager.
//!
//! Named credentials (a login name plus a password or key passphrase) are shared by many sessions; rotating one
//! updates every session that uses it. Secrets live only in the OS store (macOS Keychain, Windows Credential Manager,
//! Linux Secret Service) through `myxterm-vault`. This view never shows a secret: it can add, rotate, rename and
//! delete. Fable DES-005: no reveal, the scope (which hosts may receive the secret) is stored with the secret, and
//! listing never reads the keychain.

use crate::assets::icon;
use crate::text_input::TextInput;
use crate::theme::{c, color, size};
use crate::workspace::{Workspace, keycap, plate};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, Window,
    div, prelude::*, px,
};
use myxterm_vault::credentials::{Credential, CredentialStore, Kind};
use myxterm_vault::{Secret, SecretStore};
use std::collections::HashMap;

type Store = CredentialStore<Box<dyn SecretStore>>;

/// Tells the workspace the credential list changed (the session editor's picker re-reads it).
pub enum CredentialsEvent {
    Changed,
}

enum FormMode {
    Add,
    Rotate { id: String, label: String },
}

struct Form {
    mode: FormMode,
    label: Entity<TextInput>,
    username: Entity<TextInput>,
    hosts: Entity<TextInput>,
    secret: Entity<TextInput>,
    confirm: Entity<TextInput>,
    kind: Kind,
    presence: bool,
    error: Option<String>,
}

pub struct CredentialsView {
    store: Result<Store, String>,
    /// credential id → number of saved sessions that reference it.
    usage: HashMap<String, usize>,
    form: Option<Form>,
    confirm_delete: Option<String>,
    notice: Option<String>,
    focus: FocusHandle,
}

impl EventEmitter<CredentialsEvent> for CredentialsView {}

impl Focusable for CredentialsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Opens the credential index next to the sessions file, backed by this platform's secret store.
pub fn open_store() -> Result<Store, String> {
    // Demo mode (screenshots, UI tests): a throw-away index and an in-memory secret store, so the real
    // keychain is never touched. The memory store lives for the whole process.
    if std::env::var_os("MYXTERM_DEMO").is_some() {
        use std::sync::{Arc, OnceLock};
        static DEMO: OnceLock<Arc<myxterm_vault::MemoryStore>> = OnceLock::new();
        let mem = DEMO
            .get_or_init(|| Arc::new(myxterm_vault::MemoryStore::default()))
            .clone();
        let path = std::env::temp_dir()
            .join(format!("myxterm-demo-{}", std::process::id()))
            .join("credentials.toml");
        return CredentialStore::load(path, Box::new(mem) as Box<dyn SecretStore>)
            .map_err(|e| e.to_string());
    }
    let dir = myxterm_sessions::data_dir().ok_or("no home directory")?;
    CredentialStore::load(
        dir.join("credentials.toml"),
        myxterm_vault::platform_store(),
    )
    .map_err(|e| e.to_string())
}

/// Ids and labels for pickers (never touches the keychain).
pub fn labels() -> Vec<(String, String)> {
    open_store()
        .map(|s| {
            s.list()
                .iter()
                .map(|e| (e.id.clone(), e.label.clone()))
                .collect()
        })
        .unwrap_or_default()
}

impl CredentialsView {
    pub fn new(usage: HashMap<String, usize>, cx: &mut Context<Self>) -> CredentialsView {
        CredentialsView {
            store: open_store(),
            usage,
            form: None,
            confirm_delete: None,
            notice: None,
            focus: cx.focus_handle(),
        }
    }

    pub fn set_usage(&mut self, usage: HashMap<String, usize>, cx: &mut Context<Self>) {
        self.usage = usage;
        cx.notify();
    }

    fn field(
        placeholder: &str,
        value: &str,
        mono: bool,
        cx: &mut Context<Self>,
    ) -> Entity<TextInput> {
        cx.new(|cx| {
            let t = TextInput::new(placeholder, value, cx).max_len(256);
            if mono { t.mono() } else { t }
        })
    }

    fn secret_field(placeholder: &str, cx: &mut Context<Self>) -> Entity<TextInput> {
        cx.new(|cx| TextInput::new(placeholder, "", cx).masked().max_len(1024))
    }

    fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = Form {
            mode: FormMode::Add,
            label: Self::field("e.g. Lab admin, Core switches (RADIUS)", "", false, cx),
            username: Self::field("login name (optional)", "", true, cx),
            hosts: Self::field(
                "e.g. *.lab.example, 192.0.2.*  (empty = any host)",
                "",
                true,
                cx,
            ),
            secret: Self::secret_field("password or key passphrase", cx),
            confirm: Self::secret_field("type it again", cx),
            kind: Kind::Password,
            presence: false,
            error: None,
        };
        window.focus(&form.label.focus_handle(cx), cx);
        self.form = Some(form);
        self.notice = None;
        cx.notify();
    }

    fn open_rotate(
        &mut self,
        id: String,
        label: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = Form {
            mode: FormMode::Rotate { id, label },
            label: Self::field("", "", false, cx),
            username: Self::field("", "", true, cx),
            hosts: Self::field("", "", true, cx),
            secret: Self::secret_field("new password or passphrase", cx),
            confirm: Self::secret_field("type it again", cx),
            kind: Kind::Password,
            presence: false,
            error: None,
        };
        window.focus(&form.secret.focus_handle(cx), cx);
        self.form = Some(form);
        self.notice = None;
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let Ok(store) = self.store.as_mut() else {
            return;
        };
        // Read the two secret fields and clear them immediately, whatever happens next.
        let secret = form.secret.update(cx, |t, cx| t.take_text(cx));
        let again = form.confirm.update(cx, |t, cx| t.take_text(cx));
        if secret.is_empty() {
            form.error = Some("Enter the password or passphrase.".into());
            cx.notify();
            return;
        }
        if secret != again {
            form.error = Some("The two entries don't match. Type them again.".into());
            window.focus(&form.secret.focus_handle(cx), cx);
            cx.notify();
            return;
        }
        let secret = Secret::from(secret);
        drop(again);
        let result = match &form.mode {
            FormMode::Add => {
                let text = |e: &Entity<TextInput>| e.read(cx).text().trim().to_string();
                let label = text(&form.label);
                if label.is_empty() {
                    form.error = Some("Give the credential a name.".into());
                    cx.notify();
                    return;
                }
                let username = Some(text(&form.username)).filter(|u| !u.is_empty());
                let hosts = text(&form.hosts)
                    .split([',', ' '])
                    .map(str::trim)
                    .filter(|h| !h.is_empty())
                    .map(str::to_string)
                    .collect();
                let cred = Credential {
                    id: String::new(),
                    label: label.clone(),
                    username,
                    kind: form.kind,
                    hosts,
                    require_presence: form.presence,
                };
                store
                    .add(cred, &secret)
                    .map(|_| format!("Saved \u{201c}{label}\u{201d} in the {}.", store_name()))
            }
            FormMode::Rotate { id, label } => store
                .rotate(id, &secret)
                .map(|_| format!("Updated the secret of \u{201c}{label}\u{201d}.")),
        };
        match result {
            Ok(msg) => {
                self.form = None;
                self.notice = Some(msg);
                cx.emit(CredentialsEvent::Changed);
                window.focus(&self.focus, cx);
            }
            Err(e) => {
                if let Some(f) = self.form.as_mut() {
                    f.error = Some(e.to_string());
                }
            }
        }
        cx.notify();
    }

    fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.confirm_delete.as_deref() != Some(id) {
            self.confirm_delete = Some(id.to_string());
            cx.notify();
            return;
        }
        self.confirm_delete = None;
        if let Ok(store) = self.store.as_mut() {
            self.notice = Some(match store.delete(id) {
                Ok(true) => "Deleted. The secret was removed from the system store.".into(),
                Ok(false) => "Already gone.".into(),
                Err(e) => format!("Couldn't delete: {e}"),
            });
            cx.emit(CredentialsEvent::Changed);
        }
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.is_none() {
            return;
        }
        match ev.keystroke.key.as_str() {
            "escape" => {
                if let Some(f) = self.form.take() {
                    f.secret.update(cx, |t, cx| drop(t.take_text(cx)));
                    f.confirm.update(cx, |t, cx| drop(t.take_text(cx)));
                }
                window.focus(&self.focus, cx);
            }
            "enter" => self.submit(window, cx),
            "tab" if ev.keystroke.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn form_view(&self, form: &Form, cx: &mut Context<Self>) -> gpui::AnyElement {
        let row = |label: &'static str, control: gpui::AnyElement| {
            div()
                .flex()
                .items_center()
                .gap_3()
                .min_h(px(32.0))
                .child(
                    div()
                        .w(px(150.0))
                        .flex_none()
                        .text_color(c(color::TEXT_SECONDARY))
                        .child(label),
                )
                .child(div().flex_1().min_w_0().child(control))
        };
        let (title, adding) = match &form.mode {
            FormMode::Add => ("New credential".to_string(), true),
            FormMode::Rotate { label, .. } => (
                format!("Change the secret of \u{201c}{label}\u{201d}"),
                false,
            ),
        };
        let kind_chip = |k: Kind, text: &'static str, cx: &mut Context<Self>| {
            let on = form.kind == k;
            div()
                .id(text)
                .h(px(26.0))
                .px_2()
                .flex()
                .items_center()
                .rounded(px(5.0))
                .cursor_pointer()
                .border_1()
                .border_color(c(if on {
                    color::ACCENT
                } else {
                    color::SEPARATOR_STRONG
                }))
                .when(on, |d| d.bg(c(color::SELECTED)))
                .hover(|s| s.bg(c(color::HOVER)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = this.form.as_mut() {
                        f.kind = k;
                    }
                    cx.notify();
                }))
                .child(text)
        };
        let mut d = div()
            .on_key_down(cx.listener(Self::on_key))
            .p_4()
            .rounded(px(8.0))
            .bg(c(color::RAISED))
            .border_1()
            .border_color(c(color::SEPARATOR_STRONG))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(color::TEXT))
                    .child(title),
            );
        if adding {
            d = d
                .child(row("Name", form.label.clone().into_any_element()))
                .child(row(
                    "Type",
                    div()
                        .flex()
                        .gap_2()
                        .child(kind_chip(Kind::Password, "Login password", cx))
                        .child(kind_chip(Kind::KeyPassphrase, "Key passphrase", cx))
                        .into_any_element(),
                ))
                .child(row("Login name", form.username.clone().into_any_element()))
                .child(row("Allowed hosts", form.hosts.clone().into_any_element()));
        }
        d = d
            .child(row("Secret", form.secret.clone().into_any_element()))
            .child(row("Again", form.confirm.clone().into_any_element()));
        if adding {
            let on = form.presence;
            d = d.child(row(
                "",
                div()
                    .id("presence")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(f) = this.form.as_mut() {
                            f.presence = !f.presence;
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(16.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(c(if on { color::ACCENT } else { color::CONTROL_BORDER }))
                            .when(on, |d| d.bg(c(color::ACCENT)).child(icon("check", 12.0, color::ON_FILL))),
                    )
                    .child("Ask me to confirm before each use (Touch ID / system prompt, coming with the sign-in broker)")
                    .into_any_element(),
            ));
        }
        d.when_some(form.error.clone(), |d, e| {
            d.child(div().text_color(c(color::ERROR)).child(e))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .pt_1()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(11.0))
                        .text_color(c(color::TEXT_TERTIARY))
                        .child(keycap("↩"))
                        .child(" save   ")
                        .child(keycap("esc"))
                        .child(" cancel   · the secret is never shown again"),
                )
                .child(
                    Workspace::button("cred-cancel", "close", "Cancel", false).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.form = None;
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    Workspace::button("cred-save", "lock", "Save to system store", true)
                        .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                ),
        )
        .into_any_element()
    }
}

fn store_name() -> &'static str {
    if std::env::var_os("MYXTERM_DEMO").is_some() {
        "demo memory store (discarded on quit)"
    } else if cfg!(target_os = "macos") {
        "macOS Keychain"
    } else if cfg!(windows) {
        "Windows Credential Manager"
    } else {
        "system keyring (Secret Service)"
    }
}

impl Render for CredentialsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .flex()
            .items_center()
            .gap_3()
            .child(icon("key", 20.0, color::TEXT_SECONDARY))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(color::TEXT))
                            .child("Credentials"),
                    )
                    .child(
                        div()
                            .text_size(px(size::UI_SECONDARY))
                            .text_color(c(color::TEXT_TERTIARY))
                            .child(format!(
                                "Named logins shared by many sessions. Secrets are kept only in the {}; MyXterm never shows them.",
                                store_name()
                            )),
                    ),
            )
            .when(self.form.is_none() && self.store.is_ok(), |d| {
                d.child(
                    Workspace::button("cred-add", "plus", "New credential", true)
                        .on_click(cx.listener(|this, _, window, cx| this.open_add(window, cx))),
                )
            });

        let mut body = div().flex().flex_col().gap_3();
        if let Some(n) = &self.notice {
            body = body.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded(px(6.0))
                    .bg(c(color::SURFACE))
                    .text_color(c(color::OK))
                    .child(n.clone()),
            );
        }
        if let Some(form) = &self.form {
            body = body.child(self.form_view(form, cx));
        }
        match &self.store {
            Err(e) => {
                body = body.child(
                    div()
                        .p_4()
                        .rounded(px(8.0))
                        .bg(c(color::SURFACE))
                        .text_color(c(color::WARN))
                        .child(format!(
                            "The credential store isn't available: {e}. Passwords are never written to a plain file instead."
                        )),
                )
            }
            Ok(store) if store.list().is_empty() && self.form.is_none() => {
                body = body.child(
                    div()
                        .pt_8()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .text_color(c(color::TEXT_SECONDARY))
                        .child(icon("lock", 32.0, color::TEXT_TERTIARY))
                        .child("No saved credentials yet.")
                        .child(
                            div()
                                .text_size(px(size::UI_SECONDARY))
                                .text_color(c(color::TEXT_TERTIARY))
                                .child("Create one, then pick it in a session's Basic settings. One change updates every session that uses it."),
                        ),
                )
            }
            Ok(store) => {
                let mut list = div()
                    .flex()
                    .flex_col()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(c(color::SEPARATOR))
                    .overflow_hidden();
                for (i, e) in store.list().iter().enumerate() {
                    let used = self.usage.get(&e.id).copied().unwrap_or(0);
                    let (id1, id2, label) = (e.id.clone(), e.id.clone(), e.label.clone());
                    let confirming = self.confirm_delete.as_deref() == Some(e.id.as_str());
                    list = list.child(
                        div()
                            .id(("cred", i))
                            .h(px(44.0))
                            .px_3()
                            .flex()
                            .items_center()
                            .gap_3()
                            .bg(c(color::SURFACE))
                            .when(i > 0, |d| d.border_t_1().border_color(c(color::SEPARATOR)))
                            .child(icon(
                                if e.kind == Kind::Password { "key" } else { "lock" },
                                16.0,
                                color::TEXT_SECONDARY,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_color(c(color::TEXT)).child(e.label.clone()))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(c(color::TEXT_TERTIARY))
                                            .child(format!(
                                                "{} · used by {used} session{}",
                                                if e.kind == Kind::Password { "login password" } else { "key passphrase" },
                                                if used == 1 { "" } else { "s" }
                                            )),
                                    ),
                            )
                            .when(e.require_presence, |d| d.child(plate("CONFIRM".into(), color::ACCENT, false)))
                            .child(
                                Workspace::button("cred-rotate", "refresh", "Change secret", false)
                                    .id(("rotate", i))
                                    .h(px(28.0))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_rotate(id1.clone(), label.clone(), window, cx)
                                    })),
                            )
                            .child(
                                Workspace::button(
                                    "cred-del",
                                    "close",
                                    if confirming {
                                        if used > 0 { "Delete anyway?" } else { "Click to delete" }
                                    } else {
                                        "Delete"
                                    },
                                    false,
                                )
                                .id(("del", i))
                                .h(px(28.0))
                                .when(confirming, |d| d.text_color(c(color::ERROR)))
                                .on_click(cx.listener(move |this, _, _, cx| this.delete(&id2, cx))),
                            ),
                    );
                }
                body = body.child(list);
            }
        }

        div()
            .id("credentials")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .bg(c(color::TERMINAL))
            .text_size(px(size::UI_TEXT))
            .flex()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(820.0))
                    .px_6()
                    .py_6()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(header)
                    .child(body),
            )
    }
}
