//! Widgets drawn on the grid, in List Layouts and Groups, and on Stream Deck
//! keys.
//!
//! Each widget is a card with its title on top and a body that shows the
//! bound topic's newest value. Widget types use Elastic's exact names
//! (`"Text Display"`, `"Boolean Box"`) so Elastic layouts open unchanged.
//! A type raptaboard doesn't have (Elastic's DifferentialDrive, a plugin that
//! isn't installed) is drawn as a placeholder card.
//!
//! Every widget type is one file implementing [`WidgetType`], listed in
//! [`TYPES`]. The grid and the settings dialog only talk to that trait, so
//! a widget's drawing, settings and setting keys all live in its own file.
//! Plugin widgets implement the same trait through an adapter
//! ([`crate::plugins::PluginType`], in `plugins/widget.rs`).
//!
//! Folders: [`builtin`] holds the widget types themselves, one file each;
//! [`group`] and [`list_layout`] are the two containers;
//! [`shared`] holds what widgets share: [`card`] draws the card around a body
//! (with the border, background and tint rules of
//! [`border`](shared::border)), [`format`](shared::format) writes numbers and
//! enums as text (with their settings), [`props`] reads and writes the
//! settings many widgets have, and [`settings`](shared::settings) is the
//! settings dialog's shared rows; see [`shared`] for the rest.
//!
//! Adding a widget type:
//! 1. Make `widgets/builtin/my_widget.rs` with a unit struct implementing
//!    [`WidgetType`], and its setting keys as constants, and list the file
//!    in `builtin/mod.rs`.
//! 2. Add it to [`TYPES`].
//! 3. Add its settings to the table in `docs/spec.md`
//!    ("raptaboard widget settings").
//!
//! Widgets that change values (the toggles, Number Slider, the choosers,
//! the enum widgets, an editable Text Display) return the new value from
//! [`WidgetType::show`]; the grid sends it with
//! [`crate::nt::NtConnection::write`]. A key on a Deck tab sends values by
//! its press action instead ([`crate::deck::action`]).

pub mod builtin;
pub mod catalog;
pub mod group;
pub mod list_layout;
pub mod setting_kinds;
pub mod shared;

use std::cell::RefCell;
use std::collections::HashMap;

use eframe::egui::{self, Rect};
use nt4::Value;
use raptaboard_layout::{Rect as LayoutRect, StructMeta, WidgetContainer};
use serde_json::{Map, Value as Json};

use crate::traces::SeriesKey;
use crate::tree::DraggedTopic;
use crate::types::alerts::Level;
use crate::types::structs::FieldInfo;
use shared::{card, props};

/// What a widget draws from: its own value, what every widget shares this
/// frame ([`Frame`]), and where it's drawn ([`Place`]).
#[derive(Clone, Copy)]
pub struct Live<'a> {
    /// The newest value of the widget's topic (or struct field), if any.
    pub value: Option<&'a Value>,
    /// What every widget shares this frame.
    pub frame: &'a Frame<'a>,
    /// Where the widget is drawn: on the grid, or as a List Layout child.
    pub place: Place,
}

/// What every widget draws from this frame, the same for all of them.
pub struct Frame<'a> {
    /// Recorded values over time, for graphs.
    pub traces: &'a crate::traces::Traces,
    /// The time now, on the clock the traces use (microseconds).
    pub now_us: i64,
    /// The newest values of the other topics the open tab's widgets asked
    /// for (each widget's [`extra_topics`](WidgetType::extra_topics)), by
    /// full name, such as a chooser's `options` and `active`.
    pub others: &'a HashMap<&'a str, &'a Value>,
    /// Whether the connection to the server is up, so a widget can keep
    /// showing the last thing it saw while it's down (alerts).
    pub connected: bool,
    /// What widgets ask the app to do this frame besides sending a value:
    /// play a tone.
    pub effects: &'a RefCell<Vec<Effect>>,
    /// The server's struct schemas, for widgets that decode a whole struct
    /// (a Field's pose); `None` before they arrive.
    pub structs: Option<&'a nt4::proto::structs::StructDatabase>,
    /// Each topic's unit, from its `unit` property (WPILib 2027's
    /// `{"unit": "V"}`), by full name, for widgets with no `unit` of their
    /// own; `None` with no connection.
    pub units: Option<&'a HashMap<String, String>>,
}

