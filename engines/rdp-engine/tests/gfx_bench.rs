//! Graphics pipeline (MS-RDPEGFX) against legacy bitmap updates, on a real xrdp 0.10 server: the benchmark asked
//! for by review RDP_TLS_GFX_R1 B-3. Ignored by default; runs only with `MYXTERM_RDP_BENCH=1` on Linux, driven by
//! `benchmarks/rdp-gfx/run.sh` (CI workflow `rdp-bench.yml`), which starts xrdp + xorgxrdp in a Debian container
//! with one throwaway user per connection and a session script that switches its workload when a control file
//! appears (`$CTL/<user>/{text,video,end}`).
//!
//! Each connection (graphics mode x desktop size x round) goes through the same phases on one signed-in session:
//! `idle` (a static xterm), `latency` (a key press and its echo, repeated), `text` (an xterm scrolling 100 lines
//! a second), `video` (ffplay showing a 1280x720 30 fps test pattern), `hidden` (the video, with the tab hidden:
//! `Command::Visible(false)`, which sends Suppress Output). Measured per phase: bytes on the wire both ways (TLS
//! records, counted by a loopback relay in front of xrdp), frame batches the helper delivered (`FrameEnd`), the
//! damaged area the app saw (merged rects, an upper bound of the pixels written), CPU of the helper process, of
//! this process (the app side: the pipe reader writing into the framebuffer) and of the server (xrdp's
//! connection process and the session's Xorg), the helper's RSS, and per connection its peak RSS (VmHWM).
//!
//! Environment: `MYXTERM_RDP_BENCH_USERS` (comma list, one user per connection), `MYXTERM_RDP_TEST_PASSWORD` (the
//! same throwaway password for all of them), `MYXTERM_RDP_BENCH_CTL` (the control directory, shared with the
//! container), `MYXTERM_RDP_BENCH_OUT` (where `results.md` and `results.jsonl` go), optional
//! `MYXTERM_RDP_BENCH_SIZES` (default `1920x1080,3840x2160`), `MYXTERM_RDP_BENCH_ROUNDS` (default 2),
//! `MYXTERM_RDP_TEST_HOST` / `_PORT` (default 127.0.0.1:3389).

use myxterm_rdp::proto::{Command, ConnectRequest, Event, NlaPolicy, SecretText};
use myxterm_rdp::{Client, Update};
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const ENGINE: &str = env!("CARGO_BIN_EXE_myxterm-rdp-engine");
/// `/proc` CPU times are in USER_HZ, which is 100 on every Linux ABI.
const USER_HZ: f64 = 100.0;
const IDLE: Duration = Duration::from_secs(10);
const LOADED: Duration = Duration::from_secs(10);
const HIDDEN: Duration = Duration::from_secs(5);
const KEYS: usize = 40;

struct Cfg {
    host: String,
    port: u16,
    users: Vec<String>,
    password: Zeroizing<String>,
    ctl: PathBuf,
    out: PathBuf,
    sizes: Vec<(u16, u16)>,
    rounds: usize,
}

