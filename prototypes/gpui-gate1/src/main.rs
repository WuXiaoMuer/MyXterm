//! THROWAWAY gate-1 probe: one window with a 120×40 block of monospace text (a fake terminal screen).
//! `--exit-after-first-frame` quits right after the first render, for start-up timing with hyperfine.

use gpui::{App, Bounds, Context, SharedString, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size};
use gpui_platform::application;
use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();

struct Screen {
    lines: Vec<SharedString>,
    exit_after_first_frame: bool,
    frames: u32,
}

impl Render for Screen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frames += 1;
        if self.frames == 1 {
            let ms = START.get().map(|s| s.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0);
            eprintln!("gate1: first render at {ms:.1} ms after main");
            if self.exit_after_first_frame {
                cx.defer(|cx| cx.quit());
            }
        }
        div()
            .size_full()
            .bg(rgb(0x101319))
            .text_color(rgb(0xe5e9f0))
            .font_family("Menlo")
            .text_size(px(13.0))
            .flex()
            .flex_col()
            .children(self.lines.iter().cloned())
    }
}

fn main() {
    START.get_or_init(Instant::now);
    let exit_after_first_frame = std::env::args().any(|a| a == "--exit-after-first-frame");
    let lines: Vec<SharedString> = (0..40)
        .map(|i| format!("{i:>3} fw-edge-01 kernel: [UFW BLOCK] IN=eth0 SRC=10.20.4.{i} DST=10.20.0.1 PROTO=TCP SPT=443 DPT=5{i:03}").into())
        .collect();
    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1100.), px(700.0)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            move |_, cx| cx.new(|_| Screen { lines, exit_after_first_frame, frames: 0 }),
        )
        .expect("open window");
        cx.activate(true);
    });
}
