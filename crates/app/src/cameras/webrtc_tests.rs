//! The WebRTC reader against a pretend camera in this process: real sockets,
//! real encryption and real H.264 video, and no download.

// Tests written by Claude.

use super::*;
use openh264::encoder::{Encoder, EncoderConfig};
use openh264::formats::YUVBuffer;
use std::net::TcpListener;
use std::sync::atomic::AtomicUsize;
use str0m::change::SdpOffer;
use str0m::media::MediaTime;

/// What a pretend camera does and has seen.
#[derive(Default)]
struct Does {
    /// Whether it sends video; off, it stays connected.
    quiet: AtomicBool,
    /// Loses every this many pictures' packets on the way (0: none).
    loses: AtomicUsize,
    /// Doesn't send lost packets again, as Limelights don't.
    no_resending: AtomicBool,
    /// Viewers connected now.
    open: AtomicUsize,
    /// Viewers that said goodbye.
    ended: AtomicUsize,
    /// Whole pictures asked for.
    asked: AtomicUsize,
    /// Packets lost so far.
    lost: AtomicUsize,
    stop: AtomicBool,
}

/// A pretend camera that sends WebRTC, on a free port.
pub(crate) struct FakeWhep {
    pub port: u16,
    does: Arc<Does>,
}

impl Drop for FakeWhep {
    fn drop(&mut self) {
        self.does.stop.store(true, Ordering::Relaxed);
    }
}

impl FakeWhep {
    /// A camera sending 64 by 48 pictures, 50 a second.
    pub fn start() -> FakeWhep {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let does = Arc::new(Does::default());
        let camera = does.clone();
        std::thread::spawn(move || {
            let mut viewers: Vec<Arc<AtomicBool>> = Vec::new();
            while !camera.stop.load(Ordering::Relaxed) {
                let Ok((mut socket, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                socket.set_nonblocking(false).unwrap();
                let (method, path, body) = read_request(&mut socket);
                let mut reply = |status: &str, more: &str, body: &str| {
                    let length = body.len();
                    let _ = write!(
                        socket,
                        "HTTP/1.0 {status}\r\n{more}Content-Length: {length}\r\n\r\n{body}"
                    );
                };
                if method == "DELETE" {
                    let which = path.trim_start_matches("/viewer/").parse::<usize>();
                    viewers[which.unwrap()].store(true, Ordering::Relaxed);
                    camera.ended.fetch_add(1, Ordering::SeqCst);
                    reply("200 OK", "", "");
                } else if path == "/front" {
                    let gone = Arc::new(AtomicBool::new(false));
                    let answer = answer_viewer(&body, camera.clone(), gone.clone());
                    let location = format!("Location: /viewer/{}\r\n", viewers.len());
                    viewers.push(gone);
                    reply("201 Created", &location, &answer);
                } else if path == "/odd" {
                    reply("201 Created", "", "hello");
                } else {
                    reply("404 Not Found", "", "");
                }
            }
        });
        FakeWhep { port, does }
    }

    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/front", self.port)
    }

    pub fn open(&self) -> usize {
        self.does.open.load(Ordering::SeqCst)
    }

    /// Send video or not.
    pub fn send(&self, on: bool) {
        self.does.quiet.store(!on, Ordering::Relaxed);
    }
}

fn read_request(socket: &mut TcpStream) -> (String, String, String) {
    let mut read = Vec::new();
    let mut byte = [0];
    while find(&read, b"\r\n\r\n").is_none() {
        socket.read_exact(&mut byte).unwrap();
        read.push(byte[0]);
    }
    let headers = String::from_utf8(read).unwrap();
    let length = header(&headers, "content-length").map_or(0, |n| n.parse().unwrap());
    let mut body = vec![0; length];
    socket.read_exact(&mut body).unwrap();
    let mut words = headers.split(' ').map(str::to_owned);
    let (method, path) = (words.next().unwrap(), words.next().unwrap());
    (method, path, String::from_utf8(body).unwrap())
}

/// Take a viewer's offer and start sending to it. Returns the answer.
fn answer_viewer(offer: &str, camera: Arc<Does>, gone: Arc<AtomicBool>) -> String {
    str0m::crypto::from_feature_flags().install_process_default();
    let mut rtc = Rtc::new(Instant::now());
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let here = socket.local_addr().unwrap();
    rtc.add_local_candidate(Candidate::host(here, "udp").unwrap());
    let offer = SdpOffer::from_sdp_string(offer).unwrap();
    let answer = rtc.sdp_api().accept_offer(offer).unwrap().to_sdp_string();
    let resends = !camera.no_resending.load(Ordering::Relaxed);
    camera.open.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        send_video(rtc, &socket, here, &camera, &gone);
        camera.open.fetch_sub(1, Ordering::SeqCst);
    });
    if resends {
        return answer;
    }
    // Nor does it list the stream they'd come in ("a=ssrc-group:FID", the
    // video's number and that one's).
    let group = answer.lines().find(|l| l.starts_with("a=ssrc-group:FID"));
    let resent = group.and_then(|l| l.trim_end().rsplit(' ').next());
    let resent = format!("a=ssrc:{} ", resent.expect("a stream for resending"));
    let without = |l: &&str| {
        !l.trim_end().ends_with(" nack")
            && !l.starts_with("a=ssrc-group:FID")
            && !l.starts_with(&resent)
    };
    answer.split_inclusive('\n').filter(without).collect()
}

