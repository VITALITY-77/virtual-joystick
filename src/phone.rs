//! The phone link: a small web page that makes a phone on the same network a part of the
//! controller. Nothing to install, nothing goes through the internet, and it is off until the
//! user turns it on.
//!
//! One port speaks both http and https. The page works at once over http; only the motion
//! sensors need https, and there the phone warns once, as this PC signs its own certificate.
//! A phone gets in with the code that the window shows, and only one plays at a time. A phone
//! that goes silent is let go of, so nothing stays held.

use crate::engine::Screen;
use crate::pad;
use rand::Rng;
use rustls::pki_types::PrivatePkcs8KeyDer;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{handshake::derive_accept_key, Message, WebSocket};

const PAGE: &str = include_str!("../assets/phone.html");
const LOGO: &[u8] = include_bytes!("../assets/icon.png");
/// The usual port, two others in case it is taken, then any: a firewall rule or a bookmark
/// should stay right.
const PORTS: [u16; 4] = [4680, 4681, 4682, 0];
/// The page sends at least five times a second. After this much silence everything is released.
const SILENCE: Duration = Duration::from_millis(1500);
/// How long a whole request may take, how large it may be, and how many may be open.
const PATIENCE: Duration = Duration::from_secs(5);
const MAX_REQUEST: usize = 8 * 1024;
const MAX_OPEN: usize = 16;
/// So many wrong codes in a row, then nobody gets in for a while.
const TRIES: u32 = 8;
const LOCKED: Duration = Duration::from_secs(30);

/// What the link tells the engine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Report {
    /// A phone got in.
    Joined,
    /// What it holds now.
    Held(Screen),
    /// It is gone, or it went silent.
    Left,
}

/// The running link. Dropping it closes the port and every connection.
pub struct Link {
    hub: Arc<Hub>,
    at: SocketAddr,
}

struct Hub {
    code: String,
    tls: Arc<ServerConfig>,
    door: Mutex<Door>,
}

struct Door {
    /// None once the link is closed: nothing may reach the engine any more.
    report: Option<Box<dyn Fn(Report) + Send>>,
    /// The connection that plays now.
    player: Option<u64>,
    open: HashMap<u64, TcpStream>,
    count: u64,
    wrong: u32,
    locked_until: Option<Instant>,
}

#[derive(Debug, PartialEq)]
enum Answer {
    Welcome,
    WrongCode,
    Locked,
}

impl Link {
    pub fn start(at: IpAddr, report: impl Fn(Report) + Send + 'static) -> Result<Self, String> {
        let listener = PORTS.iter().map(|port| TcpListener::bind((at, *port))).find_map(Result::ok).ok_or("Windows gave it no port")?;
        let at = listener.local_addr().map_err(|e| e.to_string())?;
        let door = Door { report: Some(Box::new(report)), player: None, open: HashMap::new(), count: 0, wrong: 0, locked_until: None };
        let code = format!("{:06}", rand::thread_rng().gen_range(0..1_000_000));
        let hub = Arc::new(Hub { code, tls: certificate()?, door: Mutex::new(door) });
        let shared = Arc::clone(&hub);
        thread::Builder::new().name("phone link".into()).spawn(move || shared.listen(&listener)).map_err(|e| e.to_string())?;
        Ok(Self { hub, at })
    }

    pub fn port(&self) -> u16 {
        self.at.port()
    }

    pub fn code(&self) -> &str {
        &self.hub.code
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let mut door = self.hub.door();
        door.report = None;
        for (_, wire) in door.open.drain() {
            let _ = wire.shutdown(Shutdown::Both);
        }
        drop(door);
        // The listening thread sits in `accept`: a last visitor wakes it, and it sees the end.
        let ip = if self.at.ip().is_unspecified() { Ipv4Addr::LOCALHOST.into() } else { self.at.ip() };
        let _ = TcpStream::connect_timeout(&SocketAddr::new(ip, self.at.port()), Duration::from_millis(300));
    }
}

