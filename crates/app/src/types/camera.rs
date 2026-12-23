//! Cameras robot code streams, as WPILib's camera server lists them: a table
//! under `/CameraPublisher/` for each, with where to get its pictures in
//! `streams` (`mjpg:http://10.32.0.2:1181/?action=stream`) and the sizes and
//! rates it can send in `modes` (`640x480 MJPEG 30 fps`).
//!
//! What to send can be asked for in the stream's address: `resolution`,
//! `fps` and `compression` ([`Ask`]). The camera server then sends less, so
//! it saves network traffic. The streams themselves are read by
//! [`crate::cameras`].

/// Where camera tables are.
pub const ROOT: &str = "/CameraPublisher";
/// The `.type` raptaboard gives a camera's table (cameras publish none), so
/// it's known as one in the tree: Elastic's name for the widget.
pub const TYPE: &str = "Camera Stream";

/// The cameras' tables among topics `names`: the ones under
/// `/CameraPublisher/` with `streams`.
///
/// ```
/// use raptaboard::types::camera::tables;
/// let names = ["/CameraPublisher/Front/streams", "/CameraPublisher/Front/mode", "/Arm/streams"];
/// assert_eq!(tables(names), ["/CameraPublisher/Front"]);
/// ```
pub fn tables<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    names
        .into_iter()
        .filter_map(|name| name.strip_suffix("/streams"))
        .filter(|table| {
            table
                .strip_prefix(ROOT)
                .and_then(|rest| rest.strip_prefix('/'))
                .is_some_and(|camera| !camera.is_empty())
        })
        .map(str::to_owned)
        .collect()
}

/// The MJPEG addresses in a camera's `streams`, without their `mjpg:`.
///
/// ```
/// use raptaboard::types::camera::mjpeg_addresses;
/// let streams = ["mjpg:http://10.32.0.2:1181/?action=stream", "whep:http://10.32.0.11/front"];
/// assert_eq!(mjpeg_addresses(&streams.map(String::from)), ["http://10.32.0.2:1181/?action=stream"]);
/// ```
pub fn mjpeg_addresses(streams: &[String]) -> Vec<String> {
    streams
        .iter()
        .filter_map(|s| s.strip_prefix("mjpg:").or_else(|| s.strip_prefix("mjpeg:")))
        .map(str::to_owned)
        .collect()
}

/// The picture sizes in a camera's `modes`, largest first, each once.
///
/// ```
/// use raptaboard::types::camera::sizes;
/// let modes = ["320x240 MJPEG 30 fps", "640x480 MJPEG 30 fps", "640x480 YUYV 15 fps"];
/// assert_eq!(sizes(&modes.map(String::from)), [(640, 480), (320, 240)]);
/// ```
pub fn sizes(modes: &[String]) -> Vec<(u32, u32)> {
    let mut sizes: Vec<(u32, u32)> = modes
        .iter()
        .filter_map(|mode| {
            let (w, h) = mode.split_whitespace().next()?.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .collect();
    sizes.sort_by_key(|&(w, h)| std::cmp::Reverse((u64::from(w) * u64::from(h), w)));
    sizes.dedup();
    sizes
}

/// What to ask a camera to send. `None` leaves it to the camera.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Ask {
    /// Pictures a second.
    pub fps: Option<u32>,
    /// Width and height, pixels.
    pub size: Option<(u32, u32)>,
    /// JPEG quality, 1 (small and blurry) to 100. Its name in the address is
    /// `compression`, though higher is better.
    pub quality: Option<u32>,
}

/// Where a stream is: an `http://` address in parts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Address {
    /// The computer's name or IP address (an IPv6 one without its brackets).
    pub host: String,
    /// Its port: 80 if the address has none.
    pub port: u16,
    /// The rest, from the `/`.
    pub path: String,
}

