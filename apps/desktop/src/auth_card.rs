//! In-pane sign-in for built-in-engine SSH tabs (SSH-013, UI_SPEC §3.6, §5): the pane side of
//! [`myxterm_sshterm::UiBroker`].
//!
//! One [`AuthPane`] per connection attempt, owned by its [`crate::terminal_view::TerminalView`] and drawn as an
//! overlay at the top of the terminal (never resizing it). It shows:
//! - a progress line (connecting · verifying host key · signing in · opening shell) until the shell is open;
//! - one card at a time for the broker's questions: host key (first use), password, key passphrase,
//!   keyboard-interactive, "send stored password?";
//! - the host-key hard stop (changed, revoked, unverifiable, unsupported) with Disconnect as the only action;
//! - non-blocking notes (stored password rejected, host key saved, password remembered or not, X11 status) are handed
//!   to the terminal view ([`AuthEvent::Note`]), which shows them in a bar above the terminal: never over its first
//!   lines;
//! - "Remember this password" (VAULT_R1 §5) on password cards and on keyboard-interactive cards with one no-echo
//!   question, when the broker offers it: a real checkbox, never ticked by default (PROD included), stored only after
//!   that hop signed in (the broker holds the answer until then), then assigned to the saved session by the app;
//! - the server's pre-login banner under a "from the server, not verified" label.
//!
//! Focus: a card never takes focus by itself. The terminal view moves focus into the card only while its own pane
//! has focus ([`AuthPane::focus_target`]); a card in a background tab waits and the tab shows a badge
//! ([`AuthPane::needs_attention`]). Secrets are typed into [`SecureInput`] and handed over as [`Secret`]s at once.

use crate::assets::icon;
use crate::secure_input::SecureInput;
use crate::text_input::TextInput;
use crate::theme::{self, c, color, size};
use crate::workspace::Workspace;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    KeyDownEvent, KeyboardButton, MouseButton, Role, Task, Toggled, Window, div, prelude::*, px,
};
use myxterm_ssh::{Answer, HopLabel, PromptKind, Secret, Unverified};
use myxterm_sshterm::{
    Ask, Card, Connected, Failure, HardStop, Note, RememberOffer, Reply, Request, Step,
};
use std::collections::VecDeque;
use tokio::sync::mpsc;

/// Cards queued behind the visible one at most. The engine asks one question at a time, so this is only a bound.
const MAX_QUEUED: usize = 4;

pub enum AuthEvent {
    /// Attention or connection state changed (tab badge, identity strip).
    Changed,
    /// Disconnect on a hard stop: close this pane.
    CloseRequested,
    /// "Remember this password" stored the hop's password as `credential` (already in the OS store): assign it to
    /// saved session `session` (one write of the sessions file).
    Remembered {
        session: String,
        credential: String,
        label: String,
    },
    /// A note for the pane's note bar (terminal_view.rs).
    Note(Note),
}

enum Field {
    Secret(Entity<SecureInput>),
    /// A keyboard-interactive answer the server asked to echo (e.g. a user name or an OTP).
    Plain(Entity<TextInput>),
}

impl Field {
    fn focus(&self, cx: &App) -> FocusHandle {
        match self {
            Field::Secret(f) => f.focus_handle(cx),
            Field::Plain(f) => f.focus_handle(cx),
        }
    }

    fn is_empty(&self, cx: &App) -> bool {
        match self {
            Field::Secret(f) => f.read(cx).is_empty(),
            Field::Plain(f) => f.read(cx).text().is_empty(),
        }
    }

    fn take(&self, cx: &mut App) -> Secret {
        match self {
            Field::Secret(f) => f.update(cx, |f, cx| f.take_secret(cx)),
            Field::Plain(f) => Secret::new(f.update(cx, |f, cx| f.take_text(cx))),
        }
    }
}

struct Active {
    card: Card,
    fields: Vec<Field>,
    /// "Remember this password" ticked (only meaningful when the card offers it). Starts unticked, or as the user
    /// left it on this hop's previous card ([`RememberChoices`]).
    remember: bool,
}

/// The hop a card asks for (None: cards that never offer "Remember").
fn card_hop(card: &Card) -> Option<&HopLabel> {
    match &card.ask {
        Ask::Ssh(p) => Some(&p.hop),
        Ask::SystemPassword { hop } => Some(hop),
        Ask::ConfirmRelease { .. } | Ask::ConfirmProxyRelease { .. } => None,
    }
}

/// The user's "Remember this password" choice per hop, for one connection attempt (BUG-020). The first card of a
/// hop starts unticked (VAULT_R1 §5: never ticked by default, PROD included). When the server refuses the password
/// and the card comes again for the same hop, it starts as the user left it: in RC1 it came back unticked, so after
/// a typo the right password was never remembered although the user had ticked the box. A refused password is
/// still never stored (the broker wipes it); only the tick is carried.
#[derive(Default)]
struct RememberChoices(Vec<((String, u16, String), bool)>);

impl RememberChoices {
    fn key(hop: &HopLabel) -> (String, u16, String) {
        (hop.host.clone(), hop.port, hop.user.clone())
    }

    /// How a card for `hop` starts.
    fn start(&self, hop: Option<&HopLabel>) -> bool {
        hop.and_then(|h| {
            let k = Self::key(h);
            self.0.iter().find(|(key, _)| *key == k).map(|(_, on)| *on)
        })
        .unwrap_or(myxterm_vault::remember::DEFAULT_TICKED)
    }