impl<'a> Live<'a> {
    /// The unit `widget`'s topic gives itself (its `unit` property), if it
    /// gives one.
    pub fn topic_unit(&self, widget: &WidgetContainer) -> Option<&'a str> {
        let units = self.frame.units?;
        units.get(widget.topic()?).map(String::as_str)
    }

    /// The newest value of `widget`'s own topic, not the one taken once per
    /// `period`, for widgets that draw it with other topics' newest values
    /// (a Field's robot under robot-relative layers). For a widget bound to
    /// part of a struct (`struct_meta`), the part: [`Live::value`], since the
    /// topic's newest value is the whole struct.
    pub fn newest(&self, widget: &WidgetContainer) -> Option<&'a Value> {
        if widget.struct_meta().is_some() {
            return self.value;
        }
        widget
            .topic()
            .and_then(|t| self.frame.others.get(t).copied())
            .or(self.value)
    }
}

impl<'a> Frame<'a> {
    /// What a widget showing `value` draws from, at `place`.
    pub fn live(&'a self, value: Option<&'a Value>, place: Place) -> Live<'a> {
        Live {
            value,
            frame: self,
            place,
        }
    }
}

/// Where a widget is drawn, which changes how it takes input.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Place {
    /// Whether the layout is locked. Locked, a widget that takes input
    /// takes it anywhere on its card; unlocked, its title bar is left for
    /// moving the widget.
    pub locked: bool,
    /// Where input may start, if not all of the rect the widget is given:
    /// a List Layout child's row less its inside label while unlocked, so
    /// the label still drags the child. `None` for all of it.
    pub input: Option<Rect>,
    /// The part of the rect not under a List Layout child's inside label,
    /// locked or not, for widgets that lay out their value beside it (a
    /// slider's number). `None` when there's no inside label.
    pub free: Option<Rect>,
}

/// Something a widget asks the app to do, through [`Frame::effects`].
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Play a sound (unless sounds are turned off with the bell button).
    Sound(crate::sound::Clip),
    /// Write `value` to `topic`, a topic besides the widget's own (a
    /// Field's target set), publishing it as `ty` if nobody has.
    Write {
        /// The topic's full name.
        topic: String,
        /// What to send.
        value: Value,
        /// Its type, if the dashboard publishes it.
        ty: nt4::NtType,
    },
    /// Publish one struct to `topic`, a topic the dashboard owns (a Field's
    /// target), with the schemas it needs (see
    /// [`NtConnection::publish_struct`](crate::nt::NtConnection::publish_struct)).
    PublishStruct {
        /// The topic's full name.
        topic: String,
        /// The struct's name: `Pose2d`.
        struct_name: &'static str,
        /// The struct's bytes.
        bytes: Vec<u8>,
        /// (struct name, schema) for it and the structs in it.
        schemas: &'static [(&'static str, &'static str)],
    },
}

/// A reset in a widget's right-click menu ([`WidgetType::resettable`]):
/// the series whose ranges and statistics it starts again.
#[derive(Debug, Clone, PartialEq)]
pub struct Reset {
    /// The menu item: "Reset scale".
    pub label: &'static str,
    /// Its hover text.
    pub hover: &'static str,
    /// The series reset ([`Traces::reset`](crate::traces::Traces::reset)).
    pub series: Vec<SeriesKey>,
}

/// What's on the server, for widgets whose topics depend on more than their
/// own settings (an Alerts widget showing every group).
#[derive(Debug, Clone, Copy, Default)]
pub struct Server<'a> {
    /// Every table with a `.type` topic, by full name (without `/.type`).
    pub tables: &'a [String],
    /// Every topic the server has announced.
    pub topics: &'a [nt4::Topic],
}

/// What the settings dialog knows about the value a widget shows, so a
/// widget offers only the settings that fit it.
#[derive(Debug, Clone, Copy, Default)]
pub struct ValueInfo<'a> {
    /// The NT type of the value (`"double"`), if known.
    pub nt_type: Option<&'a str>,
    /// What the schema says about the struct field shown, if it's one.
    pub field: Option<&'a FieldInfo>,
    /// Every topic the server has, as (full name, NT type), for settings
    /// that refer to other topics.
    pub topics: &'a [(String, String)],
    /// The topic's own unit, if robot code gives it one.
    pub unit: Option<&'a str>,
    /// Every topic's own unit, by full name, for widgets showing several.
    pub units: Option<&'a HashMap<String, String>>,
}

impl ValueInfo<'_> {
    /// Whether the value is an enum struct field.
    pub fn is_enum(&self) -> bool {
        self.field.is_some_and(FieldInfo::is_enum)
    }
}

