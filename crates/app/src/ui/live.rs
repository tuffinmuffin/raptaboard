//! Which topics the open tab needs, and recording traced values (graphs')
//! as they arrive.

use std::borrow::Cow;
use std::collections::HashMap;

use eframe::egui;
use nt4::{Topic, Value};

use crate::traces::SeriesKey;
use crate::types::{field, structs};
use crate::widgets::shared::{border, format, props};
use crate::widgets::{self, group, list_layout};
use raptaboard_layout::WidgetContainer;

use super::DashboardApp;

/// How often traced topics are sent when no widget tracing them says
/// (seconds): about 60 a second.
const DEFAULT_TRACE_PERIOD_S: f64 = 0.016;

/// How often the topics of widgets on tabs that aren't open are sent, for
/// the tabs' marks (seconds).
const BACKGROUND_PERIOD_S: f64 = 0.25;
/// How often the robot's pose is asked for, for a trail (seconds).
const TRAIL_PERIOD_S: f64 = 0.05;

/// The widgets on `tab` raptaboard can draw: on the grid, and in lists
/// (unless hidden) and groups, as they're shown (with a group's shared
/// settings, [`group::with_shared`]).
fn drawn(tab: &raptaboard_layout::Tab) -> impl Iterator<Item = Cow<'_, WidgetContainer>> {
    let grid = &tab.grid_layout;
    grid.containers
        .iter()
        .map(Cow::Borrowed)
        .chain(grid.layouts.iter().flat_map(|l| {
            l.children
                .iter()
                .filter(|w| !list_layout::is_hidden(w))
                .map(move |w| group::with_shared(l, w))
        }))
        .filter(|w| widgets::find(&w.widget_type).is_some())
}

/// The widgets of `tab` in layout order: on the grid top to bottom, then
/// left to right, with each List Layout's children in its place, in list
/// order.
pub(super) fn in_order(tab: &raptaboard_layout::Tab) -> Vec<&WidgetContainer> {
    let grid = &tab.grid_layout;
    let mut placed: Vec<((f64, f64), Vec<&WidgetContainer>)> = grid
        .containers
        .iter()
        .map(|w| ((w.rect.y, w.rect.x), vec![w]))
        .chain(grid.layouts.iter().map(|l| {
            let shown = l.children.iter().filter(|w| !list_layout::is_hidden(w));
            ((l.rect.y, l.rect.x), shown.collect())
        }))
        .collect();
    placed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    placed.into_iter().flat_map(|(_, ws)| ws).collect()
}

impl DashboardApp {
    /// Hand the robot state sounds to the NetworkTables thread, which
    /// plays them as values arrive: the first widget in the layout with a
    /// sound plan's, or none while sounds are off. Also play a sound a
    /// settings dialog's ▶ asked for.
    pub(super) fn update_state_sounds(&mut self, ctx: &egui::Context) {
        if let Some((clip, volume)) = crate::state_sounds::take_preview(ctx) {
            self.sound.play_event(clip, volume);
        }
        let plan = self
            .layout
            .tabs
            .iter()
            .flat_map(in_order)
            .find_map(|w| widgets::find(&w.widget_type)?.state_sounds(w))
            .filter(|_| self.alert_sound)
            .map(|plan| (plan, self.sound.player()));
        self.nt.set_state_sounds(plan);
    }

    /// Tell the cameras where the server is: a camera whose own address
    /// can't be found may be there ([`crate::cameras`]).
    pub(super) fn share_server(&self, ctx: &egui::Context) {
        use crate::nt::ConnectionStatus::{Connected, Connecting, NoTarget};
        let host = match self.nt.status() {
            Connected { host, .. } | Connecting { host, .. } => Some(host),
            NoTarget => None,
        };
        crate::cameras::set_server(ctx, host.as_deref());
    }

    /// Do what a widget asked: play a sound (if sounds are on), or send a
    /// value (a failure goes in the status line).
    pub(super) fn apply_effect(&mut self, effect: widgets::Effect) {
        match effect {
            widgets::Effect::Sound(clip) => {
                if self.alert_sound {
                    self.sound.play_sound(clip);
                }
            }
            widgets::Effect::Write { topic, value, ty } => {
                if let Err(why) = self.nt.write_or_publish(&topic, value, ty) {
                    self.status = why.to_string();
                }
            }
            widgets::Effect::PublishStruct {
                topic,
                struct_name,
                bytes,
                schemas,
            } => {
                if let Err(why) = self.nt.publish_struct(&topic, struct_name, bytes, schemas) {
                    self.status = why.to_string();
                }
            }
        }
    }

