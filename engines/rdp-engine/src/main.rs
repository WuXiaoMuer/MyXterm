//! `myxterm-rdp-engine`: one RDP session per process (RDP_EMBED_R1 B1). Started by the app with `--engine`;
//! speaks `myxterm_rdp::proto` on stdin/stdout; exits when stdin closes, so it never outlives the app.
//!
//! Connection sequence (RDP_EMBED_R1 B2, P-3: built on `ironrdp-connector`/`ironrdp-async`, not `ironrdp-client`,
//! because MyXterm performs the TLS upgrade itself):
//! 1. TCP, X.224 negotiation offering **only** HYBRID/HYBRID_EX (NLA) or, for an explicit TLS-only session, only SSL.
//!    Standard RDP Security is never offered; a server that selects anything else is a typed error (P-4).
//! 2. TLS with `myxterm_tlstrust`: OS trust store, per host:port pin, a changed certificate is a hard stop even if it
//!    is CA-valid. The verifier runs inside the handshake, so on refusal not one byte of CredSSP is written (P-2).
//! 3. CredSSP (NTLM; no Kerberos KDC traffic: the network client refuses every request) bound to the verified
//!    certificate's public key.
//! 4. Active stage: graphics decoded into a BGRA image; damaged rects go to the app in strips; input arrives as
//!    scancode/Unicode/mouse commands; resize over Display Control when the server offers it.
//!
//! Nothing here logs: no tracing subscriber is installed, so IronRDP's and sspi's logs (which could name users) go
//! nowhere. No clipboard, drive, audio, printer or smart-card channel is registered.

#![forbid(unsafe_code)]

use ironrdp_async::{FramedWrite, NetworkClient};
use ironrdp_connector::sspi::generator::NetworkRequest;
use ironrdp_connector::{
    BitmapConfig, ClientConnector, ClientConnectorState, ConnectionOutcome, ConnectorError,
    ConnectorErrorKind, ConnectorResult, Credentials, DesktopSize,
};
use ironrdp_displaycontrol::client::DisplayControlClient;
use ironrdp_displaycontrol::pdu::MonitorLayoutEntry;
use ironrdp_graphics::image_processing::PixelFormat;
use ironrdp_input::{Database, MouseButton, MousePosition, Operation, Scancode, WheelRotations};
use ironrdp_pdu::geometry::InclusiveRectangle;
use ironrdp_pdu::nego::{FailureCode, SecurityProtocol};
use ironrdp_pdu::rdp::headers::ShareDataPdu;
use ironrdp_pdu::rdp::suppress_output::SuppressOutputPdu;
use ironrdp_session::image::DecodedImage;
use ironrdp_session::{ActiveStage, ActiveStageBuilder, ActiveStageOutput};
use myxterm_rdp::framebuffer::check_size;
use myxterm_rdp::proto::{
    self, Command, ConnectRequest, Event, FailKind, MAX_HEIGHT, MAX_WIDTH, MIN_SIZE, Security,
    Stage, VERSION,
};
use myxterm_tlstrust::{CertFailure, CertPin, TlsTrust, Trust};
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use zeroize::Zeroizing;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// The whole sign-in (TLS + CredSSP + capability exchange).
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(45);
/// How long the helper waits for the app's password after asking (a keychain may ask the user first).
const PASSWORD_TIMEOUT: Duration = Duration::from_secs(120);
/// Input commands waiting for the session loop.
const COMMAND_QUEUE: usize = 1024;

/// Frames and events to the app (blocking writes: a slow app slows the server down, which is the backpressure).
struct Out {
    w: BufWriter<std::io::Stdout>,
}

impl Out {
    fn event(&mut self, e: &Event) -> std::io::Result<()> {
        self.w.write_all(&e.encode())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.w.flush()
    }

    fn fail(&mut self, kind: FailKind, message: impl Into<String>) {
        let _ = self.event(&Event::Failed {
            kind,
            message: message.into(),
        });
        let _ = self.flush();
    }

