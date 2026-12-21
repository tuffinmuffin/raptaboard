//! Pictures from the images folders and raptaboard's built-in icons
//! ([`crate::images`]) in widgets: drawing one in a rectangle, the
//! settings dialog's picker, and its Import… button. The Boolean Box's
//! pictures and the Label's icon use them.
//!
//! Written by Claude.

use eframe::egui::{self, Color32, Rect};
use serde_json::{Map, Value as Json};

use super::{card, props};
use crate::images;

/// Draws the image named `name` (built in, or in the images folders) in
/// `rect`, as big as fits with its shape kept; or says it isn't there.
/// Nothing while it's still being read (a repaint comes when it's ready).
pub fn draw(painter: &egui::Painter, visuals: &egui::Visuals, rect: Rect, name: &str) {
    draw_tinted(painter, visuals, rect, name, Color32::WHITE);
}

/// Like [`draw`], its colors multiplied by `tint` (white leaves them as
/// they are): a white icon, like Tabler's, is drawn in `tint` (E3).
pub fn draw_tinted(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    name: &str,
    tint: Color32,
) {
    // A tint rule's color, while the widget is shown, in place of its own
    // (D4).
    let tint = super::card::rule_colors(painter.ctx()).tint.unwrap_or(tint);
    let Some(path) = images::find(name, &images::default_folders()) else {
        return card::draw_message(painter, visuals, rect, &format!("no image {name}"));
    };
    let Some(texture) = images::texture(painter.ctx(), &path) else {
        return;
    };
    let [w, h] = texture.size().map(|n| n as f32);
    let scale = (rect.width() / w).min(rect.height() / h);
    let fitted = Rect::from_center_size(rect.center(), egui::vec2(w, h) * scale);
    painter.image(
        texture.id(),
        fitted,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        tint,
    );
}

/// The Import… button: picks a PNG, JPEG or SVG and copies it into
/// `~/.raptaboard/images/`. Returns the copied image's name. A failed
/// import's reason is kept under `id`, for [`import_problem_row`].
pub fn import_button(ui: &mut egui::Ui, id: egui::Id) -> Option<String> {
    if ui
        .button("Import…")
        .on_hover_text("Pick a PNG, JPEG or SVG; it's copied into ~/.raptaboard/images/")
        .clicked()
        && let Some(from) = rfd::FileDialog::new()
            .add_filter("Image", &images::EXTENSIONS)
            .pick_file()
        && let Some(into) = images::import_folder()
    {
        match images::import(&from, &into) {
            Ok(name) => return Some(name),
            Err(why) => {
                ui.ctx().data_mut(|d| d.insert_temp(id, why));
            }
        }
    }
    None
}

/// Under a picker's row in a settings grid: why its last import failed,
/// if it did.
pub fn import_problem_row(ui: &mut egui::Ui, id: egui::Id) {
    if let Some(why) = ui.ctx().data(|d| d.get_temp::<String>(id)) {
        ui.label("");
        ui.colored_label(ui.visuals().warn_fg_color, why);
        ui.end_row();
    }
}

/// The hover text of a picker.
pub const PICKER_HELP: &str = "Built in: raptaboard's own icons. Tabler: Tabler Icons' \
     outline and filled icons (tabler.io, MIT), found by name or by what they show. Your \
     images: those in the images folders (images/ where raptaboard starts, beside the \
     program, and ~/.raptaboard/images/).";

/// How a picker's tile draws its small picture.
pub enum Thumb<'a> {
    /// Nothing (the "(none)" tile).
    Blank,
    /// The image of this name, built in or from the images folders.
    Image(&'a str),
    /// Drawn by the widget itself in the rectangle given, in this color
    /// (the Boolean Box's own icons).
    Drawn(&'a dyn Fn(&egui::Painter, Rect, Color32)),
}

/// One picture a picker offers: the value it sets, its name, and its
/// small picture.
pub struct Choice<'a, T> {
    /// What picking it sets.
    pub value: T,
    /// Its name: the tile's text, and what screen readers and tests find.
    pub name: String,
    /// More words the filter box finds it by (a Tabler icon's tags).
    pub words: &'a str,
    /// Its small picture.
    pub thumb: Thumb<'a>,
}

