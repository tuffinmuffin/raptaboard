//! What robot code can ask the dashboard to do: show a tab, and pop up a
//! notification. The topics and their formats are Elastic's, so robot code
//! using its library (`Elastic.selectTab`, `Elastic.sendNotification`) works
//! unchanged:
//!
//! - `/Elastic/SelectedTab` (string): a tab's name, or its number from 0.
//! - `/Elastic/RobotNotifications` (string): a [`Notification`] as JSON.
//!
//! The library sends repeats too, so asking for the same tab twice counts
//! twice: requests are told apart by when they were set, not by their text.
//!
//! Plain rules here, no egui; `ui/robot_requests.rs` carries them out.
//!
//! Written by Claude.

use std::time::Duration;

use nt4::{TopicValue, Value};
use raptaboard_layout::ElasticLayout;
use serde::{Deserialize, Serialize};

use crate::deck::model::DeckModel;
use crate::types::alerts::Level;

/// The topic robot code picks a tab with.
pub const SELECTED_TAB: &str = "/Elastic/SelectedTab";
/// The topic robot code sends notifications on.
pub const NOTIFICATIONS: &str = "/Elastic/RobotNotifications";
/// Both.
pub const TOPICS: [&str; 2] = [SELECTED_TAB, NOTIFICATIONS];

/// A notification already this old when the dashboard connects isn't shown:
/// it was for whoever was watching then.
pub const TOO_OLD: Duration = Duration::from_secs(3);

/// The layout file's key for [`Allowed`].
pub const LAYOUT_KEY: &str = "robot_code";

/// What robot code may do, as the layout file keeps it (raptaboard's own
/// object, which Elastic ignores). Each part is left out while it's on:
///
/// ```json
/// "robot_code": {"tabs": false, "notifications": false}
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Allowed {
    /// Whether it can switch tabs; on if not set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tabs: Option<bool>,
    /// Whether its notifications show; on if not set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notifications: Option<bool>,
}

impl Allowed {
    /// What `layout` says (everything on where it says nothing).
    ///
    /// ```
    /// use raptaboard::robot_requests::Allowed;
    /// let mut layout = raptaboard_layout::ElasticLayout::default();
    /// assert!(Allowed::of(&layout).tabs());
    /// let quiet = Allowed { notifications: Some(false), ..Allowed::default() };
    /// quiet.write_to(&mut layout);
    /// assert!(!Allowed::of(&layout).notifications());
    /// // Back to the defaults: nothing left in the file.
    /// Allowed::default().write_to(&mut layout);
    /// assert!(layout.extra.is_empty());
    /// ```
    pub fn of(layout: &ElasticLayout) -> Allowed {
        layout
            .extra
            .get(LAYOUT_KEY)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }

    /// Put this into `layout`, or take it out if it's all defaults.
    pub fn write_to(&self, layout: &mut ElasticLayout) {
        match serde_json::to_value(self) {
            Ok(v) if *self != Allowed::default() => {
                layout.extra.insert(LAYOUT_KEY.into(), v);
            }
            _ => {
                layout.extra.remove(LAYOUT_KEY);
            }
        }
    }

    /// Whether robot code can switch tabs.
    pub fn tabs(&self) -> bool {
        self.tabs.unwrap_or(true)
    }

    /// Whether robot code's notifications show.
    pub fn notifications(&self) -> bool {
        self.notifications.unwrap_or(true)
    }
}

/// The index in `layout.tabs` of the tab robot code asked for: by name (in
/// any mix of capitals if none matches exactly), or by number, counted from 0
/// without the Deck tabs, so adding one doesn't change what a number means.
/// `Err` holds what was asked for when no tab matches.
///
/// ```
/// use raptaboard::robot_requests::requested_tab;
/// use raptaboard_layout::{ElasticLayout, Tab};
/// let mut layout = ElasticLayout::default();
/// layout.tabs = vec![Tab::new_deck("Keys", "mk2"), Tab::new("Auto"), Tab::new("Teleop")];
/// assert_eq!(requested_tab("Teleop", &layout), Ok(2));
/// assert_eq!(requested_tab("auto", &layout), Ok(1));
/// assert_eq!(requested_tab("0", &layout), Ok(1));
/// assert_eq!(requested_tab("Climb", &layout), Err("Climb".into()));
/// ```
pub fn requested_tab(asked: &str, layout: &ElasticLayout) -> Result<usize, String> {
    let tabs = &layout.tabs;
    let name = asked.trim();
    let by_number = || {
        let n: usize = name.parse().ok()?;
        let normal = |i: &usize| DeckModel::of_tab(&tabs[*i]).is_none();
        (0..tabs.len()).filter(normal).nth(n)
    };
    (tabs.iter().position(|t| t.name == asked))
        .or_else(|| {
            tabs.iter()
                .position(|t| t.name.trim().eq_ignore_ascii_case(name))
        })
        .or_else(by_number)
        .ok_or_else(|| asked.to_owned())
}