    /// Sends the `r` part of `image` in strips that fit one message.
    fn rect(&mut self, image: &DecodedImage, r: &InclusiveRectangle) -> std::io::Result<()> {
        let (iw, ih) = (image.width(), image.height());
        if iw == 0 || ih == 0 || r.left >= iw || r.top >= ih {
            return Ok(());
        }
        let right = r.right.min(iw - 1);
        let bottom = r.bottom.min(ih - 1);
        if right < r.left || bottom < r.top {
            return Ok(());
        }
        let w = right - r.left + 1;
        let h = bottom - r.top + 1;
        let stride = image.stride();
        let strip = proto::strip_rows(w).max(1);
        let mut y = r.top;
        while y < r.top + h {
            let rows = strip.min(r.top + h - y);
            let start = usize::from(y) * stride + usize::from(r.left) * 4;
            proto::write_rect(
                &mut self.w,
                r.left,
                y,
                w,
                rows,
                &image.data()[start..],
                stride,
            )?;
            y += rows;
        }
        Ok(())
    }

    fn full(&mut self, image: &DecodedImage) -> std::io::Result<()> {
        if image.width() == 0 || image.height() == 0 {
            return Ok(());
        }
        self.rect(
            image,
            &InclusiveRectangle {
                left: 0,
                top: 0,
                right: image.width() - 1,
                bottom: image.height() - 1,
            },
        )
    }
}

/// CredSSP may ask for network traffic (Kerberos KDC). This engine never makes any: NTLM only in this slice.
struct NoNetwork;

impl NetworkClient for NoNetwork {
    async fn send(&mut self, _request: &NetworkRequest) -> ConnectorResult<Vec<u8>> {
        Err(ironrdp_connector::general_err!(
            "Kerberos network requests are not enabled in this MyXterm build"
        ))
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args != ["--engine"] {
        eprintln!("myxterm-rdp-engine is started by MyXterm, not by hand.");
        std::process::exit(2);
    }
    let (tx, rx) = mpsc::channel::<Command>(COMMAND_QUEUE);
    // stdin: commands. EOF (the app closed the pipe or died) ends the session.
    std::thread::Builder::new()
        .name("commands".into())
        .spawn(move || {
            let mut stdin = std::io::stdin().lock();
            let mut scratch = Zeroizing::new(Vec::new());
            loop {
                match proto::read_command(&mut stdin, &mut scratch) {
                    Ok(Some(c)) => {
                        if tx.blocking_send(c).is_err() {
                            return;
                        }
                    }
                    // EOF or garbage: stop. Dropping `tx` tells the session to disconnect.
                    Ok(None) | Err(_) => return,
                }
            }
        })
        .unwrap_or_else(|_| std::process::exit(3));
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(_) => std::process::exit(3),
    };
    let mut out = Out {
        w: BufWriter::with_capacity(256 << 10, std::io::stdout()),
    };
    rt.block_on(run(rx, &mut out));
    let _ = out.flush();
    // Don't wait for the command thread (blocked on stdin): exit now.
    std::process::exit(0);
}

async fn run(mut rx: mpsc::Receiver<Command>, out: &mut Out) {
    match rx.recv().await {
        Some(Command::Hello { version }) => {
            let _ = out.event(&Event::HelloAck { version: VERSION });
            if version != VERSION {
                return out.fail(FailKind::Engine, "protocol version mismatch");
            }
        }
        _ => return,
    }
    let req = match rx.recv().await {
        Some(Command::Connect(r)) => r,
        _ => return,
    };
    if let Err(e) = validate(&req) {
        return out.fail(FailKind::Engine, e);
    }
    match tokio::time::timeout(
        HANDSHAKE_TIMEOUT + CONNECT_TIMEOUT + PASSWORD_TIMEOUT,
        connect(&req, &mut rx, out),
    )
    .await
    {
        Ok(Ok(Some(session))) => {
            drop(req);
            session_loop(session, &mut rx, out).await;
        }
        Ok(Ok(None)) => {}
        Ok(Err((kind, msg))) => out.fail(kind, msg),
        Err(_) => out.fail(FailKind::Network, "timed out while connecting"),
    }
}

