//! Casting all of the computer's sound to a Chromecast or Sonos (Settings → Sound → Cast).
//! While it's on, a null sink is the default output, so every app plays into it; its monitor is
//! encoded as MP3 by ffmpeg and served over HTTP, and the device is told to play that: a
//! Chromecast through the Cast protocol's Default Media Receiver, a Sonos group as a radio
//! station (tern_common::sonos). The visualizer goes on reading the default output's monitor,
//! shown as late as the device plays it.
//!
//! The device is told to stop when casting is turned off. When it stops by itself (something
//! else is cast to it, or it's turned off), casting is turned off and the sound comes back here.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream, UdpSocket};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tern_common::cast::{self as common, Kind, SINK};
use tern_common::spectrum;

use crate::config::Config;

/// The port the device fetches the sound from (another if it's taken).
const PORT: u16 = 8019;
/// The Default Media Receiver: plays a URL.
const APP: &str = "CC1AD845";
const NS_CONN: &str = "urn:x-cast:com.google.cast.tp.connection";
const NS_HEART: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const NS_RECV: &str = "urn:x-cast:com.google.cast.receiver";
const NS_MEDIA: &str = "urn:x-cast:com.google.cast.media";
/// What's encoded: 48 kHz 16-bit stereo, as bytes a second.
const RATE: u32 = 48000;
const BYTES_PER_SEC: usize = RATE as usize * 4;

#[derive(Default)]
pub struct Cast {
    session: Option<Session>,
    /// The device a session ended on by itself: not started again until another is picked.
    ended: Option<String>,
    /// Strays from an earlier tern-shell were looked for.
    swept: bool,
}

struct Session {
    id: String,
    offset_ms: i32,
    stop: Arc<AtomicBool>,
    /// Set by the session as it ends by itself.
    done: Arc<AtomicBool>,
    offset: Arc<Mutex<i32>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Cast {
    /// Start or stop casting to match the settings. Cheap when nothing changed. True when a
    /// session ended by itself, so the setting should be turned off.
    pub fn apply(&mut self, cfg: &Config) -> bool {
        if !self.swept {
            self.swept = true;
            remove_sink(None);
        }
        let want = cfg.cast_device.trim();
        if self.ended.as_deref().is_some_and(|e| e != want) {
            self.ended = None;
        }
        if let Some(s) = &mut self.session {
            if s.done.load(Ordering::Relaxed) {
                let id = s.id.clone();
                self.stop();
                self.ended = Some(id);
                return !want.is_empty();
            }
            if s.id == want {
                if s.offset_ms != cfg.cast_offset_ms {
                    s.offset_ms = cfg.cast_offset_ms;
                    if let Ok(mut o) = s.offset.lock() {
                        *o = cfg.cast_offset_ms;
                    }
                }
                return false;
            }
            self.stop();
        }
        if want.is_empty() || self.ended.as_deref() == Some(want) {
            return false;
        }
        let (stop, done, offset) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(cfg.cast_offset_ms)));
        let (id, name) = (want.to_string(), cfg.cast_name.clone());
        let (st, dn, of) = (stop.clone(), done.clone(), offset.clone());
        let thread = std::thread::Builder::new().name("cast".into()).spawn(move || run(&id, &name, &st, &dn, &of)).ok();
        self.session = Some(Session { id: want.to_string(), offset_ms: cfg.cast_offset_ms, stop, done, offset, thread });
        false
    }

    fn stop(&mut self) {
        if let Some(mut s) = self.session.take() {
            s.stop.store(true, Ordering::Relaxed);
            if let Some(t) = s.thread.take() {
                let _ = t.join();
            }
        }
    }
}

impl Drop for Cast {
    fn drop(&mut self) {
        self.stop();
    }
}

fn status(s: &str) {
    common::write_status(s);
}