fn cfg() -> Option<Cfg> {
    if std::env::var("MYXTERM_RDP_BENCH").ok().as_deref() != Some("1") {
        eprintln!("skipped: set MYXTERM_RDP_BENCH=1 (benchmarks/rdp-gfx/run.sh)");
        return None;
    }
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is required"));
    let sizes = std::env::var("MYXTERM_RDP_BENCH_SIZES")
        .unwrap_or_else(|_| "1920x1080,3840x2160".into())
        .split(',')
        .map(|s| {
            let (w, h) = s.trim().split_once('x').expect("WxH");
            (w.parse().expect("width"), h.parse().expect("height"))
        })
        .collect();
    Some(Cfg {
        host: std::env::var("MYXTERM_RDP_TEST_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
        port: std::env::var("MYXTERM_RDP_TEST_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(3389),
        users: var("MYXTERM_RDP_BENCH_USERS")
            .split(',')
            .map(|u| u.trim().to_string())
            .collect(),
        password: Zeroizing::new(var("MYXTERM_RDP_TEST_PASSWORD")),
        ctl: PathBuf::from(var("MYXTERM_RDP_BENCH_CTL")),
        out: PathBuf::from(var("MYXTERM_RDP_BENCH_OUT")),
        sizes,
        rounds: std::env::var("MYXTERM_RDP_BENCH_ROUNDS")
            .ok()
            .and_then(|r| r.parse().ok())
            .unwrap_or(2),
    })
}

// ---------------------------------------------------------------------------------------------------------------
// The wire: a loopback relay in front of the server that counts the bytes each way.

struct Wire {
    port: u16,
    to_client: Arc<AtomicU64>,
    to_server: Arc<AtomicU64>,
}

fn relay(host: &str, port: u16) -> Wire {
    let listener = TcpListener::bind("127.0.0.1:0").expect("relay bind");
    let local = listener.local_addr().expect("relay addr").port();
    let to_client = Arc::new(AtomicU64::new(0));
    let to_server = Arc::new(AtomicU64::new(0));
    let upstream = format!("{host}:{port}");
    let (tc, ts) = (to_client.clone(), to_server.clone());
    std::thread::spawn(move || {
        let Ok((client, _)) = listener.accept() else {
            return;
        };
        let server = TcpStream::connect(&upstream).expect("connect to the RDP server");
        let _ = client.set_nodelay(true);
        let _ = server.set_nodelay(true);
        let pump = |mut from: TcpStream, mut to: TcpStream, n: Arc<AtomicU64>| {
            std::thread::spawn(move || {
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    match from.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(k) => {
                            n.fetch_add(k as u64, Ordering::Relaxed);
                            if to.write_all(&buf[..k]).is_err() {
                                break;
                            }
                        }
                    }
                }
                let _ = to.shutdown(Shutdown::Write);
            })
        };
        let a = pump(
            server.try_clone().expect("clone"),
            client.try_clone().expect("clone"),
            tc,
        );
        let b = pump(client, server, ts);
        let _ = a.join();
        let _ = b.join();
    });
    Wire {
        port: local,
        to_client,
        to_server,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// /proc

fn proc_cpu_ticks(pid: u32) -> u64 {
    let Ok(s) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return 0;
    };
    // Fields after the parenthesised comm: state is field 3, utime 14, stime 15.
    let rest = &s[s.rfind(')').map_or(0, |i| i + 2)..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    let num = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    num(11) + num(12)
}

fn proc_status_kib(pid: &str, key: &str) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(key))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(0)
}

/// Pids of the processes that serve RDP sessions: xrdp (one forked process per connection) and Xorg (one per
/// session).
fn server_pids() -> Vec<u32> {
    let mut v = Vec::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        if matches!(comm.trim(), "xrdp" | "Xorg") {
            v.push(pid);
        }
    }
    v
}

// ---------------------------------------------------------------------------------------------------------------
// One connection.

struct Conn {
    client: Client,
    wakes: Receiver<()>,
    woken: Arc<AtomicU64>,
    wire: Wire,
    pid: u32,
    /// xrdp's connection process and the session's Xorg (those that appeared with this connection).
    server: Vec<u32>,
    size: (u16, u16),
}

#[derive(Clone, Copy, Default)]
struct Snap {
    to_client: u64,
    to_server: u64,
    woken: u64,
    helper: u64,
    app: u64,
    server: u64,
}

struct Phase {
    name: &'static str,
    secs: f64,
    to_client: u64,
    to_server: u64,
    frames: u64,
    damage_px: u64,
    helper_cpu: f64,
    app_cpu: f64,
    server_cpu: f64,
    helper_rss_kib: u64,
}

impl Conn {
    fn snap(&self) -> Snap {
        Snap {
            to_client: self.wire.to_client.load(Ordering::Relaxed),
            to_server: self.wire.to_server.load(Ordering::Relaxed),
            woken: self.woken.load(Ordering::Relaxed),
            helper: proc_cpu_ticks(self.pid),
            app: proc_cpu_ticks(std::process::id()),
            server: self.server.iter().map(|p| proc_cpu_ticks(*p)).sum(),
        }
    }