fn validate(r: &ConnectRequest) -> Result<(), &'static str> {
    if r.address_host.is_empty() || r.server_name.is_empty() || r.address_port == 0 {
        return Err("missing address");
    }
    if r.address_host.starts_with('-') || r.address_host.chars().any(|c| c.is_control()) {
        return Err("invalid address");
    }
    Ok(())
}

/// The requested desktop size, made valid (even width, 200..=limits).
fn desktop_size(w: u16, h: u16) -> DesktopSize {
    let w = w.clamp(MIN_SIZE, MAX_WIDTH) & !1;
    let h = h.clamp(MIN_SIZE, MAX_HEIGHT.min(4320));
    DesktopSize {
        width: w,
        height: h,
    }
}

type Tls = tokio_rustls::client::TlsStream<tokio::net::TcpStream>;

struct Session {
    framed: ironrdp_tokio::TokioFramed<Tls>,
    stage: ActiveStage,
    image: DecodedImage,
    activation: ironrdp_connector::connection_activation::ConnectionActivationFactory,
    refresh_rect_support: bool,
    suppress_output_support: bool,
}

type Fail = (FailKind, String);

fn connector_fail(e: &ConnectorError, security: Security) -> Fail {
    let text = format!("{}", e.report());
    let kind = match e.kind() {
        ConnectorErrorKind::Negotiation(f) => {
            let code = f.code();
            if code == FailureCode::SSL_NOT_ALLOWED_BY_SERVER {
                FailKind::StandardSecurityOnly
            } else if code == FailureCode::SSL_REQUIRED_BY_SERVER && security == Security::Nla {
                FailKind::NlaNotOffered
            } else if code == FailureCode::HYBRID_REQUIRED_BY_SERVER
                || code == FailureCode::SSL_WITH_USER_AUTH_REQUIRED_BY_SERVER
            {
                return (
                    FailKind::Protocol,
                    "the server requires Network Level Authentication: set the session's security to NLA"
                        .into(),
                );
            } else {
                FailKind::Protocol
            }
        }
        // "client advertised …, but server selected …": the server picked a protocol we did not offer.
        ConnectorErrorKind::Reason(r) if r.contains("server selected") => match security {
            Security::Nla => FailKind::NlaNotOffered,
            Security::TlsOnly => FailKind::StandardSecurityOnly,
        },
        ConnectorErrorKind::Credssp(_) | ConnectorErrorKind::AccessDenied => {
            FailKind::Authentication
        }
        ConnectorErrorKind::Custom if text.contains("read") || text.contains("write") => {
            FailKind::Network
        }
        _ => FailKind::Protocol,
    };
    (kind, text)
}