    /// The user left a card for `hop` with the box `on`.
    fn record(&mut self, hop: Option<&HopLabel>, on: bool) {
        let Some(h) = hop else { return };
        let k = Self::key(h);
        match self.0.iter_mut().find(|(key, _)| *key == k) {
            Some(e) => e.1 = on,
            None => self.0.push((k, on)),
        }
    }
}

pub struct AuthPane {
    prod: bool,
    /// System OpenSSH (askpass): the terminal stays usable (ssh asks its other questions there); input is held only
    /// while a card is up.
    pty: bool,
    step: Option<(HopLabel, Step)>,
    banner: Option<Unverified>,
    active: Option<Active>,
    /// "Remember this password" as the user left it, per hop, for this connection attempt.
    choices: RememberChoices,
    queue: VecDeque<Card>,
    connected: Option<Connected>,
    failure: Option<Failure>,
    /// System OpenSSH: OpenSSH confirmed the sign-in ([`Request::SignedIn`]).
    signed_in: bool,
    /// The last sign-in activity: the pane opened, a card was shown or answered (bulk connect, RC2 S12.07).
    last_activity: std::time::Instant,
    /// Card root: takes focus for cards without fields.
    focus: FocusHandle,
    /// The "Remember this password" checkbox (a Tab stop after the fields).
    remember_focus: FocusHandle,
    /// The card's buttons, in order, as Tab stops after the fields and the checkbox (RC1 S7.04: Tab never reached
    /// them). Enter or Space on a focused button presses that button and nothing else.
    button_focus: [FocusHandle; 3],
    /// Where focus goes back after a card is answered.
    terminal_focus: FocusHandle,
    _task: Task<()>,
}

impl EventEmitter<AuthEvent> for AuthPane {}