impl Hub {
    fn door(&self) -> MutexGuard<'_, Door> {
        self.door.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn listen(self: &Arc<Self>, listener: &TcpListener) {
        for visitor in listener.incoming() {
            let mut door = self.door();
            if door.report.is_none() {
                return;
            }
            let Ok(visitor) = visitor else {
                drop(door);
                thread::sleep(Duration::from_millis(50)); // out of sockets, for example
                continue;
            };
            let Ok(copy) = visitor.try_clone() else { continue };
            if door.open.len() >= MAX_OPEN {
                continue;
            }
            door.count += 1;
            let id = door.count;
            door.open.insert(id, copy);
            drop(door);
            let hub = Arc::clone(self);
            let served = thread::Builder::new().name("phone".into()).spawn(move || {
                let _ = hub.serve(id, visitor); // a visitor that fails is just gone
                hub.leave(id);
            });
            if served.is_err() {
                self.leave(id);
            }
        }
    }

    fn serve(&self, id: u64, tcp: TcpStream) -> io::Result<()> {
        tcp.set_nodelay(true)?;
        tcp.set_read_timeout(Some(SILENCE))?;
        tcp.set_write_timeout(Some(SILENCE))?;
        let mut first = [0];
        if tcp.peek(&mut first)? == 0 {
            return Ok(());
        }
        const TLS_HELLO: u8 = 22;
        let mut wire = if first[0] == TLS_HELLO {
            let tls = ServerConnection::new(Arc::clone(&self.tls)).map_err(io::Error::other)?;
            Wire::Secret(Box::new(StreamOwned::new(tls, tcp)))
        } else {
            Wire::Plain(tcp)
        };
        let request = Request::read(&mut wire)?;
        match request.path.as_str() {
            "/" => reply(&mut wire, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
            "/v.png" => reply(&mut wire, "200 OK", "image/png", LOGO),
            "/play" => match request.accept_key() {
                Some(key) => {
                    write!(wire, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {key}\r\n\r\n")?;
                    wire.flush()?;
                    let limits = WebSocketConfig::default().read_buffer_size(4096).write_buffer_size(0).max_message_size(Some(256)).max_frame_size(Some(256));
                    let mut phone = WebSocket::from_raw_socket(wire, Role::Server, Some(limits));
                    let _ = self.play(id, &mut phone);
                    let _ = phone.close(None);
                    let _ = phone.flush();
                    Ok(())
                }
                None => reply(&mut wire, "400 Bad Request", "text/plain", b"This address is for the page itself."),
            },
            _ => reply(&mut wire, "404 Not Found", "text/plain", b"Nothing here."),
        }
    }

    /// First the code, then what the phone holds, until it is gone.
    fn play(&self, id: u64, phone: &mut WebSocket<Wire>) -> Result<(), tungstenite::Error> {
        let Message::Text(code) = phone.read()? else { return Ok(()) };
        let answer = self.ask(id, &code);
        phone.send(Message::text(match answer {
            Answer::Welcome => "welcome",
            Answer::WrongCode => "wrong code",
            Answer::Locked => "locked",
        }))?;
        if answer != Answer::Welcome {
            return Ok(());
        }
        loop {
            let Message::Binary(bytes) = phone.read()? else { continue };
            let Some(held) = read_held(&bytes) else { return Ok(()) };
            if !self.hold(id, held) {
                return phone.send(Message::text("taken"));
            }
        }
    }

    /// Lets a phone with the right code play, in place of the one before.
    fn ask(&self, id: u64, code: &str) -> Answer {
        let mut door = self.door();
        let now = Instant::now();
        if door.locked_until.is_some_and(|until| now < until) {
            return Answer::Locked;
        }
        if code != self.code {
            door.wrong += 1;
            if door.wrong >= TRIES {
                door.wrong = 0;
                door.locked_until = Some(now + LOCKED);
            }
            return Answer::WrongCode;
        }
        door.wrong = 0;
        door.player = Some(id);
        door.tell(Report::Joined);
        Answer::Welcome
    }

    /// False when another phone plays now, or the link is closed.
    fn hold(&self, id: u64, held: Screen) -> bool {
        let door = self.door();
        let plays = door.player == Some(id) && door.report.is_some();
        if plays {
            door.tell(Report::Held(held));
        }
        plays
    }

    fn leave(&self, id: u64) {
        let mut door = self.door();
        door.open.remove(&id);
        if door.player == Some(id) {
            door.player = None;
            door.tell(Report::Left);
        }
    }
}

impl Door {
    fn tell(&self, report: Report) {
        if let Some(tell) = &self.report {
            tell(report);
        }
    }
}

/// Two sticks (x and y, up is positive), the buttons and the two triggers: 12 bytes, low byte first.
fn read_held(bytes: &[u8]) -> Option<Screen> {
    let bytes: &[u8; 12] = bytes.try_into().ok()?;
    let pair = |i: usize| [bytes[i], bytes[i + 1]];
    let axis = |i: usize| (f32::from(i16::from_le_bytes(pair(i))) / 32767.0).max(-1.0);
    Some(Screen {
        lx: axis(0),
        ly: axis(2),
        rx: axis(4),
        ry: axis(6),
        buttons: u16::from_le_bytes(pair(8)) & pad::ALL_BUTTONS,
        lt: bytes[10],
        rt: bytes[11],
    })
}

/// A connection, encrypted or not.
enum Wire {
    Plain(TcpStream),
    Secret(Box<StreamOwned<ServerConnection, TcpStream>>),
}

impl Read for Wire {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            Self::Secret(s) => s.read(buf),
        }
    }
}

