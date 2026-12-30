//! The Stream Deck plugged in: the deck thread ([`raptaboard_deck::Deck`]),
//! and the active Deck tab drawn for its keys each frame
//! ([`crate::deck::keys::KeyRenderer`]) and sent when its picture changed
//! (`docs/streamdeck.md` B1, B3, F1–F3), and its keys' presses written to
//! NetworkTables ([`crate::deck::action`], C1–C3, C5). The active Deck tab is
//! the top bar's choice or the robot's (A3, A4, `ui/deck_select.rs`).
//!
//! When a deck is found it shows the splash first (B6, [`crate::deck::splash`]):
//! raptaboard's icon, its gear turning, for [`DeckOut::splash_for`], then a
//! circle from the middle dissolving it into the Deck tab (with no Deck tab
//! picked, the splash stays). While NetworkTables is disconnected, a circle
//! with an X fades in and out over the keys.
//!
//! Written by Claude.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use eframe::egui;
use image::RgbImage;
use nt4::Value;
use raptaboard_deck::{Deck, DeckEvent, Grid, Press};
use raptaboard_layout::{Tab, WidgetContainer};
use raptaboard_plugin_host::deck_key_name;

use super::DashboardApp;
use crate::binding::WidgetValues;
use crate::deck::action::KeyAction;
use crate::deck::keys::{KeyRenderer, KeyWidget, key_visuals, key_widgets};
use crate::deck::model::DeckModel;
use crate::deck::splash;
use crate::grid::Item;
use crate::plugins::PluginType;
use crate::sampling::Sampler;
use crate::widgets::{self, group, list_layout};

/// The fewest milliseconds between two pictures for the deck: at most 30 a
/// second (B3).
const DECK_FRAME: Duration = Duration::from_millis(33);

/// How often the topics keys write are sent to the dashboard, seconds:
/// quickly, so a second press soon after the first reads the first's value.
pub(super) const ACTION_PERIOD_S: f64 = 0.02;

/// How long after a press the topic must still hold what the key wrote
/// (C4): longer, and the key flashes its missed-press outline.
pub(super) const CONFIRM_WITHIN: Duration = Duration::from_millis(500);

/// How long the missed-press outline shows.
pub(super) const MISSED_FLASH: Duration = Duration::from_millis(400);

/// Where a key press came from: the deck plugged in, or a click on a key of
/// the screen's Deck tab (A6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum KeySource {
    /// The Stream Deck, showing the active Deck tab.
    Deck,
    /// The window, on the open Deck tab.
    Screen,
}

/// A key's write waiting to be checked (C4).
#[derive(Debug, Clone)]
pub(super) struct Written {
    /// The Deck tab and the widget on it.
    tab: usize,
    widget: KeyWidget,
    /// What was written where, and when.
    topic: String,
    value: Value,
    at: Instant,
}

/// The writes in `pending` that are due (written [`CONFIRM_WITHIN`] before
/// `now`), taken out of it, and of those the ones that didn't take: their
/// topic doesn't hold what was written any more (robot code or another
/// client replaced it). The server doesn't send a client's own writes back,
/// so a write that took leaves the topic as it was written.
pub(super) fn missed_writes(
    pending: &mut Vec<Written>,
    values: &HashMap<&str, &Value>,
    now: Instant,
) -> Vec<(usize, KeyWidget)> {
    let (due, waiting): (Vec<Written>, Vec<Written>) = std::mem::take(pending)
        .into_iter()
        .partition(|w| now >= w.at + CONFIRM_WITHIN);
    *pending = waiting;
    due.into_iter()
        .filter(|w| {
            !values
                .get(w.topic.as_str())
                .is_some_and(|v| crate::deck::action::same(&w.value, v))
        })
        .map(|w| (w.tab, w.widget))
        .collect()
}

/// A key with a long-press action held down (C6).
#[derive(Debug, Clone)]
pub(super) struct Hold {
    /// The Deck tab and the widget on it.
    tab: usize,
    widget: KeyWidget,
    /// When it went down, and how long it's held for its long press.
    since: Instant,
    hold: Duration,
    /// Whether its long press is done: let go, it does nothing more.
    fired: bool,
}

/// A key a plugin was told went down (G2, G5).
pub(super) struct PluginKey {
    plugin: &'static PluginType,
    widget: WidgetContainer,
    /// The key as the plugin knows it, from [`deck_key_name`].
    name: String,
}

/// The disconnected sign's frames, apart: about 15 a second is smooth for
/// a slow fade.
const FADE_FRAME: Duration = Duration::from_millis(66);