/// The full connection sequence. `Ok(None)` = ended with a certificate card (already sent).
async fn connect(
    req: &ConnectRequest,
    rx: &mut mpsc::Receiver<Command>,
    out: &mut Out,
) -> Result<Option<Session>, Fail> {
    let _ = out.event(&Event::Stage(Stage::Connecting));
    let _ = out.flush();
    let tcp = tokio::time::timeout(
        CONNECT_TIMEOUT,
        tokio::net::TcpStream::connect((req.address_host.as_str(), req.address_port)),
    )
    .await
    .map_err(|_| (FailKind::Network, "timed out".to_string()))?
    .map_err(|e| (FailKind::Network, e.to_string()))?;
    let _ = tcp.set_nodelay(true);
    let client_addr = tcp
        .local_addr()
        .map_err(|e| (FailKind::Network, e.to_string()))?;

    let nla = req.security == Security::Nla;
    // TLS-only: a password is asked for (and reaches the Client Info PDU) only on an explicit request (Q3.2).
    let wants_password = nla || req.send_password_without_nla;
    let size = desktop_size(req.width, req.height);
    let config = ironrdp_connector::Config {
        desktop_size: size,
        monitor_layout: None,
        desktop_scale_factor: u32::from(req.scale.clamp(100, 500)),
        desktop_physical_size: None,
        desktop_orientation: None,
        device_scale_factor: None,
        monitor_extended_layout: None,
        relative_mouse_input: false,
        enable_tls: !nla,
        enable_credssp: nla,
        enable_standard_rdp_security: false,
        credentials: Credentials::UsernamePassword {
            username: req.username.clone(),
            // No password yet: it is asked for after the certificate is verified (see below).
            password: String::new(),
        },
        domain: (!req.domain.is_empty()).then(|| req.domain.clone()),
        client_build: 0,
        client_name: "myxterm".into(),
        keyboard_type: ironrdp_pdu::gcc::KeyboardType::IBM_ENHANCED,
        keyboard_subtype: 0,
        keyboard_functional_keys_count: 12,
        keyboard_layout: 0x409,
        connection_type: ironrdp_pdu::gcc::ConnectionType::Lan,
        ime_file_name: String::new(),
        bitmap: Some(BitmapConfig {
            lossy_compression: false,
            color_depth: 32,
            codecs: ironrdp_pdu::rdp::capability_sets::client_codecs_capabilities(&[])
                .map_err(|e| (FailKind::Engine, e))?,
        }),
        dig_product_id: String::new(),
        client_dir: String::new(),
        alternate_shell: String::new(),
        work_dir: String::new(),
        remote_application_mode: false,
        rail_support_level: ironrdp_pdu::rdp::capability_sets::RailSupportLevel::empty(),
        platform: ironrdp_pdu::rdp::capability_sets::MajorPlatformType::UNSPECIFIED,
        hardware_id: None,
        request_data: None,
        autologon: false,
        enable_audio_playback: false,
        enable_audio_capture: false,
        performance_flags: ironrdp_pdu::rdp::client_info::PerformanceFlags::default(),
        license_cache: None,
        timezone_info: ironrdp_pdu::rdp::client_info::TimezoneInfo::default(),
        compression_type: None,
        enable_server_pointer: false,
        pointer_software_rendering: false,
        multitransport_flags: None,
        support_dyn_vc_gfx_protocol: false,
    };
    let drdynvc = ironrdp_dvc::DrdynvcClient::new()
        .with_dynamic_channel(DisplayControlClient::new(|_| Ok(Vec::new())));
    let mut connector = ClientConnector::new(config, client_addr).with_static_channel(drdynvc);

    let mut framed = ironrdp_tokio::TokioFramed::new(tcp);
    let should_upgrade = ironrdp_async::connect_begin(&mut framed, &mut connector)
        .await
        .map_err(|e| connector_fail(&e, req.security))?;
    // Belt and braces over the connector's own check: the selected protocol must be the one this session allows.
    if let ClientConnectorState::EnhancedSecurityUpgrade { selected_protocol } = &connector.state {
        let hybrid =
            selected_protocol.intersects(SecurityProtocol::HYBRID | SecurityProtocol::HYBRID_EX);
        if selected_protocol.is_standard_rdp_security() {
            return Err((FailKind::StandardSecurityOnly, String::new()));
        }
        if nla && !hybrid {
            return Err((FailKind::NlaNotOffered, String::new()));
        }
    }

    let _ = out.event(&Event::Stage(Stage::Tls));
    let _ = out.flush();
    let (tcp, leftover) = framed.into_inner();
    let trust = TlsTrust::new(&req.server_name, &Trust::Platform, req.pin.map(CertPin))
        .map_err(|e| (FailKind::Tls, e.0))?;
    let connector_tls = tokio_rustls::TlsConnector::from(trust.config.clone());
    let tls = match connector_tls.connect(trust.name.clone(), tcp).await {
        Ok(s) => s,
        Err(e) => {
            return match trust.take_failure() {
                Some(CertFailure::Untrusted(info)) => {
                    let _ = out.event(&Event::CertUntrusted(Box::new(info)));
                    let _ = out.flush();
                    Ok(None)
                }
                Some(CertFailure::Changed { pinned, presented }) => {
                    let _ = out.event(&Event::CertChanged {
                        pinned,
                        presented: Box::new(presented),
                    });
                    let _ = out.flush();
                    Ok(None)
                }
                None => Err((
                    FailKind::Tls,
                    myxterm_tlstrust::describe_handshake_io_error(&e),
                )),
            };
        }
    };
    let cert = trust
        .accepted_certificate()
        .ok_or_else(|| (FailKind::Tls, "no server certificate".to_string()))?;
    let server_public_key = public_key(&cert).ok_or_else(|| {
        (
            FailKind::Tls,
            "the server certificate has no readable public key".to_string(),
        )
    })?;

    // The certificate is verified. Only now does the app read the password (typed, or from the keychain), so a
    // rogue or changed server never causes a keychain read, let alone a send (RDP_EMBED_R1 P-2, review finding).
    if wants_password {
        let _ = out.event(&Event::NeedPassword);
        let _ = out.flush();
        let password = match wait_for_password(rx).await? {
            Some(p) => p,
            None => return Ok(None),
        };
        connector.config.credentials = Credentials::UsernamePassword {
            username: req.username.clone(),
            password: password.0.to_string(),
        };
        connector.config.autologon = !password.0.is_empty();
        drop(password);
    }

    let upgraded = ironrdp_async::mark_as_upgraded(should_upgrade, &mut connector);
    let mut framed = ironrdp_tokio::TokioFramed::new_with_leftover(tls, leftover);
    let _ = out.event(&Event::Stage(if nla {
        Stage::Authenticating
    } else {
        Stage::Negotiating
    }));
    let _ = out.flush();
    let outcome = ironrdp_async::connect_finalize(
        upgraded,
        connector,
        &mut framed,
        &mut NoNetwork,
        ironrdp_connector::ServerName::new(req.server_name.clone()),
        server_public_key,
        None,
    )
    .await
    .map_err(|e| connector_fail(&e, req.security))?;
    let result = match outcome {
        ConnectionOutcome::Connected(r) => r,
        // Q3.7: a redirect target is a new host with its own pin and card. Not in this slice.
        ConnectionOutcome::Redirected(_) => {
            return Err((
                FailKind::Protocol,
                "the server redirected the connection to another computer (load balancing), which this \
                 version doesn't follow yet. Use \"Open in system client\""
                    .into(),
            ));
        }
    };
    let (w, h) = (result.desktop_size.width, result.desktop_size.height);
    check_size(w, h).map_err(|e| (FailKind::Protocol, e.to_string()))?;
    let image = DecodedImage::new(PixelFormat::BgrA32, w, h);
    let refresh_rect_support = result.refresh_rect_support;
    let suppress_output_support = result.suppress_output_support;
    let activation = result.activation_factory.clone();
    let stage = ActiveStageBuilder {
        static_channels: result.static_channels,
        user_channel_id: result.user_channel_id,
        io_channel_id: result.io_channel_id,
        message_channel_id: result.message_channel_id,
        share_id: result.share_id,
        compression_type: result.compression_type,
        enable_server_pointer: false,
        pointer_software_rendering: false,
    }
    .build();
    let _ = out.event(&Event::Connected {
        width: w,
        height: h,
        nla,
    });
    let _ = out.flush();
    Ok(Some(Session {
        framed,
        stage,
        image,
        activation,
        refresh_rect_support,
        suppress_output_support,
    }))
}

