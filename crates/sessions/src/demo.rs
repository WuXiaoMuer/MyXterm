//! Built-in demo inventory (DES-004 §5 item 10): invented host names on RFC 5737 documentation networks, so
//! screenshots, reviews and visual regression never need real host names. Enabled with `MYXTERM_DEMO=1`; it is
//! loaded into a throw-away store in the temp directory and never touches the user's saved sessions.

use crate::{Entry, Origin};

/// (name, folder, host, user, environment, jump)
type Demo = (
    &'static str,
    &'static [&'static str],
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
);

const HOSTS: &[Demo] = &[
    // (name, folder, host, user, environment, jump)
    (
        "fw-edge-01",
        &["DC-East", "Firewalls"],
        "192.0.2.1",
        "admin",
        Some("prod"),
        None,
    ),
    (
        "fw-edge-02",
        &["DC-East", "Firewalls"],
        "192.0.2.2",
        "admin",
        Some("prod"),
        None,
    ),
    (
        "core-sw-1",
        &["DC-East", "Switching"],
        "192.0.2.11",
        "ops",
        Some("prod"),
        None,
    ),
    (
        "core-sw-2",
        &["DC-East", "Switching"],
        "192.0.2.12",
        "ops",
        Some("staging"),
        None,
    ),
    (
        "db03",
        &["DC-East"],
        "192.0.2.30",
        "ops",
        Some("prod"),
        Some("bastion01"),
    ),
    (
        "bastion01",
        &["DC-East"],
        "192.0.2.5",
        "me",
        Some("prod"),
        None,
    ),
    (
        "api-gw-1",
        &["DC-West"],
        "198.51.100.10",
        "deploy",
        Some("staging"),
        None,
    ),
    (
        "api-gw-2",
        &["DC-West"],
        "198.51.100.11",
        "deploy",
        Some("staging"),
        None,
    ),
    (
        "k8s-node-04",
        &["DC-West"],
        "198.51.100.24",
        "core",
        Some("prod"),
        Some("bastion01"),
    ),
    (
        "lab-r1",
        &["Lab"],
        "203.0.113.1",
        "tester",
        Some("lab"),
        None,
    ),
    (
        "lab-r2",
        &["Lab"],
        "203.0.113.2",
        "tester",
        Some("lab"),
        None,
    ),
    ("lab-jump", &["Lab"], "203.0.113.5", "me", Some("lab"), None),
    ("build-07", &[], "build-07.example", "ci", None, None),
    ("nas.home", &[], "nas.example", "admin", None, None),
];

/// The demo entries (saved-origin, stable `demo:` ids).
pub fn inventory() -> Vec<Entry> {
    HOSTS
        .iter()
        .map(|(name, folder, host, user, env, jump)| Entry {
            id: format!("demo:{name}"),
            name: (*name).to_string(),
            folder: folder.iter().map(|s| (*s).to_string()).collect(),
            host: (*host).to_string(),
            user: Some((*user).to_string()),
            port: None,
            jump: jump.map(str::to_string),
            identity_file: None,
            environment: env.map(str::to_string),
            notes: None,
            origin: Origin::Saved,
            ..Entry::default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn demo_hosts_are_documentation_addresses_only() {
        for e in super::inventory() {
            let doc_net = ["192.0.2.", "198.51.100.", "203.0.113."]
                .iter()
                .any(|p| e.host.starts_with(p));
            assert!(
                doc_net || e.host.ends_with(".example"),
                "{} is not a reserved address",
                e.host
            );
        }
    }
}
