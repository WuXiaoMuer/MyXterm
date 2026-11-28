//! The one place that turns a command into a control-channel line (FTP_COMMANDER_R1 B1, B2).
//!
//! FTP is a line protocol: a file name containing CR or LF would split `STOR <name>` into two commands. So every
//! argument is checked here and **refused** (never escaped) if it contains CR, LF or NUL. On a connection that is not
//! UTF-8, a 0xFF byte is doubled (Telnet IAC, RFC 959 §4.1.3 / RFC 2640 §3.1). [`Line::build`] is the only
//! constructor of a [`Line`], and [`crate::control::Control::send`] only accepts a `Line`, so no code path can put
//! unchecked bytes on the control socket. Verbs are a closed enum, and verbs that must never carry an argument
//! (`LIST`, `NLST`-style listing, `PWD`, …) are refused one here, which is what keeps paths out of `LIST` (B2).

use crate::error::Error;
use std::fmt;
use zeroize::Zeroizing;

/// Longest argument accepted, so a command line stays well inside the 4 KiB line cap servers apply too.
pub const MAX_ARG: usize = 4000;

/// How path arguments are encoded on this connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// The server announced `UTF8` in FEAT (RFC 2640): arguments must be valid UTF-8.
    Utf8,
    /// No UTF8 feature: arguments are the server's raw bytes; 0xFF is doubled.
    Raw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verb {
    User,
    Pass,
    Acct,
    Auth,
    Pbsz,
    Prot,
    Feat,
    Opts,
    Type,
    Pwd,
    Cwd,
    Epsv,
    Pasv,
    Mlsd,
    Mlst,
    List,
    Retr,
    Stor,
    Size,
    Mdtm,
    Dele,
    Rmd,
    Mkd,
    Rnfr,
    Rnto,
    /// `HASH <path>` (draft-bryan-ftpext-hash), after `OPTS HASH SHA-256`.
    Hash,
    /// The older `XSHA256 <path>`.
    Xsha256,
    /// `MFMT <time14> <path>` (draft-somers-ftp-mfxx): set a file's modification time.
    Mfmt,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Arg {
    Never,
    Required,
}

impl Verb {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Verb::User => "USER",
            Verb::Pass => "PASS",
            Verb::Acct => "ACCT",
            Verb::Auth => "AUTH",
            Verb::Pbsz => "PBSZ",
            Verb::Prot => "PROT",
            Verb::Feat => "FEAT",
            Verb::Opts => "OPTS",
            Verb::Type => "TYPE",
            Verb::Pwd => "PWD",
            Verb::Cwd => "CWD",
            Verb::Epsv => "EPSV",
            Verb::Pasv => "PASV",
            Verb::Mlsd => "MLSD",
            Verb::Mlst => "MLST",
            Verb::List => "LIST",
            Verb::Retr => "RETR",
            Verb::Stor => "STOR",
            Verb::Size => "SIZE",
            Verb::Mdtm => "MDTM",
            Verb::Dele => "DELE",
            Verb::Rmd => "RMD",
            Verb::Mkd => "MKD",
            Verb::Rnfr => "RNFR",
            Verb::Rnto => "RNTO",
            Verb::Hash => "HASH",
            Verb::Xsha256 => "XSHA256",
            Verb::Mfmt => "MFMT",
            Verb::Quit => "QUIT",
        }
    }

    fn arg(self) -> Arg {
        match self {
            // B2: LIST never carries a path (a folder named `-R` would become an option).
            Verb::List | Verb::Feat | Verb::Pwd | Verb::Epsv | Verb::Pasv | Verb::Quit => {
                Arg::Never
            }
            _ => Arg::Required,
        }
    }

    /// Arguments of these verbs are secrets and never appear in Debug output, logs or errors (m1).
    pub(crate) fn is_secret(self) -> bool {
        matches!(self, Verb::Pass | Verb::Acct)
    }
}

/// A checked command line, CRLF included. Only [`Line::build`] makes one.
pub(crate) struct Line {
    verb: Verb,
    bytes: Zeroizing<Vec<u8>>,
}

impl Line {
    /// Builds the line for `verb` with `arg`. **Every** control-channel command goes through here (B1).
    pub(crate) fn build(verb: Verb, arg: Option<&[u8]>, enc: Encoding) -> Result<Line, Error> {
        let refuse = |reason: &'static str| Error::UnsafeArgument {
            verb: verb.name(),
            reason,
        };
        let mut bytes = Zeroizing::new(Vec::with_capacity(8 + arg.map_or(0, <[u8]>::len)));
        bytes.extend_from_slice(verb.name().as_bytes());
        match (verb.arg(), arg) {
            (Arg::Never, None) => {}
            (Arg::Never, Some(_)) => return Err(refuse("this command never takes an argument")),
            (Arg::Required, None) => return Err(refuse("argument missing")),
            (Arg::Required, Some(a)) => {
                check_argument(a, enc).map_err(refuse)?;
                bytes.push(b' ');
                for &b in a {
                    bytes.push(b);
                    if b == 0xFF && enc == Encoding::Raw {
                        bytes.push(0xFF);
                    }
                }
            }
        }
        bytes.extend_from_slice(b"\r\n");
        Ok(Line { verb, bytes })
    }

    pub(crate) fn verb(&self) -> Verb {
        self.verb
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl fmt::Debug for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.verb.is_secret() {
            return write!(f, "Line({} <redacted>)", self.verb.name());
        }
        let body = self.bytes.strip_suffix(b"\r\n").unwrap_or(&self.bytes);
        write!(f, "Line({})", crate::reply::escape(body))
    }
}