/// One session, start to end, on its own thread.
fn run(id: &str, name: &str, stop: &AtomicBool, done: &AtomicBool, offset: &Mutex<i32>) {
    let label = if name.is_empty() { "the device" } else { name };
    status(&format!("Looking for {label}…"));
    let Some(dev) = common::discover().into_iter().find(|d| d.is(id)) else {
        status(&format!("Couldn't find {label} on the network"));
        done.store(true, Ordering::Relaxed);
        return;
    };
    let Ok(ip) = dev.ip.parse::<IpAddr>() else { return };
    // the address the device reaches us on: the one our packets to it leave from
    let Some(me) = UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect((ip, dev.port)).and_then(|_| s.local_addr())).ok().map(|a| a.ip()) else {
        status(&format!("Couldn't reach {}", dev.name));
        done.store(true, Ordering::Relaxed);
        return;
    };
    let server = match Server::start(stop) {
        Ok(s) => s,
        Err(e) => {
            status(&format!("Couldn't serve the sound: {e}"));
            done.store(true, Ordering::Relaxed);
            return;
        }
    };
    let before = make_sink(&dev.name);
    let url = format!("http://{me}:{}/{}.mp3", server.port, server.token);
    status(&format!("Connecting to {}…", dev.name));
    let result = match dev.kind {
        Kind::Chromecast => cast(ip, dev.port, &url, &dev.name, stop, &server, offset),
        Kind::Sonos => sonos(&format!("{ip}:{}", dev.port), &url, &dev.name, stop, &server, offset),
    };
    let ended = match result {
        Ok(()) => false,
        Err(e) => {
            status(&format!("Stopped casting to {}: {e}", dev.name));
            true
        }
    };
    server.stop.store(true, Ordering::Relaxed);
    spectrum::set_delay(Duration::ZERO);
    remove_sink(before.as_deref());
    if ended {
        done.store(true, Ordering::Relaxed);
    } else {
        status("");
    }
}

/// Make the null sink and make it the default; the default before, to go back to.
fn make_sink(name: &str) -> Option<String> {
    remove_sink(None);
    let before = pactl(&["get-default-sink"]).filter(|s| s != SINK);
    let clean: String = name.chars().filter(|c| !matches!(c, '"' | '\'' | '\\')).collect();
    // the monitor follows the volume, so the volume keys still turn it down
    // (pipewire-pulse wants the whole list quoted, and the name in it quoted again)
    let props = format!("sink_properties=\"device.description='{clean} (cast)' monitor.channel-volumes=true\"");
    pactl(&["load-module", "module-null-sink", &format!("sink_name={SINK}"), &props]);
    pactl(&["set-default-sink", SINK]);
    spectrum::default_changed();
    before
}

/// Take the null sink away, giving the default back to `before` if it's still ours.
fn remove_sink(before: Option<&str>) {
    let ours = pactl(&["get-default-sink"]).as_deref() == Some(SINK);
    if ours && let Some(b) = before {
        pactl(&["set-default-sink", b]);
    }
    for line in pactl(&["list", "short", "modules"]).unwrap_or_default().lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 3 && f[1] == "module-null-sink" && f[2].contains(&format!("sink_name={SINK}")) {
            pactl(&["unload-module", f[0]]);
        }
    }
    if ours {
        spectrum::default_changed();
    }
}

fn pactl(args: &[&str]) -> Option<String> {
    let out = Command::new("pactl").args(args).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

// ---- the sound, over HTTP ----

struct Server {
    port: u16,
    /// In the URL, so only the device (told it) can listen in.
    token: String,
    stop: Arc<AtomicBool>,
    /// When the device's stream began, to tell how far behind it plays.
    began: Arc<Mutex<Option<Instant>>>,
}

impl Server {
    fn start(session_stop: &AtomicBool) -> io::Result<Server> {
        let listener = TcpListener::bind(("0.0.0.0", PORT)).or_else(|_| TcpListener::bind(("0.0.0.0", 0)))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let token = token();
        let stop = Arc::new(AtomicBool::new(session_stop.load(Ordering::Relaxed)));
        let began = Arc::new(Mutex::new(None));
        let (st, tk, bg) = (stop.clone(), token.clone(), began.clone());
        std::thread::spawn(move || {
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((sock, _)) => {
                        let (st, tk, bg) = (st.clone(), tk.clone(), bg.clone());
                        std::thread::spawn(move || {
                            if let Err(e) = serve(sock, &tk, &st, &bg) {
                                eprintln!("cast: stream ended: {e}");
                            }
                        });
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
                    Err(_) => std::thread::sleep(Duration::from_millis(500)),
                }
            }
        });
        Ok(Server { port, token, stop, began })
    }
}