impl<'a> Choice<'a, String> {
    /// A choice of the image named `name`, setting that name.
    pub fn image(name: &'a str) -> Self {
        Choice {
            value: name.to_owned(),
            name: name.to_owned(),
            words: "",
            thumb: Thumb::Image(name),
        }
    }
}

/// The Tabler icons as picker choices, outline then filled (E2), each
/// made by `choice` from the icon's name and search words.
pub fn tabler_choices<'a, T>(
    choice: impl Fn(&'static str, &'static str) -> Choice<'a, T>,
) -> (Vec<Choice<'a, T>>, Vec<Choice<'a, T>>) {
    let (mut outline, mut filled) = (Vec::new(), Vec::new());
    for icon in crate::tabler::icons() {
        let c = choice(&icon.name, &icon.words);
        if icon.filled {
            filled.push(c);
        } else {
            outline.push(c);
        }
    }
    (outline, filled)
}

/// Whether a picker choice named `name`, also found by `words`, matches the
/// filter box's `filter`: each of its words in the name or the words,
/// ignoring case.
///
/// ```
/// use raptaboard::widgets::shared::image_pick::choice_matches;
/// assert!(choice_matches("tabler/arrow-up.svg", "arrows direction north", "north arrow"));
/// assert!(choice_matches("intake.svg", "", "INT"));
/// assert!(!choice_matches("intake.svg", "", "intake out"));
/// assert!(choice_matches("anything.png", "", "  "));
/// ```
pub fn choice_matches(name: &str, words: &str, filter: &str) -> bool {
    let name = name.to_lowercase();
    let words = words.to_lowercase();
    filter
        .split_whitespace()
        .map(str::to_lowercase)
        .all(|w| name.contains(&w) || words.contains(&w))
}

/// The side of a tile's picture, in points.
const THUMB: f32 = 48.0;
/// A tile: its picture and its name below.
const TILE: egui::Vec2 = egui::vec2(72.0, 70.0);
/// The height of the picker's grid, in points (then it scrolls).
const PICKER_HEIGHT: f32 = 470.0;
/// A picker section with more pictures than this starts folded away.
const FOLDED_PAST: usize = 200;
/// Tiles in a row of the picker.
const TILES_PER_ROW: usize = 6;
/// The dark square under each picture: raptaboard's icons are light, for
/// the dark Stream Deck keys, so they're shown on what they'll be drawn on.
const BACKING: Color32 = Color32::from_gray(32);