/// Whether `arg` may be sent as a command argument on a connection with encoding `enc`. The UI can call this to
/// disable actions on a name up front; [`Line::build`] applies the same rule and refuses.
pub fn check_argument(arg: &[u8], enc: Encoding) -> Result<(), &'static str> {
    if arg.is_empty() {
        return Err("empty argument");
    }
    if arg.len() > MAX_ARG {
        return Err("argument too long");
    }
    if arg.iter().any(|&b| b == b'\r' || b == b'\n') {
        return Err("contains a line break (CR or LF)");
    }
    if arg.contains(&0) {
        return Err("contains a NUL byte");
    }
    if enc == Encoding::Utf8 && std::str::from_utf8(arg).is_err() {
        return Err("not valid UTF-8 on a UTF-8 connection");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(verb: Verb, arg: &[u8], enc: Encoding) -> Result<Vec<u8>, Error> {
        Line::build(verb, Some(arg), enc).map(|l| l.as_bytes().to_vec())
    }

    #[test]
    fn plain_arguments_are_sent_as_given() {
        assert_eq!(
            line(Verb::Retr, b"/a b/c.txt", Encoding::Utf8).unwrap(),
            b"RETR /a b/c.txt\r\n"
        );
        assert_eq!(
            Line::build(Verb::Pwd, None, Encoding::Raw)
                .unwrap()
                .as_bytes(),
            b"PWD\r\n"
        );
        // Leading spaces and dashes are kept: the argument is a name, never re-split.
        assert_eq!(
            line(Verb::Cwd, b"/ -la", Encoding::Raw).unwrap(),
            b"CWD / -la\r\n"
        );
    }

    #[test]
    fn cr_lf_and_nul_are_refused_not_escaped() {
        for bad in [
            &b"/x\r\nDELE /important"[..],
            b"/x\nDELE y",
            b"/x\rDELE y",
            b"/x\0y",
            b"\r\n",
        ] {
            for enc in [Encoding::Utf8, Encoding::Raw] {
                for verb in [
                    Verb::Stor,
                    Verb::Retr,
                    Verb::Dele,
                    Verb::Cwd,
                    Verb::Mlsd,
                    Verb::Rnto,
                    Verb::User,
                    Verb::Pass,
                ] {
                    let err = Line::build(verb, Some(bad), enc).unwrap_err();
                    assert!(
                        matches!(err, Error::UnsafeArgument { .. }),
                        "{verb:?} {bad:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn iac_is_doubled_only_on_raw_connections() {
        assert_eq!(
            line(Verb::Dele, b"/a\xFFb", Encoding::Raw).unwrap(),
            b"DELE /a\xFF\xFFb\r\n"
        );
        // On a UTF-8 connection 0xFF can't occur in a valid argument; a non-UTF-8 argument is refused.
        assert!(line(Verb::Dele, b"/a\xFFb", Encoding::Utf8).is_err());
        assert_eq!(
            line(Verb::Dele, "/ü".as_bytes(), Encoding::Utf8).unwrap(),
            "DELE /ü\r\n".as_bytes()
        );
    }

    #[test]
    fn list_and_friends_never_take_an_argument() {
        for verb in [
            Verb::List,
            Verb::Pwd,
            Verb::Feat,
            Verb::Epsv,
            Verb::Pasv,
            Verb::Quit,
        ] {
            assert!(
                Line::build(verb, Some(b"-R".as_slice()), Encoding::Raw).is_err(),
                "{verb:?}"
            );
            assert!(Line::build(verb, None, Encoding::Raw).is_ok());
        }
        assert!(Line::build(Verb::Retr, None, Encoding::Raw).is_err());
        assert!(Line::build(Verb::Retr, Some(b"".as_slice()), Encoding::Raw).is_err());
        assert!(line(Verb::Retr, &vec![b'a'; MAX_ARG + 1], Encoding::Raw).is_err());
    }

    #[test]
    fn secret_arguments_never_show_in_debug() {
        let l = Line::build(
            Verb::Pass,
            Some(b"CANARY-secret-1".as_slice()),
            Encoding::Utf8,
        )
        .unwrap();
        let s = format!("{l:?}");
        assert!(!s.contains("CANARY"), "{s}");
        assert!(s.contains("PASS"));
        let l = Line::build(Verb::Acct, Some(b"CANARY-acct".as_slice()), Encoding::Utf8).unwrap();
        assert!(!format!("{l:?}").contains("CANARY"));
        let l = Line::build(Verb::Retr, Some(b"/visible".as_slice()), Encoding::Utf8).unwrap();
        assert!(format!("{l:?}").contains("/visible"));
        // A refused password says why, never what.
        let e =
            Line::build(Verb::Pass, Some(b"CANARY\r\nx".as_slice()), Encoding::Utf8).unwrap_err();
        assert!(!format!("{e} {e:?}").contains("CANARY"));
    }
}