    /// The topics the widgets on the open tab are bound to, grouped by how
    /// often they want updates (each widget's `period`, in seconds), with
    /// what each needs besides (`extra_topics`), from the server's `topics`.
    /// Only widgets raptaboard can draw are counted. Widgets on other tabs
    /// add what they need for their tab's mark (`background_topics`). A
    /// checklist step's widgets count too, while its screen is open.
    pub(super) fn tab_topics(&self, topics: &[Topic]) -> Vec<(f64, Vec<String>)> {
        let tab = self.layout.tabs.get(self.current_tab);
        let tables: Vec<String> = topics
            .iter()
            .filter_map(|t| t.name.strip_suffix("/.type").map(str::to_owned))
            .collect();
        let server = widgets::Server {
            tables: &tables,
            topics,
        };
        let mut groups: Vec<(f64, Vec<String>)> = Vec::new();
        let mut add = |period: f64, wanted: Vec<String>| match groups
            .iter_mut()
            .find(|(p, _)| *p == period)
        {
            Some((_, names)) => names.extend(wanted),
            None => groups.push((period, wanted)),
        };
        // A tab a plugin fills: what its subscriptions need (it has no
        // topic of its own).
        if let Some(tab) = tab
            && let Some(ty) = crate::plugins::tab_plugin(tab)
        {
            let widget = crate::plugins::tab_widget(ty, tab);
            add(
                props::period_s(&widget),
                widgets::WidgetType::extra_topics(ty, &widget.properties, server),
            );
        }
        let on_step = self.step_widgets().iter().map(Cow::Borrowed);
        for w in tab.into_iter().flat_map(drawn).chain(on_step) {
            // Its border rules' topics too, even with no topic of its own (a
            // Label).
            let mut wanted = border::topics(&w.properties);
            let Some(topic) = w.topic() else {
                add(props::period_s(&w), wanted);
                continue;
            };
            wanted.push(topic.to_owned());
            if let Some(ty) = widgets::find(&w.widget_type) {
                wanted.extend(ty.extra_topics(&w.properties, server));
            }
            add(props::period_s(&w), wanted);
        }
        // The topics the deck's keys write to, to know their values.
        add(super::deck_out::ACTION_PERIOD_S, self.deck_action_topics());
        // The Deck tab choice's topic, for the robot's writes (A4).
        add(
            super::deck_out::ACTION_PERIOD_S,
            self.deck_selection_topic().into_iter().collect(),
        );
        // The Deck tab on the deck, if it's not the open tab.
        if self.deck_tab() != Some(self.current_tab) {
            if let Some((ty, widget)) = self.deck_plugin() {
                add(
                    props::period_s(&widget),
                    widgets::WidgetType::extra_topics(ty, &widget.properties, server),
                );
            }
            for w in self.deck_widgets() {
                let mut wanted = border::topics(&w.properties);
                let Some(topic) = w.topic() else {
                    add(props::period_s(&w), wanted);
                    continue;
                };
                wanted.push(topic.to_owned());
                if let Some(ty) = widgets::find(&w.widget_type) {
                    wanted.extend(ty.extra_topics(&w.properties, server));
                }
                add(props::period_s(&w), wanted);
            }
        }
        for (i, other) in self.layout.tabs.iter().enumerate() {
            if i == self.current_tab {
                continue;
            }
            for w in drawn(other) {
                if let Some(ty) = widgets::find(&w.widget_type) {
                    let wanted = ty.background_topics(&w.properties, server);
                    if !wanted.is_empty() {
                        add(BACKGROUND_PERIOD_S, wanted);
                    }
                }
            }
        }
        groups
    }