/// What the app keeps for the deck.
#[derive(Default)]
pub(super) struct DeckOut {
    /// How long the splash shows when a deck is found (B6): [`splash::SPLASH_S`],
    /// none in tests that aren't about it.
    pub(super) splash_for: Duration,
    /// When the deck was found, for the splash's clock.
    found_at: Option<Instant>,
    /// Keys pressed during the splash: they end it, and their release is
    /// ignored too.
    swallowed: HashSet<u8>,
    /// Since when NetworkTables has been disconnected, for the sign's fade.
    disconnected_since: Option<Instant>,
    /// The deck thread; `None` with no deck support (tests, the plugin
    /// sandbox).
    deck: Option<Deck>,
    /// Draws the keys; made when a deck first connects.
    renderer: Option<KeyRenderer>,
    /// The deck's widgets' values, each taken once per its period.
    sampler: Sampler,
    /// The open deck's keys, while one is connected.
    pub(super) keys: Option<Grid>,
    /// When the last picture was drawn, and when drawing started (the
    /// widgets' clock).
    drawn_at: Option<Instant>,
    started: Option<Instant>,
    /// The last picture sent, so an unchanged one isn't sent again.
    sent: Option<RgbImage>,
    /// Each widget's ping-pong cycle direction, by its tab, the widget and
    /// whether it's its long press's.
    pub(super) backwards: HashMap<(usize, KeyWidget, bool), bool>,
    /// Keys with a long-press action held down (C6), on the deck or the
    /// screen.
    pub(super) holding: HashMap<(KeySource, u8), Hold>,
    /// Momentary keys held down, on the deck or the screen, and the topic
    /// each wrote `true` to.
    held: HashMap<(KeySource, u8), String>,
    /// Topics a momentary key wrote `true` to and hasn't written `false`
    /// to yet (the connection dropped before it could).
    momentary: HashSet<String>,
    /// Of those, the ones to set back to `false` once the robot's value
    /// arrives after reconnecting.
    to_release: HashSet<String>,
    /// Whether NetworkTables was connected last frame.
    was_connected: bool,
    /// Presses' writes to check, a write to a topic replacing the one
    /// before (C4).
    pub(super) pending: Vec<Written>,
    /// Keys whose press didn't take, by Deck tab and widget, and when
    /// their outline started.
    pub(super) missed: HashMap<(usize, KeyWidget), Instant>,
    /// Keys held down that a plugin was told of, and what it was told: it's
    /// told when they come up, whatever the deck shows by then.
    pub(super) plugin_keys: HashMap<(KeySource, u8), PluginKey>,
    /// The key held down on the screen's Deck tab (A6), let go when the
    /// mouse button comes up anywhere.
    pub(super) screen_key: Option<u8>,
    /// The tab the window opens once the frame's grid is done: a switch-tab
    /// key clicked on the screen opens its Deck tab there too.
    pub(super) open_after: Option<usize>,
    /// The Deck tab choice's topic: what was published and seen on it.
    pub(super) select: super::deck_select::Selection,
    /// While a deck is connected, the longest wait between two looks at
    /// its values, in milliseconds (the `deck_refresh_ms` setting): with
    /// the window hidden nothing else asks for one when a value changes.
    pub(super) refresh_ms: u32,
    /// The deck's screen brightness, 0 to 100 percent (the
    /// `deck_brightness` setting), sent to the deck thread when it starts
    /// and whenever it changes.
    pub(super) brightness: u8,
}

impl DeckOut {
    /// How it is with the deck; `None` with no deck thread.
    pub(super) fn deck_status(&self) -> Option<raptaboard_deck::Status> {
        self.deck.as_ref().map(Deck::status)
    }

    /// Forgets what keys were doing on the Deck tabs from place `first` on:
    /// other keys are there now. A momentary key still comes up.
    pub(super) fn forget_tabs_from(&mut self, first: usize) {
        self.holding.retain(|_, h| h.tab < first);
        self.backwards.retain(|(tab, ..), _| *tab < first);
        self.pending.retain(|w| w.tab < first);
        self.missed.retain(|(tab, _), _| *tab < first);
    }

    /// Nothing connected yet, looking at the deck's values at least every
    /// `ms` milliseconds once one is, at `brightness` percent.
    pub(super) fn with_settings(ms: u32, brightness: u8) -> DeckOut {
        DeckOut {
            refresh_ms: ms,
            brightness: brightness.min(100),
            splash_for: Duration::from_secs_f64(splash::SPLASH_S),
            ..DeckOut::default()
        }
    }
}

/// The topics to set back to `false` after reconnecting (C5): every topic a
/// momentary key left `true` whose key isn't held now.
pub(super) fn released_while_away(
    momentary: &HashSet<String>,
    held: &HashMap<(KeySource, u8), String>,
) -> HashSet<String> {
    momentary
        .iter()
        .filter(|t| !held.values().any(|h| h == *t))
        .cloned()
        .collect()
}

/// The widget on `tab` that deck key `key` (0 at the top left, along each
/// row) is part of: one on the tab, or one in a group on the keys.
pub(super) fn widget_at_key(tab: &Tab, keys: Grid, cell: f64, key: u8) -> Option<KeyWidget> {
    let (column, row) = (key % keys.columns, key / keys.columns);
    let (x, y) = (
        (f64::from(column) + 0.5) * cell,
        (f64::from(row) + 0.5) * cell,
    );
    KeyRenderer::key_widgets_on(tab, keys, cell)
        .into_iter()
        .rev()
        .find_map(|(w, r)| {
            ((r.x..r.x + r.width).contains(&x) && (r.y..r.y + r.height).contains(&y)).then_some(w)
        })
}

/// The widgets on `tab` that are on the deck `keys`, as they're drawn there:
/// single widgets, groups' widgets, and the children of lists on the keys.
pub(super) fn on_deck(tab: &Tab, keys: Grid, cell: f64) -> Vec<Cow<'_, WidgetContainer>> {
    let grid = &tab.grid_layout;
    let mut out: Vec<Cow<'_, WidgetContainer>> = KeyRenderer::key_widgets_on(tab, keys, cell)
        .into_iter()
        .filter_map(|(w, _)| w.get(grid))
        .collect();
    for (item, _) in KeyRenderer::on_keys(tab, keys, cell) {
        if let Item::List(i) = item
            && let Some(l) = grid.layouts.get(i)
            && !group::on_keys(l)
        {
            out.extend(
                l.children
                    .iter()
                    .filter(|w| !list_layout::is_hidden(w))
                    .map(|w| group::with_shared(l, w)),
            );
        }
    }
    out.retain(|w| widgets::find(&w.widget_type).is_some());
    out
}

impl DashboardApp {
    /// Starts looking for a Stream Deck: `ctx` is woken when something
    /// happens at the deck, to redraw.
    pub fn start_deck(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        self.use_deck(Deck::start(move || ctx.request_repaint()));
        // Ctrl+C in its terminal, or the computer shutting down, ends the
        // program without dropping the deck: leave the splash then too.
        if let Some(stopper) = self.deck_out.deck.as_ref().and_then(Deck::stopper) {
            crate::quit::when_told_to(move || stopper.stop());
        }
    }

    /// Sets the deck's brightness, 0 to 100 percent: now, on the deck if one
    /// is open, and for decks plugged in later.
    pub(super) fn set_deck_brightness(&mut self, percent: u8) {
        self.deck_out.brightness = percent.min(100);
        if let Some(deck) = &self.deck_out.deck {
            deck.set_brightness(self.deck_out.brightness);
        }
    }

