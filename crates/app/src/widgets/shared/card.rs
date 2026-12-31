//! The card most widgets are drawn in: a rounded box with the title in a
//! strip along the top. [`draw`] draws a whole widget through its
//! [`WidgetType`](crate::widgets::WidgetType), whose default `draw` uses this card;
//! a widget with its own frame uses the pieces here as it needs.

use eframe::egui::{self, Color32, CornerRadius, Rect, Stroke, StrokeKind};
use nt4::Value;
use raptaboard_layout::WidgetContainer;

use super::props;
use super::text_style::{self, Family, TextStyle};

// How cards look. All sizes are screen points, not grid pixels: they stay
// the same at any grid size, so text stays readable.

/// Height of a card's title strip, in points.
pub const TITLE_HEIGHT: f32 = 24.0;
/// Space between the card's edge and its body, in points.
pub const BODY_MARGIN: f32 = 6.0;
/// Corner radius of the card, in points.
pub const CORNER_RADIUS: u8 = 10;
/// Corner radius for shapes filling the body, such as a Boolean Box's
/// color, in points. Smaller than the card's, as the body sits inside it.
pub const BODY_CORNER_RADIUS: u8 = 6;
/// Width of the card's border, in points.
pub const BORDER_WIDTH: f32 = 1.0;
/// Size of the title text, in points, unless the widget sets its own
/// ([`text_style::title_size`]).
pub const TITLE_FONT_SIZE: f32 = text_style::DEFAULT_TITLE_SIZE;
/// Size of grey messages ("no value") and placeholder text, in points.
pub const MESSAGE_FONT_SIZE: f32 = 12.0;
/// Distance of each of the placeholder's two lines from the body's middle,
/// in points.
const PLACEHOLDER_LINE_OFFSET: f32 = 8.0;

/// The setting for where a card's title goes ([`TitlePlace`]).
pub const TITLE_PLACE: &str = "title_place";

/// Where a card's title goes (`docs/streamdeck.md` B5): the bar along the
/// top, small text inside the card over its body, or nowhere. Inside or
/// hidden, the body gets the whole card, which helps small widgets (a
/// Stream Deck key). While the layout is unlocked for editing every card
/// keeps its bar, which is where a widget that takes input is dragged
/// from ([`set_editing`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitlePlace {
    /// A bar along the top, the body below it (the default).
    Bar,
    /// Small text at the top, inside the card, over the body.
    InsideTop,
    /// Small text at the bottom, inside the card, over the body.
    InsideBottom,
    /// No title.
    Hidden,
}

impl TitlePlace {
    /// Every place, with how it's saved (`None` for the default) and its
    /// name in the settings dialog.
    pub const ALL: [(TitlePlace, Option<&str>, &str); 4] = [
        (TitlePlace::Bar, None, "Bar on top"),
        (TitlePlace::InsideTop, Some("inside_top"), "Inside, top"),
        (
            TitlePlace::InsideBottom,
            Some("inside_bottom"),
            "Inside, bottom",
        ),
        (TitlePlace::Hidden, Some("hidden"), "Hidden"),
    ];

    /// The place `props` sets ([`TITLE_PLACE`]); the bar if none or one
    /// this version doesn't know.
    ///
    /// ```
    /// use raptaboard::widgets::shared::card::{TITLE_PLACE, TitlePlace};
    /// let mut props = serde_json::Map::new();
    /// assert_eq!(TitlePlace::of(&props), TitlePlace::Bar);
    /// props.insert(TITLE_PLACE.into(), "hidden".into());
    /// assert_eq!(TitlePlace::of(&props), TitlePlace::Hidden);
    /// ```
    pub fn of(props: &serde_json::Map<String, serde_json::Value>) -> TitlePlace {
        let saved = props.get(TITLE_PLACE).and_then(serde_json::Value::as_str);
        TitlePlace::ALL
            .iter()
            .find(|(_, key, _)| key.is_some() && *key == saved)
            .map_or(TitlePlace::Bar, |(place, _, _)| *place)
    }
}