    /// Takes events and damage for `dur`; returns (events, damaged pixels). Any failure or exit ends the run.
    fn pump(&self, dur: Duration) -> (u64, u64) {
        let deadline = Instant::now() + dur;
        let (mut events, mut px) = (0u64, 0u64);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let _ = self
                .wakes
                .recv_timeout(left.min(Duration::from_millis(100)));
            events += self.events();
            px += self.take_damage();
        }
        (events, px)
    }

    fn events(&self) -> u64 {
        let mut batch = Vec::new();
        self.client.poll(&mut batch);
        for u in &batch {
            match u {
                Update::Event(Event::Failed {
                    kind,
                    phase,
                    message,
                }) => panic!("failed: {kind:?} in {phase:?}: {message}"),
                Update::Exited(why) => panic!("engine exited: {why:?}"),
                _ => {}
            }
        }
        batch.len() as u64
    }

    fn take_damage(&self) -> u64 {
        self.client.with_framebuffer(|fb| {
            let d = fb.take_damage();
            if d.is_full() {
                u64::from(fb.width()) * u64::from(fb.height())
            } else {
                d.rects()
                    .iter()
                    .map(|r| u64::from(r.w) * u64::from(r.h))
                    .sum()
            }
        })
    }

    fn measure(&self, name: &'static str, dur: Duration) -> Phase {
        let a = self.snap();
        let t = Instant::now();
        let (events, px) = self.pump(dur);
        let secs = t.elapsed().as_secs_f64();
        let b = self.snap();
        let cpu = |x: u64, y: u64| (y.saturating_sub(x)) as f64 / USER_HZ / secs * 100.0;
        Phase {
            name,
            secs,
            to_client: b.to_client - a.to_client,
            to_server: b.to_server - a.to_server,
            // Every FrameEnd wakes the UI once; other events wake it too and are subtracted.
            frames: (b.woken - a.woken).saturating_sub(events),
            damage_px: px,
            helper_cpu: cpu(a.helper, b.helper),
            app_cpu: cpu(a.app, b.app),
            server_cpu: cpu(a.server, b.server),
            helper_rss_kib: proc_status_kib(&self.pid.to_string(), "VmRSS:"),
        }
    }

    /// Waits until nothing has been drawn for `quiet` (at most `max`).
    fn settle(&self, quiet: Duration, max: Duration) {
        let end = Instant::now() + max;
        let mut last = Instant::now();
        while Instant::now() < end && last.elapsed() < quiet {
            let _ = self.wakes.recv_timeout(Duration::from_millis(100));
            self.events();
            if self.take_damage() > 0 {
                last = Instant::now();
            }
        }
    }

    /// Key press to the first damage after it, `KEYS` times (alternating `a` and Backspace in the idle xterm).
    fn latency(&self) -> Vec<f64> {
        let (w, h) = self.size;
        self.client.send(&Command::MouseMove {
            x: (w / 8).min(200),
            y: (h / 8).min(200),
        });
        self.settle(Duration::from_millis(800), Duration::from_secs(5));
        let mut v = Vec::with_capacity(KEYS);
        for i in 0..KEYS {
            self.settle(Duration::from_millis(250), Duration::from_secs(3));
            let sc = if i % 2 == 0 { 0x1E } else { 0x0E };
            let t = Instant::now();
            self.client.send_all(&[
                Command::Key {
                    scancode: sc,
                    down: true,
                },
                Command::Key {
                    scancode: sc,
                    down: false,
                },
            ]);
            let end = t + Duration::from_secs(2);
            let mut seen = None;
            while Instant::now() < end {
                let _ = self.wakes.recv_timeout(Duration::from_millis(50));
                self.events();
                if self.take_damage() > 0 {
                    seen = Some(t.elapsed().as_secs_f64() * 1000.0);
                    break;
                }
            }
            if let Some(ms) = seen {
                v.push(ms);
            }
        }
        v
    }
}