    /// Uses `deck` (a pretend one, in tests) as the deck, at the set
    /// brightness, with the splash left on it at the end (B6): a deck keeps
    /// its last picture, and values from a dashboard that's gone would look
    /// live.
    pub(super) fn use_deck(&mut self, deck: Deck) {
        deck.set_brightness(self.deck_out.brightness);
        deck.set_goodbye(|keys| splash::splash(keys, splash::SPLASH_S));
        self.deck_out.deck = Some(deck);
    }

    /// The open deck's keys, while one is connected.
    #[cfg(test)]
    pub(super) fn deck_out_keys(&self) -> Option<Grid> {
        self.deck_out.keys
    }

    /// The Deck tab the deck shows: the robot's page's, while its tabs are
    /// in the layout ([`Self::with_page_keys`]), else the one chosen or the first.
    pub(super) fn deck_tab(&self) -> Option<usize> {
        self.page_deck_tab()
            .or_else(|| self.deck_choice().active(&self.layout))
    }

    /// The plugin that fills the Deck tab on the deck, if one does (G1: an
    /// empty Deck tab with the plugin's tab name), and its stand-in widget.
    pub(super) fn deck_plugin(&self) -> Option<(&'static PluginType, WidgetContainer)> {
        self.deck_out.keys?;
        let tab = self.layout.tabs.get(self.deck_tab()?)?;
        let ty = crate::plugins::tab_plugin(tab)?;
        Some((ty, crate::plugins::tab_widget(ty, tab)))
    }

    /// Tells a plugin that a key of its own went down, or came up: the one
    /// filling the deck's tab (G2), its keys counted from the deck's top left.
    /// True if the press was a plugin's, so nothing else's.
    fn press_plugin(&mut self, source: KeySource, press: Press) -> bool {
        match press {
            Press::Down(key) if source == KeySource::Deck => {
                let (Some((plugin, widget)), Some(keys), Some(tab)) =
                    (self.deck_plugin(), self.deck_out.keys, self.deck_tab())
                else {
                    return false;
                };
                let model = DeckModel::of_tab(&self.layout.tabs[tab]);
                let (column, row) = (key % keys.columns, key / keys.columns);
                // Past the keys its tab has: no one's.
                if let Some(m) = model.filter(|m| column < m.columns && row < m.rows) {
                    let name = deck_key_name(m.columns, m.rows, row * m.columns + column);
                    self.tell_plugin((source, key), plugin, widget, name);
                }
                true
            }
            Press::Down(_) => false,
            Press::Up(key) => {
                let Some(k) = self.deck_out.plugin_keys.remove(&(source, key)) else {
                    return false;
                };
                k.plugin.deck_key(&k.widget, k.name, false);
                true
            }
        }
    }

    /// Tells `plugin`, running as `widget`, that its key `name` went down,
    /// at `from`, whose release it's told of too.
    fn tell_plugin(
        &mut self,
        from: (KeySource, u8),
        plugin: &'static PluginType,
        widget: WidgetContainer,
        name: String,
    ) {
        plugin.deck_key(&widget, name.clone(), true);
        let held = PluginKey {
            plugin,
            widget,
            name,
        };
        self.deck_out.plugin_keys.insert(from, held);
    }

    /// Tells the plugin `widget`, at `at` on Deck tab `tab`, that `from`
    /// went down (G5): the key counted from the widget's own top left, so a
    /// widget two keys by two has keys 0 to 3 wherever it is.
    fn press_plugin_widget(
        &mut self,
        from: (KeySource, u8),
        tab: usize,
        at: KeyWidget,
        widget: &WidgetContainer,
    ) {
        let Some((_, keys)) = self.pressed_tab(from.0) else {
            return;
        };
        let cell = f64::from(self.layout.grid_size());
        let Some(plugin) = crate::plugins::find(&widget.widget_type) else {
            return;
        };
        let Some((_, r)) = key_widgets(&self.layout.tabs[tab])
            .into_iter()
            .find(|(w, _)| *w == at)
        else {
            return;
        };
        let count = |length: f64| (length / cell).round().max(0.0) as u8;
        let (columns, rows) = (count(r.width).max(1), count(r.height).max(1));
        let column = (from.1 % keys.columns).saturating_sub(count(r.x));
        let row = (from.1 / keys.columns).saturating_sub(count(r.y));
        let name = deck_key_name(columns, rows, row * columns + column);
        self.tell_plugin(from, plugin, widget.clone(), name);
    }

    /// The picture for the deck of the tab plugin `ty` fills, and when it
    /// wants drawing next. While the window shows the plugin too, the deck
    /// shows the same pictures: they're only asked for here when it doesn't
    /// (another tab open, or the window hidden), at the deck's own size.
    fn plugin_picture(
        &mut self,
        ctx: &egui::Context,
        (ty, widget): &(&'static PluginType, WidgetContainer),
        keys: Grid,
        values: &HashMap<&str, &Value>,
        seconds: f64,
    ) -> (RgbImage, Option<Duration>) {
        let hidden = ctx.input(|i| i.viewport().visible()) == Some(false);
        let on_screen = !hidden
            && self.tab_plugin().is_some_and(|t| std::ptr::eq(t, *ty))
            && self
                .tab()
                .is_some_and(|t| crate::plugins::tab_widget(ty, t).properties == widget.properties);
        let model = self
            .deck_tab()
            .and_then(|i| DeckModel::of_tab(&self.layout.tabs[i]))
            .unwrap_or(DeckModel::of(""));
        let effects = RefCell::new(Vec::new());
        let mut next = None;
        if !on_screen {
            let frame = widgets::Frame {
                traces: &self.traces,
                now_us: self.nt.client().map_or(0, |c| c.now_us()),
                others: values,
                connected: self.nt_connected(),
                effects: &effects,
                structs: self.nt.structs(),
                units: self.nt.units(),
            };
            let place = widgets::Place {
                locked: true,
                ..Default::default()
            };
            let size = egui::vec2(f32::from(model.columns), f32::from(model.rows))
                * keys.key_pixels as f32;
            let live = frame.live(None, place);
            next = ty
                .run_for_deck(ctx, widget, &live, size, &key_visuals())
                .map(|at| at.saturating_duration_since(Instant::now()));
        }
        for effect in effects.into_inner() {
            self.apply_effect(effect);
        }
        let renderer = self.deck_out.renderer.get_or_insert_with(KeyRenderer::new);
        let picture = ty.with_latest(ctx, widget, |latest| {
            if let Some(stopped) = &latest.stopped {
                let text = format!("Plugin stopped: {}", stopped.reason);
                return renderer.draw_message(keys, &text, seconds);
            }
            let shapes = latest.picture.as_ref().map_or(&[][..], |p| &p.shapes);
            let size = latest.picture_size.into();
            renderer.draw_plugin(keys, model, shapes, size, latest.picture_number, seconds)
        });
        let (width, height) = keys.picture_size();
        (
            picture.unwrap_or_else(|| RgbImage::new(width, height)),
            next,
        )
    }

    /// The widgets the deck shows now, for subscribing their topics and
    /// recording their graphs: none with no deck connected.
    pub(super) fn deck_widgets(&self) -> Vec<Cow<'_, WidgetContainer>> {
        let (Some(keys), Some(i)) = (self.deck_out.keys, self.deck_tab()) else {
            return Vec::new();
        };
        let cell = f64::from(self.layout.grid_size());
        self.layout
            .tabs
            .get(i)
            .map_or_else(Vec::new, |tab| on_deck(tab, keys, cell))
    }