/// A picture picker: a button showing the picked picture and its name,
/// opening a grid of tiles in `sections` (a heading, then its choices; a
/// section with none says `empty`). Picking a tile sets `picked`. Returns
/// the button's response, for naming it with `labelled_by`.
pub fn picker<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    picked: &mut T,
    sections: &[(&str, &str, Vec<Choice<'_, T>>)],
) -> egui::Response {
    let all = || sections.iter().flat_map(|(_, _, c)| c);
    let current = all().find(|c| c.value == *picked);
    let name = current.map_or("(none)", |c| c.name.as_str()).to_owned();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(190.0, 30.0), egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), &name));
    if ui.is_rect_visible(rect) {
        let look = ui.style().interact(&response);
        let painter = ui.painter();
        painter.rect(
            rect,
            look.corner_radius,
            look.weak_bg_fill,
            look.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let thumb = Rect::from_min_size(rect.min + egui::vec2(4.0, 3.0), egui::vec2(24.0, 24.0));
        if let Some(c) = current {
            draw_thumb(painter, ui.visuals(), thumb, &c.thumb);
        }
        let arrow = rect.right() - 12.0;
        let text = egui::WidgetText::from(name.as_str()).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            arrow - thumb.right() - 12.0,
            egui::TextStyle::Button,
        );
        let at = egui::pos2(thumb.right() + 6.0, rect.center().y - text.size().y / 2.0);
        painter.galley(at, text, look.text_color());
        let c = egui::pos2(arrow, rect.center().y);
        painter.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(-5.0, -3.0),
                c + egui::vec2(5.0, -3.0),
                c + egui::vec2(0.0, 3.0),
            ],
            look.fg_stroke.color,
            egui::Stroke::NONE,
        ));
    }
    let filter_id = response.id.with("picture filter");
    let open_id = response.id.with("picker open");
    let was_open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    let shown = egui::Popup::from_toggle_button_response(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let width = TILE.x * TILES_PER_ROW as f32 + 4.0 * (TILES_PER_ROW - 1) as f32;
            ui.set_width(width + ui.spacing().scroll.bar_width + 4.0);
            let mut filter: String = if was_open {
                ui.data(|d| d.get_temp(filter_id)).unwrap_or_default()
            } else {
                String::new()
            };
            // Sections with no heading ("(none)") sit above the grid, beside
            // the filter box, so they're always in view.
            let (top, grid): (Vec<_>, Vec<_>) = sections.iter().partition(|(h, _, _)| h.is_empty());
            let mut typed = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for choice in top.iter().flat_map(|(_, _, c)| c) {
                    if tile(ui, choice, *picked == choice.value).clicked() {
                        *picked = choice.value.clone();
                        ui.close();
                    }
                }
                let field = ui.add(
                    egui::TextEdit::singleline(&mut filter)
                        .hint_text("Filter pictures")
                        .desired_width(f32::INFINITY),
                );
                props::name_control(
                    &field,
                    egui::accesskit::Role::SearchInput,
                    "Filter pictures",
                );
                typed = Some(field);
            });
            let typed = typed.expect("the filter box was added");
            // Enter picks the first match (the box gives up its focus on
            // Enter, but still had it when this frame began).
            let enter = (typed.has_focus() || typed.lost_focus())
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !enter && ui.memory(|m| m.focused().is_none()) {
                typed.request_focus();
            }
            let matching = |c: &&Choice<'_, T>| choice_matches(&c.name, c.words, &filter);
            let in_grid = || grid.iter().flat_map(|(_, _, c)| c);
            if enter && let Some(first) = in_grid().find(matching) {
                *picked = first.value.clone();
                ui.close();
            }
            // A fixed height, so the list doesn't shrink as it's filtered.
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(PICKER_HEIGHT)
                .min_scrolled_height(PICKER_HEIGHT)
                .show(ui, |ui| {
                    let mut any = false;
                    let mut chose = false;
                    for (heading, empty, choices) in &grid {
                        let shown: Vec<_> = choices.iter().filter(matching).collect();
                        // While filtering, sections with no match are left out.
                        if shown.is_empty() && (!filter.trim().is_empty() || empty.is_empty()) {
                            continue;
                        }
                        any |= !shown.is_empty();
                        let filtering = !filter.trim().is_empty();
                        let holds_picked = choices.iter().any(|c| *picked == c.value);
                        let mut rows = |ui: &mut egui::Ui| {
                            if shown.is_empty() {
                                ui.weak(*empty);
                            }
                            chose |= section_rows(ui, &shown, picked, was_open);
                        };
                        if heading.is_empty() || filtering {
                            // While filtering, every match shows.
                            if !heading.is_empty() {
                                ui.weak(*heading);
                            }
                            rows(ui);
                        } else {
                            // Each section folds away; a long one (Tabler's)
                            // starts folded, unless it holds the one picked.
                            egui::CollapsingHeader::new(format!("{heading} ({})", choices.len()))
                                .id_salt(("picker section", *heading))
                                .default_open(choices.len() <= FOLDED_PAST || holds_picked)
                                .show(ui, |ui| rows(ui));
                        }
                        ui.add_space(4.0);
                    }
                    if !any {
                        ui.weak("No pictures match");
                    }
                    // Picked: closed from here (a folding section's own
                    // `close` stops at the section).
                    if chose {
                        ui.close();
                    }
                });
            ui.data_mut(|d| d.insert_temp(filter_id, filter));
        });
    ui.data_mut(|d| d.insert_temp(open_id, shown.is_some()));
    response
}

/// A picker section's tiles, `shown`, in rows; picking one sets `picked`
/// and returns `true`, for the picker to close. Just opened (`was_open` false), the picked one is
/// scrolled into view. Rows out of view only take their room: there are
/// thousands with Tabler's.
fn section_rows<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    shown: &[&Choice<'_, T>],
    picked: &mut T,
    was_open: bool,
) -> bool {
    let mut chose = false;
    for row in shown.chunks(TILES_PER_ROW) {
        let room = egui::vec2(ui.available_width(), TILE.y);
        let place = Rect::from_min_size(ui.cursor().min, room);
        if !ui.is_rect_visible(place.expand(TILE.y)) {
            if !was_open && row.iter().any(|c| *picked == c.value) {
                ui.scroll_to_rect(place, Some(egui::Align::Center));
            }
            ui.allocate_space(room);
            continue;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for choice in row {
                let selected = *picked == choice.value;
                let tile = tile(ui, choice, selected);
                // Just opened: the picked one in view.
                if selected && !was_open {
                    tile.scroll_to_me(Some(egui::Align::Center));
                }
                if tile.clicked() {
                    *picked = choice.value.clone();
                    chose = true;
                }
            }
        });
    }
    chose
}

