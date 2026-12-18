//! A table of choices, a name and a value on each row, with "+ Add choice"
//! and a × per row: easier than typing `name = value` lines. A new row's
//! value is filled in for it, the name itself (for text) or the next number,
//! and stays in step with the row above until it's typed over. The Radio
//! wizard's choices (`ui/radio_wizard.rs`); meant for the Enum widgets'
//! names too.
//!
//! Written by Claude.

use eframe::egui;
use nt4::Value;

use super::props;
use crate::deck::action;

/// One row: a name and the value it stands for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choice {
    /// What the choice is called, like `Low`.
    pub name: String,
    /// Its value as typed, or as filled in while `value_set` is off.
    pub value: String,
    /// Whether the value was typed: if not, [`fill_values`] keeps it in step.
    pub value_set: bool,
}

impl Choice {
    /// A row called `name` with a typed `value`.
    pub fn new(name: &str, value: &str) -> Self {
        Choice {
            name: name.to_owned(),
            value: value.to_owned(),
            value_set: true,
        }
    }

    /// Whether nothing's been typed in the row (skipped).
    pub fn is_blank(&self) -> bool {
        self.name.trim().is_empty() && !self.value_set
    }
}

/// Fill in the values not typed: with `text_values` (a string topic) the
/// row's name; otherwise one more than the row above's number (0 for the
/// first), so `Low`, `Mid`, `High` get 0, 1, 2.
///
/// ```
/// use raptaboard::widgets::shared::choice_table::{Choice, fill_values};
/// let mut rows = vec![Choice::default(), Choice::new("Far", "10"), Choice::default()];
/// rows[0].name = "Near".into();
/// fill_values(&mut rows, false);
/// assert_eq!((rows[0].value.as_str(), rows[2].value.as_str()), ("0", "11"));
/// fill_values(&mut rows, true);
/// assert_eq!(rows[0].value, "Near");
/// ```
pub fn fill_values(rows: &mut [Choice], text_values: bool) {
    let mut last: Option<f64> = None;
    for row in rows.iter_mut() {
        if !row.value_set {
            row.value = if text_values {
                row.name.trim().to_owned()
            } else {
                action::value_text(&Value::Double(last.map_or(0.0, |n| n + 1.0)))
            };
        }
        if let Ok(n) = row.value.trim().parse::<f64>() {
            last = Some(n);
        } else {
            last = last.map(|n| n + 1.0);
        }
    }
}

/// The rows as (name, value), blank rows skipped: with `text_values` each
/// value is text, otherwise `true`, `false`, a number or text
/// ([`action::parse_value`]).
///
/// ```
/// use nt4::Value;
/// use raptaboard::widgets::shared::choice_table::{Choice, values};
/// let rows = [Choice::new("Low", "0"), Choice::default(), Choice::new("Amp", "Amp")];
/// let v = values(&rows, false);
/// assert_eq!(v, [("Low".to_owned(), Value::Double(0.0)), ("Amp".to_owned(), Value::String("Amp".into()))]);
/// ```
pub fn values(rows: &[Choice], text_values: bool) -> Vec<(String, Value)> {
    rows.iter()
        .filter(|r| !r.is_blank())
        .map(|r| {
            let value = if text_values {
                Value::String(r.value.trim().to_owned())
            } else {
                action::parse_value(&r.value)
            };
            (r.name.trim().to_owned(), value)
        })
        .collect()
}