    /// The topics the deck's press actions write, so a press knows the
    /// value now (a cycle's place, a toggle's), at [`ACTION_PERIOD_S`]; and
    /// the open Deck tab's, so its lit keys show on screen with no deck.
    pub(super) fn deck_action_topics(&self) -> Vec<String> {
        let open: Vec<Cow<'_, WidgetContainer>> = self
            .tab()
            .filter(|t| t.deck_model().is_some())
            .map_or_else(Vec::new, |t| {
                key_widgets(t)
                    .into_iter()
                    .filter_map(|(w, _)| w.get(&t.grid_layout))
                    .collect()
            });
        let mut topics: Vec<String> = self
            .deck_widgets()
            .iter()
            .chain(&open)
            .map(|w| w.as_ref())
            .flat_map(action_topics)
            .collect();
        topics.sort();
        topics.dedup();
        topics
    }

    /// The Deck tab a press from `source` acts on, and its keys: the deck's
    /// tab on the deck plugged in, or the open tab if it's a Deck tab.
    fn pressed_tab(&self, source: KeySource) -> Option<(usize, Grid)> {
        match source {
            KeySource::Deck => Some((self.deck_tab()?, self.deck_out.keys?)),
            KeySource::Screen => {
                let model = crate::deck::model::DeckModel::of_tab(self.tab()?)?;
                Some((self.current_tab, model.grid()))
            }
        }
    }

    /// A key went down or came up, on the deck or the screen (`source`):
    /// writes what its widget's press action says. Ignored while
    /// NetworkTables isn't connected (C5): presses are never queued. A key
    /// switching the Deck tab works without a robot. A key with a long-press
    /// action (C6) waits: let go before its hold time it does its press,
    /// held that long its long press ([`Self::fire_holds`]).
    pub(super) fn press_key(
        &mut self,
        source: KeySource,
        press: Press,
        values: &HashMap<&str, &Value>,
    ) {
        if self.press_plugin(source, press) {
            return;
        }
        match press {
            Press::Up(key) => {
                if let Some(hold) = self.deck_out.holding.remove(&(source, key)) {
                    if !hold.fired
                        && let Some(widget) = self.hold_widget(&hold)
                        && let Some(action) = KeyAction::of(&widget)
                    {
                        let at = (hold.tab, hold.widget, false);
                        self.do_action(source, key, at, &widget, &action, values);
                        // A plugin's key with a long press: down and up at once.
                        self.press_plugin(source, Press::Up(key));
                    }
                    return;
                }
                if !self.nt_connected() {
                    return;
                }
                // A momentary key writes `false` to what it set `true`
                // (not checked: the `true` was).
                let Some(topic) = self.deck_out.held.remove(&(source, key)) else {
                    return;
                };
                self.deck_out.pending.retain(|w| w.topic != topic);
                self.write_from_deck(&topic, Value::Boolean(false), None);
            }
            Press::Down(key) => {
                let Some((tab_index, index, widget)) = self.widget_on_key(source, key) else {
                    return;
                };
                if KeyAction::long_of(&widget).is_some() {
                    self.deck_out.holding.insert(
                        (source, key),
                        Hold {
                            tab: tab_index,
                            widget: index,
                            since: Instant::now(),
                            hold: crate::deck::action::hold_time(&widget.properties),
                            fired: false,
                        },
                    );
                    return;
                }
                let Some(action) = KeyAction::of(&widget) else {
                    return;
                };
                self.do_action(
                    source,
                    key,
                    (tab_index, index, false),
                    &widget,
                    &action,
                    values,
                );
            }
        }
    }

    /// A key `key` on `source` asked for its long press at once (C6): a
    /// right-click on the screen's Deck tab, which is also how a Mac's
    /// touchscreen sends a long touch (it decides that itself, sending no
    /// left button). The long press now, nothing when it comes up; a key
    /// with no long press goes down as for a press instead (a momentary key
    /// held till it comes up).
    pub(super) fn long_press_key(
        &mut self,
        source: KeySource,
        key: u8,
        values: &HashMap<&str, &Value>,
    ) {
        let Some((tab, index, widget)) = self.widget_on_key(source, key) else {
            return;
        };
        let Some(long) = KeyAction::long_of(&widget) else {
            self.press_key(source, Press::Down(key), values);
            return;
        };
        let hold = Hold {
            tab,
            widget: index,
            since: Instant::now(),
            hold: Duration::ZERO,
            fired: true,
        };
        self.deck_out.holding.insert((source, key), hold);
        self.do_action(source, key, (tab, index, true), &widget, &long, values);
    }

    /// The widget on key `key` of the Deck tab `source` shows: the tab, the
    /// widget and its settings now.
    fn widget_on_key(
        &self,
        source: KeySource,
        key: u8,
    ) -> Option<(usize, KeyWidget, WidgetContainer)> {
        let (tab_index, keys) = self.pressed_tab(source)?;
        let cell = f64::from(self.layout.grid_size());
        let tab = &self.layout.tabs[tab_index];
        let index = widget_at_key(tab, keys, cell, key)?;
        let widget = index.get(&tab.grid_layout)?.into_owned();
        Some((tab_index, index, widget))
    }

