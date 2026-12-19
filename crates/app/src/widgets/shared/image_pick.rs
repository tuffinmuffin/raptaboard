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
        Color32::WHITE,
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

/// The hover text of a picker's list.
pub const PICKER_HELP: &str = "Built in: raptaboard's own icons. Below the line: images in the \
     images folders (images/ where raptaboard starts, beside the program, and \
     ~/.raptaboard/images/).";

/// A settings grid row `label` picking an image for setting `key`: none,
/// a built-in icon, or one of the images folders', with Import….
pub fn image_row(ui: &mut egui::Ui, p: &mut Map<String, Json>, label: &str, key: &str) {
    let id = ui.scope_id().with(("image import", key));
    let row_name = ui.label(label).id;
    ui.horizontal(|ui| {
        let current = props::text(p, key, "").trim().to_owned();
        let mut picked = current.clone();
        let (built_in, external) = images::built_in_and_external(&images::default_folders());
        egui::ComboBox::from_id_salt(key)
            .selected_text(if picked.is_empty() { "(none)" } else { &picked })
            .width(170.0)
            .height(420.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut picked, String::new(), "(none)");
                ui.weak("Built in");
                for name in &built_in {
                    ui.selectable_value(&mut picked, name.clone(), name);
                }
                ui.separator();
                if external.is_empty() {
                    ui.weak("No images of your own yet: Import… adds one");
                }
                for name in &external {
                    ui.selectable_value(&mut picked, name.clone(), name);
                }
            })
            .response
            .labelled_by(row_name)
            .on_hover_text(PICKER_HELP);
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
