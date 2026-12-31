//! What's different about a Deck tab's grid: its keys, their parking area, and
//! pressing a key by clicking it.

use std::collections::HashMap;

use eframe::egui::{self, Pos2, Rect, Sense, Stroke};
use nt4::Value;
use raptaboard_layout::Rect as LayoutRect;

use crate::deck::keys;
use crate::deck::model::DeckModel;
use crate::grid;
use crate::ui::DashboardApp;
use crate::ui::style::{CELL_GAP, GRID_LINE_STRENGTH, GRID_LINE_WIDTH};

use super::GridView;

/// What a widget off a Deck tab's keys says.
pub(in crate::ui) const OFF_DECK: &str = "Parked: not on the deck";

/// The note in a Deck tab's parking area.
const PARKING_NOTE: &str = "Parking: widgets here are off the deck";

/// A Deck tab's keys, a rounded outline for each, and its parking area
/// past them shaded and outlined, so it's clear which cells are on the deck.
pub(super) fn draw_keys(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    view: GridView,
    deck: DeckModel,
) {
    let screen = |(w, h): (f64, f64)| {
        view.to_screen(&LayoutRect {
            x: 0.0,
            y: 0.0,
            width: w,
            height: h,
        })
    };
    let keys = screen(deck.size(view.cell));
    let area = screen(deck.parking().size(view.cell));
    let shade = visuals.extreme_bg_color.gamma_multiply(0.5);
    let parking = [
        Rect::from_min_max(Pos2::new(keys.max.x, area.min.y), area.max),
        Rect::from_min_max(
            Pos2::new(area.min.x, keys.max.y),
            Pos2::new(keys.max.x, area.max.y),
        ),
    ];
    for r in parking {
        painter.rect_filled(r.intersect(view.visible), 0.0, shade);
    }
    let line = Stroke::new(
        GRID_LINE_WIDTH,
        visuals
            .weak_text_color()
            .gamma_multiply(GRID_LINE_STRENGTH * 2.0),
    );
    painter.rect_stroke(area, 0.0, line, egui::StrokeKind::Inside);
    painter.text(
        Pos2::new(area.min.x + 8.0, area.max.y - 8.0),
        egui::Align2::LEFT_BOTTOM,
        PARKING_NOTE,
        egui::FontId::proportional(12.0),
        visuals.weak_text_color(),
    );
    // The deck's body and its keys are black, as the keys' pictures are
    // drawn on black (A6); the parking area keeps the app's background.
    painter.rect_filled(keys.intersect(view.visible), 8.0, egui::Color32::BLACK);
    let line = Stroke::new(GRID_LINE_WIDTH, egui::Color32::from_gray(60));
    for row in 0..deck.rows {
        for column in 0..deck.columns {
            let key = view.to_screen(&LayoutRect {
                x: f64::from(column) * view.cell,
                y: f64::from(row) * view.cell,
                width: view.cell,
                height: view.cell,
            });
            painter.rect_stroke(key.shrink(CELL_GAP), 8.0, line, egui::StrokeKind::Inside);
        }
    }
}

impl DashboardApp {
    /// Dims the widgets on a Deck tab that aren't on the deck's keys (parked,
    /// or left off when the tab's model changed to a smaller deck) and says
    /// so: they aren't shown on the deck or pressed.
    pub(super) fn mark_off_deck(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        view: GridView,
        deck: DeckModel,
    ) {
        let Some(tab) = self.tab() else { return };
        let visuals = ui.visuals();
        for (item, r) in grid::items(&tab.grid_layout) {
            if deck.holds(r, view.cell) {
                continue;
            }
            let rect = view.to_screen(&r).shrink(CELL_GAP);
            // Named for screen readers (and tests), as painted text isn't.
            ui.interact(rect, ui.scope_id().with(("off_deck", item)), Sense::hover())
                .widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, OFF_DECK)
                });
            painter.rect_filled(rect, 4.0, visuals.extreme_bg_color.gamma_multiply(0.7));
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                OFF_DECK,
                egui::FontId::proportional(13.0),
                visuals.warn_fg_color,
            );
        }
    }

    /// Clicks on the open Deck tab's keys, locked (A6): the mouse going down
    /// on a key presses it and coming up anywhere lets it go, as the deck's
    /// keys do, so momentary keys work. The key held is shaded.
    pub(super) fn screen_key_input(
        &mut self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        view: GridView,
        deck: DeckModel,
        values: &HashMap<&str, &Value>,
    ) {
        use crate::ui::deck_out::KeySource;
        use raptaboard_deck::Press;
        let (pressed, released, at) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.interact_pos(),
            )
        });
        // A right-click is the long press at once (C6): it's what a Mac's
        // touchscreen sends for a long touch.
        let (long_pressed, long_released) = ui.input(|i| {
            (
                i.pointer.secondary_pressed(),
                i.pointer.secondary_released(),
            )
        });
        let long_pressed = long_pressed && !pressed;
        let keys = view.to_screen(&LayoutRect {
            x: 0.0,
            y: 0.0,
            width: f64::from(deck.columns) * view.cell,
            height: f64::from(deck.rows) * view.cell,
        });
        if (pressed || long_pressed)
            && let Some(at) = at
            && keys.contains(at)
            && ui.rect_contains_pointer(view.visible)
        {
            let size = keys.width() / f32::from(deck.columns);
            let column = ((at.x - keys.min.x) / size) as u8;
            let row = ((at.y - keys.min.y) / size) as u8;
            let key = row * deck.columns + column.min(deck.columns - 1);
            if let Some(old) = self.deck_out.screen_key.replace(key) {
                self.press_key(KeySource::Screen, Press::Up(old), values);
            }
            if pressed {
                self.press_key(KeySource::Screen, Press::Down(key), values);
            } else {
                self.long_press_key(KeySource::Screen, key, values);
            }
        }
        if (released || long_released)
            && let Some(key) = self.deck_out.screen_key.take()
        {
            self.press_key(KeySource::Screen, Press::Up(key), values);
        }
        // A key held for its long press (C6): done once held long enough,
        // its ring moving till then.
        self.fire_holds(values);
        if !self.hold_progress(self.current_tab).is_empty() {
            ui.ctx().request_repaint();
        }
        if let Some(key) = self.deck_out.screen_key {
            let (column, row) = (key % deck.columns, key / deck.columns);
            let rect = view.to_screen(&LayoutRect {
                x: f64::from(column) * view.cell,
                y: f64::from(row) * view.cell,
                width: view.cell,
                height: view.cell,
            });
            painter.rect_filled(
                rect.shrink(CELL_GAP),
                8.0,
                egui::Color32::from_white_alpha(40),
            );
        }
    }

    /// A Deck tab's keys as the deck shows them: lit Radio keys' green
    /// frames, and the outline of a key whose press didn't take (C2, C4).
    pub(super) fn mark_deck_keys(
        &self,
        painter: &egui::Painter,
        view: GridView,
        deck: DeckModel,
        values: &HashMap<&str, &Value>,
    ) {
        let Some(tab) = self.tab() else { return };
        let missed = self.missed_keys(self.current_tab);
        let holding = self.hold_progress(self.current_tab);
        let marks = keys::KeyMarks {
            missed: &missed,
            holding: &holding,
        };
        for (key_widget, r) in keys::key_widgets(tab) {
            if !deck.holds(r, view.cell) {
                continue;
            }
            let Some(w) = key_widget.get(&tab.grid_layout) else {
                continue;
            };
            let rect = view.to_screen(&r).shrink(CELL_GAP);
            keys::decorate(painter, rect, tab, key_widget, &w, values, &marks);
        }
    }
}