/// Says whether the grid is being edited (unlocked) this frame: then cards
/// keep their title bar, to drag widgets by, whatever their [`TitlePlace`].
/// The grid sets it each frame; elsewhere (a Stream Deck's keys) it's off.
pub fn set_editing(ctx: &egui::Context, editing: bool) {
    ctx.data_mut(|d| d.insert_temp(editing_id(), editing));
}

fn editing(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(editing_id())).unwrap_or(false)
}

fn editing_id() -> egui::Id {
    egui::Id::unique("card_editing")
}

/// The [`TitlePlace`] a card in `props` is drawn with now: the bar while
/// editing. A plugin on a Deck tab's keys has no bar otherwise: it draws on
/// the whole of each key, labels of its own included.
pub fn title_place(
    ctx: &egui::Context,
    props: &serde_json::Map<String, serde_json::Value>,
) -> TitlePlace {
    if editing(ctx) {
        return TitlePlace::Bar;
    }
    match TitlePlace::of(props) {
        TitlePlace::Bar if props.contains_key(raptaboard_plugin_host::DECK_KEYS) => {
            TitlePlace::Hidden
        }
        place => place,
    }
}

/// Draw an empty card with `title` in a strip along the top, in the title
/// style `props` sets ([`text_style::TITLE`]), and return the space left
/// below the title for the body. Also used for List Layouts. With the title
/// inside or hidden ([`TitlePlace`]), the body is the whole card.
pub fn draw_card(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    title: &str,
    props: &serde_json::Map<String, serde_json::Value>,
) -> Rect {
    // A background rule's color, while the card's widget is shown (D4).
    let fill = rule_colors(painter.ctx())
        .background
        .unwrap_or(visuals.extreme_bg_color);
    painter.rect(
        rect,
        CornerRadius::same(CORNER_RADIUS),
        fill,
        Stroke::new(BORDER_WIDTH, visuals.widgets.noninteractive.bg_stroke.color),
        StrokeKind::Inside,
    );
    let place = title_place(painter.ctx(), props);
    match place {
        TitlePlace::Bar => {}
        TitlePlace::Hidden => return rect,
        TitlePlace::InsideTop | TitlePlace::InsideBottom => {
            draw_inside_title(painter, visuals, rect, title, props, place);
            return rect;
        }
    }
    let (title_rect, body_rect) = rect.split_top_bottom_at_y(rect.min.y + TITLE_HEIGHT);
    painter.rect_filled(
        // Inside the border, with corners that follow the card's.
        title_rect.shrink(BORDER_WIDTH),
        CornerRadius {
            nw: CORNER_RADIUS - BORDER_WIDTH as u8,
            ne: CORNER_RADIUS - BORDER_WIDTH as u8,
            sw: 0,
            se: 0,
        },
        visuals.faint_bg_color,
    );
    let style = TextStyle::read(props, text_style::TITLE);
    let size = text_style::title_size(props).min(text_style::MAX_BAR_TITLE_SIZE);
    let font = style.font(painter.ctx(), Family::Sans, size);
    style.text(
        &painter.with_clip_rect(title_rect.intersect(painter.clip_rect())),
        title_rect.center(),
        egui::Align2::CENTER_CENTER,
        title,
        font,
        style.color_or(visuals.text_color()),
    );
    body_rect
}

/// The standard card (its box and title) for a widget type whose body
/// needs a full [`Ui`](egui::Ui), with the type's
/// [`show_body`](crate::widgets::WidgetType::show_body) drawn inside it:
/// what such a type's [`show`](crate::widgets::WidgetType::show) is, so it
/// looks and works the same on the grid and in a List Layout. Returns the
/// value to send, as `show_body` does.
pub fn show_body_in_card<W: crate::widgets::WidgetType + ?Sized>(
    ty: &W,
    ui: &mut egui::Ui,
    rect: Rect,
    widget: &WidgetContainer,
    live: &crate::widgets::Live<'_>,
) -> Option<Value> {
    let body = draw_card(
        ui.painter(),
        ui.visuals(),
        rect,
        &widget.title,
        &widget.properties,
    );
    ty.show_body(ui, body.shrink(BODY_MARGIN), widget, live)
}