impl Write for Wire {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(buf),
            Self::Secret(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            Self::Secret(s) => s.flush(),
        }
    }
}

struct Request {
    path: String,
    /// Names in small letters.
    headers: HashMap<String, String>,
}

impl Request {
    fn read(wire: &mut impl Read) -> io::Result<Self> {
        let start = Instant::now();
        let (mut text, mut part) = (Vec::new(), [0; 1024]);
        while !text.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = wire.read(&mut part)?;
            if n == 0 || text.len() + n > MAX_REQUEST || start.elapsed() > PATIENCE {
                return Err(io::ErrorKind::InvalidData.into());
            }
            text.extend_from_slice(&part[..n]);
        }
        Self::parse(&String::from_utf8_lossy(&text)).ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.split("\r\n");
        let path = lines.next()?.strip_prefix("GET ")?.split([' ', '?']).next()?.to_string();
        let headers = lines.filter_map(|l| l.split_once(':')).map(|(name, value)| (name.trim().to_lowercase(), value.trim().to_string())).collect();
        Some(Self { path, headers })
    }

    fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", String::as_str)
    }

    /// The key that accepts a WebSocket, but only for our own page. Any website that is open on
    /// this network could ask for one too; the browser then names that website as the origin.
    /// The host must be a plain address, as a website can make its own name point here.
    fn accept_key(&self) -> Option<String> {
        let host = self.header("host");
        let ours = host.parse::<SocketAddr>().is_ok() && [format!("http://{host}"), format!("https://{host}")].iter().any(|o| o == self.header("origin"));
        let asks = self.header("upgrade").eq_ignore_ascii_case("websocket") && !self.header("sec-websocket-key").is_empty();
        (ours && asks).then(|| derive_accept_key(self.header("sec-websocket-key").as_bytes()))
    }
}

fn reply(wire: &mut Wire, status: &str, kind: &str, body: &[u8]) -> io::Result<()> {
    write!(
        wire,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; \
         img-src 'self' data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src ws: wss:; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        body.len()
    )?;
    wire.write_all(body)?;
    wire.flush()?;
    if let Wire::Secret(s) = wire {
        s.conn.send_close_notify();
        s.flush()?;
    }
    Ok(())
}