fn wait_for(
    c: &Client,
    rx: &Receiver<()>,
    secs: u64,
    done: impl Fn(&Update) -> bool,
) -> Vec<Update> {
    let mut all = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        let _ = rx.recv_timeout(Duration::from_millis(200));
        let mut batch = Vec::new();
        c.poll(&mut batch);
        let stop = batch.iter().any(&done);
        all.extend(batch);
        if stop {
            break;
        }
    }
    all
}

fn request(
    host: &str,
    port: u16,
    user: &str,
    size: (u16, u16),
    pin: Option<[u8; 32]>,
    legacy: bool,
) -> ConnectRequest {
    ConnectRequest {
        address_host: host.to_string(),
        address_port: port,
        server_name: host.to_string(),
        width: size.0,
        height: size.1,
        scale: 100,
        policy: NlaPolicy::Prefer,
        pin,
        username: user.to_string(),
        domain: String::new(),
        legacy_graphics: legacy,
    }
}

fn spawn(req: ConnectRequest) -> (Client, Receiver<()>, Arc<AtomicU64>) {
    let (tx, rx) = channel();
    let woken = Arc::new(AtomicU64::new(0));
    let w = woken.clone();
    let c = Client::spawn(
        Path::new(ENGINE),
        req,
        Box::new(move || {
            w.fetch_add(1, Ordering::Relaxed);
            let _ = tx.send(());
        }),
    )
    .expect("spawn engine");
    (c, rx, woken)
}

fn first_use_pin(cfg: &Cfg) -> [u8; 32] {
    let (c, rx, _) = spawn(request(
        &cfg.host,
        cfg.port,
        &cfg.users[0],
        (1024, 768),
        None,
        false,
    ));
    let seen = wait_for(&c, &rx, 30, |u| {
        matches!(
            u,
            Update::Exited(_)
                | Update::Event(Event::CertUntrusted(_))
                | Update::Event(Event::Failed { .. })
        )
    });
    seen.iter()
        .find_map(|u| match u {
            Update::Event(Event::CertUntrusted(i)) => Some(i.sha256),
            _ => None,
        })
        .unwrap_or_else(|| panic!("xrdp's certificate must be untrusted at first use: {seen:?}"))
}

