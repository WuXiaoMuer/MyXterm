//! Opens SSH tabs on the built-in engine (SSH-013): target → [`myxterm_sshterm::Target`], the saved session's
//! credential → [`CredentialPlan`], one [`UiBroker`] per connection, and the app's vault adapter.

use crate::connect::{self, SshTarget};
use crate::terminal_view::{Identity, TerminalView};
use gpui::{App, Entity};
use myxterm_sessions::Entry;
use myxterm_sshterm::{CredentialPlan, EngineLink, NoteLevel, UiBroker, Vault};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// Credentials a server rejected in this app run (DES-005 B3: "marked rejected in memory"). The vault's own mark
/// lives on one `CredentialStore` value; the app opens the store per use, so the marks are kept here and applied to
/// every store opened for a release.
fn rejected() -> &'static Mutex<HashSet<String>> {
    static R: std::sync::OnceLock<Mutex<HashSet<String>>> = std::sync::OnceLock::new();
    R.get_or_init(Mutex::default)
}

/// A server refused the secret of `id`: it is not released again in this app run until it is rotated (no
/// automatic retry with a rejected secret).
pub fn mark_rejected(id: &str) {
    AppVault.mark_rejected(id);
}

/// The user rotated or replaced the secret of `id`: it may be released again.
pub fn clear_rejected(id: &str) {
    rejected()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(id);
}

/// The app's vault: the credential index next to the sessions file, backed by the OS keychain.
struct AppVault;

impl Vault for AppVault {
    fn release(
        &self,
        id: &str,
        host: &str,
    ) -> Result<myxterm_vault::Release, myxterm_vault::Error> {
        let mut store =
            crate::credentials_view::open_store().map_err(myxterm_vault::Error::Unavailable)?;
        let marks: Vec<String> = rejected()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .cloned()
            .collect();
        for m in marks {
            store.mark_rejected(&m);
        }
        myxterm_sshterm::broker::release_stored(&store, id, host)
    }

    fn mark_rejected(&self, id: &str) {
        rejected()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.to_string());
    }
}

/// The saved session's credential for an RDP tab: (id, label, its user name). No secret is read here. Credentials
/// whose secret lives in a password manager are not offered (not fetched at sign-in yet, VAULT_102_R1).
pub fn credential_label(entry: &Entry) -> Option<(String, String, Option<String>)> {
    let plan = plan_for(entry)?;
    if plan.external.is_some() {
        return None;
    }
    Some((plan.id, plan.label, plan.username))
}

/// Releases a stored credential's secret for `host` (scope, rejected marks and presence rules as for SSH). The
/// caller moves the secret into exactly one connection request and drops it.
pub fn release_for_host(id: &str, host: &str) -> Result<myxterm_vault::Release, String> {
    AppVault.release(id, host).map_err(|e| e.to_string())
}

/// Whether a credential's host list actually restricts where it may go: a list of only wildcards (`*`, `**`) is the
/// same as "any host" (SSH_PROXIES_R2 N1).
fn restricts_hosts(hosts: &[String]) -> bool {
    hosts.iter().any(|h| {
        let h = h.trim();
        !h.is_empty() && !h.chars().all(|c| c == '*')
    })
}

/// A proxy's stored credential, read before connecting (no secret): its plan and whether its host scope is set.
fn proxy_credential(id: &str) -> Option<myxterm_sshterm::ProxyCredential> {
    let store = crate::credentials_view::open_store().ok()?;
    let row = store.get(id)?.clone();
    let details = store.details(id).ok()?;
    Some(myxterm_sshterm::ProxyCredential {
        scoped: restricts_hosts(&details.hosts),
        password: row.kind == myxterm_vault::Kind::Password,
        plan: CredentialPlan {
            id: row.id,
            label: row.label,
            username: details.username.clone(),
            require_presence: row.require_presence,
            external: row.provider.or_else(|| details.source.map(|s| s.kind())),
        },
    })
}

