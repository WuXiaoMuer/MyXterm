//! THROWAWAY grid prototype for ADR-0001. Implements just enough VT for the mxbench corpora (print, CR/LF/BS/TAB,
//! SGR, CUP, EL/ED, alt screen 1049, autowrap) with the proposed memory layout:
//! - 8-byte cells, 16-bit interned style ids, trailing blanks never stored (rows are only as long as written);
//! - hot ring of recent scrollback rows; rows leaving it are serialized (UTF-8 + style runs) into 64 KiB blocks, LZ4-compressed.
//! Measures parse+grid MB/s (budget row 9) and bytes per 100k lines of scrollback (budget row 19).

use std::collections::{HashMap, VecDeque};
use std::time::Instant;
use unicode_width::UnicodeWidthChar;
use vte::{Params, Parser, Perform};

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Style {
    fg: u32, // 0 = default, 1..=256 = indexed+1, 0x1_000000 | rgb = true colour
    bg: u32,
    flags: u8, // bold, italic, underline, inverse…
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Cell {
    ch: u32,    // char (graphemes beyond one char would go to a side table; not needed here)
    style: u16, // interned
    flags: u16, // 1 = wide, 2 = wide spacer
}
const _: () = assert!(std::mem::size_of::<Cell>() == 8);
const BLANK: Cell = Cell { ch: ' ' as u32, style: 0, flags: 0 };

#[derive(Default, Clone)]
struct Row {
    cells: Vec<Cell>, // trimmed: never longer than the last written column
    wrapped: bool,
}

struct Cold {
    blocks: Vec<Vec<u8>>, // LZ4-compressed 64 KiB blocks
    open: Vec<u8>,
    lines: usize,
}

impl Cold {
    fn push(&mut self, row: &Row) {
        // logical line encoding: varint style-run count, (style u16, run len varint, utf8 bytes)…, wrapped flag
        let mut runs: Vec<(u16, usize, usize)> = Vec::new(); // (style, start, end) over cells
        for (i, c) in row.cells.iter().enumerate() {
            if c.flags & 2 != 0 {
                continue;
            }
            match runs.last_mut() {
                Some(r) if r.0 == c.style => r.2 = i + 1,
                _ => runs.push((c.style, i, i + 1)),
            }
        }
        varint(&mut self.open, runs.len() as u64);
        let mut text = [0u8; 4];
        for &(style, start, end) in &runs {
            self.open.extend_from_slice(&style.to_le_bytes());
            let cells = &row.cells[start..end];
            let len: usize = cells
                .iter()
                .filter(|c| c.flags & 2 == 0)
                .map(|c| char::from_u32(c.ch).map_or(1, char::len_utf8))
                .sum();
            varint(&mut self.open, len as u64);
            for c in cells {
                if c.flags & 2 != 0 {
                    continue;
                }
                if c.ch < 0x80 {
                    self.open.push(c.ch as u8);
                } else {
                    let ch = char::from_u32(c.ch).unwrap_or(' ');
                    self.open.extend_from_slice(ch.encode_utf8(&mut text).as_bytes());
                }
            }
        }
        self.open.push(row.wrapped as u8);
        self.lines += 1;
        if self.open.len() >= 64 * 1024 {
            self.seal();
        }
    }
    fn seal(&mut self) {
        if !self.open.is_empty() {
            self.blocks.push(lz4_flex::compress_prepend_size(&self.open));
            self.open.clear();
        }
    }
    fn bytes(&self) -> usize {
        self.blocks.iter().map(|b| b.capacity()).sum::<usize>() + self.open.capacity() + self.blocks.capacity() * 24
    }
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

struct Grid {
    cols: usize,
    lines: usize,
    screen: Vec<Row>,
    alt: Option<Vec<Row>>,
    cx: usize,
    cy: usize,
    pending_wrap: bool,
    style: Style,
    style_id: u16,
    styles: HashMap<Style, u16>,
    hot: VecDeque<Row>,
    hot_cap: usize,
    cold: Cold,
    history_cap: usize,
}

impl Grid {
    fn new(cols: usize, lines: usize, hot_cap: usize, history_cap: usize) -> Grid {
        let mut styles = HashMap::new();
        styles.insert(Style::default(), 0);
        Grid {
            cols,
            lines,
            screen: vec![Row::default(); lines],
            alt: None,
            cx: 0,
            cy: 0,
            pending_wrap: false,
            style: Style::default(),
            style_id: 0,
            styles,
            hot: VecDeque::with_capacity(hot_cap),
            hot_cap,
            cold: Cold { blocks: Vec::new(), open: Vec::with_capacity(70 * 1024), lines: 0 },
            history_cap,
        }
    }

    fn intern(&mut self) {
        let next = self.styles.len() as u16;
        self.style_id = *self.styles.entry(self.style).or_insert(next);
    }

    fn scroll_up(&mut self) {
        self.screen.rotate_left(1);
        let last = self.lines - 1;
        if self.alt.is_none() {
            // Only the primary screen feeds scrollback. Recycle the row evicted from the hot tier
            // as the new bottom line, so steady-state scrolling allocates nothing.
            let mut fresh = Row::default();
            if self.hot.len() == self.hot_cap
                && let Some(mut old) = self.hot.pop_front()
            {
                if self.cold.lines < self.history_cap {
                    self.cold.push(&old);
                }
                old.cells.clear();
                old.wrapped = false;
                fresh = old;
            }
            let top = std::mem::replace(&mut self.screen[last], fresh);
            self.hot.push_back(top);
        } else {
            self.screen[last].cells.clear();
            self.screen[last].wrapped = false;
        }
    }

    fn newline(&mut self) {
        if self.cy + 1 >= self.lines {
            self.scroll_up();
        } else {
            self.cy += 1;
        }
    }

    #[inline]
    fn put(&mut self, c: char) {
        let w = if (c as u32) < 0x7f { 1 } else { UnicodeWidthChar::width(c).unwrap_or(1).max(1) };
        if self.pending_wrap || self.cx + w > self.cols {
            self.screen[self.cy].wrapped = true;
            self.cx = 0;
            self.pending_wrap = false;
            self.newline();
        }
        let style = self.style_id;
        let row = &mut self.screen[self.cy].cells;
        if row.len() < self.cx + w {
            row.resize(self.cx + w, BLANK);
        }
        row[self.cx] = Cell { ch: c as u32, style, flags: if w == 2 { 1 } else { 0 } };
        if w == 2 {
            row[self.cx + 1] = Cell { ch: 0, style, flags: 2 };
        }
        self.cx += w;
        if self.cx >= self.cols {
            self.cx = self.cols - 1;
            self.pending_wrap = true;
        }
    }

    fn sgr(&mut self, params: &Params) {
        let mut it = params.iter().map(|p| p.first().copied().unwrap_or(0));
        let mut any = false;
        while let Some(p) = it.next() {
            any = true;
            match p {
                0 => self.style = Style::default(),
                1 => self.style.flags |= 1,
                3 => self.style.flags |= 2,
                4 => self.style.flags |= 4,
                7 => self.style.flags |= 8,
                22 => self.style.flags &= !1,
                30..=37 => self.style.fg = u32::from(p - 30) + 1,
                39 => self.style.fg = 0,
                40..=47 => self.style.bg = u32::from(p - 40) + 1,
                49 => self.style.bg = 0,
                38 | 48 => {
                    let v = match it.next() {
                        Some(5) => it.next().map(|n| u32::from(n) + 1).unwrap_or(0),
                        Some(2) => {
                            let (r, g, b) = (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0));
                            0x100_0000 | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
                        }
                        _ => 0,
                    };
                    if p == 38 { self.style.fg = v } else { self.style.bg = v }
                }
                _ => {}
            }
        }
        if !any {
            self.style = Style::default();
        }
        self.intern();
    }
}

impl Perform for Grid {
    #[inline]
    fn print(&mut self, c: char) {
        self.put(c);
    }
    fn execute(&mut self, b: u8) {
        match b {
            b'\n' | 0x0b | 0x0c => {
                self.pending_wrap = false;
                self.newline()
            }
            b'\r' => {
                self.cx = 0;
                self.pending_wrap = false;
            }
            0x08 => self.cx = self.cx.saturating_sub(1),
            b'\t' => self.cx = ((self.cx / 8 + 1) * 8).min(self.cols - 1),
            _ => {}
        }
    }
    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        let first = |d: u16| params.iter().next().and_then(|p| p.first().copied()).filter(|v| *v != 0).unwrap_or(d);
        match (action, intermediates) {
            ('m', []) => self.sgr(params),
            ('H' | 'f', []) => {
                let mut it = params.iter().map(|p| p.first().copied().unwrap_or(1).max(1));
                self.cy = (usize::from(it.next().unwrap_or(1)) - 1).min(self.lines - 1);
                self.cx = (usize::from(it.next().unwrap_or(1)) - 1).min(self.cols - 1);
                self.pending_wrap = false;
            }
            ('K', []) => {
                let row = &mut self.screen[self.cy].cells;
                match first(0) {
                    1 => row.iter_mut().take(self.cx + 1).for_each(|c| *c = BLANK),
                    2 => row.clear(),
                    _ => row.truncate(self.cx),
                }
            }
            ('J', []) if first(0) == 2 => self.screen.iter_mut().for_each(|r| r.cells.clear()),
            ('h' | 'l', [b'?']) if first(0) == 1049 => {
                if action == 'h' && self.alt.is_none() {
                    let primary = std::mem::replace(&mut self.screen, vec![Row::default(); self.lines]);
                    self.alt = Some(primary);
                } else if action == 'l' {
                    if let Some(p) = self.alt.take() {
                        self.screen = p;
                    }
                }
            }
            _ => {}
        }
    }
}

