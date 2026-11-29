//! Run on N hosts tab (AUTO-002, S5: a tool tab, never a modal, so terminals stay usable and a hung host can't block
//! the app). The rules live in `myxterm-runon`; this view maps clicks and keys to its calls and draws the state.
//!
//! Keyboard (B4): no run button is focused by default (the command field is); Enter and Space on a focused run button
//! do nothing; the run chord (⌘↩ / Ctrl+Enter) advances once per physical press (auto-repeat ignored); Esc never
//! cancels a run. A finished stage never moves focus.

use crate::assets::icon;
use crate::run_on::{self, AuthEnv};
use crate::text_input::TextInput;
use crate::theme::{self, c, color, size};
use crate::workspace::{ButtonKind, Workspace, env_plate, focusable, keycap, plate};
use futures::StreamExt;
use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, Task,
    Window, div, prelude::*, px,
};
use myxterm_runon::results::{self, GroupKind};
use myxterm_runon::{
    Activation, AuditLog, Blocker, Env, ExecSettings, Flow, Knowledge, RunEvent, RunPlan,
    StageHandle, StageKind, Step,
};
use myxterm_sessions::{Entry, Kind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Saved and imported sessions, read fresh at every advance (the plan is compared against them, B1).
pub type SessionSource = Rc<dyn Fn(&App) -> Vec<Entry>>;
/// The session-log folder (where the audit record goes).
pub type LogRoot = Rc<dyn Fn(&App) -> Result<PathBuf, String>>;

/// Rows of the host picker shown at most (refine the filter for more).
const PICKER_ROWS: usize = 60;

fn activation(ev: &ClickEvent) -> Activation {
    match ev {
        ClickEvent::Keyboard(k) if k.button == gpui::KeyboardButton::Space => Activation::Space,
        e if e.is_keyboard() => Activation::Enter,
        _ => Activation::Pointer,
    }
}

pub struct RunOnView {
    flow: Flow,
    selected: Vec<String>,
    sessions: SessionSource,
    log_root: LogRoot,
    command: Entity<TextInput>,
    filter: Entity<TextInput>,
    concurrency: Entity<TextInput>,
    timeout: Entity<TextInput>,
    typed: Entity<TextInput>,
    known_hosts: Vec<PathBuf>,
    audit: Option<AuditLog>,
    audit_error: Option<String>,
    error: Option<String>,
    info: Option<String>,
    stage: Option<StageHandle>,
    cancel_requested: bool,
    /// The row whose full output is shown.
    open_row: Option<usize>,
    _events: Option<Task<()>>,
    _dwell: Option<Task<()>>,
    focus: FocusHandle,
}

impl Focusable for RunOnView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        // The command field, never a run button (B4 b).
        self.command.focus_handle(cx)
    }
}

impl RunOnView {
    pub fn new(
        selected: Vec<String>,
        sessions: SessionSource,
        log_root: LogRoot,
        cx: &mut Context<Self>,
    ) -> RunOnView {
        let field = |placeholder: &str, value: &str, max: usize, cx: &mut Context<Self>| {
            let (p, v) = (placeholder.to_string(), value.to_string());
            cx.new(move |cx| {
                TextInput::new(&p, &v, cx)
                    .mono()
                    .first_line_paste()
                    .max_len(max)
            })
        };
        RunOnView {
            flow: Flow::new(),
            selected,
            sessions,
            log_root,
            command: field(
                "command, e.g. uptime",
                "",
                myxterm_runon::command::MAX_COMMAND_BYTES,
                cx,
            ),
            filter: cx.new(|cx| {
                TextInput::new("Filter SSH sessions to add", "", cx)
                    .first_line_paste()
                    .max_len(128)
            }),
            concurrency: field("5", "5", 2, cx),
            timeout: field("60", "60", 4, cx),
            typed: field("PROD count", "", 6, cx),
            known_hosts: Vec::new(),
            audit: None,
            audit_error: None,
            error: None,
            info: None,
            stage: None,
            cancel_requested: false,
            open_row: None,
            _events: None,
            _dwell: None,
            focus: cx.focus_handle(),
        }
    }

    /// Adds sessions to the selection (from the sidebar or a folder). Only while composing; never runs anything.
    pub fn add_selection(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        if !matches!(self.flow.step(), Step::Compose | Step::Done(_)) {
            return;
        }
        for id in ids {
            if !self.selected.contains(&id) {
                self.selected.push(id);
            }
        }
        cx.notify();
    }

    pub fn is_running(&self) -> bool {
        self.flow.is_running()
    }

    fn stale(&self, cx: &App) -> usize {
        let Some(plan) = self.flow.plan() else {
            return 0;
        };
        let (fresh, _) = run_on::resolve_all(
            &plan.session_ids(),
            &(self.sessions)(cx),
            &AuthEnv::detect(),
        );
        plan.changed_since(&fresh)
    }