/// One kind of widget: how it's named in layouts, which topics become it,
/// how it draws, and its settings. Built-in widgets are listed in
/// [`TYPES`]: a unit struct each, or an enum for two that are nearly the
/// same ([`builtin::chooser::ChooserWidget`]).
pub trait WidgetType: Sync {
    /// The `type` names this widget is saved under. The first is the one
    /// raptaboard writes; the rest are Elastic's other names for it.
    fn names(&self) -> &'static [&'static str];

    /// Whether a topic of NT type `nt_type` dragged from the tree becomes
    /// this widget (the default widget for that type).
    fn accepts(&self, nt_type: &str) -> bool;

    /// Whether this widget can show a value of NT type `nt_type`, for the
    /// settings dialog's choice of widget type. Every type it [`accepts`]
    /// by default, and maybe more.
    ///
    /// [`accepts`]: WidgetType::accepts
    fn shows(&self, nt_type: &str) -> bool {
        self.accepts(nt_type)
    }

    /// Draw the whole widget in `rect` (its grid cells, less a small gap),
    /// for the newest `value` of its topic, if any, where it can't be used:
    /// while it's dragged. [`show`](Self::show) is the widget in use.
    ///
    /// The default is the standard card: a rounded box with the title on
    /// top and [`draw_body`](Self::draw_body) inside. Override it for a
    /// widget that needs a different frame or none, such as a camera view
    /// drawn edge to edge; [`card`] has the pieces to build one.
    fn draw(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        widget: &WidgetContainer,
        value: Option<&Value>,
    ) {
        let body = card::draw_card(painter, visuals, rect, &widget.title, &widget.properties);
        card::draw_clipped(painter, body, |painter, body| {
            self.draw_body(painter, visuals, body, &widget.properties, value);
        });
    }

    /// Show the widget on the grid in `rect` with a full [`egui::Ui`], the
    /// values over time in `live`, and input. The default is the standard
    /// card with [`show_body`](Self::show_body) inside
    /// ([`card::show_body_in_card`]), so a widget is the same on the grid
    /// and in a list. Override it for a widget that needs a different frame
    /// or takes input outside its body; one that overrides
    /// [`draw`](Self::draw) must override this too.
    ///
    /// Widgets that change their value (a toggle, a slider) return the new
    /// value when the user changes it, and the app sends it to the widget's
    /// topic. Input works locked or not: the lock only stops layout edits.
    /// A widget's input should cover its body, below the title bar, which
    /// moves the widget while unlocked. egui keeps a drag going to the widget
    /// it started on, even when the pointer leaves it.
    fn show(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        card::show_body_in_card(self, ui, rect, widget, live)
    }

    /// Show just the widget's body (no card or title) in `rect` with a
    /// full [`egui::Ui`], as List Layout children are shown, and return a
    /// value to send if the user changed it. Widgets that take input
    /// override this, and so do ones that need more than a painter (a plot,
    /// say); the default is [`draw_body`](Self::draw_body), kept to the body
    /// and the margin around it.
    fn show_body(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        let body = rect.expand(card::BODY_MARGIN);
        card::draw_clipped(ui.painter(), body, |painter, rect| {
            self.draw_body(painter, ui.visuals(), rect, &widget.properties, live.value);
        });
        None
    }

    /// Whether this widget shows a topic's value. A Label doesn't: the
    /// settings dialog then leaves out what it shows, its update period and
    /// the other types to show it as. Yes by default.
    fn bound(&self) -> bool {
        true
    }

    /// Whether this widget shows pictures that can be tinted (a Label's
    /// icon, a Boolean Box's pictures): its settings then offer tint rules
    /// (`docs/streamdeck.md` D4). No by default.
    fn tints_pictures(&self) -> bool {
        false
    }

    /// Whether this widget can show its number in another unit ("Show as",
    /// [`shared::convert`]): the value it gets is then converted already, and
    /// one it sends converted back. No by default.
    fn converts(&self) -> bool {
        false
    }

    /// How often this widget wants new values when its `period` isn't set,
    /// in seconds: Elastic's 0.06 unless a widget needs more. The window
    /// redraws for the widget this often too, so one that scrolls or moves
    /// needs about 0.016
    /// ([`graph::DEFAULT_PERIOD_S`](builtin::graph::DEFAULT_PERIOD_S)).
    fn default_period(&self) -> f64 {
        props::DEFAULT_PERIOD_S
    }

    /// The `.type`s of the tables this widget is made for, when a table is
    /// dragged from the tree: a SendableChooser's is `"String Chooser"`.
    /// None by default (it's made for single topics). A table has no value
    /// of its own to time redraws by, so widgets with any of these get a
    /// beat ([`Sampler::beat`](crate::sampling::Sampler::beat)); one that
    /// draws only its [`extra_topics`](Self::extra_topics) without being
    /// bound to a table doesn't, and would redraw 4 times a second.
    fn table_types(&self) -> &'static [&'static str] {
        &[]
    }

    /// Where the value [`show`](Self::show) returns is sent, for a widget
    /// with settings `props`, if not to the widget's `topic`: a topic under
    /// it (a chooser's `"selected"`, or `"selected/tune"` in 2027), and the
    /// NT type it's published as if nobody has published it yet. `has` says
    /// whether the server has a topic (its full name), for a widget whose
    /// target depends on the format robot code uses.
    fn sends_to(
        &self,
        _props: &Map<String, Json>,
        _has: &dyn Fn(&str) -> bool,
    ) -> Option<(&'static str, nt4::NtType)> {
        None
    }

    /// Called when a widget is changed to this type in its settings, to set
    /// up settings that can be worked out from what's on the server (an
    /// enum widget guesses where its names come from). Nothing by default.
    fn chosen(&self, _props: &mut Map<String, Json>, _value: ValueInfo<'_>) {}

    /// Topics this widget needs values for besides its own `topic`, such as
    /// a graph's other lines, given what's on the `server`. None by default.
    fn extra_topics(&self, _props: &Map<String, Json>, _server: Server<'_>) -> Vec<String> {
        Vec::new()
    }

    /// Topics this widget needs values for while its tab isn't open, for
    /// its [`tab_mark`](Self::tab_mark). None by default.
    fn background_topics(&self, _props: &Map<String, Json>, _server: Server<'_>) -> Vec<String> {
        Vec::new()
    }

    /// The robot state sounds this widget plays, if it plays them: the
    /// first widget in the layout (tab order, then top to bottom and left to
    /// right) that has a plan plays it, whichever tab is open, from the
    /// NetworkTables thread ([`crate::state_sounds`]). Others only show.
    /// `None` by default.
    fn state_sounds(&self, _widget: &WidgetContainer) -> Option<crate::state_sounds::Plan> {
        None
    }

    /// The mark this widget puts on its tab, open or not, from the server's
    /// `values`: the most urgent alert it shows. None by default.
    fn tab_mark(
        &self,
        _widget: &WidgetContainer,
        _values: &HashMap<&str, &Value>,
    ) -> Option<Level> {
        None
    }

    /// The series of values over time this widget draws, and how many
    /// seconds of each to keep, for the app to record. None by default.
    fn traced(&self, _widget: &WidgetContainer) -> Vec<(SeriesKey, f64)> {
        Vec::new()
    }

    /// The robot's pose this widget draws a trail of ([`crate::trails`]), and
    /// for how many seconds. Recorded while its tab is hidden too. None by
    /// default.
    fn trail(&self, _widget: &WidgetContainer) -> Option<(SeriesKey, f64)> {
        None
    }

    /// Whether clicks and drags only change how it's shown here (a graph's
    /// pause, a view turned round), and never send anything or play a sound.
    /// Such a widget still takes them on a checklist's step, and in a Group
    /// while unlocked. No by default.
    fn input_only_changes_view(&self) -> bool {
        false
    }

    /// What this widget's right-click menu can reset: the series whose
    /// values seen it uses (an autoscaled bar's range, a min/max/average),
    /// started again from the value now. `None` by default (no menu item).
    fn resettable(&self, _widget: &WidgetContainer) -> Option<Reset> {
        None
    }

    /// Whether topics dragged from the tree can be dropped onto this widget
    /// (a graph takes them as lines). No by default.
    fn takes_topics(&self) -> bool {
        false
    }

    /// Take `topics` dropped onto `widget`, if [`takes_topics`](Self::takes_topics).
    /// Returns what to say about it in the status line.
    fn add_topics(&self, _widget: &mut WidgetContainer, _topics: &[DraggedTopic]) -> String {
        String::new()
    }

    /// Draw the widget's body (the card below the title) in `rect`, for the
    /// newest `value` of its topic, if any. Only called by the default
    /// [`draw`](Self::draw).
    fn draw_body(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        props: &Map<String, Json>,
        value: Option<&Value>,
    );

    /// The rows this widget adds to the settings dialog's grid, after the
    /// title and update period. Changes go straight into `props`.
    fn settings(&self, ui: &mut egui::Ui, props: &mut Map<String, Json>, value: ValueInfo<'_>);

    /// This widget's own setting keys, all of which default to "not set".
    /// "Reset settings" removes them.
    fn setting_keys(&self) -> &'static [&'static str];

    /// Settings "Reset settings" keeps, as they're what the widget shows
    /// rather than how: a graph's other lines. Only listed for the
    /// [`catalog`].
    fn kept_keys(&self) -> &'static [&'static str] {
        &[]
    }

    /// Put any settings that default to a saved value back to it, for
    /// "Reset settings". Most widgets have none.
    fn reset(&self, _props: &mut Map<String, Json>) {}
}

