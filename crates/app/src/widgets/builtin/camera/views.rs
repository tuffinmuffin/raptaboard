//! A Camera Stream's named views: what it can show, and which one it does.
//!
//! The widget's own camera and settings are its first view. More are in its
//! `views` list, each a name and what's different: another camera, an address
//! typed in, or nothing at all ("Off"), with its own rate, size, quality and
//! rotation under the widget's own keys. Robot code picks one by writing its
//! name to a string topic (`view_topic`), and a tap on the picture steps to
//! the next.
//!
//! ```json
//! "view_name": "Front", "view_topic": "/Robot/CameraView",
//! "views": [{"name": "Front low", "fps": 5},
//!           {"name": "Tags", "camera": "/CameraPublisher/Vision"},
//!           {"name": "Raw", "address": "http://10.32.0.11:1181/?action=stream"},
//!           {"name": "Off", "off": true}]
//! ```
//!
//! Plain rules here, no drawing.

use serde_json::{Map, Value as Json};

use crate::widgets::shared::props;

/// The views after the first, a list of objects.
pub const VIEWS: &str = "views";
/// The first view's name.
pub const VIEW_NAME: &str = "view_name";
/// The string topic robot code picks a view with.
pub const VIEW_TOPIC: &str = "view_topic";
/// In a view: its name.
pub const NAME: &str = "name";
/// In a view: its camera's table, if it isn't the widget's own.
pub const CAMERA: &str = "camera";
/// In a view: a stream's address, for a camera the server doesn't list.
pub const ADDRESS: &str = "address";
/// In a view: `true` shows nothing, and streams nothing.
pub const OFF: &str = "off";

/// Where a view's pictures come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source<'a> {
    /// A camera the server lists, by its table.
    Table(&'a str),
    /// An address typed in.
    Address(&'a str),
    /// Nowhere: the view is off.
    Off,
}

/// One view.
#[derive(Debug, Clone)]
pub struct View<'a> {
    /// What robot code and the driver call it.
    pub name: String,
    /// Where its pictures come from.
    pub source: Source<'a>,
    /// Where its rate, size, quality and rotation are.
    pub settings: &'a Map<String, Json>,
}

/// The name of view `i` (counted from 0) in `settings`, or "View 2" for one
/// with none.
fn name(settings: &Map<String, Json>, key: &str, i: usize) -> String {
    match props::text(settings, key, "").trim() {
        "" => format!("View {}", i + 1),
        name => name.to_owned(),
    }
}

/// Every view of a widget with settings `p`, the widget's own first: never
/// empty.
///
/// ```
/// use raptaboard::widgets::builtin::camera::views::{Source, all};
/// let p = serde_json::json!({
///     "topic": "/CameraPublisher/Front", "view_name": "Front",
///     "views": [{"name": "Front low", "fps": 5}, {"off": true}]
/// });
/// let views = all(p.as_object().unwrap());
/// let names: Vec<&str> = views.iter().map(|v| v.name.as_str()).collect();
/// assert_eq!(names, ["Front", "Front low", "View 3"]);
/// assert_eq!(views[1].source, Source::Table("/CameraPublisher/Front"));
/// assert_eq!(views[2].source, Source::Off);
/// ```
pub fn all(p: &Map<String, Json>) -> Vec<View<'_>> {
    let own = props::text(p, "topic", "").trim_end_matches('/');
    let first = View {
        name: name(p, VIEW_NAME, 0),
        source: Source::Table(own),
        settings: p,
    };
    let more = extra(p).iter().enumerate().filter_map(|(i, view)| {
        let settings = view.as_object()?;
        let source = if props::flag(settings, OFF, false) {
            Source::Off
        } else if settings.contains_key(ADDRESS) {
            Source::Address(props::text(settings, ADDRESS, "").trim())
        } else {
            match props::text(settings, CAMERA, "").trim_end_matches('/') {
                "" => Source::Table(own),
                table => Source::Table(table),
            }
        };
        Some(View {
            name: name(settings, NAME, i + 1),
            source,
            settings,
        })
    });
    std::iter::once(first).chain(more).collect()
}