impl AuthPane {
    pub fn new(
        mut rx: mpsc::Receiver<Request>,
        prod: bool,
        pty: bool,
        terminal_focus: FocusHandle,
        cx: &mut Context<Self>,
    ) -> AuthPane {
        let task = cx.spawn(async move |this, cx| {
            while let Some(first) = rx.recv().await {
                let mut batch = vec![first];
                while let Ok(r) = rx.try_recv() {
                    batch.push(r);
                }
                if this
                    .update(cx, |p, cx| {
                        for r in batch {
                            p.handle(r, cx);
                        }
                        cx.emit(AuthEvent::Changed);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        AuthPane {
            prod,
            pty,
            step: None,
            banner: None,
            active: None,
            choices: RememberChoices::default(),
            queue: VecDeque::new(),
            connected: None,
            failure: None,
            signed_in: false,
            last_activity: std::time::Instant::now(),
            focus: cx.focus_handle(),
            remember_focus: cx.focus_handle(),
            button_focus: [cx.focus_handle(), cx.focus_handle(), cx.focus_handle()],
            terminal_focus,
            _task: task,
        }
    }

    fn handle(&mut self, r: Request, cx: &mut Context<Self>) {
        // A card nobody waits for any more (ssh stopped waiting for its password) leaves the pane.
        if self.active.as_ref().is_some_and(|a| !a.card.is_live()) {
            if let Some(a) = self.active.take() {
                for f in &a.fields {
                    drop(f.take(cx));
                }
            }
            self.queue.retain(Card::is_live);
            if let Some(next) = self.queue.pop_front() {
                self.show(next, cx);
            }
        }
        match r {
            Request::Card(card) => {
                if self.active.is_none() {
                    self.show(card, cx);
                } else if self.queue.len() < MAX_QUEUED {
                    self.queue.push_back(card);
                } // else: dropped, which answers Cancel
            }
            Request::Progress { hop, step } => self.step = Some((hop, step)),
            Request::Banner { text, .. } => self.banner = Some(text),
            Request::Note(n) => cx.emit(AuthEvent::Note(n)),
            Request::Connected(c) => {
                self.connected = Some(c);
                self.step = None;
                self.banner = None;
            }
            Request::Failed(f) => {
                self.failure = Some(f);
                self.step = None;
            }
            Request::SignedIn => self.signed_in = true,
            Request::Remembered {
                session,
                credential,
                label,
                ..
            } => cx.emit(AuthEvent::Remembered {
                session,
                credential,
                label,
            }),
        }
    }

    fn show(&mut self, card: Card, cx: &mut Context<Self>) {
        let mut fields = Vec::new();
        match &card.ask {
            Ask::Ssh(p) => match &p.kind {
                PromptKind::Password => {
                    fields.push(Field::Secret(cx.new(|cx| SecureInput::new("Password", cx))))
                }
                PromptKind::KeyPassphrase { .. } => fields.push(Field::Secret(
                    cx.new(|cx| SecureInput::new("Passphrase", cx)),
                )),
                PromptKind::KeyboardInteractive { prompts, .. } => {
                    for q in prompts {
                        fields.push(if q.echo {
                            Field::Plain(cx.new(|cx| TextInput::new("", "", cx).mono()))
                        } else {
                            Field::Secret(cx.new(|cx| SecureInput::new("", cx)))
                        });
                    }
                }
                PromptKind::HostKey { .. } => {}
            },
            Ask::SystemPassword { .. } => {
                fields.push(Field::Secret(cx.new(|cx| SecureInput::new("Password", cx))))
            }
            Ask::ConfirmRelease { .. } | Ask::ConfirmProxyRelease { .. } => {}
        }
        let remember = self.choices.start(card_hop(&card));
        self.last_activity = std::time::Instant::now();
        self.active = Some(Active {
            card,
            fields,
            remember,
        });
    }

    /// Whether the visible card shows the "Remember this password" checkbox.
    fn remember_offered(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|a| matches!(a.card.remember, RememberOffer::Offered { .. }))
    }

    fn toggle_remember(&mut self, cx: &mut Context<Self>) {
        if let Some(a) = self.active.as_mut()
            && matches!(a.card.remember, RememberOffer::Offered { .. })
        {
            a.remember = !a.remember;
            cx.notify();
        }
    }

    /// The Tab stops of the visible card: its fields, then the checkbox, then its buttons.
    fn tab_stops(&self, cx: &App) -> Vec<FocusHandle> {
        let Some(a) = &self.active else {
            return Vec::new();
        };
        let mut v: Vec<FocusHandle> = a.fields.iter().map(|f| f.focus(cx)).collect();
        if self.remember_offered() {
            v.push(self.remember_focus.clone());
        }
        v.extend(
            self.button_focus
                .iter()
                .take(button_count(&a.card.ask))
                .cloned(),
        );
        v
    }

    /// True while a card waits for the user (tab badge).
    pub fn needs_attention(&self) -> bool {
        self.active.is_some()
    }

    /// Typing goes to the remote shell only once it is open: before that, keys typed into the terminal (a password
    /// typed too early) are dropped, never queued for the shell.
    pub fn blocks_input(&self) -> bool {
        if self.pty {
            // ssh waits for the card's answer: anything typed now would reach the remote shell later.
            return self.active.is_some();
        }
        self.connected.is_none()
    }

    pub fn connected(&self) -> Option<&Connected> {
        self.connected.as_ref()
    }

    /// How far this pane's sign-in got, for the bulk-connect queue (RC2 S12.07).
    pub fn sign_in_facts(&self) -> crate::cold::AuthFacts {
        crate::cold::AuthFacts {
            card: self.active.is_some(),
            failed: self.failure.is_some(),
            signed_in: self.connected.is_some() || self.signed_in,
            system: self.pty,
            quiet: self.last_activity.elapsed(),
        }
    }

    /// Where focus should be while this pane's terminal has it: the card's first field, or the card itself.
    pub fn focus_target(&self, cx: &App) -> Option<FocusHandle> {
        if let Some(a) = &self.active {
            return Some(
                a.fields
                    .first()
                    .map(|f| f.focus(cx))
                    .unwrap_or_else(|| self.focus.clone()),
            );
        }
        matches!(self.failure, Some(Failure::HostKey { .. })).then(|| self.focus.clone())
    }

    fn finish(&mut self, reply: Reply, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if let Some(a) = self.active.take() {
            a.card.answer(reply);
            self.last_activity = std::time::Instant::now();
        }
        if let Some(next) = self.queue.pop_front() {
            self.show(next, cx);
        }
        if let Some(w) = window {
            w.focus(&self.terminal_focus, cx);
        }
        cx.emit(AuthEvent::Changed);
        cx.notify();
    }

    fn submit(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let remember = self.remember_offered() && self.active.as_ref().is_some_and(|a| a.remember);
        if self.remember_offered()
            && let Some(a) = &self.active
        {
            self.choices.record(card_hop(&a.card), a.remember);
        }
        let Some(a) = &self.active else { return };
        // The answer, marked "remember" only where the broker offered it (it re-checks).
        let answer = |a: Answer| {
            if remember {
                Reply::AnswerAndRemember(a)
            } else {
                Reply::Answer(a)
            }
        };
        let reply = match &a.card.ask {
            Ask::Ssh(p) => match &p.kind {
                // An encrypted key has no empty passphrase: Enter on an empty field skips the key.
                PromptKind::KeyPassphrase { .. }
                    if a.fields.first().is_some_and(|f| f.is_empty(cx)) =>
                {
                    Reply::Answer(Answer::SkipKey)
                }
                PromptKind::Password => match a.fields.first() {
                    Some(f) => answer(Answer::Secret(f.take(cx))),
                    None => return,
                },
                PromptKind::KeyPassphrase { .. } => match a.fields.first() {
                    Some(f) => Reply::Answer(Answer::Secret(f.take(cx))),
                    None => return,
                },
                PromptKind::KeyboardInteractive { .. } => {
                    let answers = a.fields.iter().map(|f| f.take(cx)).collect();
                    answer(Answer::Responses(answers))
                }
                // Enter on a first-use host key: "Trust and save", never on PROD (UI_SPEC §5: no default button).
                PromptKind::HostKey { .. } if !self.prod => Reply::TrustAndSave,
                PromptKind::HostKey { .. } => return,
            },
            Ask::SystemPassword { .. } => match a.fields.first() {
                Some(f) => answer(Answer::Secret(f.take(cx))),
                None => return,
            },
            Ask::ConfirmRelease { .. } | Ask::ConfirmProxyRelease { .. } => Reply::Confirm(true),
        };
        self.finish(reply, window, cx);
    }

    fn cancel(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(a) = &self.active else { return };
        let reply = match &a.card.ask {
            Ask::ConfirmRelease { .. } | Ask::ConfirmProxyRelease { .. } => Reply::Confirm(false),
            Ask::Ssh(_) | Ask::SystemPassword { .. } => {
                for f in &a.fields {
                    drop(f.take(cx)); // wipe whatever was typed
                }
                Reply::Answer(Answer::Cancel)
            }
        };
        self.finish(reply, window, cx);
    }

    fn key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.platform || k.modifiers.control {
            return;
        }
        if matches!(self.failure, Some(Failure::HostKey { .. })) && self.active.is_none() {
            if matches!(k.key.as_str(), "enter" | "escape") {
                cx.emit(AuthEvent::CloseRequested);
                cx.stop_propagation();
            }
            return;
        }
        let Some(a) = &self.active else { return };
        let host_key =
            matches!(&a.card.ask, Ask::Ssh(p) if matches!(p.kind, PromptKind::HostKey { .. }));
        let on_button = self.button_focus.iter().any(|h| h.is_focused(window));
        match k.key.as_str() {
            // A focused button gets Enter and Space as its own click (on key up): nothing else may act on them.
            "enter" | "space" if on_button => return,
            "enter" => self.submit(Some(window), cx),
            "escape" => self.cancel(Some(window), cx),
            "tab" if !self.tab_stops(cx).is_empty() => {
                let stops = self.tab_stops(cx);
                let focused = stops.iter().position(|h| h.is_focused(window));
                let n = stops.len();
                let next = match (focused, k.modifiers.shift) {
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                    (None, _) => 0,
                };
                window.focus(&stops[next], cx);
            }
            "s" if host_key => self.finish(Reply::TrustAndSave, Some(window), cx),
            "o" if host_key => self.finish(Reply::Answer(Answer::AcceptHostKey), Some(window), cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Rendering.

/// "target root@db:22" / "jump 1/2 ops@bastion:22": the hop a card is for, always shown.
fn hop_plate(hop: &HopLabel) -> gpui::Div {
    let (tag, col) = if hop.is_target() {
        ("TARGET".to_string(), color::ACCENT)
    } else {
        (
            format!("JUMP {}/{}", hop.index + 1, hop.count - 1),
            color::WARN,
        )
    };
    let addr = if hop.port == 22 {
        format!("{}@{}", hop.user, hop.host)
    } else {
        format!("{}@{}:{}", hop.user, hop.host, hop.port)
    };
    div()
        .flex()
        .items_center()
        .gap_1()
        .min_w_0()
        .child(
            div()
                .px_1()
                .flex_none()
                .bg(c(col))
                .text_color(c(color::ON_FILL))
                .font_weight(FontWeight::BOLD)
                .text_size(px(size::TAG))
                .child(tag),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_family(theme::MONO_FONT)
                .text_color(c(color::TEXT))
                .child(addr),
        )
}

fn step_text(hop: &HopLabel, step: &Step) -> String {
    let who = if hop.is_target() {
        format!("{}@{}", hop.user, hop.host)
    } else {
        format!(
            "jump host {}@{} ({}/{})",
            hop.user,
            hop.host,
            hop.index + 1,
            hop.count - 1
        )
    };
    match step {
        Step::Connecting => format!("Connecting to {who}…"),
        Step::KeyExchange => format!("Verifying the host key of {who}…"),
        Step::Authenticating => format!("Signing in to {who}…"),
        Step::AgentSigning { fingerprint } => format!(
            "Waiting for the SSH agent to sign with {fingerprint} (touch or confirm your key if it asks)…"
        ),
        Step::Authenticated => format!("Signed in to {who}."),
        Step::OpeningShell => "Opening a shell…".into(),
    }
}

/// Label + monospace value, e.g. the fingerprint rows.
fn kv(label: &'static str, value: String, col: u32) -> gpui::Div {
    div()
        .flex()
        .gap_2()
        .child(
            div()
                .w(px(92.0))
                .flex_none()
                .text_color(c(color::TEXT_TERTIARY))
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .font_family(theme::MONO_FONT)
                .text_color(c(col))
                .child(value),
        )
}

/// Server-chosen text in a framed box under a fixed label, so it can't pass for MyXterm's own words.
fn unverified_box(lines: Vec<String>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .p_2()
        .rounded(px(size::R_SM))
        .border_1()
        .border_color(c(color::SEPARATOR_STRONG))
        .bg(c(color::SURFACE))
        .child(
            div()
                .text_size(px(size::TAG))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(color::TEXT_TERTIARY))
                .child("FROM THE SERVER · NOT VERIFIED"),
        )
        .children(lines.into_iter().filter(|l| !l.is_empty()).map(|l| {
            div()
                .font_family(theme::MONO_FONT)
                .text_color(c(color::TEXT_SECONDARY))
                .child(l)
        }))
}

fn frame(prod: bool) -> gpui::Div {
    div()
        .w_full()
        .max_w(px(540.0))
        .p_3()
        .bg(c(color::RAISED))
        .border_1()
        .border_color(c(if prod {
            color::PROD_TEXT
        } else {
            color::SEPARATOR_STRONG
        }))
        .rounded(px(6.0))
        .shadow(theme::elevation(2))
        .flex()
        .flex_col()
        .gap_2()
        .text_size(px(size::UI_TEXT))
        .text_color(c(color::TEXT))
}

fn header(icon_name: &'static str, title: String, hop: Option<&HopLabel>, prod: bool) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(icon(icon_name, 14.0, color::TEXT_SECONDARY))
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(div().flex_1())
        .when(prod, |d| d.child(crate::workspace::env_plate("prod", true)))
        .when_some(hop, |d, h| d.child(hop_plate(h)))
}

fn hint(text: String) -> gpui::Div {
    div()
        .text_size(px(size::CAPTION))
        .text_color(c(color::TEXT_TERTIARY))
        .child(text)
}

/// How many buttons a card shows (see [`AuthPane::buttons`]).
fn button_count(ask: &Ask) -> usize {
    match ask {
        Ask::Ssh(p) => match &p.kind {
            PromptKind::HostKey { .. } | PromptKind::KeyPassphrase { .. } => 3,
            _ => 2,
        },
        Ask::SystemPassword { .. }
        | Ask::ConfirmRelease { .. }
        | Ask::ConfirmProxyRelease { .. } => 2,
    }
}

impl AuthPane {
    fn buttons(&self, cx: &mut Context<Self>) -> gpui::Div {
        let row = div().flex().justify_end().gap_2().pt_1();
        let Some(a) = &self.active else { return row };
        // Each button is a Tab stop with its own focus handle, in the order drawn.
        let next = std::cell::Cell::new(0usize);
        let focus = &self.button_focus;
        let btn =
            |id: &'static str, icon_name: &'static str, label: &'static str, primary: bool| {
                let i = next.get();
                next.set(i + 1);
                Workspace::button(id, icon_name, label, primary)
                    .h(px(26.0))
                    .track_focus(&focus[i.min(focus.len() - 1)])
            };
        match &a.card.ask {
            Ask::Ssh(p) => match &p.kind {
                PromptKind::HostKey { .. } => row
                    .child(
                        btn("hk-save", "check", "Trust and save  S", !self.prod).on_click(
                            cx.listener(|p, _, w, cx| p.finish(Reply::TrustAndSave, Some(w), cx)),
                        ),
                    )
                    .child(
                        btn("hk-once", "check", "Trust once  O", false).on_click(cx.listener(
                            |p, _, w, cx| {
                                p.finish(Reply::Answer(Answer::AcceptHostKey), Some(w), cx)
                            },
                        )),
                    )
                    .child(
                        btn("hk-cancel", "close", "Cancel", false)
                            .on_click(cx.listener(|p, _, w, cx| p.cancel(Some(w), cx))),
                    ),
                PromptKind::KeyPassphrase { .. } => row
                    .child(
                        btn("pp-ok", "key", "Unlock key", true)
                            .on_click(cx.listener(|p, _, w, cx| p.submit(Some(w), cx))),
                    )
                    .child(btn("pp-skip", "chevron-right", "Skip key", false).on_click(
                        cx.listener(|p, _, w, cx| {
                            p.finish(Reply::Answer(Answer::SkipKey), Some(w), cx)
                        }),
                    ))
                    .child(
                        btn("pp-cancel", "close", "Cancel", false)
                            .on_click(cx.listener(|p, _, w, cx| p.cancel(Some(w), cx))),
                    ),
                _ => row
                    .child(
                        btn("pw-ok", "lock", "Sign in", true)
                            .on_click(cx.listener(|p, _, w, cx| p.submit(Some(w), cx))),
                    )
                    .child(
                        btn("pw-cancel", "close", "Cancel", false)
                            .on_click(cx.listener(|p, _, w, cx| p.cancel(Some(w), cx))),
                    ),
            },
            Ask::SystemPassword { .. } => row
                .child(
                    btn("pw-ok", "lock", "Sign in", true)
                        .on_click(cx.listener(|p, _, w, cx| p.submit(Some(w), cx))),
                )
                .child(
                    btn("pw-terminal", "terminal", "Type in terminal", false)
                        .on_click(cx.listener(|p, _, w, cx| p.cancel(Some(w), cx))),
                ),
            Ask::ConfirmRelease { .. } => row
                .child(
                    btn("cr-send", "key", "Send stored password", true)
                        .on_click(cx.listener(|p, _, w, cx| p.submit(Some(w), cx))),
                )
                .child(
                    btn("cr-type", "close", "Type it instead", false)
                        .on_click(cx.listener(|p, _, w, cx| p.cancel(Some(w), cx))),
                ),
            Ask::ConfirmProxyRelease { .. } => row
                .child(
                    btn("cpr-send", "key", "Send to the proxy", true)
                        .on_click(cx.listener(|p, _, w, cx| p.submit(Some(w), cx))),
                )
                .child(
                    btn("cpr-cancel", "close", "Cancel", false)
                        .on_click(cx.listener(|p, _, w, cx| p.cancel(Some(w), cx))),
                ),
        }
    }

    fn card_view(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let a = self.active.as_ref()?;
        let prod = self.prod;
        let note = a.card.note.clone();
        let mut fields = a.fields.iter();
        let field_el = |fields: &mut std::slice::Iter<'_, Field>| -> Option<gpui::AnyElement> {
            fields.next().map(|f| match f {
                Field::Secret(e) => e.clone().into_any_element(),
                Field::Plain(e) => div()
                    .h(px(28.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded(px(size::R_MD))
                    .border_1()
                    .border_color(c(color::CONTROL_BORDER))
                    .bg(c(color::APP))
                    .child(e.clone())
                    .into_any_element(),
            })
        };
        let body = match &a.card.ask {
            Ask::Ssh(p) => match &p.kind {
                PromptKind::HostKey {
                    algorithm,
                    fingerprint,
                } => frame(prod)
                    .child(header("server", "New host key".into(), Some(&p.hop), prod))
                    .child(div().text_color(c(color::TEXT_SECONDARY)).child(format!(
                        "First connection to {}:{} from this computer: its identity can't be checked yet. Compare the fingerprint with one from the host's owner before trusting it.",
                        p.hop.host, p.hop.port
                    )))
                    .child(kv("Key type", algorithm.clone(), color::TEXT))
                    .child(kv("Fingerprint", fingerprint.clone(), color::TEXT))
                    .child(self.buttons(cx))
                    .child(hint(if prod {
                        "PROD: no default. S trusts and saves to known_hosts · O trusts this connection only · Esc cancels".into()
                    } else {
                        "Enter or S: trust and save to known_hosts · O: this connection only · Esc: cancel".into()
                    })),
                PromptKind::Password => frame(prod)
                    .child(header("lock", "Password".into(), Some(&p.hop), prod))
                    .child(div().text_color(c(color::TEXT_SECONDARY)).child(format!(
                        "Password for {}@{}{}.",
                        p.hop.user,
                        p.hop.host,
                        if p.hop.is_target() { "" } else { " (a jump host, not the target)" }
                    )))
                    .when_some(note, |d, n| d.child(note_line(&n)))
                    .when_some(field_el(&mut fields), |d, f| d.child(f))
                    .children(self.remember_row(cx))
                    .child(self.buttons(cx))
                    .child(hint(if self.remember_offered() {
                        "Enter: sign in · Tab: Remember checkbox, Space ticks it · Esc: cancel this connection".into()
                    } else {
                        "Enter: sign in · Esc: cancel this connection".into()
                    })),
                PromptKind::KeyPassphrase { path, fingerprint } => frame(prod)
                    .child(header("key", "Key passphrase".into(), Some(&p.hop), prod))
                    .child(div().text_color(c(color::TEXT_SECONDARY)).child(format!(
                        "Unlock {}{} to sign in. The passphrase never leaves this computer.",
                        path.display(),
                        fingerprint
                            .as_ref()
                            .map(|f| format!(" ({f})"))
                            .unwrap_or_default()
                    )))
                    .when_some(note, |d, n| d.child(note_line(&n)))
                    .when_some(field_el(&mut fields), |d, f| d.child(f))
                    .child(self.buttons(cx))
                    .child(hint(
                        "Enter: unlock (on an empty field: skip this key) · Esc: cancel".into(),
                    )),
                PromptKind::KeyboardInteractive {
                    name,
                    instructions,
                    prompts,
                } => {
                    let mut d = frame(prod)
                        .child(header("lock", "Sign-in question".into(), Some(&p.hop), prod))
                        .child(div().text_color(c(color::TEXT_SECONDARY)).child(format!(
                            "The server asks {} question{} (keyboard-interactive). The text below is the server's own; check it before answering.",
                            prompts.len(),
                            if prompts.len() == 1 { "" } else { "s" }
                        )))
                        .when_some(note, |d, n| d.child(note_line(&n)))
                        .child(unverified_box(vec![
                            name.as_str().to_string(),
                            instructions.as_str().to_string(),
                        ]));
                    for q in prompts {
                        d = d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_size(px(size::TAG))
                                                .text_color(c(color::TEXT_TERTIARY))
                                                .child("SERVER:"),
                                        )
                                        .child(
                                            div()
                                                .font_family(theme::MONO_FONT)
                                                .text_color(c(color::TEXT_SECONDARY))
                                                .child(q.text.as_str().to_string()),
                                        )
                                        .when(q.echo, |d| {
                                            d.child(
                                                div()
                                                    .text_size(px(size::TAG))
                                                    .text_color(c(color::WARN))
                                                    .child("shown while typing (server's choice)"),
                                            )
                                        }),
                                )
                                .when_some(field_el(&mut fields), |d, f| d.child(f)),
                        );
                    }
                    d.children(self.remember_row(cx))
                        .child(self.buttons(cx))
                        .child(hint(
                            "Enter: send · Tab: next field · Esc: cancel this connection".into(),
                        ))
                }
            },
            Ask::SystemPassword { hop } => frame(prod)
                .child(header("lock", "Password".into(), Some(hop), prod))
                .child(div().text_color(c(color::TEXT_SECONDARY)).child(format!(
                    "Password for {}@{} (system OpenSSH asks for it).",
                    hop.user, hop.host
                )))
                .when_some(note, |d, n| d.child(note_line(&n)))
                .when_some(field_el(&mut fields), |d, f| d.child(f))
                .children(self.remember_row(cx))
                .child(self.buttons(cx))
                .child(hint(if self.remember_offered() {
                    "Enter: sign in · Tab: Remember checkbox, Space ticks it · Esc: type it in the terminal instead".into()
                } else {
                    "Enter: sign in · Esc: type it in the terminal instead".into()
                })),
            Ask::ConfirmRelease { hop, credential } => frame(prod)
                .child(header("key", "Send stored password?".into(), Some(hop), prod))
                .child(div().text_color(c(color::TEXT_SECONDARY)).child(format!(
                    "\"{credential}\" asks for confirmation before each use. Send it to {}@{}:{}?",
                    hop.user, hop.host, hop.port
                )))
                .when_some(note, |d, n| d.child(note_line(&n)))
                .child(self.buttons(cx))
                .child(hint("Enter: send · Esc: type the password instead".into())),
            Ask::ConfirmProxyRelease {
                proxy,
                user,
                credential,
            } => frame(prod)
                .child(header("key", "Sign in to the proxy?".into(), None, prod))
                .child(div().text_color(c(color::TEXT_SECONDARY)).child(format!(
                    "\"{credential}\" asks for confirmation before each use. Send it as {user} to the {proxy} proxy?"
                )))
                .child(
                    div()
                        .text_color(c(color::WARN))
                        .child("Proxy sign-in is not encrypted: anyone on the path to the proxy can read it."),
                )
                .child(self.buttons(cx))
                .child(hint("Enter: send · Esc: cancel this connection".into())),
        };
        Some(body)
    }

    fn hard_stop_view(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let Some(Failure::HostKey { hop, stop }) = &self.failure else {
            return None;
        };
        let (title, lead, rows): (&str, String, Vec<gpui::Div>) = match stop {
            HardStop::Changed {
                expected,
                got,
                line,
            } => (
                "Host key changed: not connecting",
                "This host's key changed. This can mean an attack. Verify with the host owner.".into(),
                vec![
                    kv("Expected", format!("{expected}  (known_hosts line {line})"), color::TEXT),
                    kv("Presented", got.clone(), color::ERROR),
                ],
            ),
            HardStop::Revoked { fingerprint } => (
                "Host key revoked: not connecting",
                "known_hosts marks the key this host presented as @revoked. This can mean an attack. Verify with the host owner.".into(),
                vec![kv("Presented", fingerprint.clone(), color::ERROR)],
            ),
            HardStop::Unverifiable { got, line, reason } => (
                "Host key can't be checked: not connecting",
                format!("known_hosts line {line} pins this host but can't be read ({reason}), so the presented key can't be compared with it. Verify with the host owner."),
                vec![kv("Presented", got.clone(), color::ERROR)],
            ),
            HardStop::Unsupported { fingerprint, reason } => (
                "Host key can't be verified: not connecting",
                format!("{reason}. The built-in engine can't validate this host's key yet; the system ssh may."),
                vec![kv("Presented", fingerprint.clone(), color::ERROR)],
            ),
        };
        Some(
            frame(self.prod)
                .border_color(c(color::ERROR))
                .child(header("status-error", title.into(), Some(hop), self.prod))
                .child(div().text_color(c(color::TEXT)).child(lead))
                .children(rows)
                .child(
                    div()
                        .text_color(c(color::TEXT_SECONDARY))
                        .child("Nothing was sent to this host: no password, no key signature."),
                )
                .child(
                    div().flex().justify_end().pt_1().child(
                        Workspace::button("hk-disconnect", "disconnected", "Disconnect", true)
                            .h(px(26.0))
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(AuthEvent::CloseRequested)),
                            ),
                    ),
                )
                .child(hint("Enter: disconnect and close this tab".into())),
        )
    }

    fn progress_view(&self) -> Option<gpui::Div> {
        if self.active.is_some() || self.connected.is_some() || self.failure.is_some() {
            return None;
        }
        let (hop, step) = self.step.as_ref()?;
        Some(
            div()
                .px_3()
                .py_1()
                .flex()
                .items_center()
                .gap_2()
                .bg(c(color::RAISED))
                .border_1()
                .border_color(c(color::BORDER))
                .rounded(px(6.0))
                .text_size(px(size::UI_SECONDARY))
                .text_color(c(color::TEXT_SECONDARY))
                .child(icon("lock", 12.0, color::TEXT_TERTIARY))
                .child(step_text(hop, step)),
        )
    }

    fn other_failure_view(&self) -> Option<gpui::Div> {
        let Some(Failure::Other { message, category }) = &self.failure else {
            return None;
        };
        if *category == "cancelled" {
            return None;
        }
        Some(
            frame(self.prod)
                .border_color(c(color::WARN))
                .child(header(
                    "status-error",
                    format!("Couldn't connect ({category})"),
                    None,
                    self.prod,
                ))
                .child(
                    div()
                        .font_family(theme::MONO_FONT)
                        .text_color(c(color::TEXT_SECONDARY))
                        .child(message.clone()),
                )
                .child(hint("Enter: close this tab".into())),
        )
    }

    fn banner_view(&self) -> Option<gpui::Div> {
        if self.connected.is_some() {
            return None;
        }
        let b = self.banner.as_ref()?;
        Some(
            div()
                .w_full()
                .max_w(px(540.0))
                .max_h(px(180.0))
                .overflow_hidden()
                .child(unverified_box(
                    b.as_str().lines().map(str::to_string).collect(),
                )),
        )
    }
}

impl AuthPane {
    /// "Remember this password" under the field: a real checkbox (DES-007 §5.7, as in the session editor and the RDP
    /// card), unticked until the user ticks it; or the reason it isn't offered for this hop.
    fn remember_row(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let a = self.active.as_ref()?;
        match &a.card.remember {
            RememberOffer::None => None,
            RememberOffer::Unavailable(why) => Some(hint(why.clone()).into_any_element()),
            RememberOffer::Offered { label, store } => {
                let on = a.remember;
                let text = format!(
                    "Remember this password in the {store} as \u{201c}{label}\u{201d} (stored only after a successful sign-in)"
                );
                let prod = self.prod;
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            crate::workspace::focusable(div().id("auth-remember"))
                                .track_focus(&self.remember_focus)
                                .role(Role::CheckBox)
                                .aria_label(text.clone())
                                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_h(px(24.0))
                                .px_1()
                                .rounded(px(size::R_SM))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, ev: &ClickEvent, _, cx| {
                                    // Enter belongs to the card (it signs in); Space and clicks toggle.
                                    if let ClickEvent::Keyboard(k) = ev
                                        && k.button == KeyboardButton::Enter
                                    {
                                        return;
                                    }
                                    this.toggle_remember(cx);
                                }))
                                .child(
                                    div()
                                        .size(px(16.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(size::R_SM))
                                        .when(!on, |d| {
                                            d.bg(c(color::APP))
                                                .border_1()
                                                .border_color(c(color::CONTROL_BORDER))
                                        })
                                        .when(on, |d| {
                                            d.bg(c(color::ACCENT_FILL)).child(icon(
                                                "check",
                                                12.0,
                                                color::ON_ACCENT,
                                            ))
                                        }),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_size(px(size::UI_SECONDARY))
                                        .text_color(c(color::TEXT))
                                        .child(text),
                                ),
                        )
                        .when(on, |d| {
                            d.child(hint(if prod {
                                "PROD: the password is kept for this host only and never sent to another one.".into()
                            } else {
                                "Kept for this host only, never in the sessions file. If the sign-in fails, nothing is stored.".into()
                            }))
                        })
                        .into_any_element(),
                )
            }
        }
    }
}