/// Show a widget in `rect` with its type's
/// [`show`](crate::widgets::WidgetType::show), given a [`Ui`](egui::Ui) for
/// widgets that need one. Types not built yet get the placeholder card.
pub fn show(
    ui: &mut egui::Ui,
    rect: Rect,
    widget: &WidgetContainer,
    live: &crate::widgets::Live<'_>,
) -> Option<Value> {
    // Its background and tint rules' colors now (D4), for the card and its
    // pictures while it's drawn; its text black or white on the background.
    let p = &widget.properties;
    let colors = rule_colors_for(ui.ctx(), p, live.value, live.frame.others);
    let style = colors.background.map(|fill| {
        let old = ui.style().clone();
        ui.visuals_mut().override_text_color = Some(props::text_color_on(fill));
        old
    });
    let ctx = ui.ctx().clone();
    let sent = with_rule_colors(&ctx, colors, || {
        match crate::widgets::find(&widget.widget_type) {
            Some(ty) => ty.show(ui, rect, widget, live),
            None => {
                draw_plain(ui.painter(), ui.visuals(), rect, widget, live.value);
                None
            }
        }
    });
    if let Some(old) = style {
        ui.set_style(old);
    }
    // Its border rules' border, over it (D), inside a Radio key's lit frame.
    let border_rect = crate::deck::keys::border_rect(widget, rect);
    super::border::draw_on(ui.painter(), border_rect, p, live.value, live.frame.others);
    sent
}

/// The colors a widget with settings `p` gets now from its background and
/// picture tint rules (D4), its own value being `own` and other topics'
/// newest values `others`. A blinking rule's color is `None` while it's
/// off, and `ctx` is asked to draw again when it changes.
pub fn rule_colors_for(
    ctx: &egui::Context,
    p: &serde_json::Map<String, serde_json::Value>,
    own: Option<&Value>,
    others: &std::collections::HashMap<&str, &Value>,
) -> RuleColors {
    use super::border::{BACKGROUND, TINT, color_in, shown_now};
    let pick = |set| color_in(p, set, own, others).and_then(|c| shown_now(ctx, c));
    RuleColors {
        background: pick(&BACKGROUND),
        tint: pick(&TINT),
    }
}

/// Runs `draw` with `colors` lent to the drawing on `ctx` (the card's fill,
/// [`draw_card`], and its pictures' tint), then puts back the colors lent
/// before, so a widget drawn inside another keeps its own.
pub fn with_rule_colors<R>(ctx: &egui::Context, colors: RuleColors, draw: impl FnOnce() -> R) -> R {
    let before = rule_colors(ctx);
    set_rule_colors(ctx, colors);
    let out = draw();
    set_rule_colors(ctx, before);
    out
}

/// The colors a widget's background and tint rules give it now (D4), lent
/// by [`show`] to the drawing while it's shown: the card's fill
/// ([`draw_card`]) and its pictures' tint
/// ([`image_pick::draw_tinted`](super::image_pick::draw_tinted)).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RuleColors {
    /// The card's background, if a rule gives one.
    pub background: Option<Color32>,
    /// The pictures' tint, if a rule gives one.
    pub tint: Option<Color32>,
}

fn rule_colors_id() -> egui::Id {
    egui::Id::unique("card_rule_colors")
}

/// The rule colors of the widget being shown on `ctx` now (none outside
/// [`show`]).
pub fn rule_colors(ctx: &egui::Context) -> RuleColors {
    ctx.data(|d| d.get_temp(rule_colors_id()))
        .unwrap_or_default()
}

fn set_rule_colors(ctx: &egui::Context, colors: RuleColors) {
    ctx.data_mut(|d| d.insert_temp(rule_colors_id(), colors));
}

/// Run `draw` with a painter that can't draw outside `body`, and the body
/// less a small margin, so long text stays inside the card.
pub fn draw_clipped(painter: &egui::Painter, body: Rect, draw: impl FnOnce(&egui::Painter, Rect)) {
    let inside = painter.with_clip_rect(body.intersect(painter.clip_rect()));
    draw(&inside, body.shrink(BODY_MARGIN));
}

