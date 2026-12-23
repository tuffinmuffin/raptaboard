//! Camera streams over WebRTC: H.264 video in UDP packets, as Limelight's
//! cameras and SystemCore's own vision send it. H.264 sends what changed
//! between pictures, so it's a fraction of MJPEG's network traffic.
//!
//! A stream starts with one HTTP request (WHEP): we post an offer, saying what
//! we can take and where to send it, and the camera's answer says the same
//! back. The video then comes straight to a UDP port of ours, encrypted. The
//! `str0m` crate does the protocol; this file moves its packets.
//!
//! The video is unpacked by Cisco's OpenH264, a library that isn't part of
//! raptaboard: a content pack downloads it ([`Decoder`]).
//!
//! A lost packet spoils its picture and all after it, until the camera sends
//! a whole one (a keyframe). So lost packets are asked for again where the
//! camera offers it, and else a keyframe is; until one comes, the last good
//! picture stays, and the widget says when it's old.
//!
//! Written and tested against MediaMTX (a video server); not yet tried with a
//! Limelight or a SystemCore.

use std::net::UdpSocket;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};

use openh264::OpenH264API;
use openh264::formats::YUVSource;
use str0m::change::SdpAnswer;
use str0m::media::{Direction, KeyframeRequestKind, MediaData, MediaKind, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig};

use super::*;

/// How long the camera has to start sending, once it has answered.
const START: Duration = Duration::from_secs(5);
/// How often to ask for a whole picture while waiting for one.
const ASK_AGAIN: Duration = Duration::from_millis(250);
/// How many pictures may wait to be unpacked. More means this computer can't
/// keep up, and it starts again from the next whole one.
const BEHIND: usize = 15;
/// Room for packets that arrive while the last are being read, bytes. A whole
/// picture comes in one burst, and Windows has room for only 64 KB.
const ROOM: usize = 1 << 20;
/// The largest answer to an offer, bytes.
const MAX_ANSWER: usize = 65_536;

/// The line Cisco's terms ask for where its decoder is turned on and off.
pub const DECODER_CREDIT: &str = "OpenH264 Video Codec provided by Cisco Systems, Inc.";

/// Where the library that unpacks H.264 video is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoder {
    /// Cisco's OpenH264, as installed by a content pack. Only a file with the
    /// checksum of one Cisco published is loaded, whatever the pack says.
    File(PathBuf),
    /// OpenH264 built from source, so tests need no download.
    #[cfg(test)]
    BuiltIn,
}

impl Decoder {
    fn open(&self) -> Result<openh264::decoder::Decoder, String> {
        let api = match self {
            Decoder::File(path) => OpenH264API::from_blob_path(path)
                .map_err(|why| format!("the video decoder can't be loaded: {why}"))?,
            #[cfg(test)]
            Decoder::BuiltIn => OpenH264API::from_source(),
        };
        let config = openh264::decoder::DecoderConfig::new();
        openh264::decoder::Decoder::with_api_config(api, config)
            .map_err(|why| format!("the video decoder didn't start: {why}"))
    }
}

/// One picture's video, not yet unpacked.
struct Frame {
    data: Arc<[u8]>,
    at: Instant,
}

/// The network thread's end of a stream's video.
pub(super) struct Video {
    frames: SyncSender<Frame>,
    /// The unpacking thread couldn't use a frame: it needs a whole picture.
    broken: Arc<AtomicBool>,
}

/// The unpacking thread's end.
pub(super) struct Frames {
    frames: Receiver<Frame>,
    broken: Arc<AtomicBool>,
}

/// A stream's video, from the thread that receives it to the one that
/// unpacks it.
pub(super) fn video() -> (Video, Frames) {
    let (send, receive) = sync_channel(BEHIND);
    let broken = Arc::new(AtomicBool::new(false));
    let video = Video {
        frames: send,
        broken: broken.clone(),
    };
    (
        video,
        Frames {
            frames: receive,
            broken,
        },
    )
}

