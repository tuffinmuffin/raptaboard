//! The live NetworkTables connection, using the [`nt4`] crate.
//!
//! egui draws on the main thread and never waits, while the NT client runs on
//! tokio. [`NtConnection`] owns a small tokio runtime for the client and gives
//! the UI plain, non-blocking calls: point it at a host with
//! [`NtConnection::set_target`] each frame and read [`NtConnection::status`].
//!
//! Widgets that change values call [`NtConnection::write`]. As in Elastic,
//! only topics the server has announced can be written, with the topic's
//! own type (see [`convert`]); struct topics can't be written.
//!
//! WPILib 2027's alerts aren't on robot code's server but on SystemCore's
//! own, on port 6810 ([`SYSTEMCORE_PORT`]). So a second, read-only client
//! connects to the same host there and asks only for `/Netcomm/Alerts/`;
//! [`NtConnection::topics`] lists its topics with robot code's, so the tree,
//! widgets and the alert history see them as any other (see
//! [`crate::types::alerts`]).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use nt4::proto::structs::StructDatabase;

pub use crate::types::alerts::SYSTEMCORE_PORT;
use crate::types::alerts::{ALERTS_TYPE, SYSTEMCORE_ROOT};
use crate::types::tunables;
use nt4::{
    Client, ClientConfig, Event, Events, GenericPublisher, NtType, Properties, SubscriptionHandle,
    SubscriptionOptions, Topic, TopicValue, Value,
};

/// Client name sent to the server, so the server lists us as `/nt/raptaboard`.
pub const CLIENT_NAME: &str = "raptaboard";

/// Where publishers put struct schemas: `/.schema/struct:Pose2d` holds
/// the text `Translation2d translation;Rotation2d rotation`.
pub const SCHEMA_PREFIX: &str = "/.schema/";

/// Where the connection is, for the settings bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    /// No address to connect to yet (for example, waiting for the Driver Station).
    NoTarget,
    /// Trying to reach the server at this address; the client retries on its own.
    Connecting { host: String, port: u16 },
    /// Connected, with how many topics the server has announced so far.
    Connected {
        host: String,
        port: u16,
        topics: usize,
    },
}

/// One value subscription and what it was made for, so it is only redone
/// when the topic list or period changes.
#[derive(Default)]
struct Watch {
    names: Vec<String>,
    period_s: Option<f64>,
    /// Every change, not only the newest per period.
    all: bool,
    handle: Option<SubscriptionHandle>,
}

impl Watch {
    fn set(&mut self, client: &Client, names: Vec<String>, period_s: Option<f64>) {
        self.set_with(client, names, period_s, false);
    }

    fn set_with(
        &mut self,
        client: &Client,
        mut names: Vec<String>,
        period_s: Option<f64>,
        all: bool,
    ) {
        names.sort();
        names.dedup();
        if self.names == names && self.period_s == period_s && self.all == all {
            return;
        }
        // Drop the old subscription first; the new one replaces it.
        self.handle = None;
        if !names.is_empty() {
            self.handle = Some(client.subscribe_multiple(
                names.clone(),
                SubscriptionOptions {
                    periodic: period_s,
                    all,
                    ..Default::default()
                },
            ));
        }
        self.names = names;
        self.period_s = period_s;
        self.all = all;
    }
}

/// The read-only client to SystemCore's own server, for its alerts.
struct SystemCore {
    client: Client,
    // Keeps `/Netcomm/Alerts/` and its values coming.
    _alerts: SubscriptionHandle,
}

impl SystemCore {
    /// Connect to SystemCore's server at `host` and `port`, asking for every
    /// alert and its values (a few topics, so always).
    fn start(host: &str, port: u16) -> SystemCore {
        let mut config = ClientConfig::server(CLIENT_NAME, host, port);
        config.connect_timeout = Duration::from_secs(2);
        config.reconnect_delay = Duration::from_millis(500);
        let client = Client::start(config);
        let alerts = client.subscribe_multiple(
            vec![format!("{SYSTEMCORE_ROOT}/")],
            SubscriptionOptions {
                prefix: true,
                ..Default::default()
            },
        );
        SystemCore {
            client,
            _alerts: alerts,
        }
    }
}

