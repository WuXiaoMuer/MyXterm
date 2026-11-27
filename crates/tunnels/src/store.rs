//! `tunnels.toml`: saved tunnels, next to `sessions.toml`. Atomic write with a `.bak` of the previous file; a
//! damaged file is an error, never silently replaced. No secret is ever written here.

use crate::{Carrier, Tunnel, ValidationError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    version: u32,
    #[serde(default, rename = "tunnel")]
    tunnels: Vec<Tunnel>,
}

#[derive(Debug)]
pub enum Error {
    Io(PathBuf, std::io::Error),
    Parse(PathBuf, String),
    Invalid(ValidationError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(p, e) => write!(f, "{}: {e}", p.display()),
            Error::Parse(p, e) => write!(f, "{}: {e}", p.display()),
            Error::Invalid(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// The saved-tunnel store. Order is the user's order (drag to reorder).
#[derive(Debug)]
pub struct TunnelStore {
    path: PathBuf,
    tunnels: Vec<Tunnel>,
}

fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("t-{nanos:x}-{:x}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

impl TunnelStore {
    /// `<data dir>/tunnels.toml` (same directory as `sessions.toml`).
    pub fn default_path() -> Option<PathBuf> {
        myxterm_sessions::data_dir().map(|d| d.join("tunnels.toml"))
    }

    /// Loads `path`; a missing file is an empty store. A damaged file is an error.
    pub fn load(path: impl Into<PathBuf>) -> Result<TunnelStore, Error> {
        let path = path.into();
        let tunnels = match std::fs::read_to_string(&path) {
            Ok(text) => {
                toml::from_str::<File>(&text)
                    .map_err(|e| Error::Parse(path.clone(), e.to_string()))?
                    .tunnels
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(Error::Io(path, e)),
        };
        Ok(TunnelStore { path, tunnels })
    }

    pub fn tunnels(&self) -> &[Tunnel] {
        &self.tunnels
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn get(&self, id: &str) -> Option<&Tunnel> {
        self.tunnels.iter().find(|t| t.id == id)
    }

    /// Validates, assigns a fresh id and saves. Returns the id. Conflicts don't block saving: the UI shows them
    /// ([`crate::conflicts_with`]) and the runner's pre-flight check refuses to start a clashing tunnel.
    pub fn add(&mut self, mut tunnel: Tunnel) -> Result<String, Error> {
        tunnel.validate().map_err(Error::Invalid)?;
        tunnel.id = new_id();
        let id = tunnel.id.clone();
        self.tunnels.push(tunnel);
        self.save()?;
        Ok(id)
    }

    /// Replaces the tunnel with the same id and saves. `Ok(false)` (nothing written) if the id is unknown.
    pub fn update(&mut self, tunnel: Tunnel) -> Result<bool, Error> {
        tunnel.validate().map_err(Error::Invalid)?;
        let Some(slot) = self.tunnels.iter_mut().find(|t| t.id == tunnel.id) else {
            return Ok(false);
        };
        *slot = tunnel;
        self.save()?;
        Ok(true)
    }

    /// Copies a tunnel as "<name> (copy)" right after the original, with autostart off (its port would clash).
    pub fn duplicate(&mut self, id: &str) -> Result<Option<String>, Error> {
        let Some(pos) = self.tunnels.iter().position(|t| t.id == id) else {
            return Ok(None);
        };
        let mut t = self.tunnels[pos].clone();
        t.name = format!("{} (copy)", t.name);
        t.autostart = false;
        t.id = new_id();
        let new = t.id.clone();
        self.tunnels.insert(pos + 1, t);
        self.save()?;
        Ok(Some(new))
    }

    pub fn remove(&mut self, id: &str) -> Result<bool, Error> {
        let before = self.tunnels.len();
        self.tunnels.retain(|t| t.id != id);
        let removed = self.tunnels.len() != before;
        if removed {
            self.save()?;
        }
        Ok(removed)
    }

    /// Moves a tunnel to `index` (clamped). `Ok(false)` if the id is unknown.
    pub fn reorder(&mut self, id: &str, index: usize) -> Result<bool, Error> {
        let Some(pos) = self.tunnels.iter().position(|t| t.id == id) else {
            return Ok(false);
        };
        let t = self.tunnels.remove(pos);
        let index = index.min(self.tunnels.len());
        self.tunnels.insert(index, t);
        if index != pos {
            self.save()?;
        }
        Ok(true)
    }

    /// Distinct group names in first-seen order.
    pub fn groups(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for g in self.tunnels.iter().filter_map(|t| t.group.as_ref()) {
            if !out.contains(g) {
                out.push(g.clone());
            }
        }
        out
    }

    /// Tunnels of one group (start/stop as a unit).
    pub fn in_group<'a>(&'a self, group: &'a str) -> impl Iterator<Item = &'a Tunnel> + 'a {
        self.tunnels
            .iter()
            .filter(move |t| t.group.as_deref() == Some(group))
    }

    /// What to start on app restore: every autostart tunnel with its resolved carrier, or the reason it is skipped.
    /// A PROD carrier is never connected automatically (UI_SPEC §5); the user starts it by hand.
    pub fn autostart_plan(
        &self,
        sessions: &[myxterm_sessions::Entry],
    ) -> Vec<(String, Result<Carrier, String>)> {
        self.tunnels
            .iter()
            .filter(|t| t.autostart)
            .map(|t| {
                let r = t
                    .via
                    .resolve(sessions)
                    .map_err(|e| e.message)
                    .and_then(|c| {
                        if c.is_prod() {
                            Err("PROD carrier: start it by hand".to_string())
                        } else {
                            Ok(c)
                        }
                    });
                (t.id.clone(), r)
            })
            .collect()
    }

    /// Atomic write: temp file in the same directory, then rename; the previous file is kept as `.bak`.
    pub fn save(&self) -> Result<(), Error> {
        let io = |e| Error::Io(self.path.clone(), e);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let file = File {
            version: 1,
            tunnels: self.tunnels.clone(),
        };
        let text = toml::to_string_pretty(&file)
            .map_err(|e| Error::Parse(self.path.clone(), e.to_string()))?;
        let header = "# MyXterm SSH tunnels. No passwords or keys are stored here.\n\n";
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, format!("{header}{text}")).map_err(io)?;
        if self.path.exists() {
            let _ = std::fs::copy(&self.path, self.path.with_extension("toml.bak"));
        }
        std::fs::rename(&tmp, &self.path).map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, SshVia, Via};

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "myxterm-tunnels-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("tunnels.toml")
    }

    fn sample() -> Vec<Tunnel> {
        let mut web = Tunnel::new(
            "grafana",
            Kind::Local,
            3000,
            Via::Ssh(SshVia {
                destination: "ops@[2001:db8::1]:2222".into(),
                jump: Some("jump@bastion.example".into()),
                identity_file: Some("~/.ssh/id_ed25519".into()),
            }),
        );
        web.target_host = Some("127.0.0.1".into());
        web.target_port = Some(3000);
        web.group = Some("monitoring".into());
        web.autostart = true;
        let mut socks = Tunnel::new("socks", Kind::Dynamic, 1080, Via::Session("s-1".into()));
        socks.bind_host = "0.0.0.0".into();
        socks.allow_lan = true;
        let mut rev = Tunnel::new("reverse", Kind::Remote, 9000, Via::Session("s-2".into()));
        rev.target_host = Some("localhost".into());
        rev.target_port = Some(8000);
        rev.group = Some("monitoring".into());
        vec![web, socks, rev]
    }

    #[test]
    fn round_trip_through_the_file() {
        let p = tmp("roundtrip");
        let mut s = TunnelStore::load(&p).expect("missing file is empty");
        assert!(s.tunnels().is_empty());
        let ids: Vec<String> = sample()
            .into_iter()
            .map(|t| s.add(t).expect("add"))
            .collect();
        let text = std::fs::read_to_string(&p).expect("written");
        assert!(text.starts_with("# MyXterm SSH tunnels."));
        let back = TunnelStore::load(&p).expect("reload");
        assert_eq!(back.tunnels(), s.tunnels());
        assert_eq!(back.get(&ids[0]).expect("web").bind_host, "127.0.0.1");
        assert_eq!(back.groups(), ["monitoring"]);
        assert_eq!(back.in_group("monitoring").count(), 2);
        let _ = std::fs::remove_dir_all(p.parent().expect("dir"));
    }

    #[test]
    fn invalid_tunnels_are_refused_and_damaged_files_are_errors() {
        let p = tmp("invalid");
        let mut s = TunnelStore::load(&p).expect("load");
        let mut bad = sample().remove(1);
        bad.allow_lan = false;
        assert!(matches!(s.add(bad), Err(Error::Invalid(_))));
        assert!(!p.exists(), "nothing written for an invalid tunnel");
        std::fs::create_dir_all(p.parent().expect("dir")).expect("dir");
        std::fs::write(&p, "[[tunnel]]\nid='x'\nname='x'\nkind='local'\nbind_port=1\npassword='hunter2'\nvia={session='s'}\n")
            .expect("write");
        assert!(
            matches!(TunnelStore::load(&p), Err(Error::Parse(..))),
            "unknown fields are refused"
        );
        let _ = std::fs::remove_dir_all(p.parent().expect("dir"));
    }

    #[test]
    fn update_duplicate_reorder_remove_and_backup() {
        let p = tmp("ops");
        let mut s = TunnelStore::load(&p).expect("load");
        let ids: Vec<String> = sample()
            .into_iter()
            .map(|t| s.add(t).expect("add"))
            .collect();
        let mut t = s.get(&ids[0]).expect("t").clone();
        t.name = "grafana-2".into();
        assert!(s.update(t).expect("update"));
        assert_eq!(s.get(&ids[0]).expect("t").name, "grafana-2");
        let copy = s.duplicate(&ids[0]).expect("dup").expect("id");
        assert_eq!(s.tunnels()[1].id, copy);
        assert!(!s.tunnels()[1].autostart);
        assert!(s.reorder(&copy, 99).expect("reorder"));
        assert_eq!(s.tunnels().last().expect("last").id, copy);
        assert!(s.remove(&copy).expect("remove"));
        assert!(!s.remove(&copy).expect("remove again"));
        assert!(p.with_extension("toml.bak").exists());
        let _ = std::fs::remove_dir_all(p.parent().expect("dir"));
    }

    #[test]
    fn autostart_skips_prod_carriers() {
        let p = tmp("autostart");
        let mut s = TunnelStore::load(&p).expect("load");
        let mut a = sample().remove(2);
        a.autostart = true;
        let id_prod = s.add(a.clone()).expect("add");
        a.via = Via::Session("s-1".into());
        let id_lab = s.add(a).expect("add");
        let mut prod = myxterm_sessions::entry("p", "prod.example", None, None);
        prod.id = "s-2".into();
        prod.environment = Some("PROD".into());
        let mut lab = myxterm_sessions::entry("l", "lab.example", None, None);
        lab.id = "s-1".into();
        let plan = s.autostart_plan(&[prod, lab]);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].0, id_prod);
        assert!(plan[0].1.is_err());
        assert_eq!(plan[1].0, id_lab);
        assert_eq!(
            plan[1].1.as_ref().expect("lab ok").ssh.destination,
            "lab.example"
        );
        let _ = std::fs::remove_dir_all(p.parent().expect("dir"));
    }
}