/// Receive the stream until nobody wants it, connecting again when it ends.
pub(super) fn read_stream(stream: &Stream, video: &Video) {
    // Only the camera's own addresses. An MJPEG stream's spare address is
    // checked by its page's title, and WHEP has nothing to check.
    let mut places: Vec<Place> = (places(stream).into_iter())
        .filter(|place| place.name.is_none())
        .collect();
    if places.is_empty() {
        stream.state().problem = Some("its address only works on the robot".to_owned());
    }
    while stream.wanted() && !places.is_empty() {
        let why = match connect(&places, stream, Session::open) {
            Ok((which, session)) => {
                places.swap(0, which);
                match session.play(stream, video) {
                    Some(why) => why,
                    // Nobody wants it, or its video can't be unpacked.
                    None => return,
                }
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

/// A connection to a camera. Dropping it tells the camera to stop.
struct Session {
    rtc: Rtc,
    socket: UdpSocket,
    /// Our end, as the camera sees it.
    here: std::net::SocketAddr,
    /// Which of the connection's streams is the video (the only one).
    mid: Mid,
    /// What to delete to end it, if the camera said.
    ends: Option<Address>,
}

impl Session {
    /// Ask the camera at `place` for its video.
    fn open(place: &Place) -> Result<Session, String> {
        let address = &place.address;
        let host = &address.host;
        let mut asking = dial(address)?;
        let failed = |why: std::io::Error| format!("{host}: {why}");
        // The video comes to the address of ours that reached the camera.
        let ours = asking.local_addr().map_err(failed)?.ip();
        let socket = UdpSocket::bind((ours, 0)).map_err(failed)?;
        // With less room, more is lost, but it works.
        let _ = socket2::SockRef::from(&socket).set_recv_buffer_size(ROOM);
        let here = socket.local_addr().map_err(failed)?;

        str0m::crypto::from_feature_flags().install_process_default();
        let mut rtc = RtcConfig::new()
            .clear_codecs()
            .enable_h264(true)
            .build(Instant::now());
        let place = Candidate::host(here, "udp").map_err(|why| format!("{host}: {why}"))?;
        rtc.add_local_candidate(place);
        let mut offer = rtc.sdp_api();
        let mid = offer.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
        let (offer, pending) = offer.apply().ok_or("nothing to offer")?;

        let offer = offer.to_sdp_string();
        let (headers, read) = request(&mut asking, address, "POST", &address.path, Some(&offer))?;
        let status = headers.lines().next().unwrap_or_default();
        if !matches!(status.split_whitespace().nth(1), Some("200" | "201")) {
            return Err(format!("{host} said {status:?}"));
        }
        let answer = answer(&mut asking, &headers, read);
        let parsed = SdpAnswer::from_sdp_string(&answer)
            .map_err(|_| format!("{host} sent no WebRTC answer"))?;
        rtc.sdp_api()
            .accept_answer(pending, parsed)
            .map_err(|why| format!("{host}'s WebRTC answer can't be used: {why}"))?;
        if let Some(ssrc) = resends_in_place(&answer) {
            // str0m asks for lost packets again only if they'd come as a
            // stream of their own. This camera sends them in the same one.
            let mut streams = rtc.direct_api();
            streams.remove_stream_rx(ssrc.into());
            streams.expect_stream_rx(ssrc.into(), None, mid, None);
        }
        Ok(Session {
            rtc,
            socket,
            here,
            mid,
            ends: header(&headers, "location").and_then(|at| resolved(address, at)),
        })
    }

    /// Send what there is to send, then wait up to [`LOOK`] for a packet.
    /// Returns the events there were, or why the connection ended.
    fn turn(&mut self, buffer: &mut [u8]) -> Result<Vec<Event>, String> {
        let broke = |why: str0m::RtcError| format!("the connection broke: {why}");
        let mut events = Vec::new();
        let until = loop {
            match self.rtc.poll_output().map_err(broke)? {
                Output::Timeout(until) => break until,
                Output::Event(event) => events.push(event),
                Output::Transmit(packet) => {
                    // One lost on the way out is as one lost on the way.
                    let _ = (self.socket).send_to(&packet.contents, packet.destination);
                }
            }
        };
        if !events.is_empty() {
            return Ok(events);
        }
        let wait = until
            .saturating_duration_since(Instant::now())
            .clamp(Duration::from_millis(1), LOOK);
        (self.socket)
            .set_read_timeout(Some(wait))
            .map_err(|why| why.to_string())?;
        // An error is a timeout, or on Windows, that a packet of ours found
        // nobody; one that lasts ends the stream as a silent one does.
        let packet = self.socket.recv_from(buffer).ok();
        let now = Instant::now();
        let input = match &packet {
            Some((n, source)) => match buffer[..*n].try_into() {
                Ok(contents) => Input::Receive(
                    now,
                    Receive {
                        proto: Protocol::Udp,
                        source: *source,
                        destination: self.here,
                        contents,
                    },
                ),
                // Not WebRTC's.
                Err(_) => return Ok(events),
            },
            None => Input::Timeout(now),
        };
        self.rtc.handle_input(input).map_err(broke)?;
        Ok(events)
    }

    /// Hand the video on until it ends: why it did, or `None` if nobody wants
    /// it any more.
    fn play(mut self, stream: &Stream, video: &Video) -> Option<String> {
        let mut buffer = vec![0; 65_536];
        let began = Instant::now();
        let mut heard: Option<Instant> = None;
        // Nothing can be shown before a whole picture.
        let mut waiting = true;
        let mut asked: Option<Instant> = None;
        while stream.wanted() {
            let events = match self.turn(&mut buffer) {
                Ok(events) => events,
                Err(why) => return Some(why),
            };
            for event in events {
                match event {
                    Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                        return Some("lost the connection".to_owned());
                    }
                    Event::MediaData(frame) => {
                        heard = Some(Instant::now());
                        if !take(&frame, stream, video, &mut waiting) {
                            return None;
                        }
                    }
                    _ => {}
                }
            }
            if !self.rtc.is_alive() {
                return Some("the camera closed the stream".to_owned());
            }
            match heard {
                Some(at) if at.elapsed() > STALLED => {
                    return Some("the camera stopped sending".to_owned());
                }
                None if began.elapsed() > START => {
                    return Some(if self.rtc.is_connected() {
                        "connected, but no video came".to_owned()
                    } else {
                        "no video connection (is UDP blocked?)".to_owned()
                    });
                }
                _ => {}
            }
            if waiting && self.rtc.is_connected() && asked.is_none_or(|t| t.elapsed() > ASK_AGAIN) {
                asked = Some(Instant::now());
                if let Some(mut writer) = self.rtc.writer(self.mid) {
                    // A camera that doesn't take requests sends one by itself.
                    let _ = writer.request_keyframe(None, KeyframeRequestKind::Pli);
                }
            }
        }
        None
    }
}

/// Hand `frame` on to be unpacked, unless it needs one that was lost. False
/// if nothing unpacks them.
fn take(frame: &MediaData, stream: &Stream, video: &Video, waiting: &mut bool) -> bool {
    let at = Instant::now();
    (stream.state().arrivals).push_back((at, frame.data.len()));
    if video.broken.swap(false, Ordering::Relaxed) || !frame.contiguous {
        *waiting = true;
    }
    if frame.is_keyframe() {
        *waiting = false;
    }
    if *waiting {
        return true;
    }
    let data = frame.data.clone();
    match video.frames.try_send(Frame { data, at }) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) => {
            *waiting = true;
            true
        }
        Err(TrySendError::Disconnected(_)) => false,
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let Some(ends) = self.ends.take() else {
            return;
        };
        // On a thread, as the camera may be gone. It'd notice by itself, but
        // some take seconds, and send all the while.
        std::thread::spawn(move || {
            if let Ok(mut socket) = dial(&ends) {
                let _ = request(&mut socket, &ends, "DELETE", &ends.path, None);
            }
        });
    }
}

/// The rest of an answer's body, after what was `read` with its `headers`.
fn answer(socket: &mut TcpStream, headers: &str, mut read: Vec<u8>) -> String {
    let length = header(headers, "content-length").and_then(|n| n.parse().ok());
    let length = length.unwrap_or(MAX_ANSWER).min(MAX_ANSWER);
    let mut part = [0; 4096];
    while read.len() < length {
        match socket.read(&mut part) {
            Ok(n) if n > 0 => read.extend_from_slice(&part[..n]),
            _ => break,
        }
    }
    String::from_utf8_lossy(&read).into_owned()
}

/// The address `at` means in an answer from `from`: a whole one, or a path
/// there.
fn resolved(from: &Address, at: &str) -> Option<Address> {
    if at.starts_with("http://") {
        return Address::parse(at);
    }
    if at.contains("://") || at.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    let path = if at.starts_with('/') {
        at.to_owned()
    } else {
        let folder = from.path.rfind('/').map_or("", |end| &from.path[..end]);
        format!("{folder}/{at}")
    };
    Some(Address {
        path,
        ..from.clone()
    })
}

/// The video's number (its SSRC) in a camera's `answer`, if the camera sends
/// lost packets again in the same stream: it takes requests for them (`nack`)
/// but lists no second stream for them (`FID`).
fn resends_in_place(answer: &str) -> Option<u32> {
    let nack = |line: &str| line.starts_with("a=rtcp-fb:") && line.ends_with(" nack");
    if !answer.lines().any(nack) || answer.contains("a=ssrc-group:FID") {
        return None;
    }
    let mut numbers = answer.lines().filter_map(|l| l.strip_prefix("a=ssrc:"));
    numbers.next()?.split(' ').next()?.parse().ok()
}

impl Frames {
    /// Unpack the video as it comes, until the stream is over.
    pub(super) fn unpack(self, stream: &Stream, decoder: &Decoder, window: &egui::Context) {
        let mut decoder = match decoder.open() {
            Ok(decoder) => decoder,
            Err(why) => {
                stream.state().problem = Some(why);
                window.request_repaint();
                return;
            }
        };
        let mut rgb = Vec::new();
        let mut next = self.frames.recv().ok();
        while let Some(frame) = next.take() {
            let picture = decoder.decode(&frame.data);
            next = self.frames.try_recv().ok();
            match picture {
                // Behind: this one is needed for the next, not to be seen.
                Ok(Some(_)) if next.is_some() => {}
                Ok(Some(picture)) => {
                    let (width, height) = picture.dimensions();
                    rgb.resize(width * height * 3, 0);
                    picture.write_rgb8(&mut rgb);
                    let image = egui::ColorImage::from_rgb([width, height], &rgb);
                    let mut state = stream.state();
                    state.picture = Some(Picture::new(image, frame.at));
                    state.problem = None;
                    drop(state);
                    window.request_repaint();
                }
                Ok(None) => {}
                Err(_) => self.broken.store(true, Ordering::Relaxed),
            }
            if next.is_none() {
                next = self.frames.recv().ok();
            }
        }
    }
}

#[cfg(test)]
#[path = "webrtc_tests.rs"]
pub(crate) mod tests;