/// Waits for the app's [`Command::Password`]. Input that raced ahead is dropped (nothing is connected yet).
/// `Ok(None)`: the app disconnected or went away.
async fn wait_for_password(
    rx: &mut mpsc::Receiver<Command>,
) -> Result<Option<myxterm_rdp::proto::SecretText>, Fail> {
    let wait = async {
        loop {
            match rx.recv().await {
                Some(Command::Password(p)) => return Some(p),
                Some(Command::Disconnect) | None => return None,
                Some(_) => {}
            }
        }
    };
    tokio::time::timeout(PASSWORD_TIMEOUT, wait)
        .await
        .map_err(|_| {
            (
                FailKind::Engine,
                "no password arrived from the app".to_string(),
            )
        })
}

/// `subjectPublicKey` of the certificate: what CredSSP binds to (MS-CSSP 3.1.5).
fn public_key(der: &[u8]) -> Option<Vec<u8>> {
    let (_, cert) = x509_parser::parse_x509_certificate(der).ok()?;
    Some(cert.public_key().subject_public_key.data.to_vec())
}

async fn write(framed: &mut ironrdp_tokio::TokioFramed<Tls>, frame: &[u8]) -> Result<(), Fail> {
    framed
        .write_all(frame)
        .await
        .map_err(|e| (FailKind::Network, e.to_string()))
}

