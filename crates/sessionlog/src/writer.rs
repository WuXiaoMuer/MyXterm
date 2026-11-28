//! The writer thread: formats chunks, writes them, rotates at line ends, flushes and checks the file after every
//! batch, and turns every I/O error into one [`Event::Failed`](crate::Event::Failed).

use crate::plain::PlainText;
use crate::{Config, Event, Failure, FailureKind, Format, Queue, Shared, Timestamps};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// Marks the writer as ended when its thread exits; a panic is reported as a failure (the session goes on).
struct Gone(Arc<Shared>);

impl Drop for Gone {
    fn drop(&mut self) {
        self.0.set_gone();
        if std::thread::panicking() {
            self.0.fail(Failure {
                kind: FailureKind::Other,
                path: None,
                detail: "the log writer ended unexpectedly".into(),
            });
        }
    }
}

/// An open log file.
pub(crate) trait LogFile: Write + Send {
    /// Errors when the file is no longer reachable at its path (deleted, folder removed, replaced).
    fn check(&self) -> io::Result<()>;
    fn path(&self) -> &Path;
}

/// Creates log files: `part` 0 is the first file of a run, 1… the rotated ones; `fresh` starts a new run (a retry,
/// named for the current time).
pub(crate) trait Opener: Send {
    fn open(&mut self, part: u32, fresh: bool) -> io::Result<Box<dyn LogFile>>;
    /// The path a failed open was trying to create, for the failure message.
    fn target(&self) -> Option<PathBuf>;
}

/// Writes ISO 8601 line prefixes.
struct Stamper {
    mode: Timestamps,
    tz: jiff::tz::TimeZone,
}

impl Stamper {
    fn new(mode: Timestamps) -> Stamper {
        let tz = match mode {
            Timestamps::Local => jiff::tz::TimeZone::system(),
            _ => jiff::tz::TimeZone::UTC,
        };
        Stamper { mode, tz }
    }

    fn write(&self, at: SystemTime, out: &mut impl Write) -> io::Result<()> {
        let Ok(ts) = jiff::Timestamp::try_from(at) else {
            return Ok(());
        };
        match self.mode {
            Timestamps::Off => Ok(()),
            Timestamps::Utc => write!(out, "{} ", ts.strftime("%Y-%m-%dT%H:%M:%S%.3fZ")),
            Timestamps::Local => write!(
                out,
                "{} ",
                ts.to_zoned_datetime(self.tz.clone())
                    .strftime("%Y-%m-%dT%H:%M:%S%.3f%:z")
            ),
        }
    }
}

/// The file side, split from the plain converter so the converter's callback can borrow it.
struct Out {
    opener: Box<dyn Opener>,
    file: Option<BufWriter<Box<dyn LogFile>>>,
    path: Option<PathBuf>,
    part: u32,
    in_file: u64,
    /// Bytes written since the last successful check (lost if the check finds the file gone).
    since_check: u64,
    total: u64,
    at_line_start: bool,
    rotate: Option<u64>,
    stamps: Stamper,
    /// First error inside a batch (later writes are skipped).
    error: Option<io::Error>,
    shared: Arc<Shared>,
}

impl Out {
    fn open(&mut self, part: u32, fresh: bool) -> io::Result<()> {
        let f = self.opener.open(part, fresh)?;
        self.path = Some(f.path().to_path_buf());
        self.file = Some(BufWriter::with_capacity(crate::BUF_CAP, f));
        self.part = part;
        self.in_file = 0;
        self.since_check = 0;
        self.at_line_start = true;
        Ok(())
    }

    fn should_rotate(&self) -> bool {
        self.rotate.is_some_and(|l| self.in_file >= l) && self.at_line_start && self.in_file > 0
    }

    fn rotate_now(&mut self) -> io::Result<()> {
        if let Some(mut f) = self.file.take() {
            f.flush()?;
            f.get_ref().check()?;
        }
        self.open(self.part + 1, false)?;
        if let Some(p) = &self.path {
            self.shared.emit(Event::Rotated { path: p.clone() });
        }
        Ok(())
    }

    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        let Some(f) = self.file.as_mut() else {
            return Ok(());
        };
        f.write_all(bytes)?;
        let n = bytes.len() as u64;
        self.in_file += n;
        self.since_check += n;
        self.total += n;
        if let Some(&last) = bytes.last() {
            self.at_line_start = last == b'\n';
        }
        Ok(())
    }

    /// One plain line (rotation only ever happens between lines).
    fn line(&mut self, text: &str, at: SystemTime) {
        if self.error.is_some() || self.file.is_none() {
            return;
        }
        let r = (|| {
            if self.should_rotate() {
                self.rotate_now()?;
            }
            if self.stamps.mode != Timestamps::Off {
                let mut prefix = [0u8; 48];
                let mut cur = io::Cursor::new(&mut prefix[..]);
                self.stamps.write(at, &mut cur)?;
                let n = cur.position() as usize;
                self.put(&prefix[..n])?;
            }
            self.put(text.as_bytes())?;
            self.put(b"\n")
        })();
        if let Err(e) = r {
            self.error = Some(e);
        }
    }

    /// Raw bytes; with rotation on, a file ends at the first line end after the limit.
    fn raw(&mut self, mut rest: &[u8]) -> io::Result<()> {
        while !rest.is_empty() {
            if self.file.is_none() {
                return Ok(());
            }
            if self.should_rotate() {
                self.rotate_now()?;
            }
            let take = match self.rotate {
                Some(limit) if self.in_file + rest.len() as u64 >= limit => {
                    let need =
                        usize::try_from(limit.saturating_sub(self.in_file)).unwrap_or(usize::MAX);
                    let from = need.saturating_sub(1).min(rest.len());
                    match memchr::memchr(b'\n', &rest[from..]) {
                        Some(i) => from + i + 1,
                        None => rest.len(),
                    }
                }
                _ => rest.len(),
            };
            self.put(&rest[..take])?;
            rest = &rest[take..];
        }
        Ok(())
    }
}

