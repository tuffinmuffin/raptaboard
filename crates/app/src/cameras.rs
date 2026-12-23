//! Reading camera streams: MJPEG over HTTP, one JPEG picture after another
//! in an answer that never ends, as WPILib's camera server and most cameras
//! send them; and H.264 video over WebRTC ([`webrtc`]), as Limelights and
//! SystemCore's own vision do. [`crate::types::camera`] reads which cameras
//! there are.
//!
//! A widget calls [`watch`] each time it's drawn, and gets the newest
//! picture. Each stream is read by a thread of its own, so the window never
//! waits for a camera, and it stops, closing the connection, a second after
//! nothing draws it any more ([`LINGER`]). That's the only way a stream
//! ends, so a camera on a hidden tab, in a minimized window, scrolled out of
//! sight or deleted uses no network traffic. Widgets showing the same camera
//! the same way share one stream.
//!
//! Asking a camera for something else (a lower rate) is a new stream: the
//! old one is shown until the new one's first picture is there.

use std::collections::{HashMap, VecDeque};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::types::camera::{Address, Ask, Kind, is_this_computer};

pub(crate) mod webrtc;

pub use webrtc::{DECODER_CREDIT, Decoder};

/// How long a stream goes on after it was last drawn. The window draws at
/// least 4 times a second while it shows.
pub const LINGER: Duration = Duration::from_secs(1);
/// How long a new way of asking has to stay the same before it's used, so
/// dragging a setting doesn't open a stream for every value on the way.
const SETTLE: Duration = Duration::from_millis(300);
/// How long the old stream is shown while a new one has no picture yet.
const SWAP: Duration = Duration::from_secs(3);
/// How long each address gets before the next is tried as well.
const HEAD_START: Duration = Duration::from_millis(250);
/// How long connecting to an address may take.
const CONNECT: Duration = Duration::from_secs(2);
/// With no data for this long, the stream is opened again.
const STALLED: Duration = Duration::from_secs(5);
/// How long to wait before trying again.
const RETRY: Duration = Duration::from_millis(500);
/// How often a waiting thread looks whether it's still wanted.
const LOOK: Duration = Duration::from_millis(100);
/// The time the rate and traffic are measured over.
const MEASURED: Duration = Duration::from_secs(2);
/// The largest picture taken, in bytes: more means it isn't a picture.
const MAX_PICTURE: usize = 20_000_000;

/// A picture from a camera.
#[derive(Clone)]
pub struct Picture {
    /// The picture.
    pub image: Arc<egui::ColorImage>,
    /// Which picture of all streams' this is, so it's sent to the graphics
    /// card once.
    pub number: u64,
    /// When it arrived.
    pub at: Instant,
}

impl Picture {
    fn new(image: egui::ColorImage, at: Instant) -> Picture {
        use std::sync::atomic::AtomicU64;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Picture {
            image: Arc::new(image),
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            at,
        }
    }
}

/// What a camera's widget has to show.
#[derive(Clone, Default)]
pub struct View {
    /// The newest picture, if one came.
    pub picture: Option<Picture>,
    /// Why there are no new pictures, once something went wrong; `None`
    /// while connecting for the first time, and while pictures come.
    pub problem: Option<String>,
    /// Pictures a second arriving now.
    pub fps: f64,
    /// Network traffic now, in megabits a second.
    pub mbps: f64,
}

/// One stream: what its thread and the window both use.
struct Stream {
    camera: String,
    key: Key,
    started: Instant,
    state: Mutex<State>,
    /// A picture arrived, for the thread that unpacks them.
    arrived: Condvar,
    /// The stream's threads have ended or are about to.
    over: AtomicBool,
}

/// What makes two streams the same: the kind, the addresses, and which server
/// the spare address is on.
#[derive(Clone, PartialEq, Eq)]
struct Key {
    kind: Kind,
    addresses: Vec<Address>,
    server: Option<String>,
}

struct State {
    drawn: Instant,
    picture: Option<Picture>,
    problem: Option<String>,
    /// The newest JPEG not yet unpacked. A newer one takes its place, so a
    /// slow computer skips pictures and never falls behind.
    packed: Option<Vec<u8>>,
    /// When each picture lately arrived, and its size in bytes.
    arrivals: VecDeque<(Instant, usize)>,
}

