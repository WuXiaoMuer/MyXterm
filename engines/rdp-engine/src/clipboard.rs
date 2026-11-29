//! The `CLIPRDR` static channel (MS-RDPECLIP) as a bridge to the app (docs/design/RDP_CLIPBOARD.md, review
//! RDP_CLIPBOARD_R1).
//!
//! The helper never touches the OS clipboard or the file system for clipboard data: the backend below only records
//! what the channel asked for ([`Action`]s for the server, [`Event`]s for the app), and the session loop drains both
//! after every PDU, every app command and every deadline ([`Shared::take`]). Text only for now. The app enforces all
//! policy (what reaches the OS clipboard, what may be offered); the helper keeps its own bounds so a hostile server
//! can't make it queue work (R1 B2-B4):
//! - one remote fetch at a time; copies arriving meanwhile coalesce into one more fetch;
//! - one local-text request to the app at a time, answered within [`ANSWER_TIMEOUT`] or refused;
//! - a format-data response is accepted only while a fetch is outstanding and only up to the size cap.
//!
//! The channel isn't registered at all when the session's clipboard is Off (R1 B7), and with Text only no file
//! capabilities are advertised.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ironrdp_cliprdr::backend::CliprdrBackend;
use ironrdp_cliprdr::pdu::{
    ClipboardFormat, ClipboardFormatId, ClipboardGeneralCapabilityFlags, FileContentsRequest,
    FileContentsResponse, FormatDataRequest, FormatDataResponse, LockDataId,
    OwnedFormatDataResponse,
};
use myxterm_rdp::proto::{Event, MAX_CLIPBOARD_TEXT, clipboard_text_fits};

/// How long the app has to answer a NeedText, and the server to answer a fetch.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);

/// Something the channel must send to the server; done by the session loop with the session's processor.
#[derive(Debug)]
pub enum Action {
    /// Advertise the local clipboard (an empty list = "nothing to offer").
    Advertise(Vec<ClipboardFormat>),
    /// Ask the server for its clipboard in this format.
    Fetch(ClipboardFormatId),
    /// Answer the server's oldest FormatDataRequest.
    Answer(OwnedFormatDataResponse),
}

/// State shared between the backend (called inside IronRDP's channel processing) and the session loop.
#[derive(Debug, Default)]
pub struct Shared {
    actions: Vec<Action>,
    to_app: Vec<Event>,
    /// The channel finished its handshake.
    ready: bool,
    /// The app said its clipboard holds text, and the remote hasn't copied since.
    local_text: bool,
    /// The NeedText the app still has to answer: (id, deadline).
    need: Option<(u32, Instant)>,
    next_id: u32,
    /// A fetch of CF_UNICODETEXT is outstanding until this deadline.
    fetching: Option<Instant>,
    /// The remote copied again while a fetch was outstanding: fetch once more afterwards.
    refetch: bool,
}

impl Shared {
    /// Actions for the server and events for the app, in order.
    pub fn take(&mut self) -> (Vec<Action>, Vec<Event>) {
        (
            std::mem::take(&mut self.actions),
            std::mem::take(&mut self.to_app),
        )
    }

    /// The earliest deadline the session loop must wake up for (`None` = nothing outstanding: no timer, idle 0 %).
    pub fn deadline(&self) -> Option<Instant> {
        match (self.need.map(|n| n.1), self.fetching) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Expires what is overdue at `now`: an unanswered NeedText is refused to the server, a lost fetch is dropped.
    pub fn expire(&mut self, now: Instant) {
        if self.need.is_some_and(|(_, d)| d <= now) {
            self.need = None;
            self.actions
                .push(Action::Answer(OwnedFormatDataResponse::new_error()));
        }
        if self.fetching.is_some_and(|d| d <= now) {
            self.fetching = None;
            self.fetch_again_if_asked(now);
        }
    }

    /// The app's clipboard holds text: advertise it (again) when the channel is up.
    pub fn offer_text(&mut self) {
        self.local_text = true;
        if self.ready {
            self.actions.push(Action::Advertise(text_formats()));
        }
    }

    /// The app's answer to NeedText `id`. Anything not matching the outstanding request is ignored.
    pub fn answer_text(&mut self, id: u32, text: Option<String>) {
        if self.need.map(|n| n.0) != Some(id) {
            return;
        }
        self.need = None;
        let answer = match text {
            Some(t) if clipboard_text_fits(&t) => OwnedFormatDataResponse::new_unicode_string(&t),
            _ => OwnedFormatDataResponse::new_error(),
        };
        self.actions.push(Action::Answer(answer));
    }

    fn fetch_again_if_asked(&mut self, now: Instant) {
        if self.refetch {
            self.refetch = false;
            self.fetching = Some(now + ANSWER_TIMEOUT);
            self.actions
                .push(Action::Fetch(ClipboardFormatId::CF_UNICODETEXT));
        }
    }
}

fn text_formats() -> Vec<ClipboardFormat> {
    vec![ClipboardFormat::new(ClipboardFormatId::CF_UNICODETEXT)]
}

/// The most UTF-16 bytes a remote text answer may have: more can't decode to at most [`MAX_CLIPBOARD_TEXT`] bytes of
/// UTF-8, so larger answers are refused before decoding.
const MAX_TEXT_WIRE: usize = MAX_CLIPBOARD_TEXT * 2 + 2;

/// Decodes a CF_UNICODETEXT answer: UTF-16LE up to the first NUL, invalid sequences replaced. `None` = too large.
pub fn decode_text(data: &[u8]) -> Option<String> {
    if data.len() > MAX_TEXT_WIRE {
        return None;
    }
    let units: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|u| *u != 0)
        .collect();
    let text = String::from_utf16_lossy(&units);
    clipboard_text_fits(&text).then_some(text)
}