/// One tile of a picker: the picture on its dark square, the name under
/// it (without `.svg` and the like; the whole name on hover).
fn tile<T>(ui: &mut egui::Ui, choice: &Choice<'_, T>, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(TILE, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, &choice.name)
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, 4.0, visuals.selection.bg_fill);
        } else if response.hovered() {
            painter.rect_filled(rect, 4.0, visuals.widgets.hovered.weak_bg_fill);
        }
        let thumb = Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + 4.0 + THUMB / 2.0),
            egui::vec2(THUMB, THUMB),
        );
        draw_thumb(painter, visuals, thumb, &choice.thumb);
        // Without `.svg` and the like, and Tabler's `tabler/` folders.
        let file = choice.name.rsplit('/').next().unwrap_or(&choice.name);
        let short = file
            .rsplit_once('.')
            .filter(|(_, ext)| images::is_image_name(&format!("x.{ext}")))
            .map_or(file, |(stem, _)| stem);
        let text = egui::WidgetText::from(short).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            rect.width() - 4.0,
            egui::TextStyle::Small,
        );
        let at = egui::pos2(rect.center().x - text.size().x / 2.0, thumb.bottom() + 3.0);
        let color = if selected {
            visuals.selection.stroke.color
        } else {
            visuals.text_color()
        };
        painter.galley(at, text, color);
    }
    response.on_hover_text(&choice.name)
}

/// A tile's picture in `rect`, on its dark square.
fn draw_thumb(painter: &egui::Painter, visuals: &egui::Visuals, rect: Rect, thumb: &Thumb<'_>) {
    match thumb {
        Thumb::Blank => {
            // An empty square, struck through.
            let r = rect.shrink(rect.width() * 0.15);
            let stroke = egui::Stroke::new(1.5, visuals.weak_text_color());
            painter.rect_stroke(r, 4.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([r.left_bottom(), r.right_top()], stroke);
        }
        Thumb::Image(name) => {
            painter.rect_filled(rect, 4.0, BACKING);
            if images::find(name, &images::default_folders()).is_some() {
                draw(painter, visuals, rect.shrink(2.0), name);
            }
        }
        Thumb::Drawn(paint) => {
            painter.rect_filled(rect, 4.0, BACKING);
            paint(painter, rect.shrink(4.0), Color32::WHITE);
        }
    }
}

/// A settings grid row `label` picking an image for setting `key`: none,
/// a built-in icon, or one of the images folders', with Import….
pub fn image_row(ui: &mut egui::Ui, p: &mut Map<String, Json>, label: &str, key: &str) {
    let id = ui.scope_id().with(("image import", key));
    let row_name = ui.label(label).id;
    ui.horizontal(|ui| {
        let current = props::text(p, key, "").trim().to_owned();
        let mut picked = current.clone();
        let (built_in, external) = images::built_in_and_external(&images::default_folders());
        let none = Choice {
            value: String::new(),
            name: "(none)".to_owned(),
            words: "",
            thumb: Thumb::Blank,
        };
        let (outline, filled) = tabler_choices(|name, words| Choice {
            words,
            ..Choice::image(name)
        });
        let sections = [
            ("", "", vec![none]),
            (
                "Built in",
                "",
                built_in.iter().map(|n| Choice::image(n)).collect(),
            ),
            ("Tabler", "", outline),
            ("Tabler, filled", "", filled),
            (
                "Your images",
                "None yet: Import… adds one",
                external.iter().map(|n| Choice::image(n)).collect(),
            ),
        ];
        ui.push_id(key, |ui| {
            picker(ui, &mut picked, &sections)
                .labelled_by(row_name)
                .on_hover_text(PICKER_HELP);
        });
        if let Some(name) = import_button(ui, id) {
            picked = name;
        }
        if picked != current {
            props::set_property(p, key, (!picked.is_empty()).then(|| picked.into()));
        }
    });
    ui.end_row();
    import_problem_row(ui, id);
}