impl Stream {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether something still draws this stream. Once it's not, it's over.
    fn wanted(&self) -> bool {
        if self.state().drawn.elapsed() > LINGER {
            self.over.store(true, Ordering::Relaxed);
            self.arrived.notify_all();
        }
        !self.over.load(Ordering::Relaxed)
    }

    /// Say it's being drawn, and what there is to show.
    fn draw(&self) -> View {
        let mut state = self.state();
        let now = Instant::now();
        state.drawn = now;
        while (state.arrivals.front()).is_some_and(|(at, _)| now - *at > MEASURED) {
            state.arrivals.pop_front();
        }
        let span = (now - self.started).min(MEASURED).as_secs_f64().max(0.5);
        let bytes: usize = state.arrivals.iter().map(|(_, size)| size).sum();
        View {
            picture: state.picture.clone(),
            problem: state.problem.clone(),
            fps: state.arrivals.len() as f64 / span,
            mbps: bytes as f64 * 8.0 / 1e6 / span,
        }
    }
}

/// A window's streams.
#[derive(Clone, Default)]
struct Cameras(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    /// The NetworkTables server's address, for [`spare`].
    server: Option<String>,
    /// What unpacks WebRTC's video, if there's one here.
    decoder: Option<Decoder>,
    streams: Vec<Arc<Stream>>,
    /// New ways of asking a camera already streaming: since when, and when
    /// last asked for.
    settling: Vec<(Key, Instant, Instant)>,
    /// Where each camera's streams were last, kept while the server is away.
    known: HashMap<String, Vec<String>>,
}

/// `ctx`'s streams; the Stream Deck's are its window's.
fn cameras(ctx: &egui::Context) -> (egui::Context, Cameras) {
    let window = crate::plugins::window_of(ctx);
    let id = egui::Id::unique("raptaboard cameras");
    let cameras = window.data_mut(|d| d.get_temp_mut_or_default::<Cameras>(id).clone());
    (window, cameras)
}