fn token() -> String {
    let mut b = [0u8; 16];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        b = (t ^ (std::process::id() as u128) << 64).to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// One request: the stream, for as long as the device reads it.
fn serve(mut sock: TcpStream, token: &str, stop: &AtomicBool, began: &Mutex<Option<Instant>>) -> io::Result<()> {
    sock.set_nonblocking(false)?;
    sock.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut req = Vec::new();
    let mut buf = [0u8; 1024];
    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = sock.read(&mut buf)?;
        if n == 0 || req.len() > 16384 {
            return Ok(());
        }
        req.extend_from_slice(&buf[..n]);
    }
    let req = String::from_utf8_lossy(&req);
    let mut first = req.lines().next().unwrap_or_default().split(' ');
    let (method, path) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
    if path != format!("/{token}.mp3") || !matches!(method, "GET" | "HEAD") {
        sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    }
    sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nCache-Control: no-cache, no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n")?;
    if method == "HEAD" {
        return Ok(());
    }
    let mut enc = Encoder::start()?;
    let mut out = enc.ffmpeg.stdout.take().ok_or_else(|| io::Error::other("no ffmpeg output"))?;
    let mut buf = [0u8; 4096];
    let mut first = true;
    let result = loop {
        if stop.load(Ordering::Relaxed) {
            break Ok(());
        }
        let n = match out.read(&mut buf) {
            Ok(0) => break Err(io::Error::other("ffmpeg stopped")),
            Ok(n) => n,
            Err(e) => break Err(e),
        };
        if let Err(e) = sock.write_all(&buf[..n]) {
            // the device hung up (it does, between tries)
            break if e.kind() == io::ErrorKind::BrokenPipe || e.kind() == io::ErrorKind::ConnectionReset { Ok(()) } else { Err(e) };
        }
        if first {
            first = false;
            if let Ok(mut b) = began.lock() {
                *b = Some(Instant::now());
            }
        }
    };
    let _ = sock.shutdown(Shutdown::Both);
    drop(enc);
    result
}

/// parec on the null sink's monitor into ffmpeg, kept going in real time: an idle sink sends
/// nothing, and a stream that stops is one the device gives up on, so the gaps are filled
/// with silence.
struct Encoder {
    parec: Child,
    ffmpeg: Child,
    stop: Arc<AtomicBool>,
}

