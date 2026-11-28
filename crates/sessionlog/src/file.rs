//! Real log files: private, always newly created, never through a link below the log root.

use crate::template::{self, Names, Os, TemplateError};
use crate::writer::{LogFile, Opener};
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

/// Collision suffixes tried before giving up (`name-1.log` … `name-999.log`).
const MAX_ATTEMPTS: u32 = 1000;

pub(crate) struct RealOpener {
    root: PathBuf,
    template: String,
    names: Names,
    /// The current run's expanded relative path (rotation parts share it).
    rel: PathBuf,
    target: Option<PathBuf>,
}

impl RealOpener {
    pub(crate) fn new(
        root: &Path,
        template: &str,
        names: Names,
    ) -> Result<RealOpener, TemplateError> {
        let rel = expand_now(template, &names)?;
        Ok(RealOpener {
            root: root.to_path_buf(),
            template: template.to_string(),
            names,
            rel,
            target: None,
        })
    }
}

fn expand_now(template: &str, names: &Names) -> Result<PathBuf, TemplateError> {
    template::expand(
        template,
        names,
        &jiff::ZonedDateTime::now(),
        std::process::id(),
        Os::CURRENT,
    )
}

impl Opener for RealOpener {
    fn open(&mut self, part: u32, fresh: bool) -> io::Result<Box<dyn LogFile>> {
        if fresh {
            self.rel = expand_now(&self.template, &self.names)
                .map_err(|e| io::Error::new(ErrorKind::InvalidInput, e))?;
        }
        let dir = self.rel.parent().unwrap_or(Path::new(""));
        let name = self
            .rel
            .file_name()
            .map(Path::new)
            .unwrap_or(Path::new("session.log"));
        self.target = Some(self.root.join(&self.rel));
        let dir = ensure_dirs(&self.root, dir)?;
        let stem = name
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ext = name
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        for attempt in 0..MAX_ATTEMPTS {
            let mut file_name = stem.clone();
            if part > 0 {
                file_name.push_str(&format!(".{part:03}"));
            }
            if attempt > 0 {
                file_name.push_str(&format!("-{attempt}"));
            }
            file_name.push_str(&ext);
            let path = dir.join(file_name);
            self.target = Some(path.clone());
            match create_private(&path) {
                Ok(file) => return Ok(Box::new(RealFile::new(file, path)?)),
                // An existing file or a link at that name: never opened, never followed. Next name.
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "too many log files with this name",
        ))
    }

    fn target(&self) -> Option<PathBuf> {
        self.target.clone()
    }
}

/// `O_CREAT | O_EXCL` (a symlink at `path` fails with `AlreadyExists` instead of being followed), 0600 on Unix.
fn create_private(path: &Path) -> io::Result<File> {
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)
}

fn create_dir_private(path: &Path, recursive: bool) -> io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(recursive);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(path)
}

/// Creates `root` (when missing) and `rel` below it, one piece at a time; a piece that exists must be a real folder,
/// not a link (the root itself is the user's choice and may be one).
fn ensure_dirs(root: &Path, rel: &Path) -> io::Result<PathBuf> {
    if !root.is_dir() {
        create_dir_private(root, true)?;
    }
    let mut cur = root.to_path_buf();
    for c in rel.components() {
        let Component::Normal(piece) = c else {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "the log path leaves the log folder",
            ));
        };
        cur.push(piece);
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_dir() => {}
            Ok(_) => {
                return Err(io::Error::new(
                    ErrorKind::NotADirectory,
                    format!("{} is not a folder (links are not followed)", cur.display()),
                ));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => match create_dir_private(&cur, false) {
                Ok(()) => {}
                // Created by someone else in between: check it again.
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    if !std::fs::symlink_metadata(&cur)?.file_type().is_dir() {
                        return Err(io::Error::new(
                            ErrorKind::NotADirectory,
                            format!("{} is not a folder", cur.display()),
                        ));
                    }
                }
                Err(e) => return Err(e),
            },
            Err(e) => return Err(e),
        }
    }
    Ok(cur)
}

struct RealFile {
    file: File,
    path: PathBuf,
    #[cfg(unix)]
    id: (u64, u64),
}

impl RealFile {
    fn new(file: File, path: PathBuf) -> io::Result<RealFile> {
        #[cfg(unix)]
        let id = {
            use std::os::unix::fs::MetadataExt;
            let m = file.metadata()?;
            (m.dev(), m.ino())
        };
        Ok(RealFile {
            file,
            path,
            #[cfg(unix)]
            id,
        })
    }
}

impl Write for RealFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl LogFile for RealFile {
    fn check(&self) -> io::Result<()> {
        let m = match std::fs::symlink_metadata(&self.path) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(io::Error::new(
                    ErrorKind::NotFound,
                    "the log file or its folder was removed",
                ));
            }
            Err(e) => return Err(e),
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (m.dev(), m.ino()) != self.id {
                return Err(io::Error::new(
                    ErrorKind::NotFound,
                    "the log file was replaced",
                ));
            }
        }
        #[cfg(not(unix))]
        let _ = m;
        Ok(())
    }

    fn path(&self) -> &Path {
        &self.path
    }
}