/// The library calls this one deprecated as it has no defence against future quantum computers.
/// Its successor needs a C++ tool chain to build, and what is sent here is worth nothing later.
#[allow(deprecated)]
fn cipher() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// A certificate that this PC signs itself. It lives in memory only, and is new each time.
fn certificate() -> Result<Arc<ServerConfig>, String> {
    let day = Duration::from_secs(86_400);
    let own = address().unwrap_or(Ipv4Addr::LOCALHOST.into());
    let make = || -> Result<_, rcgen::Error> {
        let mut params = rcgen::CertificateParams::new(vec![own.to_string(), Ipv4Addr::LOCALHOST.to_string()])?;
        params.distinguished_name.push(rcgen::DnType::CommonName, "Virtual Joystick on this PC");
        params.not_before = (SystemTime::now() - day).into();
        params.not_after = (SystemTime::now() + 90 * day).into();
        let key = rcgen::KeyPair::generate()?;
        Ok((params.self_signed(&key)?.der().clone(), PrivatePkcs8KeyDer::from(key.serialize_der())))
    };
    let (certificate, key) = make().map_err(|e| e.to_string())?;
    let config = ServerConfig::builder_with_provider(cipher())
        .with_safe_default_protocol_versions()
        .and_then(|c| c.with_no_client_auth().with_single_cert(vec![certificate], key.into()))
        .map_err(|e| e.to_string())?;
    Ok(Arc::new(config))
}