enum Flow {
    Continue,
    Closed(String),
}

async fn session_loop(mut s: Session, rx: &mut mpsc::Receiver<Command>, out: &mut Out) {
    let mut db = Database::new();
    let mut visible = true;
    // Graphics arrived while hidden: repaint everything when shown.
    let mut stale = false;
    let mut pending_resize: Option<(u16, u16, u16)> = None;
    let mut resize_reported = false;
    let connected_at = Instant::now();
    let mut closing: Option<Instant> = None;
    loop {
        let deadline = closing.map(|t| t + Duration::from_secs(2));
        tokio::select! {
            pdu = s.framed.read_pdu() => {
                let (action, payload) = match pdu {
                    Ok(p) => p,
                    Err(e) => {
                        if closing.is_some() || e.kind() == std::io::ErrorKind::UnexpectedEof {
                            let _ = out.event(&Event::Closed { reason: if closing.is_some() {
                                String::new()
                            } else {
                                "the server closed the connection".into()
                            }});
                        } else {
                            out.fail(FailKind::Network, e.to_string());
                        }
                        let _ = out.flush();
                        return;
                    }
                };
                match process(&mut s, action, &payload, visible, &mut stale, out).await {
                    Ok(Flow::Continue) => {}
                    Ok(Flow::Closed(reason)) => {
                        let _ = out.event(&Event::Closed { reason });
                        let _ = out.flush();
                        return;
                    }
                    Err((kind, msg)) => return out.fail(kind, msg),
                }
                if let Some((w, h, scale)) = pending_resize {
                    match try_resize(&mut s, w, h, scale).await {
                        Ok(true) => pending_resize = None,
                        Ok(false) => {
                            if !resize_reported
                                && (s.stage.display_control_ready().is_none()
                                    || connected_at.elapsed() > Duration::from_secs(10))
                            {
                                resize_reported = true;
                                pending_resize = None;
                                let _ = out.event(&Event::ResizeUnavailable);
                                let _ = out.flush();
                            }
                        }
                        Err((kind, msg)) => return out.fail(kind, msg),
                    }
                }
            }
            cmd = rx.recv(), if closing.is_none() => {
                let Some(cmd) = cmd else {
                    // The app is gone: say goodbye to the server and stop.
                    let _ = shutdown(&mut s).await;
                    return;
                };
                let r = match cmd {
                    Command::Disconnect => {
                        let _ = shutdown(&mut s).await;
                        closing = Some(Instant::now());
                        Ok(())
                    }
                    Command::Resize { width, height, scale } => {
                        match try_resize(&mut s, width, height, scale).await {
                            Ok(true) => { pending_resize = None; Ok(()) }
                            Ok(false) => {
                                pending_resize = Some((width, height, scale));
                                if !resize_reported && s.stage.display_control_ready().is_none() {
                                    resize_reported = true;
                                    pending_resize = None;
                                    let _ = out.event(&Event::ResizeUnavailable);
                                    let _ = out.flush();
                                }
                                Ok(())
                            }
                            Err(e) => Err(e),
                        }
                    }
                    Command::Visible(v) => set_visible(&mut s, v, &mut visible, &mut stale, out).await,
                    other => input(&mut s, &mut db, other, out).await,
                };
                if let Err((kind, msg)) = r {
                    return out.fail(kind, msg);
                }
            }
            _ = sleep_until(deadline) => {
                let _ = out.event(&Event::Closed { reason: String::new() });
                let _ = out.flush();
                return;
            }
        }
    }
}

async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(d) => tokio::time::sleep_until(d.into()).await,
        None => std::future::pending().await,
    }
}

async fn shutdown(s: &mut Session) -> Result<(), Fail> {
    if let Ok(frames) = s.stage.graceful_shutdown() {
        for f in frames {
            if let ActiveStageOutput::ResponseFrame(frame) = f {
                write(&mut s.framed, &frame).await?;
            }
        }
    }
    Ok(())
}