fn send_video(
    mut rtc: Rtc,
    socket: &UdpSocket,
    here: std::net::SocketAddr,
    camera: &Does,
    gone: &AtomicBool,
) {
    let api = OpenH264API::from_source();
    let mut encoder = Encoder::with_api_config(api, EncoderConfig::new()).unwrap();
    let (began, mut mid, mut connected) = (Instant::now(), None, false);
    let (mut count, mut sent) = (0usize, 0usize);
    let mut buffer = [0; 2000];
    while !gone.load(Ordering::Relaxed) && !camera.stop.load(Ordering::Relaxed) && rtc.is_alive() {
        match rtc.poll_output().unwrap() {
            Output::Transmit(packet) => {
                // Video packets start with 0x80 or 0x90.
                if matches!(packet.contents[0], 0x80 | 0x90) {
                    sent += 1;
                    let loses = camera.loses.load(Ordering::Relaxed);
                    if loses > 0 && sent % loses == 0 {
                        camera.lost.fetch_add(1, Ordering::SeqCst);
                        continue;
                    }
                }
                let _ = socket.send_to(&packet.contents, packet.destination);
                continue;
            }
            Output::Event(event) => {
                match event {
                    Event::Connected => connected = true,
                    Event::MediaAdded(added) => mid = Some(added.mid),
                    Event::KeyframeRequest(_) => {
                        camera.asked.fetch_add(1, Ordering::SeqCst);
                        encoder.force_intra_frame();
                    }
                    _ => {}
                }
                continue;
            }
            Output::Timeout(_) => {}
        }
        if connected && began.elapsed() > Duration::from_millis(20) * count as u32 {
            count += 1;
            if !camera.quiet.load(Ordering::Relaxed) {
                let mut picture = vec![128; 64 * 48 * 3 / 2];
                picture[..64 * 48].fill(100 + (count % 50) as u8);
                let picture = YUVBuffer::from_vec(picture, 64, 48);
                let video = encoder.encode(&picture).unwrap().to_vec();
                let writer = rtc.writer(mid.unwrap()).unwrap();
                let pt = writer.payload_params().next().unwrap().pt();
                let time = MediaTime::from_90khz(count as u64 * 1800);
                writer.write(pt, Instant::now(), time, video).unwrap();
                continue;
            }
        }
        let wait = Some(Duration::from_millis(2));
        socket.set_read_timeout(wait).unwrap();
        let input = match socket.recv_from(&mut buffer) {
            Ok((n, source)) => Input::Receive(
                Instant::now(),
                Receive {
                    proto: Protocol::Udp,
                    source,
                    destination: here,
                    contents: buffer[..n].try_into().unwrap(),
                },
            ),
            Err(_) => Input::Timeout(Instant::now()),
        };
        rtc.handle_input(input).unwrap();
    }
}

