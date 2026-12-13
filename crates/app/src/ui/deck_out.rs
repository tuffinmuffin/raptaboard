//! The Stream Deck plugged in: the deck thread ([`raptaboard_deck::Deck`]),
//! and the active Deck tab drawn for its keys each frame
//! ([`crate::deck::keys::KeyRenderer`]) and sent when its picture changed
//! (`docs/streamdeck.md` B1, B3, F1–F3). The active Deck tab is the
//! layout's first, until the top bar's choice (A3) comes.
//!
//! Written by Claude.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui;
use image::RgbImage;
use nt4::Value;
use raptaboard_deck::{Deck, DeckEvent, Grid};
use raptaboard_layout::{Tab, WidgetContainer};

use super::DashboardApp;
use crate::binding::WidgetValues;
use crate::deck::keys::KeyRenderer;
use crate::grid::Item;
use crate::sampling::Sampler;
use crate::widgets::{self, group, list_layout};

/// The fewest milliseconds between two pictures for the deck: at most 30 a
/// second (B3).
const DECK_FRAME: Duration = Duration::from_millis(33);

/// What the app keeps for the deck.
#[derive(Default)]
pub(super) struct DeckOut {
    /// The deck thread; `None` with no deck support (tests, the plugin
    /// sandbox).
    deck: Option<Deck>,
    /// Draws the keys; made when a deck first connects.
    renderer: Option<KeyRenderer>,
    /// The deck's widgets' values, each taken once per its period.
    sampler: Sampler,
    /// The open deck's keys, while one is connected.
    keys: Option<Grid>,
    /// When the last picture was drawn, and when drawing started (the
    /// widgets' clock).
    drawn_at: Option<Instant>,
    started: Option<Instant>,
    /// The last picture sent, so an unchanged one isn't sent again.
    sent: Option<RgbImage>,
}

/// The widgets on `tab` that are on the deck `keys`, as they're drawn there:
/// single widgets, and the children of lists and groups on the keys.
pub(super) fn on_deck(tab: &Tab, keys: Grid, cell: f64) -> Vec<Cow<'_, WidgetContainer>> {
    let grid = &tab.grid_layout;
    let mut out = Vec::new();
    for (item, _) in KeyRenderer::on_keys(tab, keys, cell) {
        match item {
            Item::Widget(i) => out.extend(grid.containers.get(i).map(Cow::Borrowed)),
            Item::List(i) => {
                if let Some(l) = grid.layouts.get(i) {
                    out.extend(
                        l.children
                            .iter()
                            .filter(|w| !list_layout::is_hidden(w))
                            .map(|w| group::with_shared(l, w)),
                    );
                }
            }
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
        self.deck_out.deck = Some(Deck::start(move || ctx.request_repaint()));
    }

    /// Uses `deck` (a pretend one, in tests) as the deck.
    #[cfg(test)]
    pub(super) fn use_deck(&mut self, deck: Deck) {
        self.deck_out.deck = Some(deck);
    }

    /// The open deck's keys, while one is connected.
    #[cfg(test)]
    pub(super) fn deck_out_keys(&self) -> Option<Grid> {
        self.deck_out.keys
    }

    /// The Deck tab the deck shows: the layout's first.
    pub(super) fn deck_tab(&self) -> Option<usize> {
        self.layout
            .tabs
            .iter()
            .position(|t| crate::deck::model::DeckModel::of_tab(t).is_some())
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

    /// Once a frame: takes the deck's news, and draws the active Deck tab
    /// for its keys (at most [`DECK_FRAME`] apart), sending the picture if
    /// it changed. `values` are the topics' newest values.
    pub(super) fn show_on_deck(&mut self, ctx: &egui::Context, values: &HashMap<&str, &Value>) {
        let Some(deck) = &self.deck_out.deck else {
            return;
        };
        for event in deck.events() {
            match event {
                DeckEvent::Connected(found) => {
                    self.deck_out.keys = Some(Grid::of(found.kind));
                    self.deck_out.sent = None;
                }
                DeckEvent::Disconnected(_) => self.deck_out.keys = None,
                DeckEvent::ElgatoRunning(true) => {
                    self.status =
                        "Elgato's Stream Deck app is running: quit it to use the deck here"
                            .to_owned();
                }
                // Presses do things from the next step (C).
                DeckEvent::ElgatoRunning(false) | DeckEvent::Press(_) => {}
            }
        }
        let (Some(keys), Some(tab)) = (self.deck_out.keys, self.deck_tab()) else {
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
        let started = *self.deck_out.started.get_or_insert(now);
        let cell = f64::from(self.layout.grid_size());
        let sampler = RefCell::new(std::mem::take(&mut self.deck_out.sampler));
        // Widgets' tones and other effects come from the screen's copies.
        let effects = RefCell::new(Vec::new());
        let picture = {
            let bound = WidgetValues::new(&sampler, values, self.nt.structs(), now);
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
            };
            let renderer = self.deck_out.renderer.get_or_insert_with(KeyRenderer::new);
            renderer.draw(
                &self.layout.tabs[tab],
                keys,
                cell,
                &frame,
                &|w| bound.of(w),
                (now - started).as_secs_f64(),
            )
        };
        let mut sampler = sampler.into_inner();
        let next_value = sampler.finish_frame(now);
        self.deck_out.sampler = sampler;
        if self.deck_out.sent.as_ref() != Some(&picture) {
            deck.show(picture.clone());
            self.deck_out.sent = Some(picture);
        }
        // Drawn again when a widget is due a value or animates.
        let redraw = self
            .deck_out
            .renderer
            .as_ref()
            .and_then(KeyRenderer::wants_redraw);
        if let Some(wait) = [next_value, redraw].into_iter().flatten().min() {
            ctx.request_repaint_after(wait.max(DECK_FRAME));
        }
    }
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
        tab
    }

    #[test]
    fn the_decks_widgets_include_lists_and_groups_on_its_keys() {
        let tab = tab();
        let titles: Vec<String> = on_deck(&tab, Grid::of(Kind::Mk2), 128.0)
            .iter()
            .map(|w| w.title.clone())
            .collect();
        // Not the unknown type, the hidden child or the parked list's.
        assert_eq!(titles, ["single", "in list", "in group"]);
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
        };
        let picture =
            KeyRenderer::new().draw(&tab, Grid::of(Kind::Mk2), 128.0, &frame, &|_| None, 0.0);
        // The list's and group's cards aren't black.
        let lit = |x: u32, y: u32| picture.get_pixel(x, y).0 != [0, 0, 0];
        assert!(lit(2 * 72 + 36, 72), "the list");
        assert!(lit(4 * 72, 72), "the group");
    }
}
