//! The system proxy for an update request (UPDATE_SYSTEM.md: "uses the system proxy; never routes through a session
//! tunnel, SOCKS forward or jump host; never shows a proxy-auth prompt"). Read only when a check runs, never at start.
//!
//! Sources, first match wins: `HTTPS_PROXY` / `https_proxy` / `ALL_PROXY` (with `NO_PROXY`), then the OS setting:
//! macOS `scutil --proxy` (HTTPS proxy), Windows the per-user Internet Settings (`ProxyEnable`, `ProxyServer`,
//! `ProxyOverride`). Only plain `http://host:port` proxies (HTTP CONNECT) are used; PAC scripts, WPAD and SOCKS are
//! not, and a proxy that needs authentication is reported as such, never prompted for.

/// An HTTP CONNECT proxy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proxy {
    pub host: String,
    pub port: u16,
}

/// `http://host:port`, `host:port` or `http://host` (port 80); `None` for anything else (https://, socks, user info).
pub fn parse_proxy(s: &str) -> Option<Proxy> {
    let s = s.trim();
    if s.is_empty() || s.contains('@') || s.contains(char::is_whitespace) {
        return None;
    }
    let rest = match s.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => rest,
        Some(_) => return None,
        None => s,
    };
    let authority = rest.split('/').next()?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') || h.starts_with('[') => (h, p.parse::<u16>().ok()?),
        _ => (authority, 80),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() || port == 0 {
        return None;
    }
    Some(Proxy {
        host: host.to_ascii_lowercase(),
        port,
    })
}

/// Whether `host` is excluded by a `NO_PROXY`-style list (comma or semicolon separated; `*` = everything;
/// `.example.com` and `example.com` both match sub-domains; Windows `<local>` = names without a dot).
pub fn bypassed(host: &str, no_proxy: &str) -> bool {
    let host = host.to_ascii_lowercase();
    no_proxy
        .split([',', ';'])
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| !e.is_empty())
        .any(|e| {
            if e == "*" {
                return true;
            }
            if e == "<local>" {
                return !host.contains('.');
            }
            let e = e.trim_start_matches("*.").trim_start_matches('.');
            host == e || host.ends_with(&format!(".{e}"))
        })
}

/// Picks the proxy from environment values (pure, for tests): `(https_proxy, all_proxy, no_proxy)`.
pub fn from_env_values(
    https: Option<&str>,
    all: Option<&str>,
    no_proxy: Option<&str>,
    host: &str,
) -> Option<Proxy> {
    if no_proxy.is_some_and(|n| bypassed(host, n)) {
        return None;
    }
    https.or(all).and_then(parse_proxy)
}

/// macOS: parses `scutil --proxy` output.
pub fn from_scutil(text: &str, host: &str) -> Option<Proxy> {
    let get = |key: &str| {
        text.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            (k.trim() == key).then(|| v.trim().to_string())
        })
    };
    if get("HTTPSEnable").as_deref() != Some("1") {
        return None;
    }
    // ExceptionsList is an array; its items are lines like "0 : *.local".
    let mut in_exceptions = false;
    let mut exceptions = Vec::new();
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with("ExceptionsList") {
            in_exceptions = true;
            continue;
        }
        if in_exceptions {
            if t == "}" {
                in_exceptions = false;
            } else if let Some((_, v)) = t.split_once(':') {
                exceptions.push(v.trim().to_string());
            }
        }
    }
    if bypassed(host, &exceptions.join(",")) {
        return None;
    }
    let proxy_host = get("HTTPSProxy")?;
    let port = get("HTTPSPort")?.parse::<u16>().ok()?;
    parse_proxy(&format!("{proxy_host}:{port}"))
}

/// Windows: `ProxyServer` is `host:port` or `http=h:p;https=h:p;…`.
pub fn from_windows_values(
    enabled: bool,
    server: &str,
    overrides: &str,
    host: &str,
) -> Option<Proxy> {
    if !enabled || bypassed(host, overrides) {
        return None;
    }
    if server.contains('=') {
        let https = server.split(';').find_map(|part| {
            let (k, v) = part.split_once('=')?;
            k.trim().eq_ignore_ascii_case("https").then_some(v.trim())
        })?;
        parse_proxy(https)
    } else {
        parse_proxy(server)
    }
}

