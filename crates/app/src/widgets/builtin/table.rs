//! Table (raptaboard): rows and columns, from CSV text whose first line names
//! the columns, or from an array of any struct (a row for each). For results
//! such as every swerve module's offset. Its columns' names stay at the top
//! while the rows scroll. Read by [`crate::types::table`].
//!
//! Written by Claude.

use eframe::egui::{self, Align2, Color32, Rect, Sense, vec2};
use nt4::Value;
use raptaboard_layout::WidgetContainer;
use serde_json::{Map, Value as Json};

use crate::types::structs::{self, Shown};
use crate::types::table::Table;
use crate::widgets::shared::text_style::{self, Family, TextStyle};
use crate::widgets::shared::{card, props};
use crate::widgets::{Live, ValueInfo, WidgetType};

/// Lines between the cells.
const GRID_LINES: &str = "grid_lines";
/// Every other row, and every other column, on another color.
const STRIPE_ROWS: &str = "stripe_rows";
const STRIPE_COLUMNS: &str = "stripe_columns";
/// That color.
const STRIPE_COLOR: &str = "stripe_color";

const KEYS: [&str; 9] = [
    GRID_LINES,
    STRIPE_ROWS,
    STRIPE_COLUMNS,
    STRIPE_COLOR,
    props::FONT_SIZE,
    text_style::VALUE_STYLE_KEYS[0],
    text_style::VALUE_STYLE_KEYS[1],
    text_style::VALUE_STYLE_KEYS[2],
    text_style::VALUE_STYLE_KEYS[3],
];

/// The text size when `font_size` isn't set, points.
const DEFAULT_TEXT_SIZE: f32 = 13.0;
/// A row's height, and the room at each side of a cell, as parts of the text
/// size.
const ROW: f32 = 1.5;
const PAD: f32 = 0.5;
/// How many rows the summary for screen readers has at most.
const READ_OUT: usize = 50;

/// The Table widget.
pub struct TableView;

/// What the widget shows now, or why there's nothing.
fn read(widget: &WidgetContainer, live: &Live<'_>) -> Result<Table, &'static str> {
    let table = match live.value {
        None => return Err("no value"),
        Some(Value::String(text)) => Table::from_csv(text),
        Some(Value::Raw(bytes)) => {
            let ty = props::text(&widget.properties, props::DATA_TYPE, "");
            let decoded = live
                .frame
                .structs
                .and_then(|db| structs::decode(db, ty, bytes));
            match decoded {
                Some(Shown::Node { children, .. }) => Table::from_structs(&children),
                _ => return Err("waiting for the schema"),
            }
        }
        Some(_) => return Err("not CSV text or structs"),
    };
    if table.columns.is_empty() {
        return Err("empty");
    }
    Ok(table)
}

/// The stripes' color when `stripe_color` isn't set: grey that lets the card's
/// own color through, on a dark or a light one.
fn default_stripe() -> Color32 {
    Color32::from_rgba_unmultiplied(128, 128, 128, 50)
}

/// A cell on one line, as a row is one line high.
fn one_line(cell: &str) -> String {
    cell.replace(['\n', '\r'], " ")
}

/// The widget's summary, for screen readers and tests: `Offsets: 2 rows;
/// Module, Offset; Front left, 0.12; Front right, -0.3`.
fn summary(title: &str, table: &Table) -> String {
    let count = table.rows.len();
    let s = if count == 1 { "" } else { "s" };
    let mut parts = vec![format!("{title}: {count} row{s}")];
    let rows = table.rows.iter().take(READ_OUT);
    parts.extend(
        std::iter::once(&table.columns)
            .chain(rows)
            .map(|row| row.join(", ")),
    );
    parts.join("; ")
}

impl TableView {
    fn show_in(&self, ui: &mut egui::Ui, rect: Rect, widget: &WidgetContainer, live: &Live<'_>) {
        let read = read(widget, live);
        let text = match &read {
            Ok(table) => summary(&widget.title, table),
            Err(why) => format!("{}: {why}", widget.title),
        };
        match &read {
            Ok(table) => draw(ui, rect, widget, table),
            Err(why) => card::draw_message(ui.painter(), ui.visuals(), rect, why),
        }
        ui.interact(rect, ui.scope_id().with("table"), Sense::hover())
            .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Table, true, &text));
    }
}