    /// The widget a held key is on, if it's still there.
    fn hold_widget(&self, hold: &Hold) -> Option<WidgetContainer> {
        let tab = self.layout.tabs.get(hold.tab)?;
        Some(hold.widget.get(&tab.grid_layout)?.into_owned())
    }

    /// Does the long press of keys held their hold time (C6), once each,
    /// while still down. Each frame, from the deck's and the screen's
    /// input.
    pub(super) fn fire_holds(&mut self, values: &HashMap<&str, &Value>) {
        let now = Instant::now();
        let due: Vec<((KeySource, u8), Hold)> = self
            .deck_out
            .holding
            .iter_mut()
            .filter(|(_, h)| !h.fired && now >= h.since + h.hold)
            .map(|(k, h)| {
                h.fired = true;
                (*k, h.clone())
            })
            .collect();
        for ((source, key), hold) in due {
            if let Some(widget) = self.hold_widget(&hold)
                && let Some(action) = KeyAction::long_of(&widget)
            {
                let at = (hold.tab, hold.widget, true);
                self.do_action(source, key, at, &widget, &action, values);
            }
        }
    }

    /// How far each key held on Deck tab `tab` is to its long press, 0 to
    /// 1, by widget: its ring's progress (C6). Keys whose long press is
    /// done aren't in it.
    pub(super) fn hold_progress(&self, tab: usize) -> Vec<(KeyWidget, f32)> {
        let now = Instant::now();
        self.deck_out
            .holding
            .values()
            .filter(|h| h.tab == tab && !h.fired)
            .map(|h| {
                let p = (now - h.since).as_secs_f32() / h.hold.as_secs_f32().max(0.001);
                (h.widget, p.min(1.0))
            })
            .collect()
    }

    /// Does `action`, the press (`at.2` false) or long press of `widget`, on
    /// Deck tab `at.0`'s widget `at.1`, from `key` on `source`.
    fn do_action(
        &mut self,
        source: KeySource,
        key: u8,
        at: (usize, KeyWidget, bool),
        widget: &WidgetContainer,
        action: &KeyAction,
        values: &HashMap<&str, &Value>,
    ) {
        let (tab_index, index, long) = at;
        if let Some(name) = action.switches_to() {
            let name = name.to_owned();
            self.select_deck_tab_named(&name);
            // Clicked on the screen, the window follows, as the deck
            // does for a key pressed there.
            if source == KeySource::Screen {
                self.deck_out.open_after = crate::deck::choice::deck_tabs(&self.layout)
                    .into_iter()
                    .find(|&i| self.layout.tabs[i].name == name);
            }
            return;
        }
        if !self.nt_connected() {
            return;
        }
        if action.kind == crate::deck::action::Kind::Plugin {
            self.press_plugin_widget((source, key), tab_index, index, widget);
            return;
        }
        if action.kind == crate::deck::action::Kind::CycleEnum {
            let Some((topic, value, ty)) = crate::deck::action::enum_step(widget, values) else {
                return;
            };
            self.write_pending(tab_index, index, topic, value, ty);
            return;
        }
        let Some(topic) = action.target(widget).map(str::to_owned) else {
            self.status = format!("\"{}\" has no topic to write to", widget.title);
            return;
        };
        let backwards = self
            .deck_out
            .backwards
            .entry((tab_index, index, long))
            .or_default();
        let Some(value) = action.press(values.get(topic.as_str()).copied(), backwards) else {
            return;
        };
        if action.release().is_some() {
            self.deck_out.held.insert((source, key), topic.clone());
            self.deck_out.momentary.insert(topic.clone());
        }
        let ty = action.publish_as();
        self.write_pending(tab_index, index, topic, value, ty);
    }

    /// Writes a key press's `value` to `topic` (as [`Self::write_from_deck`])
    /// and, if sent, watches for it being replaced ([`Written`]).
    fn write_pending(
        &mut self,
        tab: usize,
        widget: KeyWidget,
        topic: String,
        value: Value,
        ty: Option<nt4::NtType>,
    ) {
        if self.write_from_deck(&topic, value.clone(), ty) {
            let pending = &mut self.deck_out.pending;
            pending.retain(|w| w.topic != topic);
            pending.push(Written {
                tab,
                widget,
                topic,
                value,
                at: Instant::now(),
            });
        }
    }

    /// Writes `value` to `topic` (publishing it as `ty` if nobody has, when
    /// given), or says why it can't in the status line with the alert tone.
    /// Whether it was sent.
    fn write_from_deck(&mut self, topic: &str, value: Value, ty: Option<nt4::NtType>) -> bool {
        let released = value == Value::Boolean(false);
        let result = match ty {
            Some(ty) => self.nt.write_or_publish(topic, value, ty),
            None => self.nt.write(topic, value),
        };
        match result {
            Ok(()) => {
                if released {
                    self.deck_out.momentary.remove(topic);
                }
                true
            }
            Err(why) => {
                self.status = format!("Stream Deck: {why}");
                if self.alert_sound {
                    self.sound.play();
                }
                false
            }
        }
    }

    /// Checks presses' writes that are due (C4), starting the outline of
    /// any that didn't take, and ends outlines that have shown long enough.
    /// Writes not checked when the connection drops are dropped (C5).
    fn check_presses(&mut self, values: &HashMap<&str, &Value>, now: Instant) {
        if !self.nt_connected() {
            self.deck_out.pending.clear();
        }
        for key in missed_writes(&mut self.deck_out.pending, values, now) {
            self.deck_out.missed.insert(key, now);
        }
        self.deck_out
            .missed
            .retain(|_, at| now < *at + MISSED_FLASH);
    }

    /// The keys flashing their missed-press outline on Deck tab `tab`, by
    /// widget index.
    pub(super) fn missed_keys(&self, tab: usize) -> Vec<KeyWidget> {
        self.deck_out
            .missed
            .keys()
            .filter(|(t, _)| *t == tab)
            .map(|(_, w)| *w)
            .collect()
    }