/// Every widget type raptaboard can draw. Types earlier in the list win
/// when more than one accepts a dropped topic.
pub static TYPES: &[&dyn WidgetType] = &[
    &builtin::boolean_box::BooleanBox,
    &builtin::toggle::ToggleSwitch,
    &builtin::toggle::ToggleButton,
    &builtin::text_display::TextDisplay,
    &builtin::number_bar::BarWidget::Number,
    &builtin::number_slider::NumberSlider,
    &builtin::number_bar::BarWidget::Voltage,
    &builtin::battery::Battery,
    &builtin::radial_gauge::RadialGauge,
    &builtin::match_time::MatchTime,
    &builtin::color_view::SingleColorView,
    &builtin::color_view::MultiColorView,
    &builtin::chooser::ChooserWidget::Dropdown,
    &builtin::chooser::ChooserWidget::SplitButtons,
    &builtin::enums::EnumWidget::Dropdown,
    &builtin::enums::EnumWidget::Toggle,
    &builtin::alerts::AlertsWidget,
    &builtin::driver_station::DriverStation,
    &builtin::commands::CommandWidget,
    &builtin::commands::SubsystemWidget,
    &builtin::commands::SchedulerWidget,
    &builtin::pid::PidWidget,
    &builtin::controller::Controller,
    &builtin::camera::CameraStream,
    &builtin::graph::Graph,
    &builtin::xy_graph::Kind::Xy,
    &builtin::xy_graph::Kind::Polar,
    &builtin::field::FieldWidget,
    &builtin::gyro::Gyro,
    &builtin::swerve::SwerveDrive,
    &builtin::chassis_speeds::ChassisSpeeds,
    &builtin::pose3d::Pose3dView,
    &builtin::mechanism::Mechanism2d,
    &builtin::label::Label,
    &builtin::table::TableView,
    // Last: any struct no widget above is made for.
    &builtin::struct_view::StructView,
];

