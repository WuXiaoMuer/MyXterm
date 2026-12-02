//! Counting-allocator check for the terminal side of a rendered frame (F-PERF-1, RENDERER_DAMAGE_R1): once the
//! snapshot's buffers have their working size, `Session::snapshot_into` allocates nothing, whether nothing changed,
//! one row changed, the screen scrolled or the whole screen was rewritten; and it hands out new row versions only
//! for rows whose content changed. The renderer's row cache hit path allocates nothing either.
//!
//! Not covered (stated in docs/performance/RESULTS_RENDERER_2026-12-02.md): frames while a find is active (its
//! regex pass over the view runs per frame), and GPUI's own shaping and scene building.

mod support;

use myxterm_terminal::{Palette, RowCache, Snapshot};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use support::Mem;

struct Counting;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        // SAFETY: forwarded to the system allocator with the caller's layout.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        // SAFETY: forwarded to the system allocator with the caller's layout.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new: usize) -> *mut u8 {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        // SAFETY: forwarded to the system allocator.
        unsafe { System.realloc(ptr, layout, new) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn allocations<R>(f: impl FnOnce() -> R) -> (usize, R) {
    let before = ALLOCS.with(Cell::get);
    let r = f();
    (ALLOCS.with(Cell::get) - before, r)
}

const COLS: u16 = 120;
const ROWS: u16 = 40;

fn plain_row(seed: usize) -> String {
    (0..119)
        .map(|i| (b'a' + ((i * 7 + seed * 11 + seed / 26) % 26) as u8) as char)
        .collect()
}

fn colour_row(seed: usize) -> String {
    let mut s = String::new();
    for i in 0..19 {
        s.push_str(&format!(
            "\x1b[38;5;{}m\x1b[48;5;{}mabcdef\x1b[0m",
            16 + (i + seed) % 200,
            232 + (i * 3 + seed) % 20
        ));
    }
    s
}

fn cjk_row(seed: usize) -> String {
    let wide = ['漢', '字', 'か', 'な', '交', 'じ'];
    (0..59).map(|i| wide[(i + seed) % wide.len()]).collect()
}

fn screen(row: fn(usize) -> String, seed: usize) -> Vec<u8> {
    let mut out = String::from("\x1b[H");
    for r in 0..usize::from(ROWS) {
        out.push_str(&row(seed * 100 + r));
        out.push_str("\x1b[K");
        if r + 1 < usize::from(ROWS) {
            out.push_str("\r\n");
        }
    }
    out.into_bytes()
}

#[test]
fn an_unchanged_frame_allocates_nothing_and_changes_no_row() {
    let mut m = Mem::open(COLS, ROWS);
    let palette = Palette::default();
    let mut snap = Snapshot::default();
    m.write(&screen(colour_row, 1));
    assert_eq!(
        m.session.snapshot_into(&palette, &mut snap),
        usize::from(ROWS)
    );
    // Warm-up: the first damaged-row check sizes the snapshot's spare row.
    assert_eq!(m.session.snapshot_into(&palette, &mut snap), 0);
    for _ in 0..50 {
        let (n, changed) = allocations(|| m.session.snapshot_into(&palette, &mut snap));
        assert_eq!(n, 0, "allocations in an unchanged frame");
        assert_eq!(changed, 0, "rows reported changed in an unchanged frame");
    }
}

#[test]
fn changed_rows_scrolls_and_full_screens_allocate_nothing_after_warm_up() {
    let palette = Palette::default();
    for (name, row) in [
        ("plain", plain_row as fn(usize) -> String),
        ("colour", colour_row),
        ("cjk", cjk_row),
    ] {
        let mut m = Mem::open(COLS, ROWS);
        let mut snap = Snapshot::default();
        // Warm-up: buffers reach their working size; scrollback fills so rows are recycled.
        for seed in 0..3 {
            m.write(&screen(row, seed));
            m.session.snapshot_into(&palette, &mut snap);
        }
        // One row rewritten (a status line / typing).
        for seed in 0..20 {
            let mut input = format!("\x1b[{};1H", ROWS / 2).into_bytes();
            input.extend_from_slice(row(1000 + seed).as_bytes());
            m.write(&input);
            let (n, changed) = allocations(|| m.session.snapshot_into(&palette, &mut snap));
            assert_eq!(n, 0, "{name}: allocations for one changed row");
            assert_eq!(
                changed, 1,
                "{name}: only the rewritten row has a new version"
            );
        }
        // Scrolling by one line: every row moved.
        m.write(format!("\x1b[{ROWS};1H").as_bytes());
        m.session.snapshot_into(&palette, &mut snap);
        for seed in 0..20 {
            let mut input = b"\r\n".to_vec();
            input.extend_from_slice(row(2000 + seed).as_bytes());
            m.write(&input);
            let (n, changed) = allocations(|| m.session.snapshot_into(&palette, &mut snap));
            assert_eq!(n, 0, "{name}: allocations for a scrolled screen");
            assert_eq!(changed, usize::from(ROWS), "{name}: every row moved");
        }
        // The whole screen rewritten.
        for seed in 0..5 {
            m.write(&screen(row, 3000 + seed));
            let (n, _) = allocations(|| m.session.snapshot_into(&palette, &mut snap));
            assert_eq!(n, 0, "{name}: allocations for a rewritten screen");
        }
    }
}

#[test]
fn selection_changes_refill_only_the_rows_involved_without_allocating() {
    let mut m = Mem::open(COLS, ROWS);
    let palette = Palette::default();
    let mut snap = Snapshot::default();
    m.write(&screen(plain_row, 1));
    m.session.snapshot_into(&palette, &mut snap);
    // Warm-up: the same selection once, so the rows' run buffers have their working size.
    for _ in 0..2 {
        m.session
            .selection_start(2, 3, myxterm_terminal::SelectKind::Simple);
        m.session.selection_update(10, 5);
        m.session.snapshot_into(&palette, &mut snap);
        m.session.selection_update(10, 4);
        m.session.snapshot_into(&palette, &mut snap);
        m.session.selection_clear();
        m.session.snapshot_into(&palette, &mut snap);
    }
    m.session
        .selection_start(2, 3, myxterm_terminal::SelectKind::Simple);
    m.session.selection_update(10, 5);
    let (n, changed) = allocations(|| m.session.snapshot_into(&palette, &mut snap));
    assert_eq!(n, 0);
    assert_eq!(changed, 3, "rows 3..=5 are selected");
    assert!(snap.lines[4].runs.iter().any(|r| r.selected));
    m.session.selection_update(10, 4);
    let (n, changed) = allocations(|| m.session.snapshot_into(&palette, &mut snap));
    assert_eq!(n, 0);
    assert_eq!(
        changed, 2,
        "row 5 lost its selection and row 4 now ends at column 10"
    );
    m.session.selection_clear();
    let (n, changed) = allocations(|| m.session.snapshot_into(&palette, &mut snap));
    assert_eq!(n, 0);
    assert_eq!(changed, 2);
    assert!(
        snap.lines
            .iter()
            .all(|l| l.runs.iter().all(|r| !r.selected))
    );
}

#[test]
fn the_row_cache_hit_path_allocates_nothing() {
    let mut m = Mem::open(COLS, ROWS);
    let palette = Palette::default();
    let mut snap = Snapshot::default();
    m.write(&screen(colour_row, 1));
    m.session.snapshot_into(&palette, &mut snap);
    m.session.snapshot_into(&palette, &mut snap);
    let mut cache: RowCache<(u32, u32), String> = RowCache::default();
    let key = (14, 120);
    let frame = |cache: &mut RowCache<(u32, u32), String>, snap: &Snapshot| {
        cache.begin(&key, snap.lines.len());
        let mut total = 0;
        for (row, line) in snap.lines.iter().enumerate() {
            total += cache
                .row(row, line, |l| l.text.clone())
                .map_or(0, String::len);
        }
        total
    };
    frame(&mut cache, &snap);
    assert_eq!(cache.take_built(), usize::from(ROWS));
    for _ in 0..20 {
        let (n, _) = allocations(|| {
            m.session.snapshot_into(&palette, &mut snap);
            frame(&mut cache, &snap)
        });
        assert_eq!(n, 0, "an unchanged frame through snapshot and row cache");
        assert_eq!(cache.take_built(), 0);
    }
    let mut input = format!("\x1b[{};1H", ROWS / 2).into_bytes();
    input.extend_from_slice(colour_row(77).as_bytes());
    m.write(&input);
    m.session.snapshot_into(&palette, &mut snap);
    frame(&mut cache, &snap);
    assert_eq!(cache.take_built(), 1, "only the changed row is built again");
}

#[test]
fn a_flood_of_titles_bells_and_output_sends_a_bounded_number_of_notices() {
    use std::sync::atomic::Ordering;
    let mut m = Mem::open(COLS, ROWS);
    let mut flood = Vec::new();
    for i in 0..100_000 {
        flood.extend_from_slice(format!("\x1b]0;title {i}\x07\x07x").as_bytes());
    }
    let long = format!("\x1b]2;{}\x07", "t".repeat(10_000));
    flood.extend_from_slice(long.as_bytes());
    m.write(&flood);
    // Nothing took anything yet: one notice of each kind, however many chunks and titles.
    assert_eq!(m.counts.title.load(Ordering::SeqCst), 1);
    assert_eq!(m.counts.bell.load(Ordering::SeqCst), 1);
    assert_eq!(m.counts.damage.load(Ordering::SeqCst), 1);
    let title = m.session.take_title().expect("latest title");
    assert_eq!(title.chars().count(), myxterm_terminal::MAX_TITLE_CHARS);
    assert!(m.session.take_title().is_none(), "latest only");
    assert!(m.session.take_bell());
    // Taken: the next ones are announced again, once.
    m.write(b"\x1b]0;again\x07\x1b]0;and again\x07");
    assert_eq!(m.counts.title.load(Ordering::SeqCst), 2);
    assert_eq!(m.session.take_title().as_deref(), Some("and again"));
    m.session
        .snapshot_into(&Palette::default(), &mut Snapshot::default());
    m.write(b"y");
    m.write(b"z");
    assert_eq!(
        m.counts.damage.load(Ordering::SeqCst),
        2,
        "re-armed by the frame"
    );
}

#[test]
fn a_clipboard_write_is_announced_on_its_own_with_its_time() {
    use std::sync::atomic::Ordering;
    let mut m = Mem::open(COLS, ROWS);
    // Output before it: Damage is pending (no frame taken), the clipboard still gets its own notice.
    m.write(b"output");
    let before = std::time::Instant::now();
    m.write(b"\x1b]52;c;aGVsbG8=\x07");
    assert_eq!(m.counts.clipboard.load(Ordering::SeqCst), 1);
    let req = m.session.take_clipboard_request().expect("request");
    assert_eq!(req.text, "hello");
    assert!(req.at >= before);
    assert!(m.session.take_clipboard_request().is_none());
}