fn connect(cfg: &Cfg, user: &str, size: (u16, u16), pin: [u8; 32], legacy: bool) -> Conn {
    let before = server_pids();
    let wire = relay(&cfg.host, cfg.port);
    let (client, wakes, woken) = spawn(request(
        "127.0.0.1",
        wire.port,
        user,
        size,
        Some(pin),
        legacy,
    ));
    let asked = wait_for(&client, &wakes, 30, |u| {
        matches!(
            u,
            Update::Exited(_)
                | Update::Event(Event::NeedPassword { .. })
                | Update::Event(Event::Failed { .. })
        )
    });
    let nonce = asked
        .iter()
        .find_map(|u| match u {
            Update::Event(Event::NeedPassword { nonce, nla: false }) => Some(*nonce),
            _ => None,
        })
        .unwrap_or_else(|| panic!("TLS password request expected: {asked:?}"));
    client.send(&Command::Password {
        nonce,
        secret: SecretText(cfg.password.clone()),
    });
    let seen = wait_for(&client, &wakes, 60, |u| {
        matches!(
            u,
            Update::Exited(_)
                | Update::Event(Event::Connected { .. })
                | Update::Event(Event::Failed { .. })
        )
    });
    let size = seen
        .iter()
        .find_map(|u| match u {
            Update::Event(Event::Connected { width, height, .. }) => Some((*width, *height)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the signed-in connection must complete: {seen:?}"));
    let pid = client.pid();
    let mut conn = Conn {
        client,
        wakes,
        woken,
        wire,
        pid,
        server: Vec::new(),
        size,
    };
    // The session's desktop: wait for the first pixels, then for the drawing to stop.
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        let _ = conn.wakes.recv_timeout(Duration::from_millis(200));
        conn.events();
        if conn.take_damage() > 0 {
            break;
        }
    }
    conn.settle(Duration::from_secs(3), Duration::from_secs(30));
    conn.server = server_pids()
        .into_iter()
        .filter(|p| !before.contains(p))
        .collect();
    conn
}

fn signal(cfg: &Cfg, user: &str, what: &str) {
    std::fs::write(cfg.ctl.join(user).join(what), b"").expect("write a control file");
}

struct Run {
    mode: &'static str,
    size: (u16, u16),
    round: usize,
    phases: Vec<Phase>,
    latency_ms: Vec<f64>,
    helper_peak_kib: u64,
    server_pids: usize,
}

fn pct(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let i = ((s.len() - 1) as f64 * p).round() as usize;
    s[i]
}

fn run_one(cfg: &Cfg, user: &str, size: (u16, u16), pin: [u8; 32], legacy: bool) -> Run {
    std::fs::create_dir_all(cfg.ctl.join(user)).expect("control dir");
    for f in ["text", "video", "end"] {
        let _ = std::fs::remove_file(cfg.ctl.join(user).join(f));
    }
    let c = connect(cfg, user, size, pin, legacy);
    let mut phases = vec![c.measure("idle", IDLE)];
    let latency_ms = c.latency();
    c.settle(Duration::from_secs(1), Duration::from_secs(5));
    signal(cfg, user, "text");
    c.pump(Duration::from_secs(2));
    phases.push(c.measure("text", LOADED));
    signal(cfg, user, "video");
    c.pump(Duration::from_secs(3));
    phases.push(c.measure("video", LOADED));
    c.client.send(&Command::Visible(false));
    c.pump(Duration::from_secs(1));
    phases.push(c.measure("hidden", HIDDEN));
    c.client.send(&Command::Visible(true));
    phases.push(c.measure("shown", Duration::from_secs(3)));
    let helper_peak_kib = proc_status_kib(&c.pid.to_string(), "VmHWM:");
    signal(cfg, user, "end");
    c.client.disconnect();
    let _ = wait_for(&c.client, &c.wakes, 15, |u| matches!(u, Update::Exited(_)));
    Run {
        mode: if legacy { "legacy" } else { "gfx" },
        size: c.size,
        round: 0,
        phases,
        latency_ms,
        helper_peak_kib,
        server_pids: c.server.len(),
    }
}

fn report(cfg: &Cfg, runs: &[Run]) {
    let mut md = String::new();
    let mut jl = String::new();
    let _ = writeln!(
        md,
        "| mode | desktop | round | phase | s | server→client KiB/s | client→server KiB/s | frames/s | damaged Mpx/s | \
         helper CPU % | app CPU % | server CPU % | helper RSS MiB |"
    );
    let _ = writeln!(md, "|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    for r in runs {
        for p in &r.phases {
            let _ = writeln!(
                md,
                "| {} | {}x{} | {} | {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.2} | {:.1} | {:.1} | {:.1} | {:.1} |",
                r.mode,
                r.size.0,
                r.size.1,
                r.round,
                p.name,
                p.secs,
                p.to_client as f64 / 1024.0 / p.secs,
                p.to_server as f64 / 1024.0 / p.secs,
                p.frames as f64 / p.secs,
                p.damage_px as f64 / 1e6 / p.secs,
                p.helper_cpu,
                p.app_cpu,
                p.server_cpu,
                p.helper_rss_kib as f64 / 1024.0
            );
            let _ = writeln!(
                jl,
                "{{\"mode\":\"{}\",\"width\":{},\"height\":{},\"round\":{},\"phase\":\"{}\",\"secs\":{:.3},\
                 \"bytes_to_client\":{},\"bytes_to_server\":{},\"frames\":{},\"damage_px\":{},\
                 \"helper_cpu_pct\":{:.3},\"app_cpu_pct\":{:.3},\"server_cpu_pct\":{:.3},\"helper_rss_kib\":{}}}",
                r.mode,
                r.size.0,
                r.size.1,
                r.round,
                p.name,
                p.secs,
                p.to_client,
                p.to_server,
                p.frames,
                p.damage_px,
                p.helper_cpu,
                p.app_cpu,
                p.server_cpu,
                p.helper_rss_kib
            );
        }
    }
    let _ = writeln!(
        md,
        "\n| mode | desktop | round | key-to-echo median ms | p95 ms | echoes seen | helper peak RSS MiB | server pids |"
    );
    let _ = writeln!(md, "|---|---|---|---|---|---|---|---|");
    for r in runs {
        let _ = writeln!(
            md,
            "| {} | {}x{} | {} | {:.1} | {:.1} | {}/{} | {:.1} | {} |",
            r.mode,
            r.size.0,
            r.size.1,
            r.round,
            pct(&r.latency_ms, 0.5),
            pct(&r.latency_ms, 0.95),
            r.latency_ms.len(),
            KEYS,
            r.helper_peak_kib as f64 / 1024.0,
            r.server_pids
        );
        let _ = writeln!(
            jl,
            "{{\"mode\":\"{}\",\"width\":{},\"height\":{},\"round\":{},\"latency_ms\":[{}],\"helper_peak_kib\":{}}}",
            r.mode,
            r.size.0,
            r.size.1,
            r.round,
            r.latency_ms
                .iter()
                .map(|v| format!("{v:.2}"))
                .collect::<Vec<_>>()
                .join(","),
            r.helper_peak_kib
        );
    }
    std::fs::create_dir_all(&cfg.out).expect("out dir");
    std::fs::write(cfg.out.join("results.md"), &md).expect("results.md");
    std::fs::write(cfg.out.join("results.jsonl"), &jl).expect("results.jsonl");
    println!("{md}");
}

#[test]
#[ignore = "needs xrdp 0.10 with xorgxrdp: benchmarks/rdp-gfx/run.sh (CI workflow rdp-bench)"]
fn gfx_vs_legacy() {
    let Some(cfg) = cfg() else { return };
    if !cfg!(target_os = "linux") {
        panic!("the benchmark reads /proc: Linux only");
    }
    let need = cfg.rounds * cfg.sizes.len() * 2;
    assert!(
        cfg.users.len() >= need,
        "{need} users needed (one session per connection), got {}",
        cfg.users.len()
    );
    let pin = first_use_pin(&cfg);
    let mut runs = Vec::new();
    let mut users = cfg.users.iter();
    for round in 0..cfg.rounds {
        for &size in &cfg.sizes {
            // Alternate which mode goes first, so a drift over the job does not favour one of them.
            let order = if round % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            };
            for legacy in order {
                let user = users.next().expect("a user per connection");
                eprintln!(
                    "round {round}, {}x{}, {}: {user}",
                    size.0,
                    size.1,
                    if legacy { "legacy" } else { "gfx" }
                );
                let mut r = run_one(&cfg, user, size, pin, legacy);
                r.round = round;
                runs.push(r);
            }
        }
    }
    report(&cfg, &runs);

    // What must hold whatever the numbers: every connection drew, idle costs (next to) nothing, and the echo of a
    // key press arrived.
    for r in &runs {
        let idle = &r.phases[0];
        assert!(
            idle.helper_cpu <= 2.0,
            "{} {}x{}: helper CPU {:.2} % on a static desktop",
            r.mode,
            r.size.0,
            r.size.1,
            idle.helper_cpu
        );
        assert!(
            r.latency_ms.len() >= KEYS * 9 / 10,
            "{} {}x{}: only {} of {KEYS} key presses drew anything",
            r.mode,
            r.size.0,
            r.size.1,
            r.latency_ms.len()
        );
        let video = r.phases.iter().find(|p| p.name == "video").expect("video");
        assert!(
            video.frames > 0 && video.damage_px > 0,
            "{} {}x{}: no frames during the video phase",
            r.mode,
            r.size.0,
            r.size.1
        );
    }
}