/// A message from robot code, to show for a while.
#[derive(Debug, Clone, PartialEq)]
pub struct Notification {
    /// How serious it is, for its color and sign.
    pub level: Level,
    /// Its first line.
    pub title: String,
    /// The rest.
    pub description: String,
    /// How long it shows; `None` until it's closed.
    pub time: Option<Duration>,
    /// Its width, in points.
    pub width: f32,
    /// Its height, in points, if robot code set one.
    pub height: Option<f32>,
}

impl Notification {
    /// The notification in `json`, as Elastic's library writes it, or `None`
    /// if it isn't one. What's left out is as in Elastic: 3 seconds, 350 wide,
    /// as tall as its text. A time of 0 shows it until it's closed.
    ///
    /// ```
    /// use raptaboard::robot_requests::Notification;
    /// use raptaboard::types::alerts::Level;
    /// use std::time::Duration;
    /// let n = Notification::parse(
    ///     r#"{"level": "WARNING", "title": "Low battery", "description": "11.2 V", "displayTime": 5000}"#,
    /// ).unwrap();
    /// assert_eq!((n.level, n.title.as_str()), (Level::Warning, "Low battery"));
    /// assert_eq!(n.time, Some(Duration::from_secs(5)));
    /// assert_eq!(Notification::parse("hello"), None);
    /// ```
    pub fn parse(json: &str) -> Option<Notification> {
        let data: serde_json::Value = serde_json::from_str(json).ok()?;
        let text = |key| data.get(key).and_then(serde_json::Value::as_str);
        let number = |key| data.get(key).and_then(serde_json::Value::as_f64);
        let (title, description) = (text("title"), text("description"));
        title.or(description)?;
        let ms = number("displayTime").unwrap_or(3000.0);
        Some(Notification {
            level: match text("level") {
                Some("ERROR") => Level::Error,
                Some("WARNING") => Level::Warning,
                _ => Level::Info,
            },
            title: title.unwrap_or_default().to_owned(),
            description: description.unwrap_or_default().to_owned(),
            // A day at most: a longer time may be more than can be counted.
            time: (ms > 0.0).then(|| Duration::from_secs_f64(ms.min(86_400_000.0) / 1000.0)),
            width: number("width").filter(|w| *w > 0.0).unwrap_or(350.0) as f32,
            height: number("height").filter(|h| *h > 0.0).map(|h| h as f32),
        })
    }
}

/// Something robot code asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Show the tab with this name or number.
    Tab(String),
    /// Show this notification.
    Notify(Notification),
    /// A notification that couldn't be read.
    Unreadable,
}

/// Turns the topics' values into requests, each once.
#[derive(Debug, Default)]
pub struct Requests {
    /// When the last tab and the last notification were set, in the server's
    /// time: a server sends the last value again after a lost connection.
    last_tab: Option<i64>,
    last_note: Option<i64>,
    /// A notification has come in on this connection.
    heard: bool,
}