    /// Whether the deck's splash is showing at `now` (B6).
    fn splashing(&self, now: Instant) -> bool {
        self.deck_out
            .found_at
            .is_some_and(|at| now < at + self.deck_out.splash_for)
    }

    pub(super) fn nt_connected(&self) -> bool {
        matches!(
            self.nt.status(),
            crate::nt::ConnectionStatus::Connected { .. }
        )
    }

    /// After reconnecting, sets momentary topics left `true` back to `false`
    /// once the robot's value is known (C5): only if it's still `true`.
    fn release_after_reconnect(&mut self, values: &HashMap<&str, &Value>) {
        let connected = self.nt_connected();
        if connected && !self.deck_out.was_connected {
            self.deck_out.to_release =
                released_while_away(&self.deck_out.momentary, &self.deck_out.held);
        }
        self.deck_out.was_connected = connected;
        if !connected {
            return;
        }
        let known: Vec<String> = self
            .deck_out
            .to_release
            .iter()
            .filter(|t| values.contains_key(t.as_str()))
            .cloned()
            .collect();
        for topic in known {
            self.deck_out.to_release.remove(&topic);
            if values.get(topic.as_str()) == Some(&&Value::Boolean(true)) {
                let _ = self.write_from_deck(&topic, Value::Boolean(false), None);
            } else {
                // A reboot, or robot code reset it: left alone.
                self.deck_out.momentary.remove(&topic);
            }
        }
    }

    /// The deck's work for one frame, from [`eframe::App::logic`]: before
    /// each frame, and while the window is hidden (eframe draws nothing
    /// then). Hidden, the graphs the deck shows are recorded here too, as
    /// the frame isn't doing it.
    pub(super) fn deck_tick(&mut self, ctx: &egui::Context) {
        self.sync_deck_selection();
        if self.deck_out.deck.is_none() {
            return;
        }
        self.follow_page_keys();
        self.with_page_keys(|app| app.deck_frame(ctx));
    }

    /// [`Self::deck_tick`], with the robot's page's keys among the Deck tabs.
    fn deck_frame(&mut self, ctx: &egui::Context) {
        let topics = self.nt.topics();
        let hidden = ctx.input(|i| i.viewport().visible()) == Some(false);
        if hidden {
            self.nt.update_structs(&topics);
            self.record_traces(&topics);
        }
        let values: HashMap<&str, &Value> = topics
            .iter()
            .filter_map(|t| Some((&*t.name, &t.value.as_ref()?.value)))
            .collect();
        self.show_on_deck(ctx, &values);
    }

    /// The picture for the deck of Deck tab `tab`'s widgets, and when one is
    /// due its next value.
    fn widgets_picture(
        &mut self,
        ctx: &egui::Context,
        tab: usize,
        keys: Grid,
        values: &HashMap<&str, &Value>,
        now: Instant,
        seconds: f64,
    ) -> (RgbImage, Option<Duration>) {
        let cell = f64::from(self.layout.grid_size());
        let missed = self.missed_keys(tab);
        let holding = self.hold_progress(tab);
        let sampler = RefCell::new(std::mem::take(&mut self.deck_out.sampler));
        // Widgets' tones and other effects come from the screen's copies;
        // plugins have one copy, which the window looks after while it shows
        // this tab, and the deck while it doesn't.
        let effects = RefCell::new(Vec::new());
        let asked = RefCell::new(Vec::new());
        let hidden = ctx.input(|i| i.viewport().visible()) == Some(false);
        let follow = !hidden && self.current_tab == tab;
        let deck_plugins: Vec<(&'static PluginType, WidgetContainer)> = if follow {
            Vec::new()
        } else {
            self.deck_widgets()
                .into_iter()
                .filter_map(|w| Some((crate::plugins::find(&w.widget_type)?, w.into_owned())))
                .collect()
        };
        let picture = {
            let bound =
                WidgetValues::new(&sampler, values, self.nt.structs(), self.nt.units(), now);
            let frame = widgets::Frame {
                traces: &self.traces,
                now_us: self.nt.client().map_or(0, |c| c.now_us()),
                others: values,
                connected: matches!(
                    self.nt.status(),
                    crate::nt::ConnectionStatus::Connected { .. }
                ),
                effects: &effects,
                structs: self.nt.structs(),
                units: self.nt.units(),
            };
            let renderer = self.deck_out.renderer.get_or_insert_with(KeyRenderer::new);
            renderer.share_plugins(ctx, follow);
            let asks = widgets::Frame {
                effects: &asked,
                ..frame
            };
            for (ty, widget) in &deck_plugins {
                ty.carry_out_for_deck(ctx, widget, &asks.live(None, Default::default()));
            }
            renderer.missed = missed;
            renderer.holding = holding;
            renderer.draw(
                &self.layout.tabs[tab],
                keys,
                cell,
                &frame,
                &|w| bound.of(w),
                seconds,
            )
        };
        let mut sampler = sampler.into_inner();
        let next_value = sampler.finish_frame(now);
        self.deck_out.sampler = sampler;
        for effect in asked.into_inner() {
            self.apply_effect(effect);
        }
        (picture, next_value)
    }