/// A running client and the address it was started for.
struct Running {
    host: String,
    port: u16,
    client: Client,
    // Keeps the "announce every topic" subscription open; dropping it unsubscribes.
    _all_topics: SubscriptionHandle,
    // Values for the topics the tree shows right now.
    tree_values: Watch,
    // Values for the widgets on the open tab: one subscription per update
    // period, keyed by the period's bits.
    widget_values: HashMap<u64, Watch>,
    // Keeps the `/.schema/` values coming; struct topics need them to decode.
    _schemas: SubscriptionHandle,
    // Struct schemas from this server, and the bytes each was added from.
    structs: StructDatabase,
    schema_bytes: HashMap<String, Vec<u8>>,
    // Each topic's `unit` property, by full name.
    units: HashMap<String, String>,
    // Every value the client receives, as it arrives, for recording graphs.
    events: Events,
    // Every change of the topics graphs record, not only the newest.
    traced_values: Watch,
    // The topics whose values `take_traced` returns.
    traced: HashSet<String>,
    // Their values, and robot code's requests, until they're taken.
    traced_arrived: Vec<(Arc<str>, TopicValue)>,
    requests_arrived: Vec<(Arc<str>, TopicValue)>,
    // Keeps robot code's requests coming, every one.
    _requests: SubscriptionHandle,
    // Topics this dashboard has written, each published once with the
    // type it was published with, and kept until the client restarts.
    publishers: HashMap<String, (NtType, GenericPublisher)>,
    // Plays the robot state sounds as values arrive; ends with the client.
    _state_sounds: crate::state_sounds::Task,
    // SystemCore's alerts, if they're asked for (see `systemcore_port`).
    systemcore: Option<SystemCore>,
}

/// Why a value couldn't be written, said so the user knows what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// Not connected to a server.
    NotConnected,
    /// The server hasn't announced the topic, so its type isn't known.
    NotPublished(String),
    /// Robot code marked the topic read-only (a tunable that isn't mutable).
    ReadOnly(String),
    /// Struct topics (and their fields) can't be written from a dashboard.
    Struct(String),
    /// The value can't be turned into the topic's type.
    WrongType {
        /// The topic's name.
        topic: String,
        /// The topic's type, such as `boolean`.
        topic_type: String,
        /// What was written, such as `text "abc"`.
        value: String,
    },
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::NotConnected => write!(f, "Can't send: not connected to the robot"),
            WriteError::NotPublished(topic) => {
                write!(f, "Can't send to {topic}: the robot hasn't published it")
            }
            WriteError::ReadOnly(topic) => {
                write!(f, "Can't send to {topic}: robot code made it read-only")
            }
            WriteError::Struct(topic) => {
                write!(f, "Can't send to {topic}: struct values can't be changed")
            }
            WriteError::WrongType {
                topic,
                topic_type,
                value,
            } => write!(f, "Can't send {value} to {topic}: it's a {topic_type}"),
        }
    }
}

/// `value` as a value of NT type `to`, for writing to a topic of that type,
/// or `None` if it can't be one: numbers become any number type (whole
/// numbers are rounded), and text is read as the type (`"true"`, `"2.5"`).
/// Of the arrays, only an `int[]` is sent, to an `int[]` topic.
///
/// ```
/// use nt4::{NtType, Value};
/// use raptaboard::nt::convert;
/// assert_eq!(convert(Value::Double(2.6), &NtType::Int), Some(Value::Int(3)));
/// assert_eq!(convert(Value::String("0.5".into()), &NtType::Double), Some(Value::Double(0.5)));
/// assert_eq!(convert(Value::Boolean(true), &NtType::Double), None);
/// assert_eq!(convert(Value::IntArray(vec![4]), &NtType::IntArray), Some(Value::IntArray(vec![4])));
/// ```
pub fn convert(value: Value, to: &NtType) -> Option<Value> {
    let number = |v: &Value| match v {
        Value::Double(n) => Some(*n),
        Value::Float(n) => Some(f64::from(*n)),
        Value::Int(n) => Some(*n as f64),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    };
    match to {
        NtType::Boolean => match value {
            Value::Boolean(b) => Some(Value::Boolean(b)),
            Value::String(text) => match text.trim().to_lowercase().as_str() {
                "true" => Some(Value::Boolean(true)),
                "false" => Some(Value::Boolean(false)),
                _ => None,
            },
            _ => None,
        },
        NtType::Double => number(&value).map(Value::Double),
        NtType::Float => number(&value).map(|n| Value::Float(n as f32)),
        NtType::Int => number(&value)
            .filter(|n| n.is_finite())
            .map(|n| Value::Int(n.round() as i64)),
        NtType::String | NtType::Json => match value {
            Value::String(text) => Some(Value::String(text)),
            _ => None,
        },
        // Only as it is (the ids a scheduler's `Cancel` takes).
        NtType::IntArray => match value {
            Value::IntArray(ids) => Some(Value::IntArray(ids)),
            _ => None,
        },
        _ => None,
    }
}