/// Whether clicks and drags on `widget` only change how it's shown
/// ([`WidgetType::input_only_changes_view`]).
pub fn only_changes_view(widget: &WidgetContainer) -> bool {
    find(&widget.widget_type).is_some_and(|t| t.input_only_changes_view())
}

/// The widget type saved as `type_name` (including Elastic's other names
/// for it), or `None` if it isn't built yet.
///
/// ```
/// use raptaboard::widgets::find;
/// assert_eq!(find("Text View").unwrap().names()[0], "Text Display");
/// assert!(find("Boolean Box").is_some());
/// assert!(find("Gyro").is_some());
/// assert!(find("SwerveDrive").is_some());
/// assert!(find("DifferentialDrive").is_none());
/// ```
pub fn find(type_name: &str) -> Option<&'static dyn WidgetType> {
    TYPES
        .iter()
        .copied()
        .find(|t| t.names().contains(&type_name))
        .or_else(|| crate::plugins::find(type_name).map(|t| t as &'static dyn WidgetType))
}

/// Bring the widgets in a layout just opened up to date. Elastic's Large
/// Text Display is a Text Display with "Fit text" on in raptaboard, so
/// each one (on the grid or in a list) becomes that, keeping its other
/// settings, and saving the layout writes it as a Text Display. A "Fit
/// text" already set (on or off) stays. Returns how many changed.
///
/// ```
/// use raptaboard::widgets::upgrade;
/// let json = r#"{"version": 1.0, "grid_size": 128, "tabs": [{"name": "A",
///     "grid_layout": {"layouts": [], "containers": [{"title": "Volts",
///     "x": 0, "y": 0, "width": 256, "height": 128,
///     "type": "Large Text Display", "properties": {"topic": "/V"}}]}}]}"#;
/// let mut layout = raptaboard_layout::ElasticLayout::from_json(json).unwrap();
/// assert_eq!(upgrade(&mut layout), 1);
/// let widget = layout.widgets().next().unwrap();
/// assert_eq!(widget.widget_type, "Text Display");
/// assert_eq!(widget.properties["fit_text"], true);
/// ```
pub fn upgrade(layout: &mut raptaboard_layout::ElasticLayout) -> usize {
    use builtin::text_display::{FIT_TEXT, LARGE_TEXT_DISPLAY};
    let mut changed = 0;
    for tab in &mut layout.tabs {
        let grid = &mut tab.grid_layout;
        let in_lists = grid.layouts.iter_mut().flat_map(|l| l.children.iter_mut());
        for widget in grid.containers.iter_mut().chain(in_lists) {
            if widget.widget_type == LARGE_TEXT_DISPLAY {
                widget.widget_type = "Text Display".to_owned();
                widget
                    .properties
                    .entry(FIT_TEXT)
                    .or_insert(Json::Bool(true));
                changed += 1;
            }
        }
    }
    changed
}

/// The widget type name to make for a topic dropped on the grid, by its NT
/// type string: a Boolean Box for booleans, a Text Display for numbers,
/// strings and arrays of them, a Struct for any whole struct (decided with
/// the user 2026-11-21: the Field, Gyro, 3D Pose, swerve view and Chassis
/// Speeds are picked from the tree's "Add as" menu, [`types_showing`]).
/// `None` for types with no widget (raw bytes, schemas); those can't be
/// dragged.
///
/// ```
/// use raptaboard::widgets::type_for_topic;
/// assert_eq!(type_for_topic("boolean"), Some("Boolean Box"));
/// assert_eq!(type_for_topic("double"), Some("Text Display"));
/// // Every whole struct makes a Struct; "Add as" offers the rest.
/// assert_eq!(type_for_topic("struct:Pose2d"), Some("Struct"));
/// assert_eq!(type_for_topic("struct:SwerveModuleState[]"), Some("Struct"));
/// assert_eq!(type_for_topic("struct:ArmState"), Some("Struct"));
/// assert_eq!(type_for_topic("raw"), None);
/// ```
pub fn type_for_topic(nt_type: &str) -> Option<&'static str> {
    TYPES
        .iter()
        .find(|t| t.accepts(nt_type))
        .map(|t| t.names()[0])
}