    /// Once a frame: takes the deck's news, and draws the active Deck tab
    /// for its keys (at most [`DECK_FRAME`] apart), sending the picture if
    /// it changed. `values` are the topics' newest values.
    pub(super) fn show_on_deck(&mut self, ctx: &egui::Context, values: &HashMap<&str, &Value>) {
        let Some(deck) = &self.deck_out.deck else {
            return;
        };
        let events = deck.events();
        self.release_after_reconnect(values);
        self.check_presses(values, Instant::now());
        for event in events {
            match event {
                DeckEvent::Connected(found) => {
                    self.deck_out.keys = Some(Grid::of(found.kind));
                    self.deck_out.sent = None;
                    // The splash first, each time a deck is found.
                    self.deck_out.found_at = Some(Instant::now());
                    self.deck_out.swallowed.clear();
                }
                DeckEvent::Disconnected(_) => {
                    self.deck_out.keys = None;
                    // Held keys with a long press do nothing more.
                    self.deck_out
                        .holding
                        .retain(|(from, _), _| *from != KeySource::Deck);
                    // Keys held can't come up now: let them go.
                    let held: Vec<u8> = self
                        .deck_out
                        .held
                        .keys()
                        .filter(|(from, _)| *from == KeySource::Deck)
                        .map(|(_, key)| *key)
                        .collect();
                    let plugin: Vec<u8> = self
                        .deck_out
                        .plugin_keys
                        .keys()
                        .filter(|(from, _)| *from == KeySource::Deck)
                        .map(|(_, key)| *key)
                        .collect();
                    for key in held.into_iter().chain(plugin) {
                        self.press_key(KeySource::Deck, Press::Up(key), values);
                    }
                }
                DeckEvent::ElgatoRunning(true) => {
                    self.status =
                        "Elgato's Stream Deck app is running: quit it to use the deck here"
                            .to_owned();
                }
                // A press during the splash ends it, and does nothing else.
                DeckEvent::Press(Press::Down(key)) if self.splashing(Instant::now()) => {
                    self.deck_out.found_at = None;
                    self.deck_out.swallowed.insert(key);
                }
                DeckEvent::Press(Press::Up(key)) if self.deck_out.swallowed.remove(&key) => {}
                DeckEvent::Press(press) => self.press_key(KeySource::Deck, press, values),
                DeckEvent::ElgatoRunning(false) => {}
            }
        }
        self.fire_holds(values);
        let Some(deck) = &self.deck_out.deck else {
            return;
        };
        let Some(keys) = self.deck_out.keys else {
            return;
        };
        let now = Instant::now();
        if let Some(at) = self.deck_out.drawn_at
            && now < at + DECK_FRAME
        {
            ctx.request_repaint_after(at + DECK_FRAME - now);
            return;
        }
        self.deck_out.drawn_at = Some(now);
        // The splash: while it runs, and for good with no Deck tab picked.
        let since_found = self.deck_out.found_at.map_or(Duration::MAX, |at| now - at);
        let tab = self.deck_tab();
        if self.splashing(now) || tab.is_none() {
            let t = since_found.min(self.deck_out.splash_for).as_secs_f64();
            let picture = splash::splash(keys, t);
            if self.deck_out.sent.as_ref() != Some(&picture) {
                deck.show(picture.clone());
                self.deck_out.sent = Some(picture);
            }
            if self.splashing(now) {
                ctx.request_repaint_after(DECK_FRAME);
            }
            return;
        }
        let Some(tab) = tab else { return };
        let started = *self.deck_out.started.get_or_insert(now);
        let seconds = (now - started).as_secs_f64();
        let plugin = self.deck_plugin();
        let (mut picture, next_value) = match &plugin {
            Some(plugin) => self.plugin_picture(ctx, plugin, keys, values, seconds),
            None => self.widgets_picture(ctx, tab, keys, values, now, seconds),
        };
        let Some(deck) = &self.deck_out.deck else {
            return;
        };
        // The splash's end: a circle from the middle showing the tab.
        let reveal = Duration::from_secs_f64(splash::REVEAL_S);
        let revealing =
            !self.deck_out.splash_for.is_zero() && since_found < self.deck_out.splash_for + reveal;
        if revealing {
            let progress =
                (since_found - self.deck_out.splash_for).as_secs_f64() / splash::REVEAL_S;
            let from = splash::splash(keys, self.deck_out.splash_for.as_secs_f64());
            picture = splash::reveal(&from, &picture, progress);
        }
        // Disconnected: the sign over the keys, fading in and out. Not over a
        // plugin's tab: a game needs no robot, and nothing there is a value.
        let connected = self.nt_connected() || plugin.is_some();
        if connected {
            self.deck_out.disconnected_since = None;
        } else {
            let since = *self.deck_out.disconnected_since.get_or_insert(now);
            splash::disconnected(&mut picture, keys, (now - since).as_secs_f64());
        }
        if self.deck_out.sent.as_ref() != Some(&picture) {
            deck.show(picture.clone());
            self.deck_out.sent = Some(picture);
        }
        // Drawn again when a widget is due a value or animates, and at
        // least every DECK_IDLE for values that change.
        let redraw = self
            .deck_out
            .renderer
            .as_ref()
            .and_then(KeyRenderer::wants_redraw);
        let idle = Duration::from_millis(u64::from(self.deck_out.refresh_ms));
        // And when a press is due its check, or an outline its end.
        let checks = self
            .deck_out
            .pending
            .iter()
            .map(|w| w.at + CONFIRM_WITHIN)
            .chain(self.deck_out.missed.values().map(|at| *at + MISSED_FLASH))
            .min()
            .map(|at| at.saturating_duration_since(now));
        // And the splash's end, a held key's ring and the disconnected
        // sign, which move.
        let moving = if revealing || !self.hold_progress(tab).is_empty() {
            Some(DECK_FRAME)
        } else if !connected {
            Some(FADE_FRAME)
        } else {
            None
        };
        let wait = [next_value, redraw, checks, moving]
            .into_iter()
            .flatten()
            .fold(idle, Duration::min);
        ctx.request_repaint_after(wait.max(DECK_FRAME));
    }
}