/// The views after the first, as saved.
fn extra(p: &Map<String, Json>) -> &[Json] {
    p.get(VIEWS)
        .and_then(Json::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Which view shows. The robot's pick and the driver's taps both count, the
/// later one winning: a tap holds until the robot asks for *another* view, so
/// robot code writing the same name every loop doesn't undo it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    /// What the robot last asked for.
    robot: Option<String>,
    /// The view tapped to since, counted from 0.
    tapped: Option<usize>,
}

impl Choice {
    /// Take in the topic's value now. With none (the robot is away), the
    /// last one counts on.
    pub fn robot_says(&mut self, asked: Option<&str>) {
        if let Some(asked) = asked
            && self.robot.as_deref() != Some(asked)
        {
            self.robot = Some(asked.to_owned());
            self.tapped = None;
        }
    }

    /// The view the robot asks for: by name, in any mix of capitals.
    /// `None` if it asks for none, or one there isn't.
    pub fn robots(&self, views: &[View<'_>]) -> Option<usize> {
        let asked = self.robot.as_deref()?.trim();
        views
            .iter()
            .position(|view| view.name.eq_ignore_ascii_case(asked))
    }

    /// What the robot asks for that isn't a view, to tell the user.
    pub fn unknown(&self, views: &[View<'_>]) -> Option<&str> {
        let asked = self.robot.as_deref()?.trim();
        (!asked.is_empty() && self.robots(views).is_none()).then_some(asked)
    }

    /// The view to show, counted from 0: the one tapped to, else the
    /// robot's, else the first.
    ///
    /// ```
    /// use raptaboard::widgets::builtin::camera::views::{Choice, all};
    /// let p = serde_json::json!({"view_name": "Front", "views": [{"name": "Back"}, {"name": "Off"}]});
    /// let views = all(p.as_object().unwrap());
    /// let mut choice = Choice::default();
    /// assert_eq!(choice.shown(&views), 0);
    /// choice.robot_says(Some("Back"));
    /// assert_eq!(choice.shown(&views), 1);
    /// choice.tap(&views);
    /// choice.robot_says(Some("Back")); // the same again: the tap holds
    /// assert_eq!(choice.shown(&views), 2);
    /// choice.robot_says(Some("Front"));
    /// assert_eq!(choice.shown(&views), 0);
    /// ```
    pub fn shown(&self, views: &[View<'_>]) -> usize {
        self.tapped
            .filter(|&i| i < views.len())
            .or_else(|| self.robots(views))
            .unwrap_or(0)
    }

    /// Step to the next view, after the last to the first.
    pub fn tap(&mut self, views: &[View<'_>]) {
        self.tapped = Some((self.shown(views) + 1) % views.len().max(1));
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use serde_json::json;

    #[test]
    fn a_view_can_be_another_camera_or_an_address() {
        let p = json!({"topic": "/CameraPublisher/Front/", "views": [
            {"camera": "/CameraPublisher/Back"},
            {"address": " http://10.32.0.11:1181/ ", "camera": "/CameraPublisher/Back"},
            {"off": true, "address": "http://x/"},
            "not a view"
        ]});
        let sources: Vec<Source> = all(p.as_object().unwrap())
            .iter()
            .map(|v| v.source)
            .collect();
        assert_eq!(
            sources,
            [
                Source::Table("/CameraPublisher/Front"),
                Source::Table("/CameraPublisher/Back"),
                Source::Address("http://10.32.0.11:1181/"),
                Source::Off,
            ]
        );
    }

    #[test]
    fn a_name_there_isnt_is_the_first_view() {
        let p = json!({"views": [{"name": "Back"}]});
        let views = all(p.as_object().unwrap());
        let mut choice = Choice::default();
        choice.robot_says(Some(" bACK "));
        assert_eq!((choice.shown(&views), choice.unknown(&views)), (1, None));
        choice.robot_says(Some("Bakc"));
        assert_eq!(
            (choice.shown(&views), choice.unknown(&views)),
            (0, Some("Bakc"))
        );
        choice.robot_says(Some(""));
        assert_eq!((choice.shown(&views), choice.unknown(&views)), (0, None));
    }

    #[test]
    fn a_tap_steps_on_from_whats_shown_and_holds_while_the_robot_is_away() {
        let p = json!({"views": [{"name": "Back"}, {"name": "Off"}]});
        let views = all(p.as_object().unwrap());
        let mut choice = Choice::default();
        choice.robot_says(Some("Off"));
        choice.tap(&views);
        assert_eq!(choice.shown(&views), 0, "round to the first");
        choice.tap(&views);
        choice.robot_says(None);
        choice.robot_says(Some("Off"));
        assert_eq!(choice.shown(&views), 1);
        // The tapped view was removed in the settings.
        assert_eq!(choice.shown(&views[..1]), 0);
    }
}