/// The saved session's credential, read before connecting: index row plus the user name and source kind from the
/// keychain record. No secret is read here.
fn plan_for(entry: &Entry) -> Option<CredentialPlan> {
    let id = entry.credential.as_deref()?;
    let store = crate::credentials_view::open_store().ok()?;
    let row = store.get(id)?.clone();
    let details = store.details(id).ok();
    Some(CredentialPlan {
        id: row.id,
        label: row.label,
        username: details.as_ref().and_then(|d| d.username.clone()),
        require_presence: row.require_presence,
        external: row
            .provider
            .or_else(|| details.and_then(|d| d.source).map(|s| s.kind())),
    })
}

/// Opens a built-in-engine SSH tab to `target`. `entry` is the saved session (for its credential), `prod` its
/// environment. Connecting runs on the session's own thread; this returns at once. The link is the pane's seat for
/// its connection: the Files panel opens SFTP on it once the shell is up (no second sign-in).
pub fn open(
    target: &SshTarget,
    entry: Option<&Entry>,
    prod: bool,
    cx: &mut App,
) -> Result<(Entity<TerminalView>, EngineLink), String> {
    let link = EngineLink::default();
    let (target, spec, requests) = prepare(target, entry, (100, 30), link.clone())?;
    let view = TerminalView::open_engine(spec, Identity::Ssh(target), requests, prod, cx)
        .map_err(|e| e.to_string())?;
    Ok((view, link))
}

/// A new built-in-engine connection to `target`, not yet started: the target with the credential's user name
/// filled in, the stream to run and the queue of its broker's sign-in requests. Used for a new tab and for a
/// reconnect (SSH-012), which therefore always gets a fresh broker: the sign-in runs again in the pane and a stored
/// credential is released under the usual rules. Nothing from an earlier connection is reused. `link` is the seat
/// the connection fills once the shell is up (the Files panel opens SFTP on it).
pub fn prepare(
    target: &SshTarget,
    entry: Option<&Entry>,
    size: (u16, u16),
    link: EngineLink,
) -> Result<
    (
        SshTarget,
        myxterm_terminal::StreamSpec,
        tokio::sync::mpsc::Receiver<myxterm_sshterm::Request>,
    ),
    String,
> {
    let plan = entry.and_then(plan_for);
    let mut target = target.clone();
    if target.user.is_none() {
        // The credential's login name, decided before connecting (VAULT_SESSION_EDITOR_R1 §3.3).
        target.user = plan.as_ref().and_then(|p| p.username.clone());
    }
    let mut t = target.builtin(connect::local_user().as_deref())?;
    let vault: Arc<dyn Vault> = Arc::new(AppVault);
    let (broker, requests) = UiBroker::new(&t, plan, Some(vault));
    // Proxy sign-in with a stored credential goes through the broker's gates (SSH_PROXIES_R1 B6); any refusal stops
    // the connection here, before anything is sent.
    if let Some(p) = &target.options.proxy
        && let Some(id) = p.credential.as_deref()
        && let Some(myxterm_ssh::Proxy::Server(server)) = t.proxy.as_mut()
    {
        let cred = proxy_credential(id).ok_or("the proxy's credential no longer exists")?;
        let auth = broker.proxy_auth(cred, p.username.as_deref(), server)?;
        server.auth = Some(auth);
    }
    if target.options.compression {
        broker.note(
            NoteLevel::Info,
            "Compression is set for this session; the built-in SSH engine doesn't use it.",
        );
    }
    let spec = myxterm_sshterm::stream_spec_linked(&t, broker, size, link);
    Ok((target, spec, requests))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_real_host_lists_count_as_a_scope() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!super::restricts_hosts(&v(&[])));
        assert!(!super::restricts_hosts(&v(&["*"])));
        assert!(!super::restricts_hosts(&v(&[" ** ", ""])));
        assert!(super::restricts_hosts(&v(&["proxy.lab"])));
        assert!(super::restricts_hosts(&v(&["*", "*.corp.example"])));
    }
}