/// The widget type name to make for a table dropped on the grid, by its
/// `.type` (a SendableChooser is `"String Chooser"`), if there is one.
///
/// ```
/// use raptaboard::widgets::type_for_table;
/// assert_eq!(type_for_table("String Chooser"), Some("Dropdown Chooser"));
/// assert_eq!(type_for_table("Mechanism2d"), Some("Mechanism2d"));
/// assert_eq!(type_for_table("DifferentialDrive"), None);
/// ```
pub fn type_for_table(table_type: &str) -> Option<&'static str> {
    TYPES
        .iter()
        .find(|t| t.table_types().contains(&table_type))
        .map(|t| t.names()[0])
}

/// A new widget for the topic `name` of NT type `nt_type`, placed at `rect`.
/// It is titled with the last part of the name and saved the way Elastic
/// saves widgets: `topic`, `period` and `data_type` properties. `None` if
/// [`type_for_topic`] has no widget for the type.
///
/// `nt_type` may instead be a table's `.type` (see [`type_for_table`]):
/// the widget is bound to the whole table.
///
/// With `field`, the widget shows one field of the struct topic `name`, and
/// `nt_type` is the field's type. It's saved with Elastic's `struct_meta`
/// and titled like `pose.translation.x`.
///
/// ```
/// use raptaboard::widgets::for_topic;
/// use raptaboard_layout::Rect;
/// let at = Rect { x: 128.0, y: 0.0, width: 128.0, height: 128.0 };
/// let w = for_topic("/Drive/Health/allModulesHealthy", "boolean", None, at).unwrap();
/// assert_eq!(w.title, "allModulesHealthy");
/// assert_eq!(w.widget_type, "Boolean Box");
/// assert_eq!(w.topic(), Some("/Drive/Health/allModulesHealthy"));
/// assert_eq!(w.period(), Some(0.06));
/// assert!(for_topic("/Arm/bytes", "raw", None, at).is_none());
/// ```
pub fn for_topic(
    name: &str,
    nt_type: &str,
    field: Option<&StructMeta>,
    rect: LayoutRect,
) -> Option<WidgetContainer> {
    let widget_type = type_for_topic(nt_type).or_else(|| type_for_table(nt_type))?;
    for_topic_as(name, nt_type, field, rect, widget_type)
}

/// Like [`for_topic`], as the widget type `widget_type` (one of
/// [`types_showing`]'s), with that type's update period. `None` if there's
/// no such type.
///
/// ```
/// use raptaboard::widgets::for_topic_as;
/// use raptaboard_layout::Rect;
/// let at = Rect { x: 0.0, y: 0.0, width: 128.0, height: 128.0 };
/// let w = for_topic_as("/Drive/pose", "struct:Pose2d", None, at, "Field").unwrap();
/// assert_eq!(w.widget_type, "Field");
/// assert_eq!(w.properties["data_type"], "struct:Pose2d");
/// let g = for_topic_as("/Arm/angle", "double", None, at, "Graph").unwrap();
/// assert!(g.period().unwrap() < 0.06, "a graph's own period");
/// ```
pub fn for_topic_as(
    name: &str,
    nt_type: &str,
    field: Option<&StructMeta>,
    rect: LayoutRect,
    widget_type: &str,
) -> Option<WidgetContainer> {
    let ty = find(widget_type)?;
    // A table (`nt_type` is its `.type`, which no type shows as a value) is
    // saved with no data type, as Elastic saves one.
    let table = !TYPES.iter().any(|t| t.shows(nt_type)) && ty.table_types().contains(&nt_type);
    let title = source_title(name, field);
    let mut properties = Map::new();
    properties.insert("topic".into(), name.into());
    properties.insert(props::PERIOD.into(), ty.default_period().into());
    if !table {
        properties.insert(props::DATA_TYPE.into(), nt_type.into());
    }
    if let Some(field) = field {
        properties.insert("struct_meta".into(), field.to_json(nt_type));
    }
    Some(WidgetContainer {
        title,
        rect,
        widget_type: ty.names()[0].to_owned(),
        properties,
        extra: Map::new(),
    })
}

