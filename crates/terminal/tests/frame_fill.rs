//! What a row looks like, checked against hand-written expectations (the differential test compares two fills that
//! share their row code, so it can't see a mistake in that code; RENDERER_DAMAGE_R2 S2).

mod support;

use myxterm_terminal::{Palette, SearchOptions, Snapshot};
use support::Mem;

#[test]
fn a_find_match_wrapped_over_two_rows_is_highlighted_on_both() {
    let mut m = Mem::open(20, 5);
    // 17 x then "needle": "nee" ends row 0, "dle" starts row 1 (soft wrap).
    m.write(format!("{}needle", "x".repeat(17)).as_bytes());
    m.session
        .find("needle", SearchOptions::default())
        .expect("find");
    let palette = Palette::default();
    let mut snap = Snapshot::default();
    m.session.snapshot_into(&palette, &mut snap);
    let highlighted = |row: usize| -> String {
        let line = &snap.lines[row];
        let mut out = String::new();
        let mut at = 0;
        for run in &line.runs {
            if run.bg == Some(palette.search_current) || run.bg == Some(palette.search_match) {
                out.push_str(&line.text[at..at + run.len]);
            }
            at += run.len;
        }
        out
    };
    assert_eq!(highlighted(0), "nee");
    assert_eq!(highlighted(1), "dle");
    // And the fresh build agrees.
    let fresh = m.session.snapshot(&palette);
    assert!(fresh.lines[0].same_content(&snap.lines[0]));
    assert!(fresh.lines[1].same_content(&snap.lines[1]));
}

#[test]
fn a_wide_character_that_wraps_leaves_a_blank_at_the_margin() {
    let mut m = Mem::open(10, 3);
    // Nine cells, then a wide character that doesn't fit in the last one: it goes to the next row.
    m.write("123456789漢".as_bytes());
    let mut snap = Snapshot::default();
    m.session.snapshot_into(&Palette::default(), &mut snap);
    assert_eq!(
        snap.lines[0].text, "123456789 ",
        "the margin cell shows as a blank"
    );
    assert!(snap.lines[1].text.starts_with('漢'));
    // The wide character takes two cells: 漢 + 8 blanks fill the 10 columns.
    assert_eq!(snap.lines[1].text.chars().count(), 9);
    // Overwriting it clears the margin flag in row 0 without damaging row 0: the row must not change.
    m.write(b"\x1b[2;1Hab");
    let before = snap.lines[0].version;
    m.session.snapshot_into(&Palette::default(), &mut snap);
    assert_eq!(snap.lines[0].text, "123456789 ");
    assert_eq!(snap.lines[0].version, before);
    assert!(snap.lines[1].text.starts_with("ab"));
}
