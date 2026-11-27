//! Credentials tool tab: MyXterm's answer to MobaXterm's password manager.
//!
//! Named credentials (a login name plus a password or key passphrase) are shared by many sessions; rotating one
//! updates every session that uses it. Secrets live only in the OS store (macOS Keychain, Windows Credential Manager,
//! Linux Secret Service) through `myxterm-vault`. This view never shows a secret: it can add, rotate, rename and
//! delete. Fable DES-005: no reveal, the scope (which hosts may receive the secret) is stored with the secret, and
//! listing never reads the keychain.
//!
//! VAULT-102: a credential's secret may instead live in 1Password, Bitwarden or KeePassXC. The form then takes a
//! reference (kept in the keychain record with the scope) and offers Test, which fetches once off the UI thread and
//! reports only the length; the value is wiped at once.

use crate::assets::icon;
use crate::text_input::TextInput;
use crate::theme::{c, color, size};
use crate::workspace::{Workspace, keycap, plate};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, Task,
    Window, div, prelude::*, px,
};
use myxterm_vault::credentials::{Credential, CredentialStore, Kind};
use myxterm_vault::external::{
    self, BitwardenField, Cancel, ExternalRef, FetchContext, ProviderKind,
};
use myxterm_vault::{Secret, SecretStore};
use std::collections::HashMap;
use std::path::PathBuf;

type Store = CredentialStore<Box<dyn SecretStore>>;

/// Tells the workspace the credential list changed (the session editor's picker re-reads it).
pub enum CredentialsEvent {
    Changed,
}

enum FormMode {
    Add,
    Rotate { id: String, label: String },
}

/// Reference fields for the external sources (only the chosen provider's are shown).
struct ExternalFields {
    op_ref: Entity<TextInput>,
    bw_id: Entity<TextInput>,
    kp_db: Entity<TextInput>,
    kp_entry: Entity<TextInput>,
    /// KeePassXC database password for Test only: handed to keepassxc-cli's stdin once, never stored.
    kp_password: Entity<TextInput>,
}

enum TestState {
    Idle,
    Running,
    Done(Result<String, String>),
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
    /// `None` = stored in the system keychain; else the password manager that holds the secret.
    source: Option<ProviderKind>,
    ext: ExternalFields,
    test: TestState,
    test_cancel: Option<Cancel>,
    _test: Option<Task<()>>,
    error: Option<String>,
}

impl Form {
    /// Stops a running Test and wipes every secret field.
    fn discard(self, cx: &mut Context<CredentialsView>) {
        if let Some(c) = &self.test_cancel {
            c.cancel();
        }
        for f in [&self.secret, &self.confirm, &self.ext.kp_password] {
            f.update(cx, |t, cx| drop(t.take_text(cx)));
        }
    }

    /// The reference typed for the chosen provider, validated (a KeePassXC database must exist).
    fn external_ref(&self, cx: &App) -> Result<Option<ExternalRef>, String> {
        let text = |e: &Entity<TextInput>| e.read(cx).text().trim().to_string();
        let r = match self.source {
            None => return Ok(None),
            Some(ProviderKind::OnePassword) => ExternalRef::OnePassword {
                item_ref: text(&self.ext.op_ref),
            },
            Some(ProviderKind::Bitwarden) => ExternalRef::Bitwarden {
                item_id: text(&self.ext.bw_id),
                field: BitwardenField::Password,
            },
            Some(ProviderKind::KeePassXc) => ExternalRef::KeePassXc {
                database_path: PathBuf::from(expand_home(&text(&self.ext.kp_db))),
                entry_path: text(&self.ext.kp_entry),
            },
        };
        r.validate().map_err(|e| e.to_string())?;
        Ok(Some(r))
    }
}