impl Cameras {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Say which address the NetworkTables server is at (`None` for no server),
/// once a frame.
pub fn set_server(ctx: &egui::Context, server: Option<&str>) {
    let (_, cameras) = cameras(ctx);
    let mut inner = cameras.lock();
    if inner.server.as_deref() != server {
        // Another robot: its cameras are somewhere else.
        inner.known.clear();
        inner.server = server.map(str::to_owned);
    }
}

/// Where `camera`'s streams are: `now` if the server says, else where they
/// were before the server went away. Pictures don't come through
/// NetworkTables, so they can go on without it.
pub fn known_addresses(ctx: &egui::Context, camera: &str, now: Option<Vec<String>>) -> Vec<String> {
    let (_, cameras) = cameras(ctx);
    let mut inner = cameras.lock();
    match now {
        Some(now) => {
            inner.known.insert(camera.to_owned(), now.clone());
            now
        }
        None => inner.known.get(camera).cloned().unwrap_or_default(),
    }
}

/// Say what unpacks WebRTC's video (`None` for nothing: those streams end).
pub fn set_decoder(ctx: &egui::Context, decoder: Option<Decoder>) {
    let (_, cameras) = cameras(ctx);
    let mut inner = cameras.lock();
    if inner.decoder != decoder {
        for stream in inner.streams.iter().filter(|s| s.key.kind == Kind::Whep) {
            stream.over.store(true, Ordering::Relaxed);
            stream.arrived.notify_all();
        }
        inner.decoder = decoder;
    }
}

/// Whether WebRTC's video can be shown here.
pub fn has_decoder(ctx: &egui::Context) -> bool {
    cameras(ctx).1.lock().decoder.is_some()
}

/// How many streams the window `ctx` has open.
pub fn open_streams(ctx: &egui::Context) -> usize {
    let (_, cameras) = cameras(ctx);
    let inner = cameras.lock();
    inner.streams.iter().filter(|s| s.wanted()).count()
}

/// The stream of `camera` (its table's name, or for an address typed in, that
/// address: it's used as it is) from one of `addresses`,
/// asking for `ask`: opened if it isn't yet, and kept open for [`LINGER`].
/// Call it each time the camera is drawn; a new picture asks for a repaint.
/// A WebRTC stream can't be asked for anything, so `ask` does nothing there.
pub fn watch(
    ctx: &egui::Context,
    camera: &str,
    kind: Kind,
    addresses: &[Address],
    ask: Ask,
) -> View {
    let (window, cameras) = cameras(ctx);
    let mut inner = cameras.lock();
    inner.streams.retain(|s| s.wanted());
    let key = Key {
        kind,
        addresses: match kind {
            Kind::Mjpeg => addresses.iter().map(|a| a.asking(ask)).collect(),
            Kind::Whep => addresses.to_vec(),
        },
        server: inner.server.clone(),
    };
    let now = Instant::now();
    // The camera's stream until now, if it's another.
    let old = inner
        .streams
        .iter()
        .filter(|s| s.camera == camera && s.key != key && s.state().picture.is_some())
        .max_by_key(|s| s.started)
        .cloned();
    let found = inner.streams.iter().find(|s| s.key == key).cloned();
    let stream = match (found, &old) {
        (Some(stream), _) => stream,
        (None, Some(old)) if !inner.settled(&key, now) => {
            window.request_repaint_after(SETTLE);
            return old.draw();
        }
        (None, _) => {
            let stream = start(camera, key, inner.decoder.clone(), window);
            inner.streams.push(stream.clone());
            stream
        }
    };
    drop(inner);
    let view = stream.draw();
    match old {
        Some(old) if view.picture.is_none() && now - stream.started < SWAP => old.draw(),
        _ => view,
    }
}

impl Inner {
    /// Whether `key` has been asked for, frame after frame, for [`SETTLE`].
    fn settled(&mut self, key: &Key, now: Instant) -> bool {
        self.settling
            .retain(|(_, _, last)| now - *last < SETTLE * 2);
        match self.settling.iter_mut().find(|(k, _, _)| k == key) {
            Some((_, since, last)) => {
                *last = now;
                now - *since >= SETTLE
            }
            None => {
                self.settling.push((key.clone(), now, now));
                false
            }
        }
    }
}

/// Start reading a stream, on two threads: one takes the pictures as they
/// come, the other unpacks the newest.
fn start(camera: &str, key: Key, decoder: Option<Decoder>, window: egui::Context) -> Arc<Stream> {
    let now = Instant::now();
    let stream = Arc::new(Stream {
        camera: camera.to_owned(),
        key,
        started: now,
        state: Mutex::new(State {
            drawn: now,
            picture: None,
            problem: None,
            packed: None,
            arrivals: VecDeque::new(),
        }),
        arrived: Condvar::new(),
        over: AtomicBool::new(false),
    });
    let named = |name: &str| std::thread::Builder::new().name(name.to_owned());
    let (reader, unpacker) = (stream.clone(), stream.clone());
    let started = match (stream.key.kind, decoder) {
        (Kind::Mjpeg, _) => named("raptaboard-camera")
            .spawn(move || read_stream(&reader))
            .and_then(|_| {
                named("raptaboard-jpeg").spawn(move || unpack_pictures(&unpacker, &window))
            }),
        (Kind::Whep, Some(decoder)) => {
            let (video, frames) = webrtc::video();
            named("raptaboard-webrtc")
                .spawn(move || webrtc::read_stream(&reader, &video))
                .and_then(|_| {
                    named("raptaboard-h264")
                        .spawn(move || frames.unpack(&unpacker, &decoder, &window))
                })
        }
        (Kind::Whep, None) => Err(std::io::Error::other("there's no decoder")),
    };
    if let Err(why) = started {
        stream.state().problem = Some(format!("can't start: {why}"));
    }
    stream
}

/// Read the stream until nobody wants it, connecting again when it ends.
fn read_stream(stream: &Stream) {
    // The address that worked goes first the next time.
    let mut places = places(stream);
    if places.is_empty() {
        stream.state().problem = Some("no address raptaboard can read".to_owned());
    }
    while stream.wanted() && !places.is_empty() {
        let why = match connect(&places, stream, open) {
            Ok((which, connection)) => {
                places.swap(0, which);
                take_pictures(connection, stream)
            }
            Err(why) => why,
        };
        stream.state().problem = Some(why);
        let since = Instant::now();
        while since.elapsed() < RETRY && stream.wanted() {
            std::thread::sleep(LOOK);
        }
    }
}

/// An address to try. With a `name`, only if the camera server there says
/// it's that camera's.
#[derive(Clone)]
struct Place {
    address: Address,
    name: Option<String>,
}

/// The addresses to try, in order: the camera's own, then their spares.
fn places(stream: &Stream) -> Vec<Place> {
    let key = &stream.key;
    let server = key.server.as_deref();
    // "This computer" in a robot's list is the robot. Here it could be
    // another camera, such as the sim's, so it only counts with the server
    // here too. Its spare still does.
    let listed = stream.camera.starts_with('/');
    let here = !listed || server.is_none_or(is_this_computer);
    let own: Vec<Address> = (key.addresses.iter())
        .filter(|address| here || !address.is_this_computer())
        .cloned()
        .collect();
    let spares: Vec<Address> = spares(&key.addresses, &own, server.filter(|_| listed)).collect();
    let own = own.into_iter().map(|address| Place {
        address,
        name: None,
    });
    let spares = spares.into_iter().map(|address| Place {
        address,
        name: stream.camera.rsplit('/').next().map(str::to_owned),
    });
    own.chain(spares).collect()
}

/// The same streams at the address raptaboard reached the server by. A robot
/// (or the sim) may list a camera only by a name this computer can't look
/// up. It's checked before it's used ([`is_camera`]), as the camera may be
/// another computer's, and the server have a different one on that port.
fn spares<'a>(
    addresses: &'a [Address],
    own: &[Address],
    server: Option<&'a str>,
) -> impl Iterator<Item = Address> + 'a {
    let mut seen: Vec<Address> = own.to_vec();
    addresses.iter().filter_map(move |a| {
        let spare = Address {
            host: server?.to_owned(),
            ..a.clone()
        };
        let new = !seen.contains(&spare);
        seen.push(spare.clone());
        new.then_some(spare)
    })
}