/// The widget types that can show a topic of NT type `nt_type` (or a table
/// whose `.type` it is), the one it makes by default first: what the
/// tree's "Add as" menu offers.
///
/// ```
/// use raptaboard::widgets::types_showing;
/// let pose = types_showing("struct:Pose2d");
/// assert_eq!(pose[0], "Struct");
/// assert!(pose.contains(&"Field") && pose.contains(&"3D Pose"));
/// assert_eq!(types_showing("String Chooser")[0], "Dropdown Chooser");
/// assert!(types_showing("raw").is_empty());
/// ```
pub fn types_showing(nt_type: &str) -> Vec<&'static str> {
    let default = type_for_topic(nt_type).or_else(|| type_for_table(nt_type));
    let others = TYPES
        .iter()
        .filter(|t| t.shows(nt_type) || t.table_types().contains(&nt_type))
        .map(|t| t.names()[0])
        .filter(|name| Some(*name) != default);
    // Then loaded plugins that can show it.
    let plugins = crate::plugins::all()
        .into_iter()
        .filter(|t| t.shows(nt_type) || t.table_types().contains(&nt_type))
        .map(|t| t.names()[0]);
    default.into_iter().chain(others).chain(plugins).collect()
}

/// The title a widget gets from what it shows: the last part of the topic
/// name, then the struct field's path if it shows one field of a struct.
///
/// ```
/// use raptaboard::widgets::source_title;
/// use raptaboard_layout::StructMeta;
/// assert_eq!(source_title("/Drive/Health/ok", None), "ok");
/// let x = StructMeta { path: vec!["translation".into(), "x".into()], schema_name: "Pose2d".into() };
/// assert_eq!(source_title("/Drive/pose", Some(&x)), "pose.translation.x");
/// let item = StructMeta { path: vec!["[2]".into(), "x".into()], schema_name: "Translation2d".into() };
/// assert_eq!(source_title("/Fleet", Some(&item)), "Fleet[2].x");
/// ```
pub fn source_title(name: &str, field: Option<&StructMeta>) -> String {
    let last = name
        .rsplit('/')
        .find(|part| !part.is_empty())
        .unwrap_or(name);
    match field {
        Some(field) => {
            let path = crate::types::structs::path_text(&field.path);
            if path.starts_with('[') {
                format!("{last}{path}")
            } else {
                format!("{last}.{path}")
            }
        }
        None => last.to_owned(),
    }
}