    fn options(&self, cx: &App) -> Result<myxterm_runon::Options, String> {
        let num = |e: &Entity<TextInput>| e.read(cx).text().trim().parse::<u64>();
        let conc = num(&self.concurrency)
            .ok()
            .filter(|n| (1..=myxterm_runon::flow::MAX_CONCURRENCY as u64).contains(n))
            .ok_or("Hosts at a time: 1 to 20.")?;
        let secs = num(&self.timeout)
            .ok()
            .filter(|n| (1..=3600).contains(n))
            .ok_or("Time limit per host: 1 to 3600 seconds.")?;
        let mut o = self.flow.options;
        o.concurrency = conc as usize;
        o.timeout = Duration::from_secs(secs);
        Ok(o.bounded())
    }

    // ---- advances -------------------------------------------------------------------------------------------------

    fn advance(&mut self, how: Activation, override_failure: bool, cx: &mut Context<Self>) {
        self.error = None;
        match self.flow.step().clone() {
            Step::Compose | Step::Done(_) => self.preview(how, cx),
            Step::Preview => self.start(how, cx),
            Step::Review { .. } => self.continue_run(how, override_failure, cx),
            Step::Running { .. } => {}
        }
        cx.notify();
    }

    fn preview(&mut self, how: Activation, cx: &mut Context<Self>) {
        if !how.is_deliberate() {
            return;
        }
        let cmd = self.command.read(cx).text();
        if let Some(why) = myxterm_runon::check_command(&cmd).refused {
            self.error = Some(why.into());
            return;
        }
        if self.selected.is_empty() {
            self.error = Some("Add at least one SSH session.".into());
            return;
        }
        let options = match self.options(cx) {
            Ok(o) => o,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let (cands, kh) =
            run_on::resolve_all(&self.selected, &(self.sessions)(cx), &AuthEnv::detect());
        if cands.is_empty() {
            self.error = Some("None of the selected sessions exist any more.".into());
            return;
        }
        self.known_hosts = kh.unwrap_or_default();
        let plan = RunPlan::build(run_on::new_run_id(), cmd, cands);
        self.flow.options = options;
        // The audit folder must be usable before a run with PROD hosts can start (B9).
        let probe = (self.log_root)(cx).and_then(|root| {
            let dir = root.join(myxterm_runon::audit::AUDIT_DIR);
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))
        });
        self.audit_error = probe
            .err()
            .map(|e| format!("The audit record can't be written ({e})."));
        self.flow.set_audit_ok(self.audit_error.is_none());
        self.audit = None;
        self.open_row = None;
        self.typed.update(cx, |t, cx| t.set_text("", cx));
        if let Err(b) = self.flow.preview(plan, how) {
            self.error = Some(b.text());
        }
    }

    fn start(&mut self, how: Activation, cx: &mut Context<Self>) {
        if !how.is_deliberate() {
            return;
        }
        let stale = self.stale(cx);
        self.flow.set_typed_count(&self.typed.read(cx).text());
        if let Some(b) = self.flow.start_blocker(stale) {
            if let Blocker::PlanChanged(_) = b {
                let _ = self.flow.start(how, stale);
            }
            self.error = Some(b.text());
            return;
        }
        // B9: the start record is written and synced before anything is sent.
        let Some(plan) = self.flow.plan().cloned() else {
            return;
        };
        let stages = self.flow.planned_stages();
        let written = (self.log_root)(cx)
            .map_err(std::io::Error::other)
            .and_then(|root| {
                let mut log = AuditLog::create(&root, &plan)?;
                log.start(
                    &plan,
                    &stages,
                    &self.flow.options,
                    |id| self.flow.included(id),
                    &run_on::origin(),
                )?;
                Ok(log)
            });
        match written {
            Ok(log) => {
                self.audit = Some(log);
                self.audit_error = None;
                self.flow.set_audit_ok(true);
            }
            Err(e) => {
                self.audit_error = Some(format!("The audit record couldn't be written: {e}."));
                self.flow.set_audit_ok(false);
            }
        }
        match self.flow.start(how, stale) {
            Ok(ids) => self.launch(0, ids, cx),
            Err(b) => self.error = Some(b.text()),
        }
    }

    fn continue_run(&mut self, how: Activation, override_failure: bool, cx: &mut Context<Self>) {
        if !how.is_deliberate() {
            return;
        }
        let stale = self.stale(cx);
        match self
            .flow
            .continue_run(how, Instant::now(), stale, override_failure)
        {
            Ok(ids) => {
                let Step::Running { stage } = self.flow.step().clone() else {
                    return;
                };
                self.launch(stage, ids, cx);
            }
            Err(b) => {
                if matches!(self.flow.step(), Step::Done(_)) {
                    self.write_end();
                }
                self.error = Some(b.text());
            }
        }
    }

    fn launch(&mut self, stage: usize, ids: Vec<usize>, cx: &mut Context<Self>) {
        if let (Some(log), Some(s)) = (self.audit.as_mut(), self.flow.stages().get(stage))
            && let Err(e) = log.stage(stage, s)
        {
            self.audit_error = Some(format!("The audit record couldn't be written: {e}."));
            self.flow.set_audit_ok(false);
        }
        let Some(plan) = self.flow.plan() else { return };
        let targets: Vec<_> = ids
            .iter()
            .filter_map(|i| plan.targets.get(*i).cloned())
            .collect();
        let command: Arc<str> = Arc::from(plan.command.as_str());
        let mut settings = ExecSettings::new(self.known_hosts.clone());
        settings.concurrency = self.flow.options.concurrency;
        settings.exec_timeout = self.flow.options.timeout;
        let rt = match myxterm_sshterm::runtime() {
            Ok(rt) => rt,
            Err(e) => {
                self.error = Some(format!("Couldn't start the SSH engine: {e}"));
                return;
            }
        };
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<RunEvent>();
        self.cancel_requested = false;
        self.stage = Some(myxterm_runon::run_stage(
            rt.handle(),
            targets,
            command,
            settings,
            Arc::new(run_on::RunSecrets),
            self.flow.tracker(),
            move |e| {
                let _ = tx.unbounded_send(e);
            },
        ));
        self._events = Some(cx.spawn(async move |this, cx| {
            while let Some(e) = rx.next().await {
                if this.update(cx, |v, cx| v.on_event(e, cx)).is_err() {
                    break;
                }
            }
        }));
    }

    fn on_event(&mut self, e: RunEvent, cx: &mut Context<Self>) {
        match e {
            RunEvent::Host { target, result } => {
                if let (Some(log), Some(t)) = (
                    self.audit.as_mut(),
                    self.flow.plan().and_then(|p| p.targets.get(target)),
                ) && let Err(err) = log.host(t, &result)
                {
                    self.audit_error =
                        Some(format!("The audit record couldn't be written: {err}."));
                    self.flow.set_audit_ok(false);
                }
                self.flow.update_host(target, result);
            }
            RunEvent::StageDone { cancelled } => {
                self.stage = None;
                self.flow
                    .stage_done(Instant::now(), cancelled || self.cancel_requested);
                match self.flow.step() {
                    Step::Done(_) => self.write_end(),
                    Step::Review { .. } => {
                        // One timer to re-draw when Continue becomes possible (no polling).
                        self._dwell = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(myxterm_runon::flow::DWELL)
                                .await;
                            let _ = this.update(cx, |_, cx| cx.notify());
                        }));
                    }
                    _ => {}
                }
            }
        }
        cx.notify();
    }

    fn write_end(&mut self) {
        let (reason, summary) = match (self.flow.step(), self.flow.plan()) {
            (Step::Done(r), Some(p)) => (r.text(), results::summary(p, self.flow.results())),
            _ => return,
        };
        if let Some(mut log) = self.audit.take()
            && let Err(e) = log.end(&reason, &summary)
        {
            self.audit_error = Some(format!("The audit end record couldn't be written: {e}."));
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        match self.flow.step() {
            Step::Running { .. } => {
                self.cancel_requested = true;
                if let Some(s) = &self.stage {
                    s.cancel();
                }
            }
            Step::Review { .. } => {
                self.flow.end_here();
                self.write_end();
            }
            _ => {}
        }
        cx.notify();
    }

    fn back_to_compose(&mut self, cx: &mut Context<Self>) {
        if self.flow.edit().is_ok() {
            self.audit = None;
            self.open_row = None;
        }
        cx.notify();
    }

    fn export(&mut self, json: bool, cx: &mut Context<Self>) {
        let Some(plan) = self.flow.plan() else { return };
        let body = if json {
            results::to_json(plan, self.flow.results())
        } else {
            results::to_tsv(plan, self.flow.results())
        };
        let name = format!("run-{}.{}", plan.run_id, if json { "json" } else { "tsv" });
        let dir = crate::platform::home_dir().unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            let msg = match write_private(&path, body.as_bytes()) {
                Ok(()) => Ok(format!("Saved to {}", path.display())),
                Err(e) => Err(format!("Couldn't save {}: {e}", path.display())),
            };
            let _ = this.update(cx, |v, cx| {
                match msg {
                    Ok(m) => v.info = Some(m),
                    Err(m) => v.error = Some(m),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let chord = if cfg!(target_os = "macos") {
            k.modifiers.platform && !k.modifiers.control
        } else {
            k.modifiers.control && !k.modifiers.platform
        };
        match k.key.as_str() {
            "enter" if chord && !k.modifiers.alt && !k.modifiers.shift => {
                // One advance per physical press: an auto-repeated chord is ignored (B4 a).
                self.advance(Activation::Chord { repeat: ev.is_held }, false, cx);
                cx.stop_propagation();
            }
            "tab" if !chord && !k.modifiers.alt => {
                if k.modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                cx.stop_propagation();
            }
            // Esc never cancels a run or discards results (B8).
            _ => {}
        }
    }

    // ---- drawing --------------------------------------------------------------------------------------------------

    fn section(title: impl Into<String>) -> gpui::Div {
        div()
            .p_4()
            .rounded(px(size::R_LG))
            .bg(c(color::SURFACE))
            .border_1()
            .border_color(c(color::BORDER))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(color::TEXT))
                    .child(title.into()),
            )
    }

    fn caption(text: impl Into<String>) -> gpui::Div {
        div()
            .text_size(px(size::UI_SECONDARY))
            .text_color(c(color::TEXT_TERTIARY))
            .child(text.into())
    }

    fn checkbox(
        id: impl Into<gpui::ElementId>,
        on: bool,
        label: impl Into<String>,
    ) -> gpui::Stateful<gpui::Div> {
        focusable(div().id(id))
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .child(
                div()
                    .size(px(16.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(c(if on {
                        color::ACCENT
                    } else {
                        color::CONTROL_BORDER
                    }))
                    .when(on, |d| {
                        d.bg(c(color::ACCENT))
                            .child(icon("check", 12.0, color::ON_FILL))
                    }),
            )
            .child(label.into())
    }

    fn env_tag(env: &Env) -> gpui::Div {
        match env {
            Env::Prod => env_plate("prod", true),
            Env::Other(t) => env_plate(t, true),
            Env::Unset => plate("ENV NOT SET".into(), color::PROD, false),
        }
    }

    fn compose(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let sessions = (self.sessions)(cx);
        let by_id = |id: &str| sessions.iter().find(|e| e.id == id);
        let mut chosen = div().flex().flex_col().gap_1();
        for id in &self.selected {
            let Some(e) = by_id(id) else { continue };
            let rid = id.clone();
            chosen = chosen.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_h(px(24.0))
                    .child(Self::env_tag(&Env::from_tag(e.environment.as_deref())))
                    .child(div().flex_1().min_w_0().truncate().child(e.name.clone()))
                    .child(Self::caption(e.label()))
                    .child(
                        ghost(
                            gpui::ElementId::Name(format!("ro-unsel-{rid}").into()),
                            "Remove",
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected.retain(|s| *s != rid);
                            cx.notify();
                        })),
                    ),
            );
        }
        let q = self.filter.read(cx).text();
        let mut picker = div().flex().flex_col().gap(px(2.0));
        let mut shown = 0;
        let mut more = 0;
        for e in sessions
            .iter()
            .filter(|e| e.kind == Kind::Ssh && !self.selected.contains(&e.id) && e.matches(&q))
        {
            if shown >= PICKER_ROWS {
                more += 1;
                continue;
            }
            shown += 1;
            let id = e.id.clone();
            picker = picker.child(
                focusable(div().id(gpui::ElementId::Name(format!("ro-pick-{id}").into())))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .min_h(px(24.0))
                    .rounded(px(size::R_MD))
                    .cursor_pointer()
                    .hover(|s| s.bg(c(color::HOVER)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.selected.contains(&id) {
                            this.selected.push(id.clone());
                        }
                        cx.notify();
                    }))
                    .child(icon("plus", 12.0, color::TEXT_TERTIARY))
                    .child(div().flex_1().min_w_0().truncate().child(e.name.clone()))
                    .when_some(
                        crate::workspace::env_marker(e.environment.as_deref()),
                        |d, m| d.child(m),
                    )
                    .child(Self::caption(e.label())),
            );
        }
        if more > 0 {
            picker = picker.child(Self::caption(format!("{more} more: refine the filter")));
        }
        let o = self.flow.options;
        let stop_first = o.stop.first_failure;
        let withhold = o.withhold_command;
        let skip = o.skip_canary;
        Self::section(format!("Hosts ({} selected)", self.selected.len()))
            .child(if self.selected.is_empty() {
                Self::caption("Select SSH sessions in the sidebar (⌘/Ctrl-click, Shift-click, a folder), or add them below.")
                    .into_any_element()
            } else {
                chosen.into_any_element()
            })
            .child(self.filter.clone())
            .child(picker)
            .child(div().h(px(8.0)))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Command"))
            .child(self.command.clone())
            .child(Self::caption(
                "Runs once per host as an SSH exec request in the account's login shell, without a terminal: no \
                 rc files, a minimal PATH, nothing can prompt, sudo with requiretty fails. The command text is \
                 written to the local audit record unless you tick the box below.",
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child("Hosts at a time")
                    .child(div().w(px(48.0)).child(self.concurrency.clone()))
                    .child("Time limit per host (s)")
                    .child(div().w(px(64.0)).child(self.timeout.clone())),
            )
            .child(Self::checkbox("ro-stop", stop_first, "Stop after the first failure").on_click(cx.listener(
                |this, _, _, cx| {
                    this.flow.options.stop.first_failure = !this.flow.options.stop.first_failure;
                    cx.notify();
                },
            )))
            .child(Self::caption("Always stops after 3 sign-in failures in a row, so a wrong key can't lock accounts."))
            .child(Self::checkbox("ro-withhold", withhold, "Don't record the command text in the audit record (this run)")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.flow.options.withhold_command = !this.flow.options.withhold_command;
                    cx.notify();
                })))
            .child(Self::checkbox("ro-skip", skip, "Skip the canary (only when every host is tagged non-PROD)")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.flow.options.skip_canary = !this.flow.options.skip_canary;
                    cx.notify();
                })))
            .into_any_element()
    }

    fn preview_view(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(plan) = self.flow.plan() else {
            return div().into_any_element();
        };
        let check = myxterm_runon::check_command(&plan.command);
        let mut notes = Vec::new();
        if check.trailing_newline {
            notes.push("ends with a newline".to_string());
        }
        if check.hidden > 0 {
            notes.push(format!(
                "{} hidden or control characters (shown as ⟨…⟩)",
                check.hidden
            ));
        }
        if check.non_ascii > 0 {
            notes.push(format!(
                "{} non-ASCII characters (look-alikes shown as ⟨U+…⟩)",
                check.non_ascii
            ));
        }
        let prod = plan.prod_count();
        let users: std::collections::BTreeSet<&str> = plan
            .targets
            .iter()
            .map(|t| t.endpoint.user.as_str())
            .collect();
        let mut header = format!(
            "{} targets ({prod} PROD or environment not set), {} excluded · users: {}",
            plan.targets.len(),
            plan.excluded.len(),
            users.iter().copied().collect::<Vec<_>>().join(", ")
        );
        if users.contains("root") {
            header.push_str(" · runs as root on some hosts");
        }
        let stages = self.flow.planned_stages();
        let stage_text: Vec<String> = stages
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let what = match s.kind {
                    StageKind::Canary => "canary",
                    StageKind::Rest => "the rest",
                    StageKind::ProdCanary => "PROD canary",
                    StageKind::ProdRest => "the rest of PROD",
                };
                let names = if s.targets.len() == 1 {
                    plan.targets[s.targets[0]].name.clone()
                } else {
                    format!("{} hosts", s.targets.len())
                };
                format!("{}. {what}: {names}", i + 1)
            })
            .collect();
        let ticks = self.flow.uses_ticks();
        let canary = self.flow.canary();
        let prod_canary = self.flow.prod_canary();
        let mut rows = div().flex().flex_col().gap_1();
        for t in &plan.targets {
            let id = t.id;
            let is_prod = t.env.counts_as_prod();
            let included = self.flow.included(id);
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .min_h(px(28.0))
                .when(!included, |d| d.opacity(0.6));
            if is_prod && ticks {
                row = row.child(
                    Self::checkbox(("ro-tick", id), self.flow.is_ticked(id), "").on_click(
                        cx.listener(move |this, ev: &ClickEvent, _, cx| {
                            if let Err(b) = this.flow.toggle_tick(id, activation(ev)) {
                                this.error = Some(b.text());
                            }
                            cx.notify();
                        }),
                    ),
                );
            }
            row = row
                .child(Self::env_tag(&t.env))
                .child(
                    div()
                        .w(px(150.0))
                        .flex_none()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(t.name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_family(theme::MONO_FONT)
                                .truncate()
                                .child(t.endpoint.display()),
                        )
                        .child(Self::caption({
                            let mut s = t.auth.describe();
                            if !t.jumps.is_empty() {
                                s = format!("via {} · {s}", t.route());
                            }
                            if !t.also.is_empty() {
                                s.push_str(&format!(" · also selected as {}", t.also.join(", ")));
                            }
                            s
                        })),
                );
            let canary_label = if Some(id) == canary && !is_prod {
                Some("canary")
            } else if Some(id) == prod_canary {
                Some("PROD canary")
            } else {
                None
            };
            row = match canary_label {
                Some(l) => row.child(plate(l.to_uppercase(), color::ACCENT, false)),
                None if (!is_prod || included) => row.child(
                    ghost(
                        ("ro-canary", id),
                        if is_prod {
                            "Make PROD canary"
                        } else {
                            "Make canary"
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let r = if is_prod {
                            this.flow.set_prod_canary(id)
                        } else {
                            this.flow.set_canary(id)
                        };
                        if let Err(b) = r {
                            this.error = Some(b.text());
                        }
                        cx.notify();
                    })),
                ),
                None => row,
            };
            row = row.child(ghost(("ro-remove", id), "Remove").on_click(cx.listener(
                move |this, _, _, cx| {
                    let _ = this.flow.remove_target(id);
                    cx.notify();
                },
            )));
            rows = rows.child(row);
        }
        for e in &plan.excluded {
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_h(px(24.0))
                    .opacity(0.7)
                    .child(icon("minus", 14.0, color::TEXT_TERTIARY))
                    .child(Self::env_tag(&e.env))
                    .child(
                        div()
                            .w(px(150.0))
                            .flex_none()
                            .truncate()
                            .child(e.name.clone()),
                    )
                    .child(Self::caption(format!(
                        "excluded: {}{}",
                        e.reason.reason(),
                        e.endpoint
                            .as_ref()
                            .map(|p| format!(" ({})", p.display()))
                            .unwrap_or_default()
                    ))),
            );
        }
        let mut s = Self::section("Preview")
            .child(Self::caption(header))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Exact command"),
            )
            .child(
                div()
                    .p_2()
                    .rounded(px(size::R_MD))
                    .bg(c(color::TERMINAL))
                    .border_1()
                    .border_color(c(color::SEPARATOR))
                    .font_family(theme::MONO_FONT)
                    .child(myxterm_runon::command::visible_command(&plan.command)),
            )
            .when(!notes.is_empty(), |d| {
                d.child(
                    div()
                        .text_color(c(color::WARN))
                        .child(format!("Check the command: {}.", notes.join("; "))),
                )
            })
            .child(Self::caption(format!("Order: {}", stage_text.join(" → "))));
        if prod > 0 && ticks {
            s = s.child(Self::caption(
                "Tick each PROD host (or host without an environment) to include it; unticked ones don't run.",
            ));
        } else if prod > 0 {
            s = s.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(format!(
                        "Type the number of PROD hosts ({prod}) to include them:"
                    ))
                    .child(div().w(px(80.0)).child(self.typed.clone())),
            );
        }
        if let Some(a) = &self.audit_error {
            s = s.child(div().text_color(c(color::ERROR)).child(a.clone()));
        }
        s.child(rows).into_any_element()
    }

    fn result_row(&self, id: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(plan) = self.flow.plan() else {
            return div().into_any_element();
        };
        let t = &plan.targets[id];
        let r = &self.flow.results()[id];
        let (glyph, col) = match r.state.knowledge() {
            _ if r.state.is_ok() => ("status-ok", color::OK),
            Knowledge::Finished => ("status-error", color::ERROR),
            Knowledge::SentOutcomeUnknown => ("warning", color::WARN),
            Knowledge::InProgress => ("clock", color::TEXT_TERTIARY),
            Knowledge::NeverStarted if r.state.is_failure() => ("status-error", color::ERROR),
            Knowledge::NeverStarted => ("minus", color::TEXT_TERTIARY),
        };
        let open = self.open_row == Some(id);
        let mut d = focusable(div().id(("ro-row", id)))
            .flex()
            .flex_col()
            .px_2()
            .py_1()
            .rounded(px(size::R_MD))
            .cursor_pointer()
            .hover(|s| s.bg(c(color::HOVER)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_row = if this.open_row == Some(id) {
                    None
                } else {
                    Some(id)
                };
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon(glyph, 14.0, col))
                    // State is a glyph plus a word, never colour alone (S6).
                    .child(
                        div()
                            .w(px(150.0))
                            .flex_none()
                            .text_color(c(col))
                            .child(r.state.word()),
                    )
                    .child(Self::env_tag(&t.env))
                    .child(
                        div()
                            .w(px(140.0))
                            .flex_none()
                            .truncate()
                            .child(t.name.clone()),
                    )
                    .child(
                        div()
                            .w(px(180.0))
                            .flex_none()
                            .truncate()
                            .font_family(theme::MONO_FONT)
                            .child(t.endpoint.display()),
                    )
                    .child(
                        div().w(px(56.0)).flex_none().child(
                            r.state
                                .exit()
                                .map(|e| format!("exit {e}"))
                                .unwrap_or_default(),
                        ),
                    )
                    .child(
                        div()
                            .w(px(56.0))
                            .flex_none()
                            .text_color(c(color::TEXT_TERTIARY))
                            .child(
                                r.duration
                                    .map(|d| format!("{:.1} s", d.as_secs_f32()))
                                    .unwrap_or_default(),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(theme::MONO_FONT)
                            .text_color(c(color::TEXT_SECONDARY))
                            .child(results::first_line(r)),
                    ),
            );
        if open {
            let mut detail = div().pl(px(22.0)).pt_1().flex().flex_col().gap_1();
            if let Some(x) = r.state.detail() {
                detail = detail.child(Self::caption(x));
            }
            detail = detail.child(Self::caption(format!(
                "connected to {} · host key {}",
                r.connected_ip.as_deref().unwrap_or("–"),
                r.host_key.as_deref().unwrap_or("–")
            )));
            for (label, o) in [("stdout", &r.stdout), ("stderr", &r.stderr)] {
                if o.is_empty() {
                    continue;
                }
                detail = detail.child(Self::caption(label)).child(
                    div()
                        .p_2()
                        .rounded(px(size::R_MD))
                        .bg(c(color::TERMINAL))
                        .font_family(theme::MONO_FONT)
                        .text_size(px(size::UI_SECONDARY))
                        // Remote output is untrusted: escapes are shown, never interpreted (B7).
                        .child(results::visible(&o.text())),
                );
            }
            d = d.child(detail);
        }
        d.into_any_element()
    }

    fn results_view(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(plan) = self.flow.plan() else {
            return div().into_any_element();
        };
        let summary = results::summary(plan, self.flow.results());
        let mut s =
            Self::section("Results").child(div().font_weight(FontWeight::MEDIUM).child(summary));
        if let Some(a) = &self.audit_error {
            s = s.child(div().text_color(c(color::ERROR)).child(a.clone()));
        }
        if let Some(r) = self.flow.stopped() {
            s = s.child(div().text_color(c(color::WARN)).child(format!(
                "{}. Hosts already running finished; the rest were not started.",
                capitalize(&r.text())
            )));
        }
        if self
            .flow
            .results()
            .iter()
            .any(|r| r.state.knowledge() == Knowledge::SentOutcomeUnknown)
        {
            s = s.child(Self::caption(
                "\"Outcome unknown\": the command was sent but the result never came back. Closing the channel \
                 usually doesn't stop the remote process; check those hosts.",
            ));
        }
        if self.flow.is_running() {
            // Stable order while running (S6): plan order, no regrouping under the cursor.
            for id in 0..plan.targets.len() {
                s = s.child(self.result_row(id, cx));
            }
        } else {
            let canary = self
                .flow
                .stages()
                .first()
                .filter(|st| st.kind.is_canary())
                .map(|st| st.targets[0]);
            for g in results::group(self.flow.results(), canary) {
                let col = match g.kind {
                    GroupKind::Unknown => color::WARN,
                    _ => color::TEXT,
                };
                s = s.child(
                    div()
                        .pt_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(col))
                        .child(g.header())
                        .when(g.has_canary, |d| {
                            d.child(plate("CANARY".into(), color::ACCENT, false))
                        }),
                );
                for id in &g.members {
                    s = s.child(self.result_row(*id, cx));
                }
            }
        }
        s.into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let step = self.flow.step().clone();
        let now = Instant::now();
        let stale = 0; // checked again on press
        let blocker = match &step {
            Step::Preview => self.flow.start_blocker(stale),
            Step::Review { .. } => self.flow.continue_blocker(now, stale, false),
            _ => None,
        };
        let label = self.flow.advance_label();
        let mut bar = div().flex().flex_wrap().items_center().gap_3().pt_1();
        bar = bar.child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(size::CAPTION))
                .text_color(c(color::TEXT_TERTIARY))
                .child(keycap(if cfg!(target_os = "macos") {
                    "⌘↩"
                } else {
                    "Ctrl+↩"
                }))
                .child(" next step (Enter alone never runs anything)"),
        );
        if let Some(i) = &self.info {
            bar = bar.child(Self::caption(i.clone()));
        }
        match step {
            Step::Running { .. } => {
                bar = bar.child(
                    Workspace::button_kind("ro-cancel", "close", "Cancel run", ButtonKind::Danger)
                        .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                );
            }
            Step::Preview | Step::Review { .. } => {
                bar = bar.child(
                    Workspace::button_kind(
                        "ro-back",
                        "",
                        if matches!(step, Step::Preview) {
                            "Edit"
                        } else {
                            "End run here"
                        },
                        ButtonKind::Secondary,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if matches!(this.flow.step(), Step::Preview) {
                            this.back_to_compose(cx);
                        } else {
                            this.cancel(cx);
                        }
                    })),
                );
                if matches!(step, Step::Review { .. })
                    && blocker == Some(Blocker::StageFailed)
                    && self
                        .flow
                        .continue_blocker(now + myxterm_runon::flow::DWELL, 0, true)
                        .is_none()
                {
                    bar = bar.child(
                        Workspace::button_kind(
                            "ro-override",
                            "",
                            "Continue although the canary failed",
                            ButtonKind::Danger,
                        )
                        .on_click(cx.listener(
                            |this, ev: &ClickEvent, _, cx| this.advance(activation(ev), true, cx),
                        )),
                    );
                }
                let enabled = blocker.is_none() || matches!(blocker, Some(Blocker::Dwell(_)));
                bar = bar.child(
                    // Never the default focus; Enter/Space on it are inert (the handler ignores keyboard clicks).
                    Workspace::button_kind(
                        "ro-advance",
                        "chevron-right",
                        label,
                        ButtonKind::Primary,
                    )
                    .when(!enabled, |d| d.opacity(0.5))
                    .on_click(cx.listener(|this, ev: &ClickEvent, _, cx| {
                        this.advance(activation(ev), false, cx)
                    })),
                );
            }
            Step::Compose | Step::Done(_) => {
                if matches!(step, Step::Done(_)) {
                    bar = bar
                        .child(
                            Workspace::button_kind(
                                "ro-tsv",
                                "download",
                                "Export TSV…",
                                ButtonKind::Secondary,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.export(false, cx))),
                        )
                        .child(
                            Workspace::button_kind(
                                "ro-json",
                                "download",
                                "Export JSON…",
                                ButtonKind::Secondary,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.export(true, cx))),
                        )
                        .child(
                            Workspace::button_kind("ro-new", "", "New run", ButtonKind::Secondary)
                                .on_click(cx.listener(|this, _, _, cx| this.back_to_compose(cx))),
                        );
                }
                bar = bar.child(
                    Workspace::button_kind(
                        "ro-preview",
                        "chevron-right",
                        "Preview",
                        ButtonKind::Primary,
                    )
                    .on_click(cx.listener(|this, ev: &ClickEvent, _, cx| {
                        this.advance(activation(ev), false, cx)
                    })),
                );
            }
        }
        let mut d = div().flex().flex_col().gap_1();
        if let Some(b) = blocker.filter(|b| !matches!(b, Blocker::Dwell(_))) {
            d = d.child(div().text_color(c(color::WARN)).child(b.text()));
        }
        if let Some(e) = &self.error {
            d = d.child(div().text_color(c(color::ERROR)).child(e.clone()));
        }
        if let Some(n) = &self.flow.notice {
            d = d.child(Self::caption(n.clone()));
        }
        d.child(bar).into_any_element()
    }
}