/// Open the first of `places` that answers with a stream. Each is tried on
/// a thread of its own a moment after the one before, as looking up a name
/// can take seconds. Returns which it was, or the first one's problem.
fn connect<T: Send + 'static>(
    places: &[Place],
    stream: &Stream,
    open: fn(&Place) -> Result<T, String>,
) -> Result<(usize, T), String> {
    let (send, answers) = mpsc::channel();
    let found = Arc::new(AtomicBool::new(false));
    for (i, place) in places.iter().enumerate() {
        let (send, place, found) = (send.clone(), place.clone(), found.clone());
        std::thread::spawn(move || {
            std::thread::sleep(HEAD_START * i as u32);
            if !found.load(Ordering::Relaxed) {
                let _ = send.send((i, open(&place)));
            }
        });
    }
    drop(send);
    let mut problems: Vec<(usize, String)> = Vec::new();
    let since = Instant::now();
    let patience = HEAD_START * places.len() as u32 + CONNECT * 2;
    while stream.wanted() && since.elapsed() < patience {
        match answers.recv_timeout(LOOK) {
            Ok((i, Ok(connection))) => {
                found.store(true, Ordering::Relaxed);
                return Ok((i, connection));
            }
            Ok((i, Err(why))) => problems.push((i, why)),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    found.store(true, Ordering::Relaxed);
    let first = problems.into_iter().min_by_key(|(i, _)| *i);
    Err(first.map_or_else(|| "no answer".to_owned(), |(_, why)| why))
}

/// An open stream, after the answer's headers.
struct Connection {
    socket: TcpStream,
    /// What was read past the headers.
    read: Vec<u8>,
    /// What's between two pictures.
    boundary: Vec<u8>,
}

/// Ask `place` for its stream.
fn open(place: &Place) -> Result<Connection, String> {
    let address = &place.address;
    if let Some(name) = &place.name
        && !is_camera(address, name)
    {
        return Err(format!("{} doesn't have this camera", address.host));
    }
    let (socket, headers, read) = get(address, &address.path)?;
    let status = headers.lines().next().unwrap_or_default();
    if status.split_whitespace().nth(1) != Some("200") {
        return Err(format!("{} said {status:?}", address.host));
    }
    let kind = header(&headers, "content-type").unwrap_or_default();
    let boundary = kind
        .split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case("boundary"))
        .map(|(_, value)| value.trim_matches('"').trim_start_matches("--"))
        .filter(|b| !b.is_empty());
    match boundary {
        Some(boundary) if kind.to_ascii_lowercase().starts_with("multipart/") => Ok(Connection {
            socket,
            read,
            boundary: format!("--{boundary}").into_bytes(),
        }),
        _ => Err(format!("{} sent no MJPEG stream", address.host)),
    }
}

/// Whether the WPILib camera server at `address` streams the camera `name`:
/// its page's title is `serve_<name> CameraServer`.
fn is_camera(address: &Address, name: &str) -> bool {
    let Ok((mut socket, _, mut page)) = get(address, "/") else {
        return false;
    };
    let title = format!("<title>serve_{name} CameraServer");
    let mut part = [0; 4096];
    while find(&page, b"</title>").is_none() && page.len() < 65_536 {
        match socket.read(&mut part) {
            Ok(n) if n > 0 => page.extend_from_slice(&part[..n]),
            _ => break,
        }
    }
    find(&page, title.as_bytes()).is_some()
}

/// Ask `address` for `path`: the connection, the answer's headers, and what
/// was read after them.
fn get(address: &Address, path: &str) -> Result<(TcpStream, String, Vec<u8>), String> {
    let mut socket = dial(address)?;
    let (headers, after) = request(&mut socket, address, "GET", path, None)?;
    Ok((socket, headers, after))
}

/// Connect to `address`.
fn dial(address: &Address) -> Result<TcpStream, String> {
    let Address { host, port, .. } = address;
    let places = (host.as_str(), *port)
        .to_socket_addrs()
        .map_err(|_| format!("can't find {host}"))?;
    let mut socket = None;
    for place in places {
        socket = TcpStream::connect_timeout(&place, CONNECT).ok();
        if socket.is_some() {
            break;
        }
    }
    let socket = socket.ok_or_else(|| format!("no answer from {host}:{port}"))?;
    let failed = |why: std::io::Error| format!("{host}:{port}: {why}");
    socket.set_read_timeout(Some(CONNECT)).map_err(failed)?;
    socket.set_write_timeout(Some(CONNECT)).map_err(failed)?;
    Ok(socket)
}

/// Send a request for `path`, with an SDP `body` if there's one: the answer's
/// headers, and what was read after them. HTTP/1.0, so the answer comes as it
/// is, not in chunks.
fn request(
    socket: &mut TcpStream,
    address: &Address,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<(String, Vec<u8>), String> {
    let Address { host, port, .. } = address;
    let failed = |why: std::io::Error| format!("{host}:{port}: {why}");
    let name = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    let mut text =
        format!("{method} {path} HTTP/1.0\r\nHost: {name}:{port}\r\nUser-Agent: raptaboard\r\n");
    if let Some(body) = body {
        let length = body.len();
        text += &format!(
            "Content-Type: application/sdp\r\nAccept: application/sdp\r\nContent-Length: {length}\r\n"
        );
    }
    text += "\r\n";
    text += body.unwrap_or_default();
    socket.write_all(text.as_bytes()).map_err(failed)?;
    let mut read = Vec::new();
    let mut part = [0; 4096];
    loop {
        if let Some(end) = find(&read, b"\r\n\r\n") {
            let after = read.split_off(end + 4);
            return Ok((String::from_utf8_lossy(&read).into_owned(), after));
        }
        match socket.read(&mut part) {
            Ok(n) if n > 0 && read.len() < 65_536 => read.extend_from_slice(&part[..n]),
            Ok(_) => return Err(format!("{host}:{port} didn't answer as a camera does")),
            Err(_) => return Err(format!("no answer from {host}:{port}")),
        }
    }
}

/// A header's value (its `name` in small letters).
fn header<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim())
}