/// The table: a row per choice, its name and value boxes and a ×, then
/// "+ Add choice" (Enter in the last name adds one too). Values not typed
/// are filled in ([`fill_values`]). Without `show_values` there's no value
/// column: each value is its name (a string enum's states). Controls are
/// named "Choice 1 name",
/// "Choice 1 value", "Remove choice 1" and so on for screen readers.
pub fn table(
    ui: &mut egui::Ui,
    id: &str,
    rows: &mut Vec<Choice>,
    text_values: bool,
    show_values: bool,
) {
    let focus_id = ui.make_persistent_id((id, "focus"));
    let focus: Option<usize> = ui.data_mut(|d| d.remove_temp(focus_id));
    let mut remove = None;
    let mut add = false;
    egui::Grid::new(id)
        .num_columns(if show_values { 3 } else { 2 })
        .spacing([6.0, 4.0])
        .show(ui, |ui| {
            ui.weak("Name");
            if show_values {
                ui.weak("Value");
            }
            ui.end_row();
            let last = rows.len().saturating_sub(1);
            for (i, row) in rows.iter_mut().enumerate() {
                let n = i + 1;
                // Sized, not desired_width: a grid cell is only as wide as
                // its column was last frame.
                let name = ui.add_sized(
                    [150.0, 22.0],
                    egui::TextEdit::singleline(&mut row.name).hint_text(if i == 0 {
                        "Low"
                    } else {
                        ""
                    }),
                );
                props::name_control(
                    &name,
                    egui::accesskit::Role::TextInput,
                    &format!("Choice {n} name"),
                );
                if focus == Some(i) {
                    name.request_focus();
                }
                if i == last
                    && name.lost_focus()
                    && ui.input(|inp| inp.key_pressed(egui::Key::Enter))
                {
                    add = true;
                }
                if show_values {
                    let value =
                        ui.add_sized([90.0, 22.0], egui::TextEdit::singleline(&mut row.value));
                    props::name_control(
                        &value,
                        egui::accesskit::Role::TextInput,
                        &format!("Choice {n} value"),
                    );
                    if value.changed() {
                        row.value_set = !row.value.trim().is_empty();
                    }
                }
                let x = ui.small_button("×").on_hover_text("Remove this choice");
                props::name_control(
                    &x,
                    egui::accesskit::Role::Button,
                    &format!("Remove choice {n}"),
                );
                if x.clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        rows.remove(i);
    }
    if ui
        .button("+ Add choice")
        .on_hover_text("Another row; its value is filled in and can be changed")
        .clicked()
    {
        add = true;
    }
    if add {
        rows.push(Choice::default());
        ui.data_mut(|d| d.insert_temp(focus_id, rows.len() - 1));
    }
    fill_values(rows, text_values || !show_values);
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn values_follow_the_row_above_until_typed() {
        let mut rows = vec![Choice::default(); 3];
        fill_values(&mut rows, false);
        let v: Vec<&str> = rows.iter().map(|r| r.value.as_str()).collect();
        assert_eq!(v, ["0", "1", "2"]);
        // The first typed as 5: the others follow it.
        rows[0].value = "5".into();
        rows[0].value_set = true;
        fill_values(&mut rows, false);
        assert_eq!((rows[1].value.as_str(), rows[2].value.as_str()), ("6", "7"));
        // A row of text in between still counts as a place.
        rows[1] = Choice::new("Amp", "Amp");
        fill_values(&mut rows, false);
        assert_eq!(rows[2].value, "7");
    }

    #[test]
    fn blank_rows_are_skipped_and_text_values_stay_text() {
        let mut rows = vec![Choice::default(), Choice::default()];
        rows[1].name = "5".into();
        fill_values(&mut rows, true);
        assert!(rows[0].is_blank());
        assert_eq!(
            values(&rows, true),
            [("5".to_owned(), Value::String("5".into()))]
        );
        assert_eq!(values(&rows, false), [("5".to_owned(), Value::Double(5.0))]);
    }

    #[test]
    fn the_remove_button_is_in_raptaboards_own_fonts() {
        // Symbols like ✕ and 🗑 come from the computer's fonts, on demand,
        // and some computers lack them (an empty box, 2026-12-17). The ×
        // the remove and close buttons use is in the fonts raptaboard
        // brings, so it shows everywhere: no system fonts here.
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        crate::widgets::shared::text_style::install_fonts(&ctx);
        let glyph = |c: char| {
            ctx.fonts_mut(|f| {
                let g = f.layout_no_wrap(
                    c.to_string(),
                    egui::FontId::proportional(14.0),
                    egui::Color32::WHITE,
                );
                g.rows[0].row.glyphs[0].uv_rect.min
            })
        };
        let missing = glyph('\u{E123}');
        assert_ne!(glyph('×'), missing);
        assert_eq!(glyph('✕'), missing, "the check can tell a missing glyph");
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
    }
}