async fn try_resize(s: &mut Session, w: u16, h: u16, scale: u16) -> Result<bool, Fail> {
    let (w, h) = MonitorLayoutEntry::adjust_display_size(u32::from(w), u32::from(h));
    let scale = u32::from(scale.clamp(100, 500));
    match s.stage.encode_resize(w, h, Some(scale), None) {
        Some(Ok(frame)) => {
            write(&mut s.framed, &frame).await?;
            Ok(true)
        }
        Some(Err(e)) => Err((FailKind::Protocol, e.to_string())),
        None => Ok(false),
    }
}

async fn set_visible(
    s: &mut Session,
    v: bool,
    visible: &mut bool,
    stale: &mut bool,
    out: &mut Out,
) -> Result<(), Fail> {
    if *visible == v {
        return Ok(());
    }
    *visible = v;
    let (w, h) = (s.image.width(), s.image.height());
    if s.suppress_output_support && w > 0 && h > 0 {
        let pdu = SuppressOutputPdu {
            desktop_rect: v.then(|| InclusiveRectangle {
                left: 0,
                top: 0,
                right: w - 1,
                bottom: h - 1,
            }),
        };
        let mut buf = ironrdp_core::WriteBuf::new();
        s.stage
            .encode_static(&mut buf, ShareDataPdu::SuppressOutput(pdu))
            .map_err(|e| (FailKind::Protocol, e.to_string()))?;
        write(&mut s.framed, buf.filled()).await?;
    }
    if v && *stale {
        *stale = false;
        out.full(&s.image)
            .and_then(|_| out.event(&Event::FrameEnd))
            .and_then(|_| out.flush())
            .map_err(|e| (FailKind::Engine, e.to_string()))?;
    }
    Ok(())
}

async fn input(
    s: &mut Session,
    db: &mut Database,
    cmd: Command,
    out: &mut Out,
) -> Result<(), Fail> {
    let events = match cmd {
        Command::Key { scancode, down } => {
            let sc = Scancode::from_u16(scancode);
            db.apply([if down {
                Operation::KeyPressed(sc)
            } else {
                Operation::KeyReleased(sc)
            }])
        }
        Command::Unicode { ch, down } => db.apply([if down {
            Operation::UnicodeKeyPressed(ch)
        } else {
            Operation::UnicodeKeyReleased(ch)
        }]),
        Command::MouseMove { x, y } => {
            let x = x.min(s.image.width().saturating_sub(1));
            let y = y.min(s.image.height().saturating_sub(1));
            db.apply([Operation::MouseMove(MousePosition { x, y })])
        }
        Command::MouseButton { button, down } => {
            let Some(b) = MouseButton::from_idx(usize::from(button)) else {
                return Ok(());
            };
            db.apply([if down {
                Operation::MouseButtonPressed(b)
            } else {
                Operation::MouseButtonReleased(b)
            }])
        }
        Command::Wheel { vertical, units } => {
            db.apply([Operation::WheelRotations(WheelRotations {
                is_vertical: vertical,
                rotation_units: units.clamp(-255, 255),
            })])
        }
        Command::ReleaseAll => db.release_all(),
        Command::SyncLocks { caps, num, scroll } => {
            let mut v = db.apply([]);
            v.push(ironrdp_input::synchronize_event(scroll, num, caps, false));
            v
        }
        _ => return Ok(()),
    };
    if events.is_empty() {
        return Ok(());
    }
    let outputs = s
        .stage
        .process_fastpath_input(&mut s.image, &events)
        .map_err(|e| (FailKind::Protocol, e.to_string()))?;
    for o in outputs {
        if let ActiveStageOutput::ResponseFrame(frame) = o {
            write(&mut s.framed, &frame).await?;
        }
    }
    let _ = out;
    Ok(())
}