/// Where `what` first is in `bytes`.
fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).position(|w| w == what)
}

/// Take pictures from `connection` until it ends or nobody wants them.
/// Returns why it ended.
fn take_pictures(mut connection: Connection, stream: &Stream) -> String {
    if connection.socket.set_read_timeout(Some(LOOK)).is_err() {
        return "the connection closed".to_owned();
    }
    let mut parts = Parts {
        read: std::mem::take(&mut connection.read),
        boundary: connection.boundary,
    };
    let mut buffer = vec![0; 65_536];
    let mut heard = Instant::now();
    loop {
        loop {
            match parts.next_picture() {
                Ok(Some(jpeg)) => {
                    let mut state = stream.state();
                    state.arrivals.push_back((Instant::now(), jpeg.len()));
                    state.packed = Some(jpeg);
                    drop(state);
                    stream.arrived.notify_all();
                }
                Ok(None) => break,
                Err(why) => return why.to_owned(),
            }
        }
        if !stream.wanted() {
            return String::new();
        }
        match connection.socket.read(&mut buffer) {
            Ok(0) => return "the camera closed the stream".to_owned(),
            Ok(n) => {
                parts.read.extend_from_slice(&buffer[..n]);
                heard = Instant::now();
            }
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                if heard.elapsed() > STALLED {
                    return "the camera stopped sending".to_owned();
                }
            }
            Err(_) => return "lost the connection".to_owned(),
        }
    }
}