/// A small text-only ghost button with its own id (rows repeat it).
fn ghost(id: impl Into<gpui::ElementId>, label: &'static str) -> gpui::Stateful<gpui::Div> {
    focusable(div().id(id))
        .h(px(24.0))
        .px_2()
        .flex_none()
        .flex()
        .items_center()
        .rounded(px(size::R_MD))
        .cursor_pointer()
        .text_size(px(size::UI_SECONDARY))
        .text_color(c(color::TEXT_SECONDARY))
        .hover(|s| s.bg(c(color::HOVER)).text_color(c(color::TEXT)))
        .child(label)
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Exported results hold remote output: owner-only (S9). Never follows a link at the path's place.
fn write_private(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(std::io::Error::other("the file is a link"));
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path)?;
    f.write_all(data)?;
    f.sync_data()
}

impl Render for RunOnView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let step = self.flow.step().clone();
        let body = match step {
            Step::Compose => self.compose(cx),
            Step::Preview => self.preview_view(cx),
            Step::Running { .. } | Step::Review { .. } | Step::Done(_) => self.results_view(cx),
        };
        let header = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(color::TEXT))
                    .child("Run command on hosts"),
            )
            .child(Self::caption(
                "Preview, then one canary host, then the rest after you look. PROD hosts come last and each needs a tick. Nothing runs until you press the run button.",
            ));
        div()
            .id("run-on")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .overflow_y_scroll()
            .bg(c(color::TERMINAL))
            .text_size(px(size::UI_TEXT))
            .text_color(c(color::TEXT))
            .flex()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(size::TOOL_PAGE + 200.0))
                    .px_6()
                    .py_6()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(header)
                    .child(body)
                    .child(self.footer(cx)),
            )
    }
}