const FRONT: &str = "/CameraPublisher/Front";

fn window(decoder: Option<Decoder>) -> egui::Context {
    let ctx = egui::Context::default();
    set_decoder(&ctx, decoder);
    ctx
}

/// Watch `path` on `camera` as a widget would, until `done`.
fn watch_until(
    ctx: &egui::Context,
    camera: &FakeWhep,
    path: &str,
    done: impl Fn(&View) -> bool,
) -> View {
    let address = Address::parse(&format!("http://127.0.0.1:{}{path}", camera.port)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let addresses = std::slice::from_ref(&address);
        let view = watch(ctx, FRONT, Kind::Whep, addresses, Ask::default());
        if done(&view) {
            return view;
        }
        assert!(Instant::now() < deadline, "still {:?}", view.problem);
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The number of pictures there have been after this one, at least.
fn later(ctx: &egui::Context, camera: &FakeWhep, pictures: usize) {
    for _ in 0..pictures {
        let last = watch_until(ctx, camera, "/front", |v| v.picture.is_some());
        let last = last.picture.unwrap().number;
        watch_until(ctx, camera, "/front", |v| {
            v.picture.as_ref().is_some_and(|p| p.number != last)
        });
    }
}

#[test]
fn pictures_come_and_the_camera_is_told_when_nobody_watches() {
    let camera = FakeWhep::start();
    let ctx = window(Some(Decoder::BuiltIn));
    let view = watch_until(&ctx, &camera, "/front", |v| v.picture.is_some());
    let image = view.picture.unwrap().image;
    assert_eq!(image.size, [64, 48]);
    // A gray of brightness 100 to 149, of video's 16 to 235.
    let [r, g, b, _] = image.pixels[64 * 24 + 32].to_array();
    assert!((90..165).contains(&g), "{g}");
    assert!(r.abs_diff(g) < 6 && b.abs_diff(g) < 6);
    later(&ctx, &camera, 5);
    assert_eq!((camera.open(), open_streams(&ctx)), (1, 1));

    wait_for("the camera hears it's over", || {
        camera.does.ended.load(Ordering::SeqCst) == 1 && camera.open() == 0
    });
    assert_eq!(open_streams(&ctx), 0);
}

#[test]
fn lost_packets_are_asked_for_again() {
    let camera = FakeWhep::start();
    camera.does.loses.store(7, Ordering::Relaxed);
    let ctx = window(Some(Decoder::BuiltIn));
    later(&ctx, &camera, 40);
    assert!(camera.does.lost.load(Ordering::SeqCst) > 3);
}

#[test]
fn a_camera_that_never_resends_is_asked_for_a_whole_picture() {
    let camera = FakeWhep::start();
    camera.does.no_resending.store(true, Ordering::Relaxed);
    let ctx = window(Some(Decoder::BuiltIn));
    later(&ctx, &camera, 1);
    let before = camera.does.asked.load(Ordering::SeqCst);
    camera.does.loses.store(30, Ordering::Relaxed);
    wait_for("a whole picture is asked for", || {
        later(&ctx, &camera, 1);
        camera.does.asked.load(Ordering::SeqCst) > before
    });
    assert!(camera.does.lost.load(Ordering::SeqCst) > 0);
    later(&ctx, &camera, 5);
}

#[test]
fn a_camera_that_goes_quiet_is_connected_to_again() {
    let camera = FakeWhep::start();
    let ctx = window(Some(Decoder::BuiltIn));
    later(&ctx, &camera, 1);
    camera.send(false);
    let view = watch_until(&ctx, &camera, "/front", |v| v.problem.is_some());
    assert_eq!(view.problem.as_deref(), Some("the camera stopped sending"));
    assert!(view.picture.is_some(), "the last one stays");
    camera.send(true);
    let view = watch_until(&ctx, &camera, "/front", |v| v.problem.is_none());
    assert!(view.picture.unwrap().at.elapsed() < Duration::from_secs(1));
}

#[test]
fn what_went_wrong_is_said() {
    let camera = FakeWhep::start();
    let said = |decoder, path| {
        let ctx = window(decoder);
        let view = watch_until(&ctx, &camera, path, |v| v.problem.is_some());
        view.problem.unwrap()
    };
    let built_in = || Some(Decoder::BuiltIn);
    assert_eq!(
        said(built_in(), "/nowhere"),
        "127.0.0.1 said \"HTTP/1.0 404 Not Found\""
    );
    assert_eq!(said(built_in(), "/odd"), "127.0.0.1 sent no WebRTC answer");
    let file = std::env::temp_dir().join(format!("not-a-decoder-{}", std::process::id()));
    std::fs::write(&file, "not Cisco's").unwrap();
    let why = said(Some(Decoder::File(file.clone())), "/front");
    assert!(
        why.starts_with("the video decoder can't be loaded"),
        "{why}"
    );
    std::fs::remove_file(file).unwrap();
    assert!(said(None, "/front").contains("there's no decoder"));
}

#[test]
fn turning_the_decoder_off_ends_the_stream() {
    let camera = FakeWhep::start();
    let ctx = window(Some(Decoder::BuiltIn));
    later(&ctx, &camera, 1);
    set_decoder(&ctx, None);
    assert!(!has_decoder(&ctx));
    wait_for("it ends", || camera.open() == 0);
}

#[test]
fn the_address_to_end_a_stream_is_worked_out() {
    let from = Address::parse("http://cam:8889/front/whep").unwrap();
    let path = |at: &str| resolved(&from, at).map(|a| (a.host, a.port, a.path));
    let at_cam = |path: &str| Some(("cam".to_owned(), 8889, path.to_owned()));
    assert_eq!(path("/whep/7"), at_cam("/whep/7"));
    assert_eq!(path("7"), at_cam("/front/7"));
    let other = Some(("other".to_owned(), 80, "/7".to_owned()));
    assert_eq!(path("http://other/7"), other);
    assert_eq!(path("https://other/7"), None);
    assert_eq!(path("/7\r\nX: y"), None);
}

#[test]
fn where_lost_packets_are_resent_is_read() {
    let line = "a=rtcp-fb:108 nack\r\na=ssrc:42 cname:x\r\na=ssrc:42 msid:y\r\n";
    assert_eq!(resends_in_place(line), Some(42));
    let own = format!("{line}a=ssrc-group:FID 42 43\r\na=ssrc:43 cname:x\r\n");
    assert_eq!(resends_in_place(&own), None);
    // Only takes requests for whole pictures.
    assert_eq!(
        resends_in_place("a=rtcp-fb:108 nack pli\r\na=ssrc:42 cname:x"),
        None
    );
}

/// A real server's stream with Cisco's own decoder. Set `RAPTABOARD_WHEP` to
/// its address and `RAPTABOARD_H264` to the decoder's file:
/// `cargo test -p raptaboard --lib a_real_whep_server -- --ignored --nocapture`.
#[test]
#[ignore]
fn a_real_whep_server_streams() {
    let address = std::env::var("RAPTABOARD_WHEP").expect("RAPTABOARD_WHEP");
    let address = Address::parse(&address).expect("an http:// address");
    let file = std::env::var("RAPTABOARD_H264").expect("RAPTABOARD_H264");
    let ctx = window(Some(Decoder::File(file.into())));
    let (began, mut last, mut pictures) = (Instant::now(), 0, 0);
    let mut view = View::default();
    while began.elapsed() < Duration::from_secs(10) {
        let addresses = std::slice::from_ref(&address);
        view = watch(&ctx, FRONT, Kind::Whep, addresses, Ask::default());
        if let Some(picture) = view.picture.as_ref().filter(|p| p.number != last) {
            (last, pictures) = (picture.number, pictures + 1);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let size = view.picture.as_ref().map(|p| p.image.size);
    println!("{pictures} pictures, {size:?}, {:.1} Mbit/s", view.mbps);
    assert!(pictures > 100, "{:?}", view.problem);
}
