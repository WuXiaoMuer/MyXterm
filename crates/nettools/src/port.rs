//! TCP port check: a full `connect()` with a timeout to one host, up to 64 ports, 16 at a time. A reachability
//! check, not a scanner: no SYN/half-open probes, no host ranges, no service fingerprinting.

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Connections in flight at once.
pub const CONCURRENCY: usize = 16;
/// Default wait for one connection.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq)]
pub enum PortState {
    /// The handshake completed (connect time in ms).
    Open(f64),
    /// The host answered with a reset: nothing listens there.
    Closed,
    /// No answer before the timeout: a firewall drops it, or the host is down.
    Filtered,
    /// Anything else (network unreachable, no route …).
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PortResult {
    pub port: u16,
    pub state: PortState,
}

/// Hard limit for one run: name lookup, then every batch timing out, plus slack.
pub fn time_limit(ports: usize, per_port: Duration) -> Duration {
    let batches = ports.div_ceil(CONCURRENCY).max(1) as u32;
    crate::dns::LOOKUP_TIMEOUT + per_port * batches + Duration::from_secs(5)
}

/// Runs `f` on every item with at most `cap` futures in flight; `done` sees each result as it completes.
pub async fn for_each_bounded<T, R, F, Fut>(
    items: Vec<T>,
    cap: usize,
    f: F,
    mut done: impl FnMut(R),
) where
    T: Send + 'static,
    R: Send + 'static,
    F: Fn(T) -> Fut,
    Fut: Future<Output = R> + Send + 'static,
{
    let sem = Arc::new(tokio::sync::Semaphore::new(cap.max(1)));
    let mut set = tokio::task::JoinSet::new();
    for item in items {
        // Wait for a slot before spawning, so no more than `cap` tasks exist at once.
        let Ok(permit) = sem.clone().acquire_owned().await else {
            break;
        };
        let fut = f(item);
        set.spawn(async move {
            let r = fut.await;
            drop(permit);
            r
        });
        // Report what already finished while the queue is still filling.
        while let Some(Ok(r)) = set.try_join_next() {
            done(r);
        }
    }
    while let Some(r) = set.join_next().await {
        if let Ok(r) = r {
            done(r);
        }
    }
}

/// Connects to `addr` and classifies the outcome.
pub async fn probe(addr: SocketAddr, timeout: Duration) -> PortState {
    let t0 = Instant::now();
    match tokio::time::timeout(timeout, tokio::net::TcpStream::connect(addr)).await {
        Ok(Ok(stream)) => {
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            drop(stream);
            PortState::Open(ms)
        }
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => PortState::Closed,
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::TimedOut => PortState::Filtered,
        Ok(Err(e)) => PortState::Error(e.to_string()),
        Err(_) => PortState::Filtered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn concurrency_never_exceeds_the_cap() {
        let live = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let mut seen = Vec::new();
        rt().block_on(for_each_bounded(
            (0..64u16).collect(),
            CONCURRENCY,
            |i| {
                let (live, peak) = (live.clone(), peak.clone());
                async move {
                    let now = live.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(5 + u64::from(i % 3))).await;
                    live.fetch_sub(1, Ordering::SeqCst);
                    i
                }
            },
            |i| seen.push(i),
        ));
        assert_eq!(peak.load(Ordering::SeqCst), CONCURRENCY);
        seen.sort_unstable();
        assert_eq!(seen, (0..64).collect::<Vec<_>>());
    }

    #[test]
    fn open_and_closed_on_loopback() {
        rt().block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let open = listener.local_addr().unwrap();
            assert!(matches!(
                probe(open, DEFAULT_TIMEOUT).await,
                PortState::Open(_)
            ));
            // A port that was just free: bind, read the number, close.
            let closed = {
                let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                l.local_addr().unwrap()
            };
            assert_eq!(probe(closed, DEFAULT_TIMEOUT).await, PortState::Closed);
        });
    }
}