async fn process(
    s: &mut Session,
    action: ironrdp_pdu::Action,
    payload: &[u8],
    visible: bool,
    stale: &mut bool,
    out: &mut Out,
) -> Result<Flow, Fail> {
    let received_at = s.framed.last_read_at();
    let outputs = s
        .stage
        .process(&mut s.image, action, payload, received_at)
        .map_err(|e| (FailKind::Protocol, e.to_string()))?;
    let mut drew = false;
    for o in outputs {
        match o {
            ActiveStageOutput::ResponseFrame(frame) => {
                if !frame.is_empty() {
                    write(&mut s.framed, &frame).await?;
                }
            }
            ActiveStageOutput::GraphicsUpdate(region) => {
                if visible {
                    out.rect(&s.image, &region)
                        .map_err(|e| (FailKind::Engine, e.to_string()))?;
                    drew = true;
                } else {
                    *stale = true;
                }
            }
            ActiveStageOutput::Terminate(reason) => return Ok(Flow::Closed(reason.description())),
            ActiveStageOutput::DeactivateAll => {
                reactivate(s).await?;
                let _ = out.event(&Event::DesktopSize {
                    width: s.image.width(),
                    height: s.image.height(),
                });
                *stale = !visible;
                if visible {
                    out.full(&s.image)
                        .map_err(|e| (FailKind::Engine, e.to_string()))?;
                    drew = true;
                }
            }
            ActiveStageOutput::ServerRedirection(_) => {
                return Ok(Flow::Closed(
                    "the server redirected the session to another computer, which this version doesn't follow yet"
                        .into(),
                ));
            }
            _ => {}
        }
    }
    if s.stage.take_bitmap_recovery_request() {
        let (w, h) = (s.image.width(), s.image.height());
        if w > 0
            && h > 0
            && let Ok(frames) =
                s.stage
                    .request_full_redraw(w, h, s.refresh_rect_support, s.suppress_output_support)
        {
            for f in frames {
                write(&mut s.framed, &f).await?;
            }
        }
    }
    if drew {
        out.event(&Event::FrameEnd)
            .and_then(|_| out.flush())
            .map_err(|e| (FailKind::Engine, e.to_string()))?;
    }
    Ok(Flow::Continue)
}

/// Deactivation-Reactivation Sequence (MS-RDPBCGR 1.3.1.3): servers run it after a Display Control resize.
async fn reactivate(s: &mut Session) -> Result<(), Fail> {
    use ironrdp_connector::connection_activation::ConnectionActivationState;
    let mut seq = s.activation.create();
    let mut buf = ironrdp_core::WriteBuf::new();
    loop {
        let written = tokio::time::timeout(
            HANDSHAKE_TIMEOUT,
            ironrdp_async::single_sequence_step_read(&mut s.framed, &mut seq, &mut buf),
        )
        .await
        .map_err(|_| {
            (
                FailKind::Network,
                "timed out while the server resized".to_string(),
            )
        })?
        .map_err(|e| (FailKind::Protocol, format!("{}", e.report())))?;
        if written.size().is_some() {
            write(&mut s.framed, buf.filled()).await?;
        }
        match seq.connection_activation_state() {
            ConnectionActivationState::Finalized {
                desktop_size,
                share_id,
                static_channel_chunk_size,
                enable_server_pointer: _,
                pointer_software_rendering: _,
                refresh_rect_support,
                suppress_output_support,
                ..
            } => {
                check_size(desktop_size.width, desktop_size.height)
                    .map_err(|e| (FailKind::Protocol, e.to_string()))?;
                s.image =
                    DecodedImage::new(PixelFormat::BgrA32, desktop_size.width, desktop_size.height);
                if !s.stage.reactivate(
                    seq.io_channel_id(),
                    seq.user_channel_id(),
                    share_id,
                    false,
                    false,
                    static_channel_chunk_size,
                ) {
                    return Err((FailKind::Protocol, "invalid channel chunk size".into()));
                }
                s.refresh_rect_support = refresh_rect_support;
                s.suppress_output_support = suppress_output_support;
                return Ok(());
            }
            ConnectionActivationState::Redirected { .. } => {
                return Err((
                    FailKind::Protocol,
                    "the server redirected the session to another computer".into(),
                ));
            }
            _ => {}
        }
    }
}
