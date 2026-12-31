//! Where the pointer really was, for taps on a touchscreen.
//!
//! A touchscreen on macOS sends a whole tap in one frame (a move to the tap,
//! the press and release there) and then puts the cursor back where the
//! mouse was, so by the end of the frame "where the pointer is" is somewhere
//! else. The button events carry where they happened.

use eframe::egui;

/// Where the primary button was let go this frame, if it was, in `ui`'s own
/// points ([`in_layer`]).
pub fn released_at(ui: &egui::Ui) -> Option<egui::Pos2> {
    released_in(ui.ctx()).map(|p| in_layer(ui, p))
}

/// A point on the screen in the points `ui` draws in: those of its layer,
/// which a Group or a tab's scale draws larger or smaller.
pub fn in_layer(ui: &egui::Ui, p: egui::Pos2) -> egui::Pos2 {
    on_layer(ui.ctx(), ui.layer_id(), p)
}

fn on_layer(ctx: &egui::Context, layer: egui::LayerId, p: egui::Pos2) -> egui::Pos2 {
    match ctx.layer_transform_from_global(layer) {
        Some(from_screen) => from_screen * p,
        None => p,
    }
}

/// Where the pointer is on a plot, in the plot's values. For
/// `PlotUi::pointer_coordinate`, which takes the pointer's place on the
/// screen for its place on the plot's layer, so is wrong in a Group or on a
/// scaled tab.
pub fn on_plot(plot: &egui_plot::PlotUi<'_>) -> Option<egui_plot::PlotPoint> {
    let response = plot.response();
    let at = plot.ctx().input(|i| i.pointer.latest_pos())?;
    let at = on_layer(plot.ctx(), response.layer_id, at);
    // What's drawn is a frame behind a drag, as in egui_plot's own.
    Some(plot.plot_from_screen(at - response.drag_delta()))
}

/// Ctrl and the wheel turned over a widget that zooms by itself (a paused
/// Graph), so the tab doesn't change its scale too.
pub fn use_zoom(ctx: &egui::Context) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("zoom_used"), frame));
}

/// Whether a widget took this frame's zoom ([`use_zoom`]).
pub fn zoom_used(ctx: &egui::Context) -> bool {
    let frame = ctx.data(|d| d.get_temp::<u64>(egui::Id::unique("zoom_used")));
    frame == Some(ctx.cumulative_frame_nr())
}

/// Where the primary button was let go this frame, if it was, in screen
/// points.
pub fn released_in(ctx: &egui::Context) -> Option<egui::Pos2> {
    ctx.input(|i| {
        i.raw.events.iter().rev().find_map(|e| match e {
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                ..
            } => Some(*pos),
            _ => None,
        })
    })
}