fn note_line(n: &str) -> gpui::Div {
    div()
        .flex()
        .gap_1()
        .items_start()
        .text_size(px(size::UI_SECONDARY))
        .text_color(c(color::WARN))
        .child(icon("info", 12.0, color::WARN))
        .child(n.to_string())
}

impl Render for AuthPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = self
            .card_view(cx)
            .or_else(|| self.hard_stop_view(cx))
            .or_else(|| self.other_failure_view());
        let progress = self.progress_view();
        let banner = if card.is_some() || progress.is_some() {
            self.banner_view()
        } else {
            None
        };
        div()
            .id("auth-pane")
            .absolute()
            .top(px(10.0))
            .left(px(12.0))
            .right(px(12.0))
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .when_some(progress, |d, p| d.child(p))
            .when_some(card, |d, card| {
                d.child(
                    div()
                        .w_full()
                        .flex()
                        .justify_center()
                        .track_focus(&self.focus)
                        .key_context("AuthCard")
                        .on_key_down(cx.listener(Self::key_down))
                        // Clicks on a card never reach the terminal (no selection, no focus change underneath).
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(card),
                )
            })
            .when_some(banner, |d, b| d.child(b))
    }
}

#[cfg(test)]
mod tests {
    /// RC1 S7.04: every button of every card is a Tab stop, and Enter / Space on a focused button are left to that
    /// button (nothing else acts on them). `button_count` must match what `buttons` draws.
    #[test]
    fn every_card_button_is_a_tab_stop_and_enter_on_it_presses_only_it() {
        let src = include_str!("auth_card.rs");
        let code = src.split("#[cfg(test)]\nmod tests").next().unwrap_or(src);
        let buttons = code
            .split("fn buttons(&self")
            .nth(1)
            .and_then(|b| b.split("\n    fn ").next())
            .expect("fn buttons");
        // Host key 3, passphrase 3, password 2, system password 2, confirm release 2, proxy release 2.
        assert_eq!(buttons.matches("btn(\"").count(), 3 + 3 + 2 + 2 + 2 + 2);
        assert!(buttons.contains(".track_focus(&focus["));
        assert!(code.contains("v.extend(\n            self.button_focus"));
        assert!(code.contains("\"enter\" | \"space\" if on_button => return,"));
        // PROD host key: Enter on the card itself trusts nothing (no default button, UI_SPEC §5).
        assert!(code.contains("PromptKind::HostKey { .. } => return,"));
    }

