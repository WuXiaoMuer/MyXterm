//! THROWAWAY M02 gate 2: headless benchmark of `alacritty_terminal` 0.26 as the VT engine.
//! Measures parser+grid throughput on the mxbench corpora (budget row 9) and live heap bytes per 100k lines of
//! scrollback (budget row 19). Usage: engine-bench <corpus-file>... (generate with `mxbench corpus`).

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// Counting allocator: live heap bytes, to measure scrollback memory precisely (not RSS noise).
struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
// SAFETY: forwards every call to the system allocator unchanged; only adds atomic bookkeeping.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            LIVE.fetch_add(l.size(), Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        LIVE.fetch_sub(l.size(), Ordering::Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            LIVE.fetch_add(new, Ordering::Relaxed);
            LIVE.fetch_sub(l.size(), Ordering::Relaxed);
        }
        q
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

struct Size {
    cols: usize,
    lines: usize,
}
impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

fn term(history: usize) -> Term<VoidListener> {
    let config = Config { scrolling_history: history, ..Config::default() };
    Term::new(config, &Size { cols: 120, lines: 40 }, VoidListener)
}

fn feed(t: &mut Term<VoidListener>, p: &mut Processor<StdSyncHandler>, data: &[u8]) {
    for chunk in data.chunks(64 * 1024) {
        p.advance(t, chunk);
    }
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    println!("| Corpus | Size | MB/s (median of 5) | min | max |\n|---|---|---|---|---|");
    for path in &files {
        let data = std::fs::read(path).expect("read corpus");
        let mut runs: Vec<f64> = (0..5)
            .map(|_| {
                let mut t = term(10_000);
                let mut p = Processor::<StdSyncHandler>::new();
                let start = Instant::now();
                feed(&mut t, &mut p, &data);
                std::hint::black_box(&t);
                data.len() as f64 / start.elapsed().as_secs_f64() / 1e6
            })
            .collect();
        runs.sort_by(f64::total_cmp);
        let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy();
        println!("| {name} | {} MiB | **{:.0}** | {:.0} | {:.0} |", data.len() >> 20, runs[2], runs[0], runs[4]);
    }

    // Parser ceiling: the bare `vte` state machine with a no-op performer (no grid).
    struct Noop(u64);
    impl alacritty_terminal::vte::Perform for Noop {
        fn print(&mut self, c: char) {
            self.0 = self.0.wrapping_add(c as u64);
        }
        fn execute(&mut self, b: u8) {
            self.0 = self.0.wrapping_add(b as u64);
        }
    }
    println!("\n| Corpus | bare vte parser MB/s (median of 5) |\n|---|---|");
    for path in &files {
        let data = std::fs::read(path).expect("read corpus");
        let mut runs: Vec<f64> = (0..5)
            .map(|_| {
                let mut parser = alacritty_terminal::vte::Parser::new();
                let mut sink = Noop(0);
                let start = Instant::now();
                for chunk in data.chunks(64 * 1024) {
                    parser.advance(&mut sink, chunk);
                }
                std::hint::black_box(sink.0);
                data.len() as f64 / start.elapsed().as_secs_f64() / 1e6
            })
            .collect();
        runs.sort_by(f64::total_cmp);
        let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy();
        println!("| {name} | **{:.0}** |", runs[2]);
    }

    // Scrollback memory: 100k lines of ~80-char log text at 120 columns.
    let line = b"Nov 27 10:52:06 fw-edge-01 kernel: [UFW BLOCK] IN=eth0 OUT= SRC=10.20.4.17 DST=10.20.0.1 PROTO=TCP\r\n";
    let mut data = Vec::with_capacity(line.len() * 100_000);
    for _ in 0..100_000 {
        data.extend_from_slice(line);
    }
    let before = LIVE.load(Ordering::Relaxed);
    let mut t = term(100_000);
    let mut p = Processor::<StdSyncHandler>::new();
    feed(&mut t, &mut p, &data);
    let after = LIVE.load(Ordering::Relaxed);
    let hist = t.grid().history_size();
    println!(
        "\nScrollback: {hist} history lines (+40 screen) at 120 cols, line length {} chars: live heap {:.1} MiB → {:.1} MiB per 100k lines \
         (budget ≤ 25 MB, fail > 60 MB); cell size {} bytes",
        line.len() - 2,
        (after - before) as f64 / 1_048_576.0,
        (after - before) as f64 / 1_048_576.0 * 100_000.0 / hist.max(1) as f64,
        std::mem::size_of::<alacritty_terminal::term::cell::Cell>()
    );
    drop(t);
}