fn hot_bytes(g: &Grid) -> usize {
    g.hot.iter().map(|r| r.cells.capacity() * 8 + std::mem::size_of::<Row>()).sum::<usize>()
        + g.screen.iter().map(|r| r.cells.capacity() * 8).sum::<usize>()
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    println!("| Corpus | MB/s parse+grid (median of 5) | min | max |\n|---|---|---|---|");
    for path in &files {
        let data = std::fs::read(path).expect("read corpus");
        let mut runs: Vec<f64> = (0..5)
            .map(|_| {
                let hot = std::env::var("HOT").ok().and_then(|v| v.parse().ok()).unwrap_or(2_000);
                let mut g = Grid::new(120, 40, hot, 10_000);
                let mut p = Parser::new();
                let t = Instant::now();
                for chunk in data.chunks(64 * 1024) {
                    p.advance(&mut g, chunk);
                }
                std::hint::black_box(&g);
                data.len() as f64 / t.elapsed().as_secs_f64() / 1e6
            })
            .collect();
        runs.sort_by(f64::total_cmp);
        let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy();
        println!("| {name} | **{:.0}** | {:.0} | {:.0} |", runs[2], runs[0], runs[4]);
    }

    let line = b"Nov 27 10:52:06 fw-edge-01 kernel: [UFW BLOCK] IN=eth0 OUT= SRC=10.20.4.17 DST=10.20.0.1 PROTO=TCP\r\n";
    let mut g = Grid::new(120, 40, 2_000, 1_000_000);
    let mut p = Parser::new();
    for i in 0..100_000u32 {
        // vary the line a little so compression isn't unrealistically perfect
        let s = format!("{:>6} ", i);
        p.advance(&mut g, s.as_bytes());
        p.advance(&mut g, line);
    }
    g.cold.seal();
    let total = g.cold.bytes() + hot_bytes(&g);
    println!(
        "\nScrollback: {} cold + {} hot lines at 120 cols, ~105-char log lines: cold {:.2} MiB in {} blocks + hot {:.2} MiB = **{:.2} MiB per 100k lines** (budget ≤ 25 MB, stretch ≤ 10 MB); cell = {} bytes",
        g.cold.lines,
        g.hot.len(),
        g.cold.bytes() as f64 / 1_048_576.0,
        g.cold.blocks.len(),
        hot_bytes(&g) as f64 / 1_048_576.0,
        total as f64 / 1_048_576.0,
        std::mem::size_of::<Cell>()
    );
}