/// The texts `ty` draws on the grid for `/Battery` at `value`, with the
/// settings `props` and the topics' units `units` (name, unit).
#[cfg(test)]
pub(crate) fn drawn_texts(
    ty: &dyn WidgetType,
    props: serde_json::Value,
    value: Value,
    units: &[(&str, &str)],
) -> Vec<String> {
    // Tests written by Claude.
    let mut widget: WidgetContainer = serde_json::from_value(serde_json::json!({
        "title": "Battery", "x": 0.0, "y": 0.0, "width": 256.0, "height": 128.0,
        "type": ty.names()[0], "properties": props,
    }))
    .unwrap();
    widget.properties.insert("topic".into(), "/Battery".into());
    let units: HashMap<String, String> = units
        .iter()
        .map(|(t, u)| (t.to_string(), u.to_string()))
        .collect();
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(256.0, 128.0));
        let (others, effects, traces) = Default::default();
        let frame = Frame {
            traces: &traces,
            now_us: 0,
            others: &others,
            connected: true,
            effects: &effects,
            structs: None,
            units: Some(&units),
        };
        ty.show(
            ui,
            rect,
            &widget,
            &frame.live(Some(&value), Default::default()),
        );
    });
    output.textures_delta.clear();
    output
        .shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn dropped_topics_become_widgets() {
        let at = LayoutRect {
            x: 0.0,
            y: 256.0,
            width: 128.0,
            height: 128.0,
        };
        let w = for_topic("/DashTest/ModeName", "string", None, at).unwrap();
        assert_eq!(
            (w.title.as_str(), w.widget_type.as_str()),
            ("ModeName", "Text Display")
        );
        assert_eq!(w.rect, at);
        assert_eq!(w.properties["data_type"], "string");
        // It can be drawn: the type is one raptaboard knows.
        assert!(find(&w.widget_type).is_some());
        // A name ending in a slash still gets a title.
        assert_eq!(for_topic("/odd/", "double", None, at).unwrap().title, "odd");
        // A struct field keeps the struct topic and says which field.
        let field = StructMeta {
            path: vec!["translation".into(), "x".into()],
            schema_name: "Pose2d".into(),
        };
        let x = for_topic("/Drive/pose", "double", Some(&field), at).unwrap();
        assert_eq!(x.title, "pose.translation.x");
        assert_eq!(x.topic(), Some("/Drive/pose"));
        assert_eq!(x.struct_meta(), Some(field));
        assert_eq!(
            x.properties["struct_meta"],
            serde_json::json!({"path": ["translation", "x"], "schema_name": "Pose2d", "type": "double"})
        );
        // Arrays go in a Text Display; raw bytes and schemas have no widget.
        assert_eq!(type_for_topic("int[]"), Some("Text Display"));
        assert_eq!(type_for_topic("boolean[]"), Some("Text Display"));
        assert_eq!(type_for_topic("raw"), None);
        assert_eq!(type_for_topic("structschema"), None);
        // The JSON matches what Elastic writes for a dropped topic.
        let json = serde_json::to_value(&w).unwrap();
        assert_eq!(
            json["properties"],
            serde_json::json!({"topic": "/DashTest/ModeName", "period": 0.06, "data_type": "string"})
        );
    }

    /// A widget drawn edge to edge, with no card.
    struct Frameless;

    impl WidgetType for Frameless {
        fn names(&self) -> &'static [&'static str] {
            &["Frameless"]
        }
        fn accepts(&self, _: &str) -> bool {
            false
        }
        fn draw(
            &self,
            painter: &egui::Painter,
            _: &egui::Visuals,
            rect: Rect,
            _: &WidgetContainer,
            _: Option<&Value>,
        ) {
            painter.rect_filled(rect, 0, egui::Color32::BLUE);
        }
        fn draw_body(
            &self,
            _: &egui::Painter,
            _: &egui::Visuals,
            _: Rect,
            _: &Map<String, Json>,
            _: Option<&Value>,
        ) {
            unreachable!("draw is overridden")
        }
        fn settings(&self, _: &mut egui::Ui, _: &mut Map<String, Json>, _: ValueInfo<'_>) {}
        fn setting_keys(&self) -> &'static [&'static str] {
            &[]
        }
    }

    /// The text drawn by `ty.draw` for a widget titled "Sine" showing 0.5.
    fn drawn_text(ty: &dyn WidgetType) -> Vec<String> {
        let at = LayoutRect {
            x: 0.0,
            y: 0.0,
            width: 128.0,
            height: 128.0,
        };
        let mut widget = for_topic("/Sine", "double", None, at).unwrap();
        widget.title = "Sine".into();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(128.0, 128.0));
            ty.draw(
                ui.painter(),
                ui.visuals(),
                rect,
                &widget,
                Some(&Value::Double(0.5)),
            );
        });
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn widgets_can_replace_the_card() {
        // The default draw is the card: title, then the body.
        assert_eq!(
            drawn_text(&builtin::text_display::TextDisplay),
            ["Sine", "0.5"]
        );
        // An override draws instead, with no card or title.
        assert!(drawn_text(&Frameless).is_empty());
    }

    #[test]
    fn a_painted_widget_is_drawn_the_same_in_use_as_while_dragged() {
        // The ones with neither `show` nor `show_body` of their own, whose
        // drawing must stay clipped to the card's body, and Label, which
        // has a card of its own.
        for (name, value) in [
            ("Boolean Box", Value::Boolean(true)),
            ("Match Time", Value::Double(75.0)),
            ("Single Color View", Value::String("#FF8800".into())),
            ("Label", Value::Double(0.0)),
        ] {
            let ty = find(name).unwrap();
            let widget: WidgetContainer = serde_json::from_value(serde_json::json!({
                "title": "Title", "x": 0.0, "y": 0.0, "width": 128.0, "height": 128.0,
                "type": name, "properties": {"topic": "/Test/a"}
            }))
            .unwrap();
            let drawn = |in_use: bool| {
                let ctx = egui::Context::default();
                let others = HashMap::new();
                let frame = Frame {
                    traces: &Default::default(),
                    now_us: 0,
                    others: &others,
                    connected: true,
                    effects: &Default::default(),
                    structs: None,
                    units: None,
                };
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(128.0, 128.0));
                    if in_use {
                        let live = frame.live(Some(&value), Place::default());
                        assert_eq!(ty.show(ui, rect, &widget, &live), None);
                    } else {
                        ty.draw(ui.painter(), ui.visuals(), rect, &widget, Some(&value));
                    }
                });
                output.textures_delta.clear();
                output.shapes
            };
            let (dragged, used) = (drawn(false), drawn(true));
            assert!(dragged.len() > 1, "{name} draws something");
            assert_eq!(dragged, used, "{name}");
        }
    }

    #[test]
    fn every_type_name_is_unique() {
        // A name in two types would make `find` depend on list order.
        let mut names: Vec<&str> = TYPES
            .iter()
            .flat_map(|t| t.names().iter().copied())
            .collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }
}
