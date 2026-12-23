//! The stream reader against pretend cameras: real sockets on this
//! computer, no camera and no internet.

// Tests written by Claude.

use super::*;
use std::net::TcpListener;
use std::sync::atomic::AtomicUsize;

/// A pretend camera server on a free port, answering as WPILib's does.
pub(crate) struct FakeCamera {
    pub port: u16,
    /// The paths asked for, in order.
    pub asked: Arc<Mutex<Vec<String>>>,
    /// How many streams are open now.
    pub open: Arc<AtomicUsize>,
    /// Whether it sends pictures; off, it goes quiet but stays connected.
    pub sending: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Drop for FakeCamera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// A JPEG, `w` by `h`, all one gray.
pub(crate) fn jpeg(w: u32, h: u32, gray: u8) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(w, h, image::Rgb([gray; 3]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

impl FakeCamera {
    /// A camera called `name`, sending pictures 100 times a second: 64 by 48,
    /// or 32 by 24 when asked for a rate.
    pub fn start(name: &str) -> FakeCamera {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let camera = FakeCamera {
            port: listener.local_addr().unwrap().port(),
            asked: Arc::default(),
            open: Arc::default(),
            sending: Arc::new(AtomicBool::new(true)),
            stop: Arc::default(),
        };
        listener.set_nonblocking(true).unwrap();
        let (asked, open) = (camera.asked.clone(), camera.open.clone());
        let (sending, stop) = (camera.sending.clone(), camera.stop.clone());
        let title = format!("<html><head><title>serve_{name} CameraServer</title>");
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Ok((mut socket, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                socket.set_nonblocking(false).unwrap();
                let (asked, open, title) = (asked.clone(), open.clone(), title.clone());
                let (sending, stop) = (sending.clone(), stop.clone());
                std::thread::spawn(move || {
                    let mut request = Vec::new();
                    let mut byte = [0];
                    while find(&request, b"\r\n\r\n").is_none() {
                        if !matches!(socket.read(&mut byte), Ok(1)) {
                            return;
                        }
                        request.push(byte[0]);
                    }
                    let request = String::from_utf8(request).unwrap();
                    let path = request.split(' ').nth(1).unwrap().to_owned();
                    asked.lock().unwrap().push(path.clone());
                    if !path.contains("action=stream") {
                        let _ = write!(socket, "HTTP/1.0 200 OK\r\n\r\n{title}");
                        return;
                    }
                    open.fetch_add(1, Ordering::SeqCst);
                    let _ = socket.write_all(
                        b"HTTP/1.0 200 OK\r\nContent-Type: multipart/x-mixed-replace;boundary=edge\r\n\r\n",
                    );
                    let picture = if path.contains("fps=") {
                        jpeg(32, 24, 200)
                    } else {
                        jpeg(64, 48, 100)
                    };
                    socket.set_nonblocking(true).unwrap();
                    while !stop.load(Ordering::Relaxed) {
                        if sending.load(Ordering::Relaxed) {
                            let mut part = format!(
                                "\r\n--edge\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n",
                                picture.len()
                            )
                            .into_bytes();
                            part.extend_from_slice(&picture);
                            if socket.write_all(&part).is_err() {
                                break;
                            }
                        }
                        // The dashboard hung up.
                        if matches!(socket.read(&mut byte), Ok(0)) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    open.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        camera
    }

    pub fn address(&self, host: &str) -> String {
        format!("http://{host}:{}/?action=stream", self.port)
    }

    pub fn open(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }
}

/// Watch as a widget drawn 50 times a second would, until `done`.
fn watch_until(
    ctx: &egui::Context,
    addresses: &[Address],
    ask: Ask,
    done: impl Fn(&View) -> bool,
) -> View {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let view = watch(ctx, "/CameraPublisher/Front", Kind::Mjpeg, addresses, ask);
        if done(&view) {
            return view;
        }
        assert!(Instant::now() < deadline, "still {:?}", view.problem);
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn width(view: &View) -> Option<usize> {
    Some(view.picture.as_ref()?.image.size[0])
}

const SLOW: Ask = Ask {
    fps: Some(5),
    size: None,
    quality: None,
};

#[test]
fn a_stream_runs_only_while_its_drawn() {
    let camera = FakeCamera::start("Front");
    let ctx = egui::Context::default();
    let addresses = [Address::parse(&camera.address("127.0.0.1")).unwrap()];
    let view = watch_until(&ctx, &addresses, Ask::default(), |v| {
        v.picture.is_some() && v.fps > 5.0
    });
    assert_eq!(width(&view), Some(64));
    assert!(view.mbps > 0.0 && view.problem.is_none());
    // A second widget on the same camera shares it.
    watch(
        &ctx,
        "/CameraPublisher/Front",
        Kind::Mjpeg,
        &addresses,
        Ask::default(),
    );
    assert_eq!((camera.open(), open_streams(&ctx)), (1, 1));
    // Nothing draws it: the connection closes.
    wait_for("the stream closes", || camera.open() == 0);
    assert_eq!(open_streams(&ctx), 0);
    // Drawn again, it's opened again.
    watch_until(&ctx, &addresses, Ask::default(), |v| v.picture.is_some());
}

#[test]
fn a_change_shows_the_old_stream_until_the_new_one_has_a_picture() {
    let camera = FakeCamera::start("Front");
    let ctx = egui::Context::default();
    let addresses = [Address::parse(&camera.address("127.0.0.1")).unwrap()];
    watch_until(&ctx, &addresses, Ask::default(), |v| v.picture.is_some());
    // Values passed on the way (a dragged setting) open nothing.
    for fps in 20..25 {
        let ask = Ask {
            fps: Some(fps),
            ..SLOW
        };
        assert_eq!(
            width(&watch(
                &ctx,
                "/CameraPublisher/Front",
                Kind::Mjpeg,
                &addresses,
                ask
            )),
            Some(64)
        );
    }
    watch_until(&ctx, &addresses, SLOW, |v| {
        assert!(v.picture.is_some(), "never blank");
        width(v) == Some(32)
    });
    let asked = camera.asked.lock().unwrap().clone();
    assert_eq!(asked, ["/?action=stream", "/?action=stream&fps=5"]);
    // The old one closes; only the new one is left.
    watch_until(&ctx, &addresses, SLOW, |_| camera.open() == 1);
}

#[test]
fn a_name_that_cant_be_found_falls_back_to_the_servers_address() {
    let camera = FakeCamera::start("Front");
    let ctx = egui::Context::default();
    let addresses = [Address::parse(&camera.address("no-such-robot.invalid")).unwrap()];
    set_server(&ctx, Some("127.0.0.1"));
    watch_until(&ctx, &addresses, Ask::default(), |v| v.picture.is_some());
}

#[test]
fn the_servers_address_isnt_used_for_another_camera() {
    // A coprocessor's camera can't be reached, and the robot has another on
    // the same port: showing that one would be wrong.
    let camera = FakeCamera::start("Back");
    let ctx = egui::Context::default();
    let addresses = [Address::parse(&camera.address("coprocessor.invalid")).unwrap()];
    set_server(&ctx, Some("127.0.0.1"));
    let view = watch_until(&ctx, &addresses, Ask::default(), |v| v.problem.is_some());
    assert!(view.picture.is_none());
    assert_eq!(view.problem.unwrap(), "can't find coprocessor.invalid");
    assert_eq!(camera.asked.lock().unwrap()[0], "/");
    assert_eq!(camera.open(), 0);
}

#[test]
fn addresses_are_kept_while_the_server_is_away() {
    let ctx = egui::Context::default();
    set_server(&ctx, Some("10.32.0.2"));
    let streams = vec!["mjpg:http://a/".to_owned()];
    assert_eq!(known_addresses(&ctx, "/C", Some(streams.clone())), streams);
    assert_eq!(known_addresses(&ctx, "/C", None), streams);
    // But not for another robot.
    set_server(&ctx, Some("10.32.1.2"));
    assert!(known_addresses(&ctx, "/C", None).is_empty());
}

#[test]
fn pictures_are_found_however_the_stream_is_cut_up() {
    let mut sent = Vec::new();
    for (body, says_length) in [
        (&b"one"[..], true),
        (b"\r\n\r\ntwo", true),
        (b"three", false),
    ] {
        sent.extend_from_slice(b"\r\n--edge\r\nContent-Type: image/jpeg\r\n");
        if says_length {
            sent.extend_from_slice(format!("content-length: {}\r\n", body.len()).as_bytes());
        }
        sent.extend_from_slice(b"\r\n");
        sent.extend_from_slice(body);
    }
    sent.extend_from_slice(b"\r\n--edge\r\n");
    for step in [1, 7, sent.len()] {
        let mut parts = Parts {
            read: Vec::new(),
            boundary: b"--edge".to_vec(),
        };
        let mut found = Vec::new();
        for piece in sent.chunks(step) {
            parts.read.extend_from_slice(piece);
            while let Some(picture) = parts.next_picture().unwrap() {
                found.push(picture);
            }
        }
        assert_eq!(found, [&b"one"[..], b"\r\n\r\ntwo", b"three\r\n"]);
    }
    let mut huge = Parts {
        read: b"--edge\r\nContent-Length: 99999999999\r\n\r\n".to_vec(),
        boundary: b"--edge".to_vec(),
    };
    assert!(huge.next_picture().is_err());
}

#[test]
fn something_else_at_the_address_is_said() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for answer in [
            "HTTP/1.0 404 Not Found\r\n\r\n",
            "HTTP/1.0 200 OK\r\nContent-Type: text/html\r\n\r\nhello",
        ] {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 512];
            let _ = socket.read(&mut request);
            let _ = socket.write_all(answer.as_bytes());
        }
    });
    let place = Place {
        address: Address::parse(&format!("http://127.0.0.1:{port}/")).unwrap(),
        name: None,
    };
    let said = |place| open(place).err().unwrap();
    assert!(said(&place).contains("404"));
    assert!(said(&place).contains("no MJPEG stream"));
}

#[test]
fn every_picture_wakes_the_window() {
    let camera = FakeCamera::start("Front");
    let ctx = egui::Context::default();
    let draw = |ctx: &egui::Context| {
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
    };
    let woken = Arc::new(AtomicUsize::new(0));
    let count = woken.clone();
    ctx.set_request_repaint_callback(move |_| {
        count.fetch_add(1, Ordering::Relaxed);
    });
    let addresses = [Address::parse(&camera.address("127.0.0.1")).unwrap()];
    watch_until(&ctx, &addresses, Ask::default(), |v| v.picture.is_some());
    // With nothing else going on, the window would draw 4 times a second.
    let before = woken.load(Ordering::Relaxed);
    draw(&ctx);
    wait_for("pictures wake the window", || {
        watch(
            &ctx,
            "/CameraPublisher/Front",
            Kind::Mjpeg,
            &addresses,
            Ask::default(),
        );
        draw(&ctx);
        woken.load(Ordering::Relaxed) >= before + 10
    });
}

#[test]
fn this_computer_in_a_robots_list_isnt_this_one() {
    // PhotonVision on another computer lists 0.0.0.0, and a sim here has a
    // camera on the same port.
    let sim = FakeCamera::start("Back Camera");
    let ctx = egui::Context::default();
    set_server(&ctx, Some("no-such-robot.invalid"));
    let addresses = ["0.0.0.0", "127.0.0.1", "localhost"]
        .map(|host| Address::parse(&sim.address(host)).unwrap());
    let view = watch_until(&ctx, &addresses, Ask::default(), |v| v.problem.is_some());
    assert!(view.picture.is_none());
    assert!(sim.asked.lock().unwrap().is_empty(), "never asked");
    // With the server here, they're this computer's.
    set_server(&ctx, Some("127.0.0.1"));
    watch_until(&ctx, &addresses[1..2], Ask::default(), |v| {
        v.picture.is_some()
    });
}