    /// Record the newest values of the series the open tab's widgets trace
    /// (graphs' lines), and forget what none traces any more.
    pub(super) fn record_traces(&mut self, topics: &[Topic]) {
        // Every value received since last frame, for the traced topics.
        let arrived = self.nt.take_traced();
        // Statistics since reset start again when the server comes back.
        self.traces.connected(matches!(
            self.nt.status(),
            crate::nt::ConnectionStatus::Connected { .. }
        ));
        let empty = raptaboard_layout::GridLayout::default();
        let tab = self.layout.tabs.get(self.current_tab);
        let grid = tab.map_or(&empty, |t| &t.grid_layout);
        let mut wanted = Vec::new();
        let mut fastest = f64::INFINITY;
        let mut trails = Vec::new();
        let children = grid
            .layouts
            .iter()
            .flat_map(|l| l.children.iter().map(move |w| group::with_shared(l, w)));
        // And those of the Deck tab on the deck, if it's not the open tab.
        let deck = if self.deck_tab() == Some(self.current_tab) {
            Vec::new()
        } else {
            self.deck_widgets()
        };
        for w in grid
            .containers
            .iter()
            .map(Cow::Borrowed)
            .chain(children)
            .chain(deck)
            .chain(self.step_widgets().iter().map(Cow::Borrowed))
        {
            let Some(ty) = widgets::find(&w.widget_type) else {
                continue;
            };
            let traced = ty.traced(&w);
            if !traced.is_empty() {
                fastest = fastest.min(props::period_s(&w));
                wanted.extend(traced);
            }
        }
        // Fields' trails, those on hidden tabs too.
        let everywhere = self.layout.tabs.iter().flat_map(drawn);
        for w in everywhere.chain(self.step_widgets().iter().map(Cow::Borrowed)) {
            trails.extend(widgets::find(&w.widget_type).and_then(|ty| ty.trail(&w)));
        }
        if !trails.is_empty() {
            fastest = fastest.min(TRAIL_PERIOD_S);
        }
        // Ask for every change of the traced topics, not only the newest.
        let both = wanted.iter().chain(&trails);
        let mut names: Vec<String> = both.map(|(k, _)| k.topic.clone()).collect();
        names.sort();
        names.dedup();
        let period = if fastest.is_finite() {
            fastest
        } else {
            DEFAULT_TRACE_PERIOD_S
        };
        self.nt.trace(names, period);

        let by_name: HashMap<&str, &Topic> = topics.iter().map(|t| (&*t.name, t)).collect();
        let structs = self.nt.structs();
        // A sample as a number to plot: a struct field decoded, booleans as
        // 0 and 1.
        let number_of = |key: &SeriesKey, value: &Value| -> Option<f64> {
            let value = match (&key.field, value) {
                (None, v) => Some(v.clone()),
                (Some(path), Value::Raw(bytes)) => {
                    let ty = by_name.get(key.topic.as_str())?.ty.to_string();
                    let ((schema, _), db) = structs::struct_type(&ty).zip(structs)?;
                    structs::field_value(db, schema, bytes, path)
                }
                (Some(_), _) => None,
            }?;
            match value {
                Value::Boolean(b) => Some(f64::from(u8::from(b))),
                v => format::number_of(&v),
            }
        };
        let now_us = self.nt.client().map_or(0, |c| c.now_us());
        for (key, seconds) in &wanted {
            let new = self.traces.want(key, *seconds);
            // A new line starts from the last value known, so a topic that
            // rarely changes still shows.
            if new
                && let Some(sample) = by_name
                    .get(key.topic.as_str())
                    .and_then(|t| t.value.as_ref())
                && let Some(n) = number_of(key, &sample.value)
            {
                self.traces.start_from(key, sample.local_time_us, n, now_us);
            }
        }
        for (name, sample) in &arrived {
            for (key, _) in wanted.iter().filter(|(k, _)| k.topic == **name) {
                if let Some(n) = number_of(key, &sample.value) {
                    self.traces.record(key, sample.local_time_us, n);
                }
            }
        }
        self.traces.finish_frame(now_us);

        // Where the robot was, from a value of its pose's topic.
        let place_of = |key: &SeriesKey, value: &Value| -> Option<(f64, f64)> {
            let ty = by_name.get(key.topic.as_str())?.ty.to_string();
            let pose = match (&key.field, value) {
                (None, v) => field::poses_of(v, &ty, structs),
                (Some(path), Value::Raw(bytes)) => {
                    let ((schema, _), db) = structs::struct_type(&ty).zip(structs)?;
                    let (ty, inner) = structs::nested_struct(db, schema, bytes, path)?;
                    field::poses_of(&Value::Raw(inner), &ty, structs)
                }
                (Some(_), _) => Vec::new(),
            };
            pose.first().map(|p| (p.x, p.y))
        };
        let trail = &mut self.traces.trails;
        trail.robot(self.robot.mode.map(|m| m.is_enabled()));
        for (key, seconds) in &trails {
            trail.want(key, *seconds);
            for (_, sample) in arrived.iter().filter(|(name, _)| **name == *key.topic) {
                if let Some((x, y)) = place_of(key, &sample.value) {
                    trail.record(key, sample.local_time_us, x, y);
                }
            }
            // A robot standing still sends nothing: start from where it is.
            if trail.is_empty(key)
                && let Some(sample) = by_name
                    .get(key.topic.as_str())
                    .and_then(|t| t.value.as_ref())
                && let Some((x, y)) = place_of(key, &sample.value)
            {
                trail.record(key, now_us, x, y);
            }
        }
        trail.finish_frame(now_us);
    }
}