/// `~/x` → the home directory joined with `x` (the user typed a path, not a shell word: nothing else is expanded).
fn expand_home(p: &str) -> String {
    match (p.strip_prefix("~/").or(p.strip_prefix("~\\")), dirs_home()) {
        (Some(rest), Some(home)) => home.join(rest).to_string_lossy().into_owned(),
        _ => p.to_string(),
    }
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// One line about how each provider unlocks, shown under the source chips.
fn provider_note(kind: ProviderKind) -> String {
    match kind {
        ProviderKind::OnePassword => "Read with the 1Password CLI (op) when a session connects. Turn on Settings > Developer > Integrate with 1Password CLI; the 1Password app asks for Touch ID / Windows Hello. MyXterm never sees your 1Password password.".into(),
        ProviderKind::Bitwarden => format!(
            "Read with the Bitwarden CLI (bw). Run `bw unlock` in a terminal and start MyXterm from that shell; MyXterm never asks for your master password. {}",
            if std::env::var_os("BW_SESSION").is_some_and(|v| !v.is_empty()) {
                "An unlocked session (BW_SESSION) is present."
            } else {
                "No BW_SESSION in MyXterm's environment, so Bitwarden counts as locked."
            }
        ),
        ProviderKind::KeePassXc => "Read with keepassxc-cli. The database password is asked each time it's needed, goes straight to keepassxc-cli and is never stored.".into(),
    }
}

fn kdbx_placeholder() -> &'static str {
    if cfg!(windows) {
        r"e.g. C:\Users\you\Documents\Passwords.kdbx"
    } else if cfg!(target_os = "macos") {
        "e.g. ~/Documents/Passwords.kdbx (absolute path or ~/)"
    } else {
        "e.g. ~/Passwords.kdbx (absolute path or ~/)"
    }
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

    fn external_fields(cx: &mut Context<Self>) -> ExternalFields {
        let wide = |placeholder: &str, max: usize, cx: &mut Context<Self>| {
            cx.new(|cx| {
                TextInput::new(placeholder, "", cx)
                    .mono()
                    .first_line_paste()
                    .max_len(max)
            })
        };
        ExternalFields {
            op_ref: wide("op://vault/item/password", 512, cx),
            bw_id: wide(
                "item id (UUID) from `bw list items --search <name>`",
                36,
                cx,
            ),
            kp_db: wide(kdbx_placeholder(), 1024, cx),
            kp_entry: wide(
                "entry path in the database, e.g. Network/core-switch",
                512,
                cx,
            ),
            kp_password: Self::secret_field("only for Test: used once, never stored", cx),
        }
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
            source: None,
            ext: Self::external_fields(cx),
            test: TestState::Idle,
            test_cancel: None,
            _test: None,
            error: None,
        };
        if let Some(old) = self.form.take() {
            old.discard(cx);
        }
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
            source: None,
            ext: Self::external_fields(cx),
            test: TestState::Idle,
            test_cancel: None,
            _test: None,
            error: None,
        };
        if let Some(old) = self.form.take() {
            old.discard(cx);
        }
        window.focus(&form.secret.focus_handle(cx), cx);
        self.form = Some(form);
        self.notice = None;
        cx.notify();
    }

    /// The credential fields shared by both storage choices (name, type, login, hosts, presence).
    fn credential_from(form: &Form, cx: &App) -> Result<Credential, String> {
        let text = |e: &Entity<TextInput>| e.read(cx).text().trim().to_string();
        let label = text(&form.label);
        if label.is_empty() {
            return Err("Give the credential a name.".into());
        }
        Ok(Credential {
            id: String::new(),
            label,
            username: Some(text(&form.username)).filter(|u| !u.is_empty()),
            kind: form.kind,
            hosts: text(&form.hosts)
                .split([',', ' '])
                .map(str::trim)
                .filter(|h| !h.is_empty())
                .map(str::to_string)
                .collect(),
            require_presence: form.presence,
            source: None,
        })
    }

    /// Saves a credential whose secret lives in a password manager (nothing is fetched here).
    fn submit_external(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let Ok(store) = self.store.as_mut() else {
            return;
        };
        let result = Self::credential_from(form, cx).and_then(|mut cred| {
            cred.source = form.external_ref(cx)?;
            let provider = cred.source.as_ref().map(ExternalRef::kind);
            let label = cred.label.clone();
            store.add_external(cred).map_err(|e| e.to_string())?;
            Ok(format!(
                "Saved \u{201c}{label}\u{201d}. The secret stays in {} and is fetched only when a session connects.",
                provider.map_or("the password manager", ProviderKind::name)
            ))
        });
        match result {
            Ok(msg) => {
                if let Some(f) = self.form.take() {
                    f.discard(cx);
                }
                self.notice = Some(msg);
                cx.emit(CredentialsEvent::Changed);
                window.focus(&self.focus, cx);
            }
            Err(e) => form.error = Some(e),
        }
        cx.notify();
    }

    /// Test: is the CLI installed, and does fetching work? Runs off the UI thread; reports only the length.
    fn run_test(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let Ok(store) = self.store.as_ref() else {
            return;
        };
        if matches!(form.test, TestState::Running) {
            return;
        }
        let r = match form.external_ref(cx) {
            Ok(Some(r)) => r,
            Ok(None) => return,
            Err(e) => {
                form.test = TestState::Done(Err(e));
                cx.notify();
                return;
            }
        };
        // The KeePassXC password is taken out of the field now: one use, then wiped.
        let pw = form.ext.kp_password.update(cx, |t, cx| t.take_text(cx));
        let pw = (r.kind() == ProviderKind::KeePassXc && !pw.is_empty()).then(|| Secret::from(pw));
        let providers = store.providers().clone();
        let cancel = Cancel::new();
        form.test_cancel = Some(cancel.clone());
        form.test = TestState::Running;
        form._test = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let pw = std::sync::Mutex::new(pw);
                    let unlock =
                        |_: ProviderKind, _: &str| -> Option<Secret> { pw.lock().ok()?.take() };
                    let ctx = FetchContext {
                        timeout: external::DEFAULT_TIMEOUT,
                        cancel: Some(&cancel),
                        unlock: Some(&unlock),
                    };
                    external::test_source(providers.get(r.kind()), &r, &ctx)
                        .map(|rep| {
                            format!(
                                "OK, secret received ({} character{}). {} {} at {}",
                                rep.chars,
                                if rep.chars == 1 { "" } else { "s" },
                                rep.version.provider.cli_name(),
                                rep.version.version,
                                rep.version.path.display()
                            )
                        })
                        .map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(f) = this.form.as_mut() {
                    f.test = TestState::Done(result);
                    f.test_cancel = None;
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        if matches!(form.mode, FormMode::Add) && form.source.is_some() {
            return self.submit_external(window, cx);
        }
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
                let cred = match Self::credential_from(form, cx) {
                    Ok(c) => c,
                    Err(e) => {
                        form.error = Some(e);
                        cx.notify();
                        return;
                    }
                };
                let label = cred.label.clone();
                store
                    .add(cred, &secret)
                    .map(|_| format!("Saved \u{201c}{label}\u{201d} in the {}.", store_name()))
            }
            FormMode::Rotate { id, label } => store.rotate(id, &secret).map(|_| {
                // A new secret may be released again (it was rejected only as the old value).
                crate::ssh_tab::clear_rejected(id);
                format!("Updated the secret of \u{201c}{label}\u{201d}.")
            }),
        };
        match result {
            Ok(msg) => {
                if let Some(f) = self.form.take() {
                    f.discard(cx);
                }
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
                    f.discard(cx);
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
        let source_chip =
            |src: Option<ProviderKind>, text: &'static str, cx: &mut Context<Self>| {
                let on = form.source == src;
                div()
                    .id(text)
                    .h(px(26.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_1()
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
                        if let Some(f) = this.form.as_mut()
                            && f.source != src
                        {
                            if let Some(c) = f.test_cancel.take() {
                                c.cancel();
                            }
                            f.ext.kp_password.update(cx, |t, cx| drop(t.take_text(cx)));
                            f.source = src;
                            f.test = TestState::Idle;
                            f._test = None;
                            f.error = None;
                        }
                        cx.notify();
                    }))
                    .child(icon(
                        if src.is_none() { "lock" } else { "link" },
                        12.0,
                        if on {
                            color::ACCENT
                        } else {
                            color::TEXT_TERTIARY
                        },
                    ))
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
                .child(row(
                    "Secret comes from",
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(source_chip(None, "Stored in system keychain", cx))
                        .child(source_chip(
                            Some(ProviderKind::OnePassword),
                            "1Password",
                            cx,
                        ))
                        .child(source_chip(Some(ProviderKind::Bitwarden), "Bitwarden", cx))
                        .child(source_chip(Some(ProviderKind::KeePassXc), "KeePassXC", cx))
                        .into_any_element(),
                ))
                .when_some(form.source, |d, k| {
                    d.child(row(
                        "",
                        div()
                            .text_size(px(size::CAPTION))
                            .text_color(c(color::TEXT_TERTIARY))
                            .child(provider_note(k))
                            .into_any_element(),
                    ))
                })
                .child(row("Login name", form.username.clone().into_any_element()))
                .child(row("Allowed hosts", form.hosts.clone().into_any_element()));
        }
        match form.source.filter(|_| adding) {
            None => {
                d = d
                    .child(row("Secret", form.secret.clone().into_any_element()))
                    .child(row("Again", form.confirm.clone().into_any_element()));
            }
            Some(k) => {
                d = match k {
                    ProviderKind::OnePassword => d.child(row(
                        "Secret reference",
                        form.ext.op_ref.clone().into_any_element(),
                    )),
                    ProviderKind::Bitwarden => {
                        d.child(row("Item id", form.ext.bw_id.clone().into_any_element()))
                    }
                    ProviderKind::KeePassXc => d
                        .child(row("Database", form.ext.kp_db.clone().into_any_element()))
                        .child(row("Entry", form.ext.kp_entry.clone().into_any_element()))
                        .child(row(
                            "Database password",
                            form.ext.kp_password.clone().into_any_element(),
                        )),
                };
                let (status_color, status): (u32, String) = match &form.test {
                    TestState::Idle => (
                        color::TEXT_TERTIARY,
                        "Checks the CLI is installed and fetches the secret once. The value is never shown."
                            .into(),
                    ),
                    TestState::Running => (
                        color::TEXT_SECONDARY,
                        format!("Testing\u{2026} {} may ask you to confirm.", k.name()),
                    ),
                    TestState::Done(Ok(m)) => (color::OK, m.clone()),
                    TestState::Done(Err(e)) => (color::ERROR, e.clone()),
                };
                d = d.child(row(
                    "",
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            Workspace::button("cred-test", "bolt", "Test", false)
                                .h(px(28.0))
                                .when(matches!(form.test, TestState::Running), |d| {
                                    d.opacity(0.5).cursor_default()
                                })
                                .on_click(cx.listener(|this, _, _, cx| this.run_test(cx))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(size::CAPTION))
                                .text_color(c(status_color))
                                .child(status),
                        )
                        .into_any_element(),
                ));
            }
        }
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
                        .text_size(px(size::CAPTION))
                        .text_color(c(color::TEXT_TERTIARY))
                        .child(keycap("↩"))
                        .child(" save   ")
                        .child(keycap("esc"))
                        .child(if adding && form.source.is_some() {
                            " cancel   · only the reference is saved, never the secret"
                        } else {
                            " cancel   · the secret is never shown again"
                        }),
                )
                .child(
                    Workspace::button("cred-cancel", "close", "Cancel", false).on_click(
                        cx.listener(|this, _, window, cx| {
                            if let Some(f) = this.form.take() {
                                f.discard(cx);
                            }
                            window.focus(&this.focus, cx);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    Workspace::button(
                        "cred-save",
                        "lock",
                        if adding && form.source.is_some() {
                            "Save reference"
                        } else {
                            "Save to system store"
                        },
                        true,
                    )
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
                                "Named logins shared by many sessions. Secrets are kept only in the {} or in your password manager (1Password, Bitwarden, KeePassXC); MyXterm never shows them.",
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
                                            .text_size(px(size::CAPTION))
                                            .text_color(c(color::TEXT_TERTIARY))
                                            .child(format!(
                                                "{}{} · used by {used} session{}",
                                                if e.kind == Kind::Password { "login password" } else { "key passphrase" },
                                                e.provider.map(|p| format!(" from {}", p.name())).unwrap_or_default(),
                                                if used == 1 { "" } else { "s" }
                                            )),
                                    ),
                            )
                            .when_some(e.provider, |d, p| {
                                d.child(plate(p.name().to_uppercase(), color::TEXT_SECONDARY, false))
                            })
                            .when(e.require_presence, |d| d.child(plate("CONFIRM".into(), color::ACCENT, false)))
                            // An external secret is changed in its password manager, not here.
                            .when(e.provider.is_none(), |d| {
                                d.child(
                                    Workspace::button("cred-rotate", "refresh", "Change secret", false)
                                        .id(("rotate", i))
                                        .h(px(28.0))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_rotate(id1.clone(), label.clone(), window, cx)
                                        })),
                                )
                            })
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
                    .max_w(px(size::TOOL_PAGE))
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