/// The proxy for `host` on this machine right now.
pub fn system(host: &str) -> Option<Proxy> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let https = var("HTTPS_PROXY").or_else(|| var("https_proxy"));
    let all = var("ALL_PROXY").or_else(|| var("all_proxy"));
    let no = var("NO_PROXY").or_else(|| var("no_proxy"));
    if https.is_some() || all.is_some() {
        return from_env_values(https.as_deref(), all.as_deref(), no.as_deref(), host);
    }
    os_proxy(host)
}

#[cfg(target_os = "macos")]
fn os_proxy(host: &str) -> Option<Proxy> {
    let out = std::process::Command::new("/usr/sbin/scutil")
        .arg("--proxy")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    from_scutil(&String::from_utf8_lossy(&out.stdout), host)
}

#[cfg(windows)]
fn os_proxy(host: &str) -> Option<Proxy> {
    let key = windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    let enabled = key.get_u32("ProxyEnable").unwrap_or(0) != 0;
    let server = key.get_string("ProxyServer").unwrap_or_default();
    let overrides = key.get_string("ProxyOverride").unwrap_or_default();
    from_windows_values(enabled, &server, &overrides, host)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn os_proxy(_host: &str) -> Option<Proxy> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(h: &str, port: u16) -> Option<Proxy> {
        Some(Proxy {
            host: h.into(),
            port,
        })
    }

    #[test]
    fn proxy_urls_parse_and_odd_ones_are_ignored() {
        assert_eq!(parse_proxy("http://proxy.corp:3128"), p("proxy.corp", 3128));
        assert_eq!(parse_proxy("proxy.corp:8080/"), p("proxy.corp", 8080));
        assert_eq!(parse_proxy("http://proxy.corp"), p("proxy.corp", 80));
        assert_eq!(parse_proxy("http://[::1]:3128"), p("::1", 3128));
        for bad in [
            "socks5://p:1080",
            "https://p:443",
            "http://u:pw@p:3128",
            "",
            "p:0",
            "p:x",
        ] {
            assert_eq!(parse_proxy(bad), None, "{bad}");
        }
    }

    #[test]
    fn no_proxy_lists_bypass_matching_hosts() {
        assert!(bypassed("github.com", "localhost, github.com"));
        assert!(bypassed("api.github.com", ".github.com"));
        assert!(bypassed("api.github.com", "*.github.com"));
        assert!(!bypassed("notgithub.com", "github.com"));
        assert!(bypassed("anything", "*"));
        assert!(bypassed("intranet", "<local>"));
        assert!(!bypassed("github.com", "<local>"));
        assert_eq!(
            from_env_values(
                Some("http://p:3128"),
                None,
                Some("github.com"),
                "github.com"
            ),
            None
        );
        assert_eq!(
            from_env_values(None, Some("http://p:3128"), None, "github.com"),
            p("p", 3128)
        );
    }

    #[test]
    fn macos_and_windows_settings_parse() {
        let scutil = "<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n    1 : 169.254/16\n  }\n  HTTPSEnable : 1\n  HTTPSPort : 8080\n  HTTPSProxy : proxy.corp\n}\n";
        assert_eq!(from_scutil(scutil, "github.com"), p("proxy.corp", 8080));
        assert_eq!(from_scutil(scutil, "printer.local"), None);
        assert_eq!(
            from_scutil(
                &scutil.replace("HTTPSEnable : 1", "HTTPSEnable : 0"),
                "github.com"
            ),
            None
        );
        assert_eq!(
            from_windows_values(true, "proxy.corp:8080", "<local>;*.corp", "github.com"),
            p("proxy.corp", 8080)
        );
        assert_eq!(
            from_windows_values(true, "http=a:80;https=b:8443", "", "github.com"),
            p("b", 8443)
        );
        assert_eq!(
            from_windows_values(true, "http=a:80", "", "github.com"),
            None
        );
        assert_eq!(from_windows_values(false, "p:1", "", "github.com"), None);
        assert_eq!(
            from_windows_values(true, "p:1", "*.github.com;github.com", "github.com"),
            None
        );
    }
}