/// Text laid out as `galley` with its top left at `at`, on a see-through
/// box so it reads over a plot. Returns the box.
pub fn draw_backed(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    at: egui::Pos2,
    galley: std::sync::Arc<egui::Galley>,
) -> Rect {
    let back = Rect::from_min_size(at, galley.size()).expand(3.0);
    painter.rect_filled(
        back,
        CornerRadius::same(3),
        visuals.extreme_bg_color.gamma_multiply(0.85),
    );
    painter.galley(at, galley, visuals.text_color());
    back
}

/// The title as small text inside the card, at its top or bottom, on a
/// dark backing so it reads over anything. It's drawn on a layer just above
/// the card's, as the widget's body is drawn after the card.
fn draw_inside_title(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    title: &str,
    props: &serde_json::Map<String, serde_json::Value>,
    place: TitlePlace,
) {
    if title.is_empty() {
        return;
    }
    let base = painter.layer_id();
    let layer = egui::LayerId::new(
        base.order,
        base.id
            .with(("card_title", rect.min.x.to_bits(), rect.min.y.to_bits())),
    );
    painter.ctx().set_sublayer(base, layer);
    let top = painter.clone().with_layer_id(layer);
    let style = TextStyle::read(props, text_style::TITLE);
    let font = style.font(painter.ctx(), Family::Sans, text_style::title_size(props));
    let color = style.color_or(visuals.text_color());
    let galley = style.galley(&top, title, font.clone(), color);
    let inner = rect.shrink(BORDER_WIDTH + 2.0);
    let size = galley.size().min(inner.size()) + egui::vec2(8.0, 2.0);
    let backing = match place {
        TitlePlace::InsideBottom => Rect::from_center_size(
            egui::pos2(inner.center().x, inner.max.y - size.y / 2.0),
            size,
        ),
        _ => Rect::from_center_size(
            egui::pos2(inner.center().x, inner.min.y + size.y / 2.0),
            size,
        ),
    };
    let top = top.with_clip_rect(rect.intersect(painter.clip_rect()));
    top.rect_filled(
        backing,
        CornerRadius::same(BODY_CORNER_RADIUS),
        visuals.extreme_bg_color.gamma_multiply(0.75),
    );
    style.text(
        &top.with_clip_rect(backing.intersect(top.clip_rect())),
        backing.center(),
        egui::Align2::CENTER_CENTER,
        title,
        font,
        color,
    );
}

/// Draw a widget in `rect` with its type's [`draw`](crate::widgets::WidgetType::draw)
/// (the standard card unless the type has its own), with only a painter: a
/// drag's preview, and widgets drawn whole on the deck's keys. `value` is
/// the newest value of the widget's topic, if any, and `others` other
/// topics' newest values, for its background, tint and border rules, as
/// [`show`] uses them. Types that aren't built yet get a card saying what
/// they are and what they're bound to.
pub fn draw(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    widget: &WidgetContainer,
    value: Option<&Value>,
    others: &std::collections::HashMap<&str, &Value>,
) {
    let p = &widget.properties;
    let colors = rule_colors_for(painter.ctx(), p, value, others);
    let mut visuals = visuals.clone();
    if let Some(fill) = colors.background {
        visuals.override_text_color = Some(props::text_color_on(fill));
    }
    with_rule_colors(painter.ctx(), colors, || {
        draw_plain(painter, &visuals, rect, widget, value);
    });
    let border_rect = crate::deck::keys::border_rect(widget, rect);
    super::border::draw_on(painter, border_rect, p, value, others);
}

/// [`draw`] without the widget's rules.
fn draw_plain(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    rect: Rect,
    widget: &WidgetContainer,
    value: Option<&Value>,
) {
    if let Some(ty) = crate::widgets::find(&widget.widget_type) {
        ty.draw(painter, visuals, rect, widget, value);
        return;
    }
    let body = draw_card(painter, visuals, rect, &widget.title, &widget.properties);
    let what = placeholder_text(&widget.widget_type);
    draw_clipped(painter, body, |painter, body| {
        let font = egui::FontId::proportional(MESSAGE_FONT_SIZE);
        for (line, dy) in [
            (what.as_str(), -PLACEHOLDER_LINE_OFFSET),
            (widget.topic().unwrap_or(""), PLACEHOLDER_LINE_OFFSET),
        ] {
            painter.text(
                body.center() + egui::vec2(0.0, dy),
                egui::Align2::CENTER_CENTER,
                line,
                font.clone(),
                visuals.weak_text_color(),
            );
        }
    });
}