/// Finds the pictures in what a stream sends: each has a boundary line,
/// headers, an empty line and the JPEG.
struct Parts {
    read: Vec<u8>,
    boundary: Vec<u8>,
}

impl Parts {
    /// The next whole picture, if it has all arrived.
    fn next_picture(&mut self) -> Result<Option<Vec<u8>>, &'static str> {
        if self.read.len() > MAX_PICTURE {
            return Err("the stream has no pictures in it");
        }
        let Some(start) = find(&self.read, &self.boundary) else {
            return Ok(None);
        };
        let headers_at = start + self.boundary.len();
        let Some(length) = find(&self.read[headers_at..], b"\r\n\r\n") else {
            return Ok(None);
        };
        let body = headers_at + length + 4;
        let headers = String::from_utf8_lossy(&self.read[headers_at..body]);
        let size = header(&headers, "content-length").and_then(|n| n.parse::<usize>().ok());
        let end = match size {
            Some(size) if size > MAX_PICTURE => return Err("a picture is too large"),
            Some(size) => body + size,
            // Some cameras don't say: it goes on until the next boundary.
            None => match find(&self.read[body..], &self.boundary) {
                Some(next) => body + next,
                None => return Ok(None),
            },
        };
        if self.read.len() < end {
            return Ok(None);
        }
        let picture = self.read[body..end].to_vec();
        self.read.drain(..end);
        Ok(Some(picture))
    }
}

/// Unpack the newest picture whenever one arrives, until the stream is over.
fn unpack_pictures(stream: &Stream, window: &egui::Context) {
    loop {
        let mut state = stream.state();
        let jpeg = loop {
            if stream.over.load(Ordering::Relaxed) || state.drawn.elapsed() > LINGER {
                return;
            }
            if let Some(jpeg) = state.packed.take() {
                break jpeg;
            }
            state = (stream.arrived.wait_timeout(state, LINGER))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        };
        drop(state);
        let at = Instant::now();
        let image = unpack(&jpeg);
        let mut state = stream.state();
        match image {
            Some(image) => {
                state.picture = Some(Picture::new(image, at));
                state.problem = None;
            }
            None => state.problem = Some("a picture can't be read".to_owned()),
        }
        drop(state);
        window.request_repaint();
    }
}

fn unpack(jpeg: &[u8]) -> Option<egui::ColorImage> {
    let picture = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
        .ok()?
        .into_rgb8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(egui::ColorImage::from_rgb(size, &picture))
}

#[cfg(test)]
#[path = "cameras/tests.rs"]
pub(crate) mod tests;