impl Requests {
    /// The requests in `values` (topic and value, oldest first) that are new.
    /// `now_us` is this client's clock, as the values' `local_time_us` is.
    pub fn read<'a>(
        &mut self,
        connected: bool,
        values: impl IntoIterator<Item = (&'a str, &'a TopicValue)>,
        now_us: i64,
    ) -> Vec<Request> {
        let mut requests = Vec::new();
        for (topic, value) in values {
            let Value::String(text) = &value.value else {
                continue;
            };
            let at = Some(value.server_time_us);
            if topic == SELECTED_TAB {
                if self.last_tab != at && !text.trim().is_empty() {
                    requests.push(Request::Tab(text.clone()));
                }
                self.last_tab = at;
            } else if topic == NOTIFICATIONS {
                let age_us = now_us.saturating_sub(value.local_time_us);
                let old = !self.heard && i128::from(age_us) > TOO_OLD.as_micros() as i128;
                if self.last_note != at && !old && !text.is_empty() {
                    requests.push(
                        Notification::parse(text).map_or(Request::Unreadable, Request::Notify),
                    );
                }
                self.last_note = at;
                self.heard = true;
            }
        }
        if !connected {
            self.heard = false;
        }
        requests
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use raptaboard_layout::Tab;

    fn value(text: &str, at_us: i64) -> TopicValue {
        TopicValue {
            value: Value::String(text.into()),
            server_time_us: at_us,
            local_time_us: at_us,
        }
    }

    const NOTE: &str = r#"{"level":"INFO","title":"Hi","description":"there"}"#;

    #[test]
    fn a_tab_named_like_a_number_wins_and_numbers_skip_deck_tabs() {
        let layout = ElasticLayout {
            tabs: vec![
                Tab::new_deck("Keys", "mk2"),
                Tab::new("A"),
                Tab::new("a"),
                Tab::new("1"),
            ],
            ..Default::default()
        };
        assert_eq!(requested_tab("1", &layout), Ok(3));
        assert_eq!(requested_tab("0", &layout), Ok(1));
        assert_eq!(requested_tab("a", &layout), Ok(2), "exactly, if it can");
        assert_eq!(requested_tab("Keys", &layout), Ok(0), "a Deck tab, by name");
        assert_eq!(requested_tab("3", &layout), Err("3".into()));
        assert_eq!(requested_tab("-1", &layout), Err("-1".into()));
    }

    #[test]
    fn the_same_tab_asked_for_again_counts_but_a_value_sent_again_doesnt() {
        let mut requests = Requests::default();
        let (first, again) = (value("Auto", 5), value("Auto", 9));
        let both = [(SELECTED_TAB, &first), (SELECTED_TAB, &again)];
        assert_eq!(requests.read(true, both, 10).len(), 2);
        // The connection drops, and the server sends its last value again.
        assert!(requests.read(false, [], 11).is_empty());
        assert!(requests.read(true, [(SELECTED_TAB, &again)], 12).is_empty());
        // Robot code restarts: its clock too.
        let new = value("Auto", 2);
        let asked = requests.read(true, [(SELECTED_TAB, &new)], 13);
        assert_eq!(asked, [Request::Tab("Auto".into())]);
    }

    #[test]
    fn an_old_notification_is_skipped_only_when_connecting() {
        let (old, new) = (value(NOTE, 1), value(NOTE, 2));
        let late = 10_000_000;
        let mut requests = Requests::default();
        assert!(
            requests
                .read(true, [(NOTIFICATIONS, &old)], late)
                .is_empty()
        );
        // Held up on the way, but sent while we were here.
        assert_eq!(requests.read(true, [(NOTIFICATIONS, &new)], late).len(), 1);
        // One just sent shows on a new connection.
        let mut requests = Requests::default();
        assert_eq!(
            requests
                .read(true, [(NOTIFICATIONS, &old)], 2_000_000)
                .len(),
            1
        );
    }

    #[test]
    fn a_notification_fills_in_what_it_doesnt_say() {
        let n = Notification::parse(NOTE).unwrap();
        assert_eq!((n.time, n.width, n.height), (Some(TOO_OLD), 350.0, None));
        let odd = r#"{"level":"LOUD","title":"T","description":"D","displayTime":0,"width":-5,"height":-1}"#;
        let n = Notification::parse(odd).unwrap();
        assert_eq!((n.level, n.time), (Level::Info, None));
        assert_eq!((n.width, n.height), (350.0, None));
        let endless = r#"{"title":"T","displayTime":1e300}"#;
        assert!(Notification::parse(endless).unwrap().time.is_some());
        assert_eq!(Notification::parse(r#"{"level":"INFO"}"#), None);
        assert_eq!(Notification::parse("5"), None);
        let mut requests = Requests::default();
        let bad = value("not json", 1);
        assert_eq!(
            requests.read(true, [(NOTIFICATIONS, &bad)], 2),
            [Request::Unreadable]
        );
    }
}