/// The topics `widget`'s press action needs the values of: the one it
/// writes, and for an enum's next state (C7), where its names come from.
fn action_topics(widget: &WidgetContainer) -> Vec<String> {
    let Some(action) = KeyAction::of(widget) else {
        return Vec::new();
    };
    let mut topics: Vec<String> = action
        .target(widget)
        .map(str::to_owned)
        .into_iter()
        .collect();
    if action.kind == crate::deck::action::Kind::CycleEnum {
        use crate::widgets::builtin::enums;
        topics.extend(enums::states_topics(widget));
        // A chooser's states_topics already hold both formats' pick topics,
        // so which one it sends to doesn't matter here.
        topics.extend(enums::sends_to(widget, &|_| false).map(|(t, _)| t));
    }
    topics
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use raptaboard_deck::Kind;
    use raptaboard_layout::{LayoutContainer, Rect};

    fn at(column: f64, row: f64, wide: f64, high: f64) -> Rect {
        Rect {
            x: column * 128.0,
            y: row * 128.0,
            width: wide * 128.0,
            height: high * 128.0,
        }
    }

    fn widget(title: &str, ty: &str, rect: Rect) -> WidgetContainer {
        let mut properties = serde_json::Map::new();
        properties.insert("topic".into(), format!("/Test/{title}").into());
        WidgetContainer {
            title: title.into(),
            rect,
            widget_type: ty.into(),
            properties,
            extra: Default::default(),
        }
    }

    fn container(ty: &str, rect: Rect, children: Vec<WidgetContainer>) -> LayoutContainer {
        LayoutContainer {
            title: ty.into(),
            rect,
            layout_type: ty.into(),
            properties: Default::default(),
            children,
            extra: Default::default(),
        }
    }

    /// A Deck tab with a widget, a list and a group on the keys, and a
    /// parked list.
    fn tab() -> Tab {
        let mut tab = Tab::new_deck("Deck", "mk2");
        let mut hidden = widget("hidden", "Text Display", at(0.0, 0.0, 1.0, 1.0));
        hidden
            .properties
            .insert(list_layout::HIDDEN.into(), true.into());
        tab.grid_layout.containers = vec![
            widget("single", "Boolean Box", at(0.0, 0.0, 1.0, 1.0)),
            widget("unknown", "Not A Widget Type", at(1.0, 0.0, 1.0, 1.0)),
        ];
        tab.grid_layout.layouts = vec![
            container(
                list_layout::TYPE_NAME,
                at(2.0, 0.0, 1.0, 2.0),
                vec![
                    widget("in list", "Text Display", at(0.0, 0.0, 1.0, 1.0)),
                    hidden,
                ],
            ),
            container(
                group::TYPE_NAME,
                at(3.0, 0.0, 2.0, 2.0),
                vec![widget("in group", "Boolean Box", at(0.0, 0.0, 1.0, 1.0))],
            ),
            container(
                list_layout::TYPE_NAME,
                at(5.0, 0.0, 1.0, 2.0),
                vec![widget("parked", "Text Display", at(0.0, 0.0, 1.0, 1.0))],
            ),
        ];
        // As the app keeps groups on Deck tabs: on keys.
        crate::deck::model::fit_key_groups(&mut tab.grid_layout, 128.0);
        tab
    }

    #[test]
    fn writes_are_checked_once_due_and_missed_if_the_topic_changed() {
        let start = Instant::now();
        let written = |widget, topic: &str, value, after_ms| Written {
            tab: 1,
            widget: KeyWidget::Widget(widget),
            topic: topic.into(),
            value,
            at: start + Duration::from_millis(after_ms),
        };
        let mut pending = vec![
            written(0, "/kept", Value::Boolean(true), 0),
            written(1, "/replaced", Value::Double(2.0), 0),
            written(2, "/gone", Value::Double(2.0), 0),
            written(3, "/later", Value::Boolean(true), 300),
        ];
        let (yes, one, no) = (Value::Boolean(true), Value::Int(1), Value::Boolean(false));
        let values = HashMap::from([("/kept", &yes), ("/replaced", &one), ("/later", &no)]);
        // Not yet due: nothing.
        let early = start + Duration::from_millis(100);
        assert!(missed_writes(&mut pending, &values, early).is_empty());
        assert_eq!(pending.len(), 4);
        // Due: the replaced and the gone ones missed; the later one waits.
        let due = start + CONFIRM_WITHIN;
        assert_eq!(
            missed_writes(&mut pending, &values, due),
            [(1, KeyWidget::Widget(1)), (1, KeyWidget::Widget(2))]
        );
        assert_eq!(pending.len(), 1);
        let after = start + CONFIRM_WITHIN + Duration::from_millis(300);
        assert_eq!(
            missed_writes(&mut pending, &values, after),
            [(1, KeyWidget::Widget(3))]
        );
        assert!(pending.is_empty());
    }

    #[test]
    fn the_decks_widgets_include_lists_and_groups_on_its_keys() {
        let tab = tab();
        let titles: Vec<String> = on_deck(&tab, Grid::of(Kind::Mk2), 128.0)
            .iter()
            .map(|w| w.title.clone())
            .collect();
        // Not the unknown type, the hidden child or the parked list's.
        assert_eq!(titles, ["single", "in group", "in list"]);
    }

    #[test]
    fn a_key_in_a_group_presses_the_groups_widget_on_it() {
        let tab = tab();
        let mk2 = Grid::of(Kind::Mk2);
        assert_eq!(
            widget_at_key(&tab, mk2, 128.0, 0),
            Some(KeyWidget::Widget(0))
        );
        // The group's first key (the tab's fourth) holds its widget.
        assert_eq!(
            widget_at_key(&tab, mk2, 128.0, 3),
            Some(KeyWidget::Child { group: 1, child: 0 })
        );
        // Its other keys are empty; the list's widgets aren't on keys.
        assert_eq!(widget_at_key(&tab, mk2, 128.0, 4), None);
        assert_eq!(widget_at_key(&tab, mk2, 128.0, 2), None);
        let child = KeyWidget::Child { group: 1, child: 0 };
        assert_eq!(child.get(&tab.grid_layout).unwrap().title, "in group");
        assert!(
            KeyWidget::Child { group: 1, child: 5 }
                .get(&tab.grid_layout)
                .is_none()
        );
    }

    #[test]
    fn lists_and_groups_draw_on_the_keys() {
        let tab = tab();
        let traces = crate::traces::Traces::default();
        let others = HashMap::new();
        let effects = RefCell::new(Vec::new());
        let frame = widgets::Frame {
            traces: &traces,
            now_us: 0,
            others: &others,
            connected: false,
            effects: &effects,
            structs: None,
            units: None,
        };
        let picture =
            KeyRenderer::new().draw(&tab, Grid::of(Kind::Mk2), 128.0, &frame, &|_| None, 0.0);
        // The list's card isn't black, nor the group's widget's; the
        // group itself draws nothing on its empty keys.
        let lit = |x: u32, y: u32| picture.get_pixel(x, y).0 != [0, 0, 0];
        assert!(lit(2 * 72 + 36, 72), "the list");
        assert!(lit(3 * 72 + 36, 36), "the group's widget");
        assert!(!lit(4 * 72 + 36, 72 + 36), "the group's empty key");
    }
}