    /// VAULT_R1 §5: the card's checkbox starts unticked (PROD included) and only a password or keyboard-interactive
    /// answer can carry "remember"; a passphrase or host key never does.
    #[test]
    fn remember_starts_unticked_and_only_password_answers_carry_it() {
        const { assert!(!myxterm_vault::remember::DEFAULT_TICKED) };
        let src = include_str!("auth_card.rs");
        let code = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(code.contains(".unwrap_or(myxterm_vault::remember::DEFAULT_TICKED)"));
        assert!(code.contains("let remember = self.choices.start(card_hop(&card));"));
        assert_eq!(
            code.matches("answer(Answer::").count(),
            3,
            "password (built-in and system OpenSSH) + kbd only"
        );
        assert!(code.contains("Some(f) => answer(Answer::Secret(f.take(cx))),"));
        assert!(code.contains("answer(Answer::Responses(answers))"));
        // The checkbox is real: a Tab stop exposed as a checkbox with its state.
        assert!(code.contains(".role(Role::CheckBox)") && code.contains(".aria_toggled("));
    }

    fn hop(host: &str) -> myxterm_ssh::HopLabel {
        myxterm_ssh::HopLabel {
            index: 0,
            count: 1,
            host: host.into(),
            port: 22,
            user: "ops".into(),
        }
    }

    /// BUG-020 (RC1 S6.03): tick Remember, mistype, the card comes again for the same hop: it is still ticked, so
    /// the right password is remembered. A first card, another hop and "no hop" start unticked.
    #[test]
    fn a_card_that_comes_again_after_a_refused_password_keeps_the_tick() {
        let mut c = super::RememberChoices::default();
        let db = hop("db1.lab.example");
        assert!(!c.start(Some(&db)), "never ticked by default");
        c.record(Some(&db), true);
        assert!(c.start(Some(&db)), "the retry card keeps the user's tick");
        assert!(
            !c.start(Some(&hop("jump.lab.example"))),
            "another hop starts unticked"
        );
        assert!(!c.start(None));
        c.record(Some(&db), false);
        assert!(!c.start(Some(&db)), "unticking is kept too");
    }
}