impl Address {
    /// The parts of `address`, or `None` if it isn't an `http://` one.
    ///
    /// ```
    /// use raptaboard::types::camera::Address;
    /// let a = Address::parse("http://10.32.0.2:1181/?action=stream").unwrap();
    /// assert_eq!((a.host.as_str(), a.port, a.path.as_str()), ("10.32.0.2", 1181, "/?action=stream"));
    /// assert_eq!(Address::parse("http://camera.local").unwrap().port, 80);
    /// assert_eq!(Address::parse("http://[fe80::1]:1181/").unwrap().host, "fe80::1");
    /// assert!(Address::parse("https://camera.local/").is_none());
    /// ```
    pub fn parse(address: &str) -> Option<Address> {
        // A line break would end the request it's sent in.
        if address.chars().any(|c| c.is_control() || c == ' ') {
            return None;
        }
        let rest = address.strip_prefix("http://")?;
        let split = rest.find(['/', '?']).unwrap_or(rest.len());
        let (place, path) = rest.split_at(split);
        let (host, port) = match place.strip_prefix('[') {
            Some(v6) => {
                let (host, after) = v6.split_once(']')?;
                (host, after.strip_prefix(':'))
            }
            None => match place.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (place, None),
            },
        };
        if host.is_empty() {
            return None;
        }
        Some(Address {
            host: host.to_owned(),
            port: port.map_or(Some(80), |p| p.parse().ok())?,
            path: if path.starts_with('/') {
                path.to_owned()
            } else {
                format!("/{path}")
            },
        })
    }

    /// Whether the host means "the computer reading this" (`127.0.0.1`,
    /// `localhost`, `0.0.0.0`), not one that can be found from another. A
    /// camera server can list such addresses; PhotonVision does.
    ///
    /// ```
    /// use raptaboard::types::camera::Address;
    /// let here = |a| Address::parse(a).unwrap().is_this_computer();
    /// assert!(here("http://0.0.0.0:1182/") && here("http://localhost:1181/"));
    /// assert!(!here("http://10.32.0.11:1182/"));
    /// ```
    pub fn is_this_computer(&self) -> bool {
        is_this_computer(&self.host)
    }

    /// This address asking for `ask`: each part set replaces the address's
    /// own.
    ///
    /// ```
    /// use raptaboard::types::camera::{Address, Ask};
    /// let a = Address::parse("http://10.32.0.2:1181/?action=stream&fps=30").unwrap();
    /// let ask = Ask { fps: Some(10), size: Some((320, 240)), quality: None };
    /// assert_eq!(a.asking(ask).path, "/?action=stream&fps=10&resolution=320x240");
    /// ```
    pub fn asking(&self, ask: Ask) -> Address {
        let (path, query) = self.path.split_once('?').unwrap_or((&self.path, ""));
        let wanted = [
            ("fps", ask.fps.map(|n| n.to_string())),
            ("resolution", ask.size.map(|(w, h)| format!("{w}x{h}"))),
            ("compression", ask.quality.map(|n| n.to_string())),
        ];
        let mut parts: Vec<String> = query
            .split('&')
            .filter(|part| {
                let key = part.split('=').next().unwrap_or_default();
                !part.is_empty() && !wanted.iter().any(|(k, v)| *k == key && v.is_some())
            })
            .map(str::to_owned)
            .collect();
        parts.extend(
            wanted
                .into_iter()
                .filter_map(|(key, value)| Some(format!("{key}={}", value?))),
        );
        let path = if parts.is_empty() {
            path.to_owned()
        } else {
            format!("{path}?{}", parts.join("&"))
        };
        Address {
            path,
            ..self.clone()
        }
    }
}

/// Whether `host` means the computer reading it
/// ([`Address::is_this_computer`]).
///
/// ```
/// use raptaboard::types::camera::is_this_computer;
/// assert!(is_this_computer("127.0.0.1") && !is_this_computer("10.32.0.2"));
/// ```
pub fn is_this_computer(host: &str) -> bool {
    match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback() || ip.is_unspecified(),
        Err(_) => host.eq_ignore_ascii_case("localhost"),
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn odd_addresses_are_read_or_refused() {
        let path = |a: &str| Address::parse(a).map(|a| (a.host, a.port, a.path));
        assert_eq!(
            path("http://cam?action=stream"),
            Some(("cam".into(), 80, "/?action=stream".into()))
        );
        assert_eq!(path("http://:1181/"), None);
        assert_eq!(path("http://cam:port/"), None);
        assert_eq!(path("http://cam:99999/"), None);
        assert_eq!(path("http://cam/a\r\nX: y"), None);
        assert_eq!(path("rtsp://cam/"), None);
    }

    #[test]
    fn asking_for_nothing_changes_nothing() {
        for address in ["http://cam:1181/?action=stream", "http://cam/stream.mjpg"] {
            let address = Address::parse(address).unwrap();
            assert_eq!(address.asking(Ask::default()), address);
        }
        let plain = Address::parse("http://cam/stream.mjpg").unwrap();
        let quality = Ask {
            quality: Some(30),
            ..Ask::default()
        };
        assert_eq!(plain.asking(quality).path, "/stream.mjpg?compression=30");
    }

    #[test]
    fn only_tables_under_the_camera_server_are_cameras() {
        let names = ["/CameraPublisher/streams", "/CameraPublishers/a/streams"];
        assert!(tables(names).is_empty());
        assert!(sizes(&["whatever".into(), "axb".into()]).is_empty());
    }
}