/// This PC's address in the network that leads out, which is the one that it shares with a
/// phone. None while there is no network. Nothing is sent.
pub fn address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?; // an address for examples
    socket.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_unspecified())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{self, Receiver};

    const SOON: Duration = Duration::from_secs(4);

    /// Only this PC can reach it: a port that is open to the network makes Windows ask the user.
    fn link() -> (Link, Receiver<Report>) {
        let (tx, rx) = mpsc::channel();
        let link = Link::start(Ipv4Addr::LOCALHOST.into(), move |r| _ = tx.send(r)).unwrap();
        (link, rx)
    }

    fn call(link: &Link) -> TcpStream {
        let tcp = TcpStream::connect(link.at).unwrap();
        tcp.set_read_timeout(Some(SOON)).unwrap();
        tcp
    }

    fn join_as(link: &Link, code: &str) -> (WebSocket<TcpStream>, String) {
        let host = link.at.to_string();
        let mut tcp = call(link);
        write!(tcp, "GET /play HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut one = [0];
            tcp.read_exact(&mut one).unwrap();
            head.push(one[0]);
        }
        assert!(String::from_utf8(head).unwrap().contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
        let mut ws = WebSocket::from_raw_socket(tcp, Role::Client, None);
        ws.send(Message::text(code)).unwrap();
        let answer = ws.read().unwrap().into_text().unwrap().to_string();
        (ws, answer)
    }

    fn join(link: &Link) -> WebSocket<TcpStream> {
        let (ws, answer) = join_as(link, link.code());
        assert_eq!(answer, "welcome");
        ws
    }

    fn held(buttons: u16) -> Message {
        let [low, high] = buttons.to_le_bytes();
        Message::binary(vec![0xff, 0x7f, 0, 0x80, 0, 0, 0, 0, low, high, 255, 0])
    }

    #[test]
    fn a_phone_plays_and_lets_go_when_it_leaves() {
        let (link, rx) = link();
        let mut phone = join(&link);
        assert_eq!(rx.recv_timeout(SOON), Ok(Report::Joined));
        phone.send(held(pad::BTN_A | 0x0400)).unwrap();
        // 0x0400 is no button: only known ones get through.
        let want = Screen { lx: 1.0, ly: -1.0, buttons: pad::BTN_A, lt: 255, ..Screen::default() };
        assert_eq!(rx.recv_timeout(SOON), Ok(Report::Held(want)));
        phone.close(None).unwrap();
        assert_eq!(rx.recv_timeout(SOON), Ok(Report::Left));
    }

    #[test]
    fn a_silent_phone_is_let_go_of() {
        let (link, rx) = link();
        let mut phone = join(&link);
        phone.send(held(pad::BTN_A)).unwrap();
        assert!(rx.iter().take(2).all(|r| r != Report::Left));
        let start = Instant::now();
        assert_eq!(rx.recv_timeout(SOON), Ok(Report::Left));
        assert!(start.elapsed() < SILENCE + Duration::from_secs(1), "{:?}", start.elapsed());
    }

    #[test]
    fn the_code_cannot_be_guessed_by_trying() {
        let (link, rx) = link();
        let wrong = if link.code() == "000000" { "000001" } else { "000000" };
        for _ in 0..TRIES {
            assert_eq!(join_as(&link, wrong).1, "wrong code");
        }
        assert_eq!(join_as(&link, link.code()).1, "locked");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_second_phone_takes_over() {
        let (link, rx) = link();
        let (mut first, mut second) = (join(&link), join(&link));
        assert!(rx.iter().take(2).all(|r| r == Report::Joined));
        first.send(held(pad::BTN_B)).unwrap();
        assert_eq!(first.read().unwrap(), Message::text("taken"));
        second.send(held(0)).unwrap();
        // The first one leaving does not release what the second holds.
        assert!(matches!(rx.recv_timeout(SOON), Ok(Report::Held(s)) if s.buttons == 0));
    }

    #[test]
    fn nothing_arrives_once_the_link_is_closed() {
        let (link, rx) = link();
        let at = link.at;
        let mut phone = join(&link);
        assert_eq!(rx.recv_timeout(SOON), Ok(Report::Joined));
        drop(link);
        let _ = phone.send(held(pad::BTN_A));
        assert!(phone.read().is_err());
        assert!(rx.recv_timeout(SOON).is_err()); // and the sender is gone
        let gone = (0..40).any(|_| {
            thread::sleep(Duration::from_millis(50));
            TcpListener::bind(at).is_ok()
        });
        assert!(gone, "the port is still open");
    }

    #[test]
    fn only_our_own_page_may_connect() {
        let ask = |host: &str, origin: &str| {
            let text = format!("GET /play HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nUpgrade: websocket\r\nSec-WebSocket-Key: abc\r\n\r\n");
            Request::parse(&text).unwrap().accept_key().is_some()
        };
        assert!(ask("192.168.1.5:4680", "http://192.168.1.5:4680"));
        assert!(ask("192.168.1.5:4680", "https://192.168.1.5:4680"));
        assert!(!ask("192.168.1.5:4680", "https://example.com"));
        assert!(!ask("example.com:4680", "http://example.com:4680"));
        assert!(!ask("192.168.1.5:4680", "null"));
        assert!(Request::parse("POST / HTTP/1.1\r\n\r\n").is_none());
    }

    #[test]
    fn the_page_comes_plain_and_encrypted() {
        let (link, _rx) = link();
        let mut plain = call(&link);
        plain.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut text = String::new();
        plain.read_to_string(&mut text).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK") && text.ends_with(PAGE));

        // The first bytes of an encrypted visit are answered in kind (22: handshake).
        let roots = rustls::RootCertStore::empty();
        let config = rustls::ClientConfig::builder_with_provider(cipher()).with_safe_default_protocol_versions().unwrap().with_root_certificates(roots).with_no_client_auth();
        let mut tls = rustls::ClientConnection::new(Arc::new(config), "127.0.0.1".try_into().unwrap()).unwrap();
        let mut tcp = call(&link);
        while tls.wants_write() {
            tls.write_tls(&mut tcp).unwrap();
        }
        let mut first = [0];
        tcp.read_exact(&mut first).unwrap();
        assert_eq!(first[0], 22);
    }
}