/// What the placeholder card says a widget is: its type, or for a plugin
/// that isn't installed (its pack removed, or never installed here), that.
/// The widget keeps its settings, for when the plugin is back.
///
/// ```
/// use raptaboard::widgets::shared::card::placeholder_text;
/// assert_eq!(placeholder_text("plugin:doom"), "Missing plugin: doom");
/// assert_eq!(placeholder_text("Some New Widget"), "Some New Widget");
/// ```
pub fn placeholder_text(widget_type: &str) -> String {
    match widget_type.strip_prefix(crate::plugins::TYPE_PREFIX) {
        Some(name) => format!("Missing plugin: {name}"),
        None => widget_type.to_string(),
    }
}

/// Draw `text` as large as fits in `rect`, centered, in `color`. For
/// widgets whose whole body is one value (a Text Display with Fit text, Match Time).
pub fn draw_fitted(painter: &egui::Painter, rect: Rect, text: &str, color: egui::Color32) {
    draw_fitted_styled(
        painter,
        rect,
        text,
        color,
        &TextStyle::default(),
        Family::Sans,
    );
}

/// [`draw_fitted`] in `style` (its font, or `default`; bold; italic). The
/// color is `color`: the caller picks between the style's and its own.
pub fn draw_fitted_styled(
    painter: &egui::Painter,
    rect: Rect,
    text: &str,
    color: egui::Color32,
    style: &TextStyle,
    default: Family,
) {
    // Measure at a known size, then scale to fit both ways.
    const MEASURE: f32 = 100.0;
    let font = |size| style.font(painter.ctx(), default, size);
    let size = style.galley(painter, text, font(MEASURE), color).size();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let fitted = (MEASURE * scale).clamp(4.0, 400.0);
    style.text(
        painter,
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font(fitted),
        color,
    );
}

/// Say in grey why a widget has nothing to show: `"no value"` yet, or a
/// value of the wrong type.
pub fn draw_message(painter: &egui::Painter, visuals: &egui::Visuals, rect: Rect, why: &str) {
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        why,
        egui::FontId::proportional(MESSAGE_FONT_SIZE),
        visuals.weak_text_color(),
    );
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    /// The body `draw_card` leaves for a card with title place `place`
    /// (`None` for the default), editing or not, and how many shapes it drew.
    fn body_for(place: Option<&str>, editing: bool) -> (Rect, usize) {
        let ctx = egui::Context::default();
        let mut props = serde_json::Map::new();
        if let Some(p) = place {
            props.insert(TITLE_PLACE.into(), p.into());
        }
        let rect = Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(128.0, 128.0));
        let mut body = Rect::NOTHING;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            set_editing(ui.ctx(), editing);
            body = draw_card(ui.painter(), ui.visuals(), rect, "Title", &props);
        });
        out.textures_delta.clear();
        (body, out.shapes.len())
    }

    #[test]
    fn the_body_is_below_the_bar_or_the_whole_card() {
        let card = Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(128.0, 128.0));
        let (bar, _) = body_for(None, false);
        assert_eq!(bar.min.y, card.min.y + TITLE_HEIGHT);
        for place in ["inside_top", "inside_bottom", "hidden"] {
            assert_eq!(body_for(Some(place), false).0, card, "{place}");
        }
        // Inside draws the title; hidden draws only the card.
        assert!(body_for(Some("inside_top"), false).1 > body_for(Some("hidden"), false).1);
        // Unknown: the bar.
        assert_eq!(body_for(Some("sideways"), false).0, bar);
    }

    #[test]
    fn editing_keeps_the_bar_to_drag_by() {
        let (bar, _) = body_for(None, false);
        for place in ["inside_top", "inside_bottom", "hidden"] {
            assert_eq!(body_for(Some(place), true).0, bar, "{place}");
        }
    }
}