#[derive(Debug)]
pub struct Bridge {
    shared: Arc<Mutex<Shared>>,
}

impl Bridge {
    pub fn new(shared: Arc<Mutex<Shared>>) -> Bridge {
        Bridge { shared }
    }

    fn with<R>(&self, f: impl FnOnce(&mut Shared) -> R) -> R {
        let mut g = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g)
    }
}

impl ironrdp_core::AsAny for Bridge {
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn core::any::Any {
        self
    }
}

impl CliprdrBackend for Bridge {
    fn temporary_directory(&self) -> &str {
        // Sent to the server in a Temporary Directory PDU: a fixed value, never a real local path (R1 B12).
        "C:\\Temp"
    }

    fn client_capabilities(&self) -> ClipboardGeneralCapabilityFlags {
        // Text only: no file-transfer capabilities are advertised (R1 B7).
        ClipboardGeneralCapabilityFlags::USE_LONG_FORMAT_NAMES
    }

    fn on_ready(&mut self) {
        self.with(|s| {
            s.ready = true;
            s.to_app.push(Event::ClipboardReady);
        });
    }

    fn on_request_format_list(&mut self) {
        // MS-RDPECLIP 1.3.2.1: the client sends its Format List once the channel is up, even when empty.
        self.with(|s| {
            let formats = if s.local_text {
                text_formats()
            } else {
                Vec::new()
            };
            s.actions.push(Action::Advertise(formats));
        });
    }

    fn on_process_negotiated_capabilities(&mut self, _: ClipboardGeneralCapabilityFlags) {}

    fn on_remote_copy(&mut self, formats: &[ClipboardFormat]) {
        let has_text = formats
            .iter()
            .any(|f| f.id() == ClipboardFormatId::CF_UNICODETEXT);
        self.with(|s| {
            // The remote owns the clipboard now: our advertisement is void.
            s.local_text = false;
            if !has_text {
                return;
            }
            if s.fetching.is_some() {
                s.refetch = true; // coalesce a flood of copies into one more fetch
            } else {
                s.fetching = Some(Instant::now() + ANSWER_TIMEOUT);
                s.actions
                    .push(Action::Fetch(ClipboardFormatId::CF_UNICODETEXT));
            }
        });
    }

    fn on_format_data_request(&mut self, request: FormatDataRequest) {
        self.with(|s| {
            let text = request.format == ClipboardFormatId::CF_UNICODETEXT;
            if !text || !s.local_text || s.need.is_some() {
                // Not advertised, or one request is already with the app: refuse at once (one at a time).
                s.actions
                    .push(Action::Answer(OwnedFormatDataResponse::new_error()));
                return;
            }
            s.next_id = s.next_id.wrapping_add(1);
            s.need = Some((s.next_id, Instant::now() + ANSWER_TIMEOUT));
            s.to_app.push(Event::NeedText { id: s.next_id });
        });
    }

    fn on_format_data_response(&mut self, response: FormatDataResponse<'_>) {
        self.with(|s| {
            if s.fetching.take().is_none() {
                return; // nothing asked (or it already timed out): ignore (R1 B4)
            }
            if !response.is_error() {
                match decode_text(response.data()) {
                    Some(t) => s.to_app.push(Event::RemoteText(t)),
                    None => s.to_app.push(Event::RemoteTextTooLarge),
                }
            }
            s.fetch_again_if_asked(Instant::now());
        });
    }

    fn on_file_contents_request(&mut self, _: FileContentsRequest) {
        // No file capabilities were advertised and no files offered; Cliprdr refuses these itself.
    }