impl Encoder {
    fn start() -> io::Result<Encoder> {
        let mut parec = Command::new("parec")
            .args(["--raw", "--format=s16le", "--channels=2", &format!("--rate={RATE}"), "--latency-msec=20"])
            .arg(format!("--device={SINK}.monitor"))
            .args(["--client-name=Tern cast", "--stream-name=Tern cast"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut ffmpeg = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "s16le", "-ar", &RATE.to_string(), "-ac", "2", "-i", "pipe:0"])
            .args(["-c:a", "libmp3lame", "-b:a", "256k", "-write_xing", "0", "-id3v2_version", "0", "-flush_packets", "1", "-f", "mp3", "pipe:1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .inspect_err(|_| {
                let _ = parec.kill();
            })?;
        let stop = Arc::new(AtomicBool::new(false));
        let queue: Arc<Mutex<VecDeque<u8>>> = Arc::new(Mutex::new(VecDeque::new()));
        // read what plays
        if let Some(mut src) = parec.stdout.take() {
            let (q, st) = (queue.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while !st.load(Ordering::Relaxed) {
                    match src.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if let Ok(mut q) = q.lock() {
                                q.extend(&buf[..n]);
                            }
                        }
                    }
                }
            });
        }
        // and pass it on at the rate it plays, silence in the gaps
        if let Some(mut sink) = ffmpeg.stdin.take() {
            let (q, st) = (queue, stop.clone());
            std::thread::spawn(move || {
                let start = Instant::now();
                let mut sent = 0usize;
                let (slack, most) = (BYTES_PER_SEC / 10, BYTES_PER_SEC * 3 / 10);
                while !st.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(10));
                    let due = (start.elapsed().as_secs_f64() * BYTES_PER_SEC as f64) as usize / 4 * 4;
                    let mut chunk = Vec::new();
                    if let Ok(mut q) = q.lock() {
                        // fallen far behind (it came all at once after a gap): skip ahead
                        if q.len() > most {
                            let drop = (q.len() - slack) / 4 * 4;
                            q.drain(..drop);
                        }
                        let take = (due.saturating_sub(sent)).min(q.len()) / 4 * 4;
                        chunk.extend(q.drain(..take));
                    }
                    sent += chunk.len();
                    // nothing came for a while: silence, up to now less a little
                    if due > sent + slack {
                        let pad = (due - sent - slack / 2) / 4 * 4;
                        chunk.resize(chunk.len() + pad, 0);
                        sent += pad;
                    }
                    if !chunk.is_empty() && sink.write_all(&chunk).is_err() {
                        break;
                    }
                }
            });
        }
        Ok(Encoder { parec, ffmpeg, stop })
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for c in [&mut self.parec, &mut self.ffmpeg] {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

// ---- the Cast protocol ----

/// The connection to the device: TLS on its port, then length-prefixed protobuf CastMessages,
/// each carrying JSON.
struct Conn {
    tls: rustls::StreamOwned<rustls::ClientConnection, TcpStream>,
    buf: Vec<u8>,
    request: u64,
}

/// A message from the device: who from, its namespace, and its JSON.
struct Msg {
    from: String,
    ns: String,
    body: Value,
}

/// Chromecasts' certificates are their own, signed by Google for the device; nothing on the
/// LAN can check them against a name, so any is taken (as every Cast sender does).
#[derive(Debug)]
struct AnyCert;

impl rustls::client::danger::ServerCertVerifier for AnyCert {
    fn verify_server_cert(
        &self,
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(&self, _: &[u8], _: &rustls::pki_types::CertificateDer<'_>, _: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(&self, _: &[u8], _: &rustls::pki_types::CertificateDer<'_>, _: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        provider().signature_verification_algorithms.supported_schemes()
    }
}

/// ring's algorithms. (Deprecated for lacking post-quantum key exchange, which a Chromecast
/// doesn't offer anyway, and nothing here is secret beyond the stream's address.)
#[allow(deprecated)]
fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

impl Conn {
    fn open(ip: IpAddr, port: u16) -> io::Result<Conn> {
        let provider = Arc::new(provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AnyCert))
            .with_no_client_auth();
        let conn = rustls::ClientConnection::new(Arc::new(config), rustls::pki_types::ServerName::IpAddress(ip.into())).map_err(io::Error::other)?;
        let sock = TcpStream::connect_timeout(&(ip, port).into(), Duration::from_secs(5))?;
        sock.set_read_timeout(Some(Duration::from_millis(250)))?;
        sock.set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(Conn { tls: rustls::StreamOwned::new(conn, sock), buf: Vec::new(), request: 0 })
    }

    fn send(&mut self, to: &str, ns: &str, mut body: Value) -> io::Result<u64> {
        self.request += 1;
        if body.get("type").is_some_and(|t| t != "PING" && t != "PONG" && t != "CONNECT" && t != "CLOSE") {
            body["requestId"] = json!(self.request);
        }
        let frame = encode("sender-0", to, ns, &body.to_string());
        self.tls.write_all(&frame)?;
        self.tls.flush()?;
        Ok(self.request)
    }

    /// The next message, or None if none came in a moment.
    fn recv(&mut self) -> io::Result<Option<Msg>> {
        loop {
            if self.buf.len() >= 4 {
                let len = u32::from_be_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]) as usize;
                if len > 1 << 20 {
                    return Err(io::Error::other("bad message from the device"));
                }
                if self.buf.len() >= 4 + len {
                    let msg: Vec<u8> = self.buf.drain(..4 + len).skip(4).collect();
                    let Some((from, ns, payload)) = decode(&msg) else { continue };
                    let body = serde_json::from_str(&payload).unwrap_or(Value::Null);
                    return Ok(Some(Msg { from, ns, body }));
                }
            }
            let mut chunk = [0u8; 4096];
            match self.tls.read(&mut chunk) {
                Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the device hung up")),
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
    }
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// A CastMessage (protocol version 0, a string payload), length first.
fn encode(from: &str, to: &str, ns: &str, payload: &str) -> Vec<u8> {
    let mut m = vec![0x08, 0x00];
    for (tag, s) in [(0x12u8, from), (0x1a, to), (0x22, ns)] {
        m.push(tag);
        varint(&mut m, s.len() as u64);
        m.extend_from_slice(s.as_bytes());
    }
    m.extend_from_slice(&[0x28, 0x00, 0x32]);
    varint(&mut m, payload.len() as u64);
    m.extend_from_slice(payload.as_bytes());
    let mut out = (m.len() as u32).to_be_bytes().to_vec();
    out.extend(m);
    out
}

/// A CastMessage's source, namespace and string payload.
fn decode(m: &[u8]) -> Option<(String, String, String)> {
    let (mut from, mut ns, mut payload) = (String::new(), String::new(), String::new());
    let mut i = 0;
    let read_varint = |i: &mut usize| -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = *m.get(*i)?;
            *i += 1;
            v |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    };
    while i < m.len() {
        let key = read_varint(&mut i)?;
        match key & 7 {
            0 => {
                read_varint(&mut i)?;
            }
            2 => {
                let len = read_varint(&mut i)? as usize;
                let bytes = m.get(i..i + len)?;
                i += len;
                let s = String::from_utf8_lossy(bytes).into_owned();
                match key >> 3 {
                    2 => from = s,
                    4 => ns = s,
                    6 => payload = s,
                    _ => {}
                }
            }
            _ => return None,
        }
    }
    Some((from, ns, payload))
}

/// Launch the media receiver on the device, have it play `url`, and keep it going until
/// `stop` (Ok) or it stops by itself (Err, saying why).
fn cast(ip: IpAddr, port: u16, url: &str, name: &str, stop: &AtomicBool, server: &Server, offset: &Mutex<i32>) -> Result<(), String> {
    let mut c = Conn::open(ip, port).map_err(|e| format!("couldn't connect ({e})"))?;
    let io = |e: io::Error| e.to_string();
    c.send("receiver-0", NS_CONN, json!({"type": "CONNECT"})).map_err(io)?;
    c.send("receiver-0", NS_RECV, json!({"type": "LAUNCH", "appId": APP})).map_err(io)?;

    let mut session = String::new();
    let mut transport = String::new();
    let mut media_session: Option<u64> = None;
    let mut loaded = false;
    let mut playing = false;
    let start = Instant::now();
    let mut pinged = Instant::now();
    let mut asked = Instant::now();
    let mut lag: Option<f64> = None;

    loop {
        if stop.load(Ordering::Relaxed) {
            if !session.is_empty() {
                let _ = c.send("receiver-0", NS_RECV, json!({"type": "STOP", "sessionId": session}));
            }
            let _ = c.send("receiver-0", NS_CONN, json!({"type": "CLOSE"}));
            return Ok(());
        }
        if transport.is_empty() && start.elapsed() > Duration::from_secs(20) {
            return Err("it didn't start the player".into());
        }
        if pinged.elapsed() > Duration::from_secs(5) {
            pinged = Instant::now();
            c.send("receiver-0", NS_HEART, json!({"type": "PING"})).map_err(io)?;
        }
        if let Some(ms) = media_session
            && asked.elapsed() > Duration::from_secs(2)
        {
            asked = Instant::now();
            c.send(&transport, NS_MEDIA, json!({"type": "GET_STATUS", "mediaSessionId": ms})).map_err(io)?;
        }
        let Some(msg) = c.recv().map_err(io)? else { continue };
        let kind = msg.body["type"].as_str().unwrap_or_default().to_string();
        match (msg.ns.as_str(), kind.as_str()) {
            (NS_HEART, "PING") => {
                c.send(&msg.from, NS_HEART, json!({"type": "PONG"})).map_err(io)?;
            }
            (NS_CONN, "CLOSE") if msg.from == transport || msg.from == "receiver-0" => {
                return Err("the device closed it".into());
            }
            (NS_RECV, "RECEIVER_STATUS") => {
                let apps = msg.body["status"]["applications"].as_array().cloned().unwrap_or_default();
                if !session.is_empty() {
                    if !apps.iter().any(|a| a["sessionId"].as_str() == Some(&session)) {
                        return Err("something else is playing on it".into());
                    }
                    continue;
                }
                if let Some(app) = apps.iter().find(|a| a["appId"].as_str() == Some(APP)) {
                    session = app["sessionId"].as_str().unwrap_or_default().to_string();
                    transport = app["transportId"].as_str().unwrap_or_default().to_string();
                    c.send(&transport, NS_CONN, json!({"type": "CONNECT"})).map_err(io)?;
                    c.send(
                        &transport,
                        NS_MEDIA,
                        json!({
                            "type": "LOAD",
                            "sessionId": session,
                            "autoplay": true,
                            "media": {
                                "contentId": url,
                                "contentType": "audio/mpeg",
                                "streamType": "LIVE",
                                "metadata": {"metadataType": 3, "title": "This computer", "artist": "Tern"},
                            },
                        }),
                    )
                    .map_err(io)?;
                    loaded = true;
                    status(&format!("Starting on {name}…"));
                }
            }
            (NS_RECV, "LAUNCH_ERROR") => return Err(format!("it wouldn't start the player ({})", msg.body["reason"].as_str().unwrap_or("no reason given"))),
            (NS_MEDIA, "LOAD_FAILED" | "LOAD_CANCELLED") => return Err("it couldn't play the sound from this computer (is a firewall blocking it?)".into()),
            (NS_MEDIA, "MEDIA_STATUS") if loaded => {
                let Some(st) = msg.body["status"].as_array().and_then(|a| a.first()).cloned() else { continue };
                media_session = st["mediaSessionId"].as_u64().or(media_session);
                match st["playerState"].as_str().unwrap_or_default() {
                    "PLAYING" => {
                        if !playing {
                            playing = true;
                            status(&format!("Casting to {name}"));
                        }
                        // how far behind it plays: what's been sent, less what it's played
                        let began = server.began.lock().ok().and_then(|b| *b);
                        if let (Some(b), Some(t)) = (began, st["currentTime"].as_f64()) {
                            let now = (b.elapsed().as_secs_f64() - t).clamp(0.0, 8.0);
                            let l = lag.map_or(now, |l| l + (now - l) * 0.3);
                            lag = Some(l);
                            let adjust = offset.lock().map(|o| *o).unwrap_or(0) as f64 / 1000.0;
                            spectrum::set_delay(Duration::from_secs_f64((l + adjust).max(0.0)));
                        }
                    }
                    "BUFFERING" => {}
                    "IDLE" if playing || st["idleReason"].is_string() => {
                        let why = st["idleReason"].as_str().unwrap_or_default();
                        return Err(match why {
                            "ERROR" => "the device couldn't keep playing the sound".into(),
                            "INTERRUPTED" | "CANCELLED" => "something else is playing on it".into(),
                            _ => "it stopped playing".into(),
                        });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

// ---- Sonos ----

/// Have the Sonos group led by `addr` play `url` as a radio station, and keep watching until
/// `stop` (Ok) or something else is played on it (Err, saying why).
fn sonos(addr: &str, url: &str, name: &str, stop: &AtomicBool, server: &Server, offset: &Mutex<i32>) -> Result<(), String> {
    use tern_common::sonos;
    sonos::play_stream(addr, url, "This computer").map_err(|e| format!("it wouldn't play ({e})"))?;
    status(&format!("Starting on {name}…"));
    let start = Instant::now();
    let mut playing = false;
    let mut lag: Option<f64> = None;
    let mut misses = 0;
    let mut asked: Option<Instant> = None;
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = sonos::stop(addr);
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
        // often while it starts, to see when it does; then every couple of seconds
        let every = if playing { Duration::from_secs(2) } else { Duration::from_millis(250) };
        if asked.is_some_and(|a| a.elapsed() < every) {
            continue;
        }
        asked = Some(Instant::now());
        let (uri, state) = match sonos::now_playing(addr) {
            Ok(n) => {
                misses = 0;
                n
            }
            Err(_) => {
                misses += 1;
                if misses >= 5 {
                    return Err("it stopped answering".into());
                }
                continue;
            }
        };
        // (by the stream's own secret part, however it writes the rest)
        if !uri.contains(&server.token) {
            return Err("something else is playing on it".into());
        }
        if state == "PLAYING" && !playing {
            playing = true;
            status(&format!("Casting to {name}"));
            // it buffered from when the stream began until it started playing: that far behind
            let began = server.began.lock().ok().and_then(|b| *b);
            lag = Some(began.map_or(0.0, |b| b.elapsed().as_secs_f64()).clamp(0.0, 8.0));
        }
        if let Some(l) = lag {
            let adjust = offset.lock().map(|o| *o).unwrap_or(0) as f64 / 1000.0;
            spectrum::set_delay(Duration::from_secs_f64((l + adjust).max(0.0)));
        }
        if !playing && start.elapsed() > Duration::from_secs(20) {
            let _ = sonos::stop(addr);
            return Err("it couldn't play the sound from this computer (is a firewall blocking it?)".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip() {
        let f = encode("sender-0", "receiver-0", NS_RECV, r#"{"type":"LAUNCH"}"#);
        let len = u32::from_be_bytes([f[0], f[1], f[2], f[3]]) as usize;
        assert_eq!(len, f.len() - 4);
        let (from, ns, payload) = decode(&f[4..]).unwrap();
        assert_eq!((from.as_str(), ns.as_str(), payload.as_str()), ("sender-0", NS_RECV, r#"{"type":"LAUNCH"}"#));
    }

    #[test]
    fn long_payloads_take_two_length_bytes() {
        let body = "x".repeat(300);
        let f = encode("a", "b", "c", &body);
        assert_eq!(decode(&f[4..]).unwrap().2, body);
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// Serves the null sink's monitor, without making it the default; run by hand.
    #[test]
    #[ignore]
    fn serves_sound_and_silence() {
        let m = pactl(&["load-module", "module-null-sink", &format!("sink_name={SINK}")]).unwrap();
        let stop = AtomicBool::new(false);
        let server = Server::start(&stop).unwrap();
        let url = format!("http://127.0.0.1:{}/{}.mp3", server.port, server.token);
        let bad = Command::new("curl").args(["-s", "-o", "/dev/null", "-w", "%{http_code}", &format!("http://127.0.0.1:{}/nope.mp3", server.port)]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&bad.stdout), "404");
        // 2 s idle, then a tone for 2 s
        let tone = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(2));
            let _ = Command::new("sh").arg("-c").arg(format!("timeout 2 ffmpeg -loglevel error -re -f lavfi -i sine=440 -f s16le -ar 48000 -ac 2 - | pacat --raw --format=s16le --rate=48000 --channels=2 -d {SINK}")).status();
        });
        let out = Command::new("curl").args(["-s", "--max-time", "4", &url]).output().unwrap();
        tone.join().unwrap();
        server.stop.store(true, Ordering::Relaxed);
        pactl(&["unload-module", &m]);
        let path = std::env::temp_dir().join("tern-cast-test.mp3");
        std::fs::write(&path, &out.stdout).unwrap();
        eprintln!("{} bytes in 4 s, at {}", out.stdout.len(), path.display());
        assert!(server.began.lock().unwrap().is_some());
        // 256 kb/s for about 4 s, silence included
        assert!(out.stdout.len() > 100_000, "{}", out.stdout.len());
    }

    /// Asks a device (TERN_CAST_IP) what it's running: only reads, plays nothing.
    #[test]
    #[ignore]
    fn asks_a_device_its_status() {
        let Ok(ip) = std::env::var("TERN_CAST_IP") else { return };
        let mut c = Conn::open(ip.parse().unwrap(), 8009).unwrap();
        c.send("receiver-0", NS_CONN, json!({"type": "CONNECT"})).unwrap();
        c.send("receiver-0", NS_RECV, json!({"type": "GET_STATUS"})).unwrap();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if let Some(m) = c.recv().unwrap()
                && m.body["type"] == "RECEIVER_STATUS"
            {
                eprintln!("{}", m.body["status"]);
                let _ = c.send("receiver-0", NS_CONN, json!({"type": "CLOSE"}));
                return;
            }
        }
        panic!("no status");
    }
}