impl Drop for RunOnView {
    fn drop(&mut self) {
        // Closing the tab during a run behaves as Cancel (B8); the audit record says so.
        if let Some(s) = self.stage.take() {
            s.cancel();
        }
        if let (Some(mut log), Some(p)) = (self.audit.take(), self.flow.plan()) {
            let _ = log.end(
                "tab closed during the run",
                &results::summary(p, self.flow.results()),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_clicks_map_to_inert_activations() {
        assert!(!Activation::Enter.is_deliberate());
        assert!(!Activation::Space.is_deliberate());
        assert!(!Activation::Chord { repeat: true }.is_deliberate());
        assert!(Activation::Pointer.is_deliberate());
    }

    /// Every run button handler maps keyboard clicks through `activation`, so Enter/Space on a focused run button
    /// can never advance (B4 b).
    #[test]
    fn run_buttons_go_through_the_activation_gate() {
        let src = include_str!("run_on_view.rs");
        let code = src.split("#[cfg(test)]").next().unwrap();
        for id in ["\"ro-advance\"", "\"ro-preview\"", "\"ro-override\""] {
            let at = code.find(id).unwrap_or_else(|| panic!("{id} missing"));
            let handler = &code[at..at + 400];
            assert!(
                handler.contains("activation(ev)"),
                "{id} must use activation(ev)"
            );
        }
        assert!(!code.contains("\"escape\""), "Esc never cancels a run");
    }

    #[test]
    fn exports_are_owner_only() {
        let p = std::env::temp_dir().join(format!("myxterm-run-export-{}.tsv", std::process::id()));
        let _ = std::fs::remove_file(&p);
        write_private(&p, b"a\tb\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let _ = std::fs::remove_file(&p);
    }
}