    fn on_file_contents_response(&mut self, _: FileContentsResponse<'_>) {}

    fn on_lock(&mut self, _: LockDataId) {}

    fn on_unlock(&mut self, _: LockDataId) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bridge() -> (Bridge, Arc<Mutex<Shared>>) {
        let shared = Arc::new(Mutex::new(Shared::default()));
        (Bridge::new(shared.clone()), shared)
    }

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    fn text_request() -> FormatDataRequest {
        FormatDataRequest {
            format: ClipboardFormatId::CF_UNICODETEXT,
        }
    }

    #[test]
    fn text_decodes_to_the_first_nul_and_replaces_bad_surrogates() {
        assert_eq!(decode_text(&utf16("héllo\r\n🙂")).unwrap(), "héllo\r\n🙂");
        let mut bad = vec![0x00, 0xD8]; // lone high surrogate
        bad.extend(utf16("x"));
        assert_eq!(decode_text(&bad).unwrap(), "\u{FFFD}x");
        assert_eq!(decode_text(&[]).unwrap(), "");
        assert_eq!(decode_text(b"a").unwrap(), "", "odd byte ignored");
    }

    #[test]
    fn oversized_text_is_refused_before_decoding() {
        assert!(decode_text(&vec![b'a'; MAX_TEXT_WIRE + 2]).is_none());
        // Under the wire cap but over the UTF-8 cap after decoding (3-byte chars).
        let big: String = std::iter::repeat_n('€', MAX_CLIPBOARD_TEXT / 3 + 1).collect();
        assert!(decode_text(&utf16(&big)).is_none());
    }

    #[test]
    fn unsolicited_and_late_answers_are_ignored_and_copies_coalesce() {
        let (mut b, shared) = bridge();
        b.on_ready();
        b.on_format_data_response(FormatDataResponse::new_data(utf16("sneaky")));
        for _ in 0..50 {
            b.on_remote_copy(&text_formats()); // a flood while the first fetch is outstanding
        }
        b.on_format_data_response(FormatDataResponse::new_data(utf16("copied")));
        let (actions, events) = shared.lock().unwrap().take();
        let fetches = actions
            .iter()
            .filter(|a| matches!(a, Action::Fetch(_)))
            .count();
        assert_eq!(fetches, 2, "the first, plus one for the whole flood");
        assert_eq!(
            events,
            vec![Event::ClipboardReady, Event::RemoteText("copied".into())]
        );
        // The second fetch times out; its late answer is ignored.
        let mut s = shared.lock().unwrap();
        s.expire(Instant::now() + ANSWER_TIMEOUT * 2);
        assert!(s.deadline().is_none());
        drop(s);
        b.on_format_data_response(FormatDataResponse::new_data(utf16("late")));
        assert!(shared.lock().unwrap().take().1.is_empty());
    }

    #[test]
    fn local_text_is_asked_for_only_when_the_server_wants_it() {
        let (mut b, shared) = bridge();
        shared.lock().unwrap().offer_text();
        assert!(
            shared.lock().unwrap().take().0.is_empty(),
            "not before the channel is up"
        );
        b.on_ready();
        b.on_request_format_list();
        b.on_format_data_request(text_request());
        b.on_format_data_request(text_request()); // second while the first is with the app: refused
        b.on_format_data_request(FormatDataRequest {
            format: ClipboardFormatId::CF_DIB,
        });
        let (actions, events) = shared.lock().unwrap().take();
        assert!(matches!(&actions[0], Action::Advertise(f) if f.len() == 1));
        assert!(matches!(&actions[1], Action::Answer(r) if r.is_error()));
        assert!(matches!(&actions[2], Action::Answer(r) if r.is_error()));
        assert_eq!(events.last(), Some(&Event::NeedText { id: 1 }));
        let mut s = shared.lock().unwrap();
        s.answer_text(99, Some("wrong id".into()));
        assert!(s.take().0.is_empty());
        s.answer_text(1, Some("from mac".into()));
        match &s.take().0[0] {
            Action::Answer(r) => assert_eq!(r.to_unicode_string().unwrap(), "from mac"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_unanswered_need_is_refused_at_the_deadline_and_a_remote_copy_voids_the_offer() {
        let (mut b, shared) = bridge();
        b.on_ready();
        shared.lock().unwrap().offer_text();
        b.on_format_data_request(text_request());
        let mut s = shared.lock().unwrap();
        s.take();
        let d = s.deadline().unwrap();
        s.expire(d);
        assert!(matches!(&s.take().0[..], [Action::Answer(r)] if r.is_error()));
        s.answer_text(1, Some("too late".into()));
        assert!(s.take().0.is_empty());
        drop(s);
        b.on_remote_copy(&[]);
        b.on_format_data_request(text_request());
        assert!(
            matches!(&shared.lock().unwrap().take().0[..], [Action::Answer(r)] if r.is_error())
        );
    }

    #[test]
    fn over_long_local_text_is_refused_not_cut() {
        let (mut b, shared) = bridge();
        b.on_ready();
        shared.lock().unwrap().offer_text();
        b.on_format_data_request(text_request());
        let mut s = shared.lock().unwrap();
        s.take();
        s.answer_text(1, Some("a".repeat(MAX_CLIPBOARD_TEXT + 1)));
        assert!(matches!(&s.take().0[..], [Action::Answer(r)] if r.is_error()));
    }
}