/// Draw `table` in `rect`: the names, and the rows under them, which scroll.
fn draw(ui: &mut egui::Ui, rect: Rect, widget: &WidgetContainer, table: &Table) {
    let size = props::font_size_set(&widget.properties).unwrap_or(DEFAULT_TEXT_SIZE);
    // The cells in the text style; the names stay plain.
    let style = TextStyle::read(&widget.properties, text_style::VALUE);
    let font = style.font(ui.ctx(), Family::Mono, size);
    let name_font = egui::FontId::proportional(size);
    let color = style.color.unwrap_or(ui.visuals().text_color());
    let weak = ui.visuals().weak_text_color();
    let (row_height, pad) = ((size * ROW).round(), size * PAD);
    let width_of = |text: &str, font: &egui::FontId| {
        let galley = ui
            .painter()
            .layout_no_wrap(one_line(text), font.clone(), color);
        galley.size().x
    };
    // Each column's left edge and width. Only its longest cell is measured
    // (by its letters: most fonts here have them all as wide).
    let mut columns: Vec<(f32, f32)> = Vec::new();
    let mut end = 0.0;
    for (i, name) in table.columns.iter().enumerate() {
        let cells = table.rows.iter().map(|row| row[i].as_str());
        let longest = cells.max_by_key(|cell| cell.chars().count()).unwrap_or("");
        let wide = width_of(longest, &font).max(width_of(name, &name_font)) + 2.0 * pad;
        columns.push((end, wide));
        end += wide;
    }
    let numbers: Vec<bool> = (0..columns.len()).map(|i| table.is_numbers(i)).collect();
    let line =
        |painter: &egui::Painter, at: egui::Pos2, row: &[String], font: &egui::FontId, color| {
            for (i, cell) in row.iter().enumerate() {
                let (left, wide) = columns[i];
                let (x, align) = if numbers[i] {
                    (left + wide - pad, Align2::RIGHT_CENTER)
                } else {
                    (left + pad, Align2::LEFT_CENTER)
                };
                let at = at + vec2(x, row_height / 2.0);
                painter.text(at, align, one_line(cell), font.clone(), color);
            }
        };

    let (names, body) = rect.split_top_bottom_at_y((rect.top() + row_height).min(rect.bottom()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
    child.set_clip_rect(body.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing.y = 0.0;
    let props = &widget.properties;
    let stripe = props::color_property(props, STRIPE_COLOR).unwrap_or(default_stripe());
    let stripe_rows = props::flag(props, STRIPE_ROWS, true);
    let stripe_columns = props::flag(props, STRIPE_COLUMNS, false);
    let grid = props::flag(props, GRID_LINES, false);
    let thin = ui.visuals().widgets.noninteractive.bg_stroke;
    // The line at each column's right, for a row or the names.
    let between = |painter: &egui::Painter, row: Rect| {
        for (left, wide) in &columns {
            painter.vline(row.left() + left + wide, row.y_range(), thin);
        }
    };
    let out = egui::ScrollArea::both()
        .id_salt(child.scope_id().with("table rows"))
        .auto_shrink([false, false])
        .show_rows(&mut child, row_height, table.rows.len(), |ui, shown| {
            let wide = end.max(ui.available_width());
            for i in shown {
                let (_, row) = ui.allocate_space(vec2(wide, row_height));
                if stripe_rows && i % 2 == 1 {
                    ui.painter().rect_filled(row, 0.0, stripe);
                }
                if stripe_columns {
                    for (left, wide) in columns.iter().skip(1).step_by(2) {
                        let at = row.min + vec2(*left, 0.0);
                        let cell = Rect::from_min_size(at, vec2(*wide, row_height));
                        ui.painter().rect_filled(cell, 0.0, stripe);
                    }
                }
                line(ui.painter(), row.min, &table.rows[i], &font, color);
                if grid {
                    between(ui.painter(), row);
                    let across = row.left()..=row.left() + end;
                    ui.painter().hline(across, row.bottom() - 0.5, thin);
                }
            }
        });
    // The names go sideways with the rows, and not up.
    let painter = ui.painter().with_clip_rect(names.intersect(ui.clip_rect()));
    let at = names.min - vec2(out.state.clamped_offset().x, 0.0);
    line(&painter, at, &table.columns, &name_font, weak);
    if grid {
        between(&painter, Rect::from_min_size(at, names.size()));
    }
    painter.hline(names.x_range(), names.bottom() - 0.5, thin);
}

impl WidgetType for TableView {
    fn names(&self) -> &'static [&'static str] {
        &["Table"]
    }

    /// None by itself: most text isn't CSV, and a struct array makes a
    /// Struct. It's picked with "Add as".
    fn accepts(&self, _nt_type: &str) -> bool {
        false
    }

    fn shows(&self, nt_type: &str) -> bool {
        nt_type == "string" || structs::struct_type(nt_type).is_some_and(|(_, array)| array)
    }

    /// The only clicks and drags it takes are for scrolling.
    fn input_only_changes_view(&self) -> bool {
        true
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        card::show_body_in_card(self, ui, rect, widget, live)
    }

    fn show_body(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        widget: &WidgetContainer,
        live: &Live<'_>,
    ) -> Option<Value> {
        self.show_in(ui, rect, widget, live);
        None
    }

    /// For previews while dragging.
    fn draw_body(
        &self,
        painter: &egui::Painter,
        visuals: &egui::Visuals,
        rect: Rect,
        _: &Map<String, Json>,
        _: Option<&Value>,
    ) {
        card::draw_message(painter, visuals, rect, "table");
    }

    fn settings(&self, ui: &mut egui::Ui, p: &mut Map<String, Json>, _: ValueInfo<'_>) {
        text_style::text_row(ui, p, Some(DEFAULT_TEXT_SIZE), Family::Mono, true);
        props::flag_row(ui, p, "Grid", "Lines between the cells", GRID_LINES, false);
        props::flag_row(ui, p, "Rows", "Color every other one", STRIPE_ROWS, true);
        props::flag_row(
            ui,
            p,
            "Columns",
            "Color every other one",
            STRIPE_COLUMNS,
            false,
        );
        if props::flag(p, STRIPE_ROWS, true) || props::flag(p, STRIPE_COLUMNS, false) {
            props::color_row(ui, p, "Their color", STRIPE_COLOR, default_stripe());
        }
    }

    fn setting_keys(&self) -> &'static [&'static str] {
        &KEYS
    }
}