/// How a value is named in a [`WriteError`], such as `text "abc"`.
fn describe(value: &Value) -> String {
    match value {
        Value::Boolean(b) => b.to_string(),
        Value::Double(n) => n.to_string(),
        Value::Float(n) => n.to_string(),
        Value::Int(n) => n.to_string(),
        Value::String(text) => format!("\"{text}\""),
        _ => "that value".to_owned(),
    }
}

/// The dashboard's NT connection: a tokio runtime plus at most one client.
///
/// ```no_run
/// use raptaboard::nt::{ConnectionStatus, NtConnection};
/// let mut nt = NtConnection::new().expect("tokio runtime");
/// nt.set_target(Some("127.0.0.1"), 5810);
/// // Later, once per frame:
/// if let ConnectionStatus::Connected { topics, .. } = nt.status() {
///     println!("{topics} topics");
/// }
/// ```
pub struct NtConnection {
    // Dropped after `running`, so the client stops inside a live runtime.
    running: Option<Running>,
    runtime: tokio::runtime::Runtime,
    // What the robot state sound task plays, kept across clients.
    state_sounds: crate::state_sounds::Shared,
    // The port SystemCore's alerts are read from, or `None` for no second
    // connection.
    systemcore_port: Option<u16>,
}

impl NtConnection {
    /// Start the tokio runtime the client runs on (one worker thread).
    pub fn new() -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("raptaboard-nt")
            .enable_all()
            .build()?;
        Ok(NtConnection {
            running: None,
            runtime,
            state_sounds: Default::default(),
            systemcore_port: Some(SYSTEMCORE_PORT),
        })
    }

    /// Where SystemCore's alerts are read from: `Some(port)` on the same
    /// host as robot code (6810, [`SYSTEMCORE_PORT`], unless changed), or
    /// `None` for no second connection (tests that serve no alerts, so the
    /// computer's own sim doesn't leak into them). Cheap to call every frame.
    pub fn set_systemcore_port(&mut self, port: Option<u16>) {
        if self.systemcore_port == port {
            return;
        }
        self.systemcore_port = port;
        if let Some(r) = &mut self.running {
            let _guard = self.runtime.enter();
            r.systemcore = Self::systemcore_for(&r.host, r.port, port);
        }
    }

    /// The SystemCore client for robot code at `host` and `port`: none if
    /// it's turned off, or robot code's port is SystemCore's (connected
    /// there already). Call inside the runtime.
    fn systemcore_for(host: &str, port: u16, systemcore: Option<u16>) -> Option<SystemCore> {
        systemcore
            .filter(|&p| p != port)
            .map(|p| SystemCore::start(host, p))
    }

    /// Whether the SystemCore alerts connection is up: `None` when there's
    /// none (no target, turned off), else `Some(connected)`. On a robot
    /// without SystemCore (a 2026 robot, a sim without a stand-in) it stays
    /// `Some(false)`, which is normal.
    pub fn systemcore_connected(&self) -> Option<bool> {
        let sc = self.running.as_ref()?.systemcore.as_ref()?;
        Some(sc.client.is_connected())
    }

    /// Connect to `host` on `port`, or disconnect when `host` is `None` or blank.
    ///
    /// Cheap to call every frame: the client only restarts when the address
    /// changes. While the server is unreachable the client keeps retrying.
    pub fn set_target(&mut self, host: Option<&str>, port: u16) {
        let host = host.map(str::trim).filter(|h| !h.is_empty());
        let same = match (&self.running, host) {
            (Some(r), Some(h)) => r.host == h && r.port == port,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        // Stop the old client before starting the new one.
        self.running = None;
        if let Some(host) = host {
            let _guard = self.runtime.enter();
            let mut config = ClientConfig::server(CLIENT_NAME, host, port);
            config.connect_timeout = Duration::from_secs(2);
            config.reconnect_delay = Duration::from_millis(500);
            let client = Client::start(config);
            // Ask for every topic's announcement (names and types, no values)
            // so the topic count and, later, the NT tree can list them.
            let all_topics = client.subscribe_multiple(
                vec![String::new()],
                SubscriptionOptions {
                    prefix: true,
                    topics_only: true,
                    ..Default::default()
                },
            );
            // Struct schemas are small and needed to show any struct value.
            let schemas = client.subscribe_multiple(
                vec![SCHEMA_PREFIX.into()],
                SubscriptionOptions {
                    prefix: true,
                    ..Default::default()
                },
            );
            // Every request, not only the newest: robot code may send two
            // notifications at once.
            let requests = client.subscribe_multiple(
                crate::robot_requests::TOPICS.map(String::from).to_vec(),
                SubscriptionOptions {
                    all: true,
                    ..Default::default()
                },
            );
            // Every value as it arrives; taken from before any subscription
            // can deliver one.
            let events = client.events();
            let state_sounds =
                crate::state_sounds::spawn(client.clone(), self.state_sounds.clone());
            let systemcore = Self::systemcore_for(host, port, self.systemcore_port);
            self.running = Some(Running {
                host: host.to_owned(),
                port,
                client,
                _all_topics: all_topics,
                tree_values: Watch::default(),
                widget_values: HashMap::new(),
                _schemas: schemas,
                structs: StructDatabase::new(),
                schema_bytes: HashMap::new(),
                units: HashMap::new(),
                events,
                traced_values: Watch::default(),
                traced: HashSet::new(),
                traced_arrived: Vec::new(),
                requests_arrived: Vec::new(),
                _requests: requests,
                publishers: HashMap::new(),
                _state_sounds: state_sounds,
                systemcore,
            });
        }
    }

    /// What the robot state sounds play, and on which player: the first
    /// Driver Station widget's [`Plan`](crate::state_sounds::Plan), or `None` for
    /// no sounds. Cheap to call every frame. The sounds play on the
    /// NetworkTables thread as values arrive, so they don't wait for the
    /// window to draw; the last plan given stays in use meanwhile.
    pub fn set_state_sounds(
        &mut self,
        plan: Option<(crate::state_sounds::Plan, crate::sound::SoundPlayer)>,
    ) {
        let Ok(mut shared) = self.state_sounds.lock() else {
            return;
        };
        let same = match (&*shared, &plan) {
            (None, None) => true,
            (Some((a, pa)), Some((b, pb))) => a == b && pa.same_as(pb),
            _ => false,
        };
        if !same {
            *shared = plan;
        }
    }

    /// Where the connection is right now. Never blocks.
    pub fn status(&self) -> ConnectionStatus {
        let Some(r) = &self.running else {
            return ConnectionStatus::NoTarget;
        };
        let (host, port) = (r.host.clone(), r.port);
        if r.client.is_connected() {
            ConnectionStatus::Connected {
                host,
                port,
                topics: r.client.topics().len(),
            }
        } else {
            ConnectionStatus::Connecting { host, port }
        }
    }

    /// Every topic the server has announced, with its newest value if one
    /// has arrived. Empty with no target or before the first connection.
    ///
    /// SystemCore's alerts come too, from the second connection: its
    /// `/Netcomm/Alerts/` topics with their values, and a `.type` of
    /// `"Alerts"` for each group (`/Netcomm/Alerts/CTRE`), made here (id -1;
    /// SystemCore doesn't publish them), so they're alert tables. Cameras'
    /// tables have no `.type` either, and get `"Camera Stream"` the same way
    /// ([`crate::types::camera`]).
    pub fn topics(&self) -> Vec<Topic> {
        let Some(r) = &self.running else {
            return Vec::new();
        };
        let mut topics = r.client.topics();
        let made = |table: String, ty: &str| Topic {
            name: format!("{table}/.type").into(),
            id: -1,
            ty: NtType::String,
            properties: Properties::new(),
            value: Some(TopicValue {
                value: Value::String(ty.to_owned()),
                server_time_us: 0,
                local_time_us: 0,
            }),
        };
        let cameras = crate::types::camera::tables(topics.iter().map(|t| &*t.name));
        topics.extend(
            cameras
                .into_iter()
                .map(|table| made(table, crate::types::camera::TYPE)),
        );
        if let Some(sc) = &r.systemcore {
            let alerts = sc.client.topics();
            let tables = crate::types::alerts::systemcore_tables(alerts.iter().map(|t| &*t.name));
            topics.extend(tables.into_iter().map(|table| made(table, ALERTS_TYPE)));
            topics.extend(alerts);
        }
        topics
    }

    /// Ask the server for the values of exactly these topics (full names),
    /// replacing the tree's previous request. Cheap to call every frame: it
    /// only resubscribes when the list changes. An empty list stops them.
    ///
    /// The tree uses this so only topics in open folders use bandwidth.
    pub fn watch_values(&mut self, names: Vec<String>) {
        let Some(r) = &mut self.running else { return };
        r.tree_values.set(&r.client, names, None);
    }

    /// Like [`watch_values`](Self::watch_values), for the widgets on the open
    /// tab. Each group is an update period in seconds (Elastic's default is
    /// 0.06) and the topics wanted that often; each period gets its own
    /// subscription, so a slow widget doesn't use bandwidth at a fast one's
    /// rate. A topic in two groups comes at the faster one. Kept apart from
    /// the tree's request so opening a folder doesn't slow a widget down.
    pub fn watch_widget_values(&mut self, groups: Vec<(f64, Vec<String>)>) {
        let Some(r) = &mut self.running else { return };
        let mut wanted = HashMap::new();
        for (period_s, names) in groups {
            wanted
                .entry(period_s.to_bits())
                .or_insert_with(Vec::new)
                .extend(names);
        }
        r.widget_values
            .retain(|period, _| wanted.contains_key(period));
        for (period, names) in wanted {
            r.widget_values.entry(period).or_default().set(
                &r.client,
                names,
                Some(f64::from_bits(period)),
            );
        }
    }

    /// Record every value of these topics (full names), at up to one every
    /// `period_s` seconds, for graphs: each change is sent, not only the
    /// newest, and [`take_traced`](Self::take_traced) returns them all.
    /// Cheap to call every frame. An empty list stops it.
    pub fn trace(&mut self, names: Vec<String>, period_s: f64) {
        let Some(r) = &mut self.running else { return };
        r.traced = names.iter().cloned().collect();
        r.traced_values
            .set_with(&r.client, names, Some(period_s), true);
    }

    /// Every value of the [`trace`](Self::trace)d topics received since the
    /// last call, oldest first, with its topic name. Call once a frame:
    /// other values are thrown away here, so nothing piles up.
    pub fn take_traced(&mut self) -> Vec<(Arc<str>, TopicValue)> {
        self.sort_arrived();
        let running = self.running.as_mut();
        running.map_or_else(Vec::new, |r| std::mem::take(&mut r.traced_arrived))
    }

    /// Every value of [`robot_requests::TOPICS`](crate::robot_requests::TOPICS)
    /// received since the last call, oldest first, with its topic name.
    pub fn take_requests(&mut self) -> Vec<(Arc<str>, TopicValue)> {
        self.sort_arrived();
        let running = self.running.as_mut();
        running.map_or_else(Vec::new, |r| std::mem::take(&mut r.requests_arrived))
    }

    /// Put the values that came in where they'll be taken from.
    fn sort_arrived(&mut self) {
        let Some(r) = &mut self.running else { return };
        while let Some(event) = r.events.try_recv() {
            let Event::Value { name, value, .. } = event else {
                continue;
            };
            if crate::robot_requests::TOPICS.contains(&&*name) {
                // A tab's own window never takes them.
                if r.requests_arrived.len() < 100 {
                    r.requests_arrived.push((name, value));
                }
            } else if r.traced.contains(&*name) {
                r.traced_arrived.push((name, value));
            }
        }
    }

    /// Add any struct schemas in `topics` that are new or changed, so struct
    /// values can be decoded with [`structs`](Self::structs). Pass the list
    /// from [`topics`](Self::topics); cheap when nothing changed.
    pub fn update_structs(&mut self, topics: &[Topic]) {
        let Some(r) = &mut self.running else { return };
        for topic in topics {
            let Some(name) = topic
                .name
                .strip_prefix(SCHEMA_PREFIX)
                .and_then(|n| n.strip_prefix("struct:"))
            else {
                continue;
            };
            let Some(Value::Raw(bytes)) = topic.value.as_ref().map(|v| &v.value) else {
                continue;
            };
            if r.schema_bytes.get(name) == Some(bytes) {
                continue;
            }
            // A schema that doesn't parse is skipped; its topics show as bytes.
            let text = String::from_utf8_lossy(bytes);
            let _ = r.structs.add(name, &text);
            r.schema_bytes.insert(name.to_owned(), bytes.clone());
        }
    }

    /// Note each topic's unit (its `unit` property) from `topics`, for
    /// [`units`](Self::units). Pass the list from [`topics`](Self::topics).
    pub fn update_units(&mut self, topics: &[Topic]) {
        let Some(r) = &mut self.running else { return };
        r.units.clear();
        r.units.extend(topics.iter().filter_map(|t| {
            let unit = crate::types::units::from_properties(&t.properties)?;
            Some((t.name.to_string(), unit.to_owned()))
        }));
    }

    /// Each topic's unit, by full name: those that give one.
    pub fn units(&self) -> Option<&HashMap<String, String>> {
        self.running.as_ref().map(|r| &r.units)
    }

    /// Struct schemas received from this server so far.
    pub fn structs(&self) -> Option<&StructDatabase> {
        self.running.as_ref().map(|r| &r.structs)
    }

    /// Send `value` to topic `name` (full name), as a widget does when it's
    /// changed. The topic must be announced by the server; the value is
    /// turned into the topic's type with [`convert`]. The first write to a
    /// topic publishes it, without changing its properties, and it stays
    /// published until the connection restarts. Never blocks.
    pub fn write(&mut self, name: &str, value: Value) -> Result<(), WriteError> {
        self.write_as(name, value, None, None)
    }

    /// Like [`write`](Self::write), but a topic nobody has published yet is
    /// published as `ty`, as a SendableChooser's `selected` is: robot code
    /// only reads it, so the dashboard publishes it (as Elastic does).
    pub fn write_or_publish(
        &mut self,
        name: &str,
        value: Value,
        ty: NtType,
    ) -> Result<(), WriteError> {
        self.write_as(name, value, Some(ty), None)
    }

    /// Like [`write_or_publish`](Self::write_or_publish), but stamped later
    /// than `after_us` (a value's time on this client's clock, nt4's
    /// `TopicValue::local_time_us`), for an answer to that value.
    /// NetworkTables keeps the newest value by timestamp, and this client
    /// stamps its writes with its estimate of the server's clock: a little
    /// behind on a busy computer, an answer sent straight after the value it
    /// answers could look older and be dropped by the server.
    pub fn answer(
        &mut self,
        name: &str,
        value: Value,
        ty: NtType,
        after_us: i64,
    ) -> Result<(), WriteError> {
        self.write_as(name, value, Some(ty), Some(after_us))
    }

    fn write_as(
        &mut self,
        name: &str,
        value: Value,
        if_new: Option<NtType>,
        after_us: Option<i64>,
    ) -> Result<(), WriteError> {
        let Some(running) = &mut self.running else {
            return Err(WriteError::NotConnected);
        };
        if !running.client.is_connected() {
            return Err(WriteError::NotConnected);
        }
        let mut topic = running.client.topic(name);
        if topic
            .as_ref()
            .is_some_and(|t| tunables::read_only(&t.properties))
        {
            return Err(WriteError::ReadOnly(name.to_owned()));
        }
        // A robust tunable listens beside its value, on a topic only
        // dashboards publish.
        let tune = topic
            .as_ref()
            .and_then(|t| Some((tunables::tune_topic(name, &t.properties)?, t.ty.clone())));
        let (name, if_new) = match &tune {
            Some((tune, ty)) => {
                topic = running.client.topic(tune);
                (tune.as_str(), Some(ty.clone()))
            }
            None => (name, if_new),
        };
        let ty = match (topic, if_new) {
            (Some(topic), _) => topic.ty,
            // Ours already (the server's announcement may still be coming).
            (None, Some(_)) if running.publishers.contains_key(name) => {
                running.publishers[name].0.clone()
            }
            (None, Some(ty)) => ty,
            (None, None) => return Err(WriteError::NotPublished(name.to_owned())),
        };
        if matches!(ty, NtType::Struct { .. }) || name.starts_with(SCHEMA_PREFIX) {
            return Err(WriteError::Struct(name.to_owned()));
        }
        let shown = describe(&value);
        let Some(value) = convert(value, &ty) else {
            return Err(WriteError::WrongType {
                topic: name.to_owned(),
                topic_type: ty.to_string(),
                value: shown,
            });
        };
        // Published again if the robot changed the topic's type.
        let stale = running
            .publishers
            .get(name)
            .is_some_and(|(published, _)| *published != ty);
        if stale || !running.publishers.contains_key(name) {
            running.publishers.remove(name);
            let publisher = running.client.publish_generic(
                name,
                ty.clone(),
                Properties::new(),
                // Every value goes, not only the newest each period: a quick
                // press and release (a Stream Deck key, a momentary button)
                // must reach the robot as two values.
                nt4::PublishOptions {
                    send_all: true,
                    ..Default::default()
                },
            );
            running
                .publishers
                .insert(name.to_owned(), (ty.clone(), publisher));
        }
        let (_, publisher) = &running.publishers[name];
        let now = running.client.now_us();
        let at = after_us.map_or(now, |t| now.max(t.saturating_add(1)));
        publisher
            .set_at(value, at)
            .map_err(|_| WriteError::NotConnected)?;
        // Send now, not at the next 0.1 s period: a person is waiting.
        running.client.flush();
        Ok(())
    }

    /// Stop publishing topic `name`. A topic still published when the server
    /// goes away is sent again, with its last value, as soon as one is back:
    /// this is for a value that must not be. The next write publishes it anew.
    pub fn unpublish(&mut self, name: &str) {
        if let Some(running) = &mut self.running {
            running.publishers.remove(name);
        }
    }

    /// Publish `bytes`, one `struct_name` struct (a `Pose2d`'s x, y and
    /// rotation), to `name`: a topic the dashboard owns, such as a Field's
    /// target. Unlike [`write`](Self::write), which never rewrites the
    /// robot's structs, this publishes struct topics, but only one nobody
    /// has published or that already holds this struct type. `schemas`
    /// (struct name, schema text, nested ones too) are published under
    /// `/.schema/` when the server doesn't have them, so other dashboards
    /// can decode it.
    pub fn publish_struct(
        &mut self,
        name: &str,
        struct_name: &str,
        bytes: Vec<u8>,
        schemas: &[(&str, &str)],
    ) -> Result<(), WriteError> {
        let Ok(ty) = format!("struct:{struct_name}").parse::<NtType>();
        let Some(running) = &mut self.running else {
            return Err(WriteError::NotConnected);
        };
        if !running.client.is_connected() {
            return Err(WriteError::NotConnected);
        }
        if let Some(topic) = running.client.topic(name)
            && topic.ty != ty
        {
            return Err(WriteError::WrongType {
                topic: name.to_owned(),
                topic_type: topic.ty.to_string(),
                value: format!("a {struct_name}"),
            });
        }
        for (schema_name, text) in schemas {
            let schema_topic = format!("{SCHEMA_PREFIX}struct:{schema_name}");
            if running.client.topic(&schema_topic).is_some()
                || running.publishers.contains_key(&schema_topic)
            {
                continue;
            }
            let Ok(schema_type) = "structschema".parse::<NtType>();
            let publisher = running.client.publish_generic(
                &schema_topic,
                schema_type.clone(),
                Properties::new(),
                Default::default(),
            );
            // Best effort: the target is still sent if a schema isn't.
            let _ = publisher.set(Value::Raw(text.as_bytes().to_vec()));
            running
                .publishers
                .insert(schema_topic, (schema_type, publisher));
        }
        if !running.publishers.contains_key(name) {
            let publisher = running.client.publish_generic(
                name,
                ty.clone(),
                Properties::new(),
                Default::default(),
            );
            running.publishers.insert(name.to_owned(), (ty, publisher));
        }
        let (_, publisher) = &running.publishers[name];
        publisher
            .set(Value::Raw(bytes))
            .map_err(|_| WriteError::NotConnected)
    }

    /// The running client, for subscribing widgets. `None` with no target.
    pub fn client(&self) -> Option<&Client> {
        self.running.as_ref().map(|r| &r.client)
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};
    use std::time::Instant;

    #[test]
    fn an_unpublished_value_is_not_sent_to_the_next_server() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let start = |port| {
            let config = nt4::ServerConfig {
                listen_address: IpAddr::V4(Ipv4Addr::LOCALHOST),
                port,
                persist_file: None,
            };
            runtime.block_on(nt4::Server::start(config))
        };
        let begun = Instant::now();
        let wait = || {
            assert!(begun.elapsed() < Duration::from_secs(10), "took too long");
            std::thread::sleep(Duration::from_millis(5));
        };
        let connected =
            |nt: &NtConnection| matches!(nt.status(), ConnectionStatus::Connected { .. });
        let server = start(0).unwrap();
        let port = server.local_addr().port();
        let mut nt = NtConnection::new().unwrap();
        nt.set_target(Some("127.0.0.1"), port);
        while !connected(&nt) {
            wait();
        }
        for name in ["/Test/old", "/Test/kept"] {
            nt.write_or_publish(name, Value::Boolean(true), NtType::Boolean)
                .unwrap();
        }
        drop(server);
        while connected(&nt) {
            wait();
        }
        nt.unpublish("/Test/old");
        let server = loop {
            // The port may take a moment to be free.
            match start(port) {
                Ok(server) => break server,
                Err(_) => wait(),
            }
        };
        let mut events = server.events();
        let _heard = ["/Test/old", "/Test/kept", "/Test/later"]
            .map(|name| server.subscribe::<bool>(name, Default::default()));
        while !connected(&nt) {
            wait();
        }
        // Once a later value is there, so is all that's sent on connecting.
        nt.write_or_publish("/Test/later", Value::Boolean(true), NtType::Boolean)
            .unwrap();
        let mut heard: Vec<String> = Vec::new();
        while heard.last().is_none_or(|name| name != "/Test/later") {
            match events.try_recv() {
                Some(nt4::ServerEvent::Value { name, .. }) => heard.push(name.to_string()),
                Some(_) => {}
                None => wait(),
            }
        }
        heard.retain(|name| name.starts_with("/Test/"));
        assert_eq!(heard, ["/Test/kept", "/Test/later"]);
    }

    #[test]
    fn tunables_are_written_where_robot_code_listens() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let server = runtime
            .block_on(nt4::Server::start(nt4::ServerConfig {
                listen_address: IpAddr::V4(Ipv4Addr::LOCALHOST),
                port: 0,
                persist_file: None,
            }))
            .unwrap();
        let publish = |name: &str, robust: bool, mutable: bool| {
            let publisher = server.publish::<f64>(name);
            publisher.set(1.0);
            let mut properties = Properties::new();
            properties.insert("robust".into(), robust.into());
            properties.insert("mutable".into(), mutable.into());
            server.set_properties(name, properties);
            publisher
        };
        let _topics = [
            publish("/Tunables/kP/value", true, true),
            publish("/Tunables/kD", false, true),
            publish("/Tunables/fixed", false, false),
        ];
        let _heard = ["/Tunables/kP/tune", "/Tunables/kP/value", "/Tunables/kD"]
            .map(|t| server.subscribe::<f64>(t, Default::default()));
        let mut events = server.events();

        let mut nt = NtConnection::new().unwrap();
        nt.set_target(Some("127.0.0.1"), server.local_addr().port());
        let start = Instant::now();
        let known = |nt: &NtConnection| {
            let named = |t: &Topic| t.name.starts_with("/Tunables/");
            let marked = |t: &Topic| t.properties.contains_key("mutable");
            nt.topics().iter().filter(|t| named(t) && marked(t)).count() == 3
        };
        while !known(&nt) {
            assert!(start.elapsed() < Duration::from_secs(10), "didn't connect");
            std::thread::sleep(Duration::from_millis(5));
        }
        let why = nt.write("/Tunables/fixed", Value::Double(2.0)).unwrap_err();
        assert_eq!(why, WriteError::ReadOnly("/Tunables/fixed".into()));
        assert!(why.to_string().contains("read-only"));
        // Twice: the first publishes `tune`. Text is read as a number, as
        // `value` is one.
        nt.write("/Tunables/kP/value", Value::Double(2.0)).unwrap();
        nt.write("/Tunables/kP/value", Value::String("3".into()))
            .unwrap();
        nt.write("/Tunables/kD", Value::Double(4.0)).unwrap();
        let mut heard = Vec::new();
        while heard.len() < 3 {
            assert!(start.elapsed() < Duration::from_secs(10), "{heard:?}");
            match events.try_recv() {
                Some(nt4::ServerEvent::Value {
                    name, value, local, ..
                }) if !local => heard.push((name.to_string(), value.value)),
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        let sent = [
            ("/Tunables/kP/tune", 2.0),
            ("/Tunables/kP/tune", 3.0),
            ("/Tunables/kD", 4.0),
        ];
        assert_eq!(heard, sent.map(|(t, v)| (t.to_owned(), Value::Double(v))));
    }

    #[test]
    fn quick_writes_all_reach_the_server_at_once() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let server = runtime
            .block_on(nt4::Server::start(nt4::ServerConfig {
                listen_address: IpAddr::V4(Ipv4Addr::LOCALHOST),
                port: 0,
                persist_file: None,
            }))
            .unwrap();
        let publisher = server.publish::<bool>("/Test/pressed");
        publisher.set(false);
        let _heard = server.subscribe::<bool>("/Test/pressed", Default::default());
        let mut events = server.events();

        let mut nt = NtConnection::new().unwrap();
        nt.set_target(Some("127.0.0.1"), server.local_addr().port());
        let start = Instant::now();
        while !matches!(nt.status(), ConnectionStatus::Connected { topics, .. } if topics > 0) {
            assert!(start.elapsed() < Duration::from_secs(5), "didn't connect");
            std::thread::sleep(Duration::from_millis(5));
        }

        // A quick press and release, twice: four values, none on a period.
        let start = Instant::now();
        for on in [true, false, true, false] {
            nt.write("/Test/pressed", Value::Boolean(on)).unwrap();
        }
        let mut heard = Vec::new();
        while heard.len() < 4 && start.elapsed() < Duration::from_secs(2) {
            match events.try_recv() {
                Some(nt4::ServerEvent::Value { value, local, .. }) if !local => {
                    heard.push(value.value)
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        let took = start.elapsed();
        assert_eq!(
            heard,
            [true, false, true, false].map(Value::Boolean),
            "every value, in order"
        );
        // Well under the 100 ms period values otherwise wait for (and loose
        // enough for a busy CI machine).
        assert!(took < Duration::from_millis(60), "took {took:?}");
    }
}
