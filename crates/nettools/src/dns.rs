//! DNS lookup through the system resolver (`getaddrinfo` via Tokio), so the answer is exactly what `ssh` and the
//! other tools on this machine get: hosts file, search domains, VPN split DNS, mDNS.
//!
//! Reverse (PTR) lookup is not offered: the standard library and Tokio expose no `getnameinfo`, and the pure-Rust
//! resolver (hickory-resolver) would add ~30 crates and bypass the system's resolver configuration. Revisit with
//! TOOL-001's DNS slice (dig-style record types).

use std::net::IpAddr;
use std::time::{Duration, Instant};

/// Longest wait for the system resolver.
pub const LOOKUP_TIMEOUT: Duration = Duration::from_secs(10);
/// Most addresses reported for one name.
const MAX_ADDRS: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct DnsAnswer {
    pub v4: Vec<IpAddr>,
    pub v6: Vec<IpAddr>,
    pub elapsed_ms: f64,
}

/// Resolves `host` (A and AAAA). Errors carry the resolver's message.
pub async fn resolve(host: &str) -> Result<DnsAnswer, String> {
    let t0 = Instant::now();
    let addrs = match tokio::time::timeout(LOOKUP_TIMEOUT, tokio::net::lookup_host((host, 0))).await
    {
        Ok(Ok(a)) => a,
        Ok(Err(e)) => return Err(format!("couldn't resolve {host}: {e}")),
        Err(_) => {
            return Err(format!(
                "the system resolver didn't answer within {} s",
                LOOKUP_TIMEOUT.as_secs()
            ));
        }
    };
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let mut v4 = Vec::new();
    let mut v6 = Vec::new();
    for a in addrs.take(MAX_ADDRS * 4) {
        let ip = a.ip();
        let list = if ip.is_ipv4() { &mut v4 } else { &mut v6 };
        if !list.contains(&ip) && list.len() < MAX_ADDRS {
            list.push(ip);
        }
    }
    Ok(DnsAnswer { v4, v6, elapsed_ms })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_localhost_and_ip_literals() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let a = resolve("127.0.0.1").await.unwrap();
            assert_eq!(a.v4, ["127.0.0.1".parse::<IpAddr>().unwrap()]);
            assert!(a.v6.is_empty());
            // `localhost` comes from the hosts file on every OS: no network needed.
            let a = resolve("localhost").await.unwrap();
            assert!(!a.v4.is_empty() || !a.v6.is_empty());
            assert!(a.elapsed_ms >= 0.0);
        });
    }
}