pub(crate) struct Writer {
    format: Format,
    plain: PlainText,
    out: Out,
}

impl Writer {
    pub(crate) fn new(opener: Box<dyn Opener>, config: &Config, shared: Arc<Shared>) -> Writer {
        Writer {
            format: config.format,
            plain: PlainText::new(),
            out: Out {
                opener,
                file: None,
                path: None,
                part: 0,
                in_file: 0,
                since_check: 0,
                total: 0,
                at_line_start: true,
                rotate: config.rotate_bytes.filter(|n| *n > 0),
                stamps: Stamper::new(config.timestamps),
                error: None,
                shared,
            },
        }
    }

    fn shared(&self) -> &Shared {
        &self.out.shared
    }

    pub(crate) fn run(mut self) {
        let shared = self.out.shared.clone();
        let _gone = Gone(shared.clone());
        match self.out.open(0, false) {
            Ok(()) => {
                if let Some(p) = &self.out.path {
                    self.shared().emit(Event::Opened { path: p.clone() });
                }
            }
            Err(e) => {
                let target = self.out.opener.target();
                self.shared().fail(Failure::from_io(&e, target));
            }
        }
        let mut spare = Queue::with_capacity();
        loop {
            {
                let mut q = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
                while q.data.is_empty() && !shared.stopping() && !shared.retry_requested() {
                    q = shared.ready.wait(q).unwrap_or_else(|e| e.into_inner());
                }
                std::mem::swap(&mut *q, &mut spare);
            }
            self.batch(&mut spare);
            if shared.stopping() {
                // Output received before the stop still goes to the file.
                std::mem::swap(
                    &mut *shared.queue.lock().unwrap_or_else(|e| e.into_inner()),
                    &mut spare,
                );
                self.batch(&mut spare);
                break;
            }
            if shared.take_retry() && shared.is_failed() {
                self.retry();
            }
        }
        self.close();
    }

    /// Writes one swapped-out queue, flushes, checks the file and empties the buffer for the next swap.
    fn batch(&mut self, q: &mut Queue) {
        if !q.data.is_empty() {
            let n = q.marks.len();
            if n == 0 {
                self.chunk(&q.data, SystemTime::now());
            }
            for i in 0..n {
                let (off, at) = q.marks[i];
                let end = q.marks.get(i + 1).map_or(q.data.len(), |m| m.0);
                self.chunk(&q.data[off..end], at);
            }
            self.end_batch();
        }
        q.clear();
        // After a burst, give the memory back (the next burst grows it again).
        if q.data.capacity() > 4 * crate::QUEUE_START {
            q.data.shrink_to(crate::QUEUE_START);
        }
    }

    fn chunk(&mut self, bytes: &[u8], at: SystemTime) {
        if self.out.file.is_none() {
            self.out.shared.add_unlogged(bytes.len() as u64);
            return;
        }
        match self.format {
            Format::Raw => {
                if let Err(e) = self.out.raw(bytes) {
                    self.out.error = Some(e);
                }
            }
            Format::Plain => {
                let out = &mut self.out;
                self.plain.feed(bytes, at, &mut |l, t| out.line(l, t));
            }
        }
        if let Some(e) = self.out.error.take() {
            self.failed(&e);
        }
    }

    fn end_batch(&mut self) {
        let Some(f) = self.out.file.as_mut() else {
            return;
        };
        let r = f.flush().and_then(|()| f.get_ref().check());
        match r {
            Ok(()) => self.out.since_check = 0,
            Err(e) => {
                // What went into a file that is gone is lost too.
                self.out.shared.add_unlogged(self.out.since_check);
                self.failed(&e);
            }
        }
    }

    fn failed(&mut self, e: &io::Error) {
        let path = self.out.path.clone().or_else(|| self.out.opener.target());
        // Dropping the BufWriter tries one more flush and ignores its result: the file is already broken.
        self.out.file = None;
        self.plain.reset();
        self.out.shared.fail(Failure::from_io(e, path));
    }

    fn retry(&mut self) {
        if let Some(mut f) = self.out.file.take() {
            let _ = f.flush();
        }
        self.plain.reset();
        match self.out.open(0, true) {
            Ok(()) => {
                let p = self.out.path.clone().unwrap_or_default();
                self.out.shared.resumed(p);
            }
            Err(e) => {
                let target = self.out.opener.target();
                // Still failed: say so again (the user asked).
                self.out
                    .shared
                    .emit(Event::Failed(Failure::from_io(&e, target)));
            }
        }
    }

    fn close(mut self) {
        if self.out.file.is_some() && self.format == Format::Plain {
            let out = &mut self.out;
            self.plain
                .finish(SystemTime::now(), &mut |l, t| out.line(l, t));
        }
        if let Some(mut f) = self.out.file.take() {
            let r = f.flush().and_then(|()| f.get_ref().check());
            if let Err(e) = r.or(self.out.error.take().map_or(Ok(()), Err)) {
                let path = self.out.path.clone();
                self.out.shared.fail(Failure::from_io(&e, path));
            }
        }
        self.out.shared.emit(Event::Stopped {
            bytes: self.out.total,
        });
    }
}
