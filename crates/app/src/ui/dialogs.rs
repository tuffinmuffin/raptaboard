//! The settings dialogs for widgets, List Layouts and Groups. A widget's is
//! in pages: General, Colors (border, background and tint rules) and, on a
//! Deck tab, Deck key.

use eframe::egui::{self, Color32, Sense};
use raptaboard_layout::{LayoutContainer, WidgetContainer};

use crate::grid;
use crate::tabs::TabAction;
use crate::types::structs::{self, FieldInfo};
use crate::widgets::shared::props;
use crate::widgets::shared::settings as widget_settings;
use crate::widgets::{ValueInfo, group, list_layout};

use super::DashboardApp;
use super::deck_settings::{DeckKey, EnumStates};

/// A widget whose settings dialog is open.
#[derive(Debug, Clone)]
pub(super) enum Editing {
    /// A widget on the grid: its tab, its index in the tab's `containers`,
    /// and the widget as it was when the dialog opened, for Cancel. `new` is
    /// set for a widget just made to be named (New Label): Cancel removes it.
    Widget {
        tab: usize,
        index: usize,
        original: WidgetContainer,
        new: bool,
    },
    /// A List Layout: its tab, its index in the tab's `layouts`, and the
    /// list (with its children) as it was, for Cancel. `child` is the child
    /// whose settings are open inside the list's dialog, with that child as
    /// it was when they opened. `child_only` is set when they were opened
    /// by double-clicking the child: closing them then closes the dialog,
    /// rather than going back to the list's settings.
    List {
        tab: usize,
        index: usize,
        original: Box<LayoutContainer>,
        child: Option<(usize, WidgetContainer)>,
        child_only: bool,
    },
}

/// How dark the dim behind a settings dialog is, from 0 (none) to 255;
/// light, so the widget being changed can be seen.
pub(super) const SETTINGS_BACKDROP_ALPHA: u8 = 40;

/// A settings dialog's size when it first opens, in points, if the window
/// has room: tall enough for most widgets' settings without scrolling.
const SETTINGS_SIZE: egui::Vec2 = egui::vec2(720.0, 640.0);

/// The smallest a settings dialog can be made, in points.
const SETTINGS_MIN: egui::Vec2 = egui::vec2(320.0, 240.0);

/// The room kept between a settings dialog and the window's edges, in
/// points.
const SETTINGS_MARGIN: f32 = 24.0;

/// A part of a settings dialog, which [`show_settings`]'s `contents` draws
/// when asked for it, each once a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// Above the settings, always in view: a widget's pages.
    Top,
    /// The settings themselves, scrolled when they don't fit.
    Body,
    /// Below the settings, always in view: Done, Cancel and the like.
    Bottom,
}

/// Show a settings dialog titled `title`, which can be moved out of the
/// way of the widget it's changing by dragging its title bar, and resized
/// from its edges. It starts in the middle of the window, never larger than
/// the window, and reopens where and as large as it was last left (for this
/// run). `contents` draws each [`Part`]: the body scrolls between the top and
/// bottom, which stay in view. The grid behind is blocked while it's open,
/// as for any dialog, but only lightly dimmed, so changes can be seen.
/// `name` tells dialogs apart.
pub(super) fn show_settings(
    ctx: &egui::Context,
    name: &str,
    title: &str,
    mut contents: impl FnMut(&mut egui::Ui, Part),
) {
    // A backdrop over everything but the dialog, catching clicks and drags
    // so the grid can't be changed underneath.
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique((name, "backdrop")))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_black_alpha(SETTINGS_BACKDROP_ALPHA),
            );
        });
    let room = (screen.size() - egui::Vec2::splat(2.0 * SETTINGS_MARGIN)).max(SETTINGS_MIN);
    let size = SETTINGS_SIZE.min(room);
    egui::Window::new(title)
        .id(egui::Id::unique(name))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(true)
        .default_size(size)
        .min_size(SETTINGS_MIN)
        .max_size(room)
        .constrain(true)
        // Placed by its top left corner, in the middle: centered on its
        // middle instead, egui moved its far side as it was resized,
        // jiggling it to and fro under the pointer.
        .default_pos(screen.center() - size / 2.0)
        .show(ctx, |ui| {
            let part = |id: &str| egui::Id::unique((name, id));
            egui::Panel::bottom(part("bottom"))
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 6)))
                .resizable(false)
                .show(ui, |ui| contents(ui, Part::Bottom));
            egui::Panel::top(part("top"))
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 2)))
                .resizable(false)
                .show_separator_line(false)
                .show(ui, |ui| contents(ui, Part::Top));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    // Solid bars, shown whenever there's more to scroll to,
                    // not only once the pointer is over the settings.
                    ui.spacing_mut().scroll = super::scrolling::solid_bars();
                    egui::ScrollArea::both()
                        .id_salt(part("body"))
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            ui.add_space(4.0);
                            contents(ui, Part::Body);
                        });
                });
        });
}

/// A page of a widget's settings dialog, picked by the tabs along its top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    /// Its title, what it shows and how: the widget's own settings.
    #[default]
    General,
    /// Its border, background and tint rules.
    Colors,
    /// On a Deck tab, what its key does when pressed.
    DeckKey,
}

impl Page {
    /// Its tab's name.
    fn name(self) -> &'static str {
        match self {
            Page::General => "General",
            Page::Colors => "Colors",
            Page::DeckKey => "Deck key",
        }
    }
}

/// Where the widget settings dialog keeps its page, which stays picked for
/// the next widget's (for this run).
fn page_id() -> egui::Id {
    egui::Id::unique("widget_settings_page")
}

/// The settings dialog's "Preview" checkbox: while it's on, the grid is
/// drawn as the deck (or the locked layout) shows it.
pub(super) struct Preview<'a> {
    /// The checkbox's value.
    pub on: &'a mut bool,
    /// Whether the widget is on a Deck tab, for the checkbox's hint.
    pub deck: bool,
}

/// Where a widget whose settings are open is.
pub(super) enum WidgetIn<'a> {
    /// On the grid: it can be pinned in place. On a Deck tab its key can
    /// have a press action.
    Grid {
        /// On a Deck tab, what its key's rows need (the layout's Deck
        /// tabs' names, an enum's names); `None` on a normal tab.
        deck: Option<DeckKey<'a>>,
    },
    /// In a List Layout or Group; with the layout's shared settings, if it
    /// has any: a checkbox to use them, a note, and the rows they grey out.
    /// In a group on a Deck tab's keys, what its key's rows need: its key
    /// can have a press action too.
    Layout(Option<&'a Shared>, Option<DeckKey<'a>>),
}

/// A List Layout's or Group's shared settings, as a widget inside's dialog
/// shows them.
pub(super) struct Shared {
    /// What they set: "update period 0.50 s, text size 24 pt".
    pub note: String,
    /// The settings they set ([`group::controlled_keys`]).
    pub keys: Vec<&'static str>,
}

/// One widget's settings in a dialog titled `heading`, with Done, Cancel
/// and Reset settings; `within` adds "Pin in place" (on the grid) or a
/// note above the settings (in a group). Returns `Some(true)` for Done, `Some(false)` for
/// Cancel or Esc, `None` while it stays open. Changes are made to `widget`
/// as they happen; on Cancel the caller puts the original back.
/// `preview` is the "Preview" checkbox. `tints` are the Deck tab's Radio
/// groups' tints, changed by a Radio key's rows ([`crate::deck::tint`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn widget_window(
    ctx: &egui::Context,
    heading: &str,
    widget: &mut WidgetContainer,
    value: ValueInfo<'_>,
    within: WidgetIn<'_>,
    preview: Preview<'_>,
    tints: &mut serde_json::Map<String, serde_json::Value>,
) -> Option<bool> {
    let topics = value.topics;
    let mut close = None;
    let (shared, deck_key, on_grid) = match within {
        WidgetIn::Grid { deck } => (None, deck, true),
        WidgetIn::Layout(shared, deck) => (shared, deck, false),
    };
    let pages: &[Page] = if deck_key.is_some() {
        &[Page::General, Page::Colors, Page::DeckKey]
    } else {
        &[Page::General, Page::Colors]
    };
    let mut page = ctx
        .data(|d| d.get_temp::<Page>(page_id()))
        .filter(|p| pages.contains(p))
        .unwrap_or_default();
    show_settings(ctx, "widget_settings", heading, |ui, part| match part {
        Part::Top => {
            ui.horizontal(|ui| {
                for p in pages {
                    ui.selectable_value(&mut page, *p, p.name());
                }
            });
            ui.separator();
        }
        Part::Body => match page {
            Page::General => {
                // What the widget's group or list sets is greyed out while
                // it uses them.
                let using = props::flag(&widget.properties, group::USE_SHARED, true);
                let controlled = match shared {
                    Some(shared) if using => shared.keys.as_slice(),
                    _ => &[],
                };
                props::set_controlled(ui.ctx(), controlled);
                if let Some(shared) = shared {
                    let mut using = using;
                    if ui
                        .checkbox(&mut using, "Use the shared settings")
                        .on_hover_text(
                            "Off, this widget uses only its own settings, not its group's or list's",
                        )
                        .changed()
                    {
                        let value = (!using).then_some(false.into());
                        props::set_property(&mut widget.properties, group::USE_SHARED, value);
                    }
                    ui.add_enabled_ui(using, |ui| ui.weak(&shared.note));
                    ui.add_space(4.0);
                }
                widget_settings::show(ui, widget, value);
                props::set_controlled(ui.ctx(), &[]);
                if on_grid {
                    ui.add_space(4.0);
                    pin_checkbox(ui, &mut widget.properties);
                }
            }
            Page::Colors => widget_settings::colors(ui, widget, topics),
            Page::DeckKey => {
                if let Some(deck_key) = &deck_key {
                    super::deck_settings::deck_key_rows(
                        ui,
                        &mut widget.properties,
                        &widget.widget_type,
                        topics,
                        deck_key,
                        tints,
                    );
                }
            }
        },
        Part::Bottom => {
            ui.horizontal(|ui| {
                if ui.button("Done").clicked() {
                    close = Some(true);
                }
                if ui.button("Cancel").on_hover_text("Esc").clicked() {
                    close = Some(false);
                }
                ui.separator();
                let custom = widget_settings::has_custom_settings(widget);
                if ui
                    .add_enabled(custom, egui::Button::new("Reset settings"))
                    .on_hover_text(
                        "Put every setting back to its default. The title is kept; \
                         Cancel still undoes this.",
                    )
                    .on_disabled_hover_text("All settings are at their defaults")
                    .clicked()
                {
                    widget_settings::reset_settings(widget);
                }
                ui.separator();
                if ui
                    .checkbox(preview.on, "Preview")
                    .on_hover_text(if preview.deck {
                        "Show the widgets as the Stream Deck's keys draw them while this dialog \
                         is open, titles in their chosen place"
                    } else {
                        "Show the widgets as they look when the layout is locked while this \
                         dialog is open, titles in their chosen place"
                    })
                    .changed()
                {
                    ui.ctx().request_repaint();
                }
            });
        }
    });
    ctx.data_mut(|d| d.insert_temp(page_id(), page));
    // Esc cancels. A click outside does nothing, so a stray click doesn't
    // throw away the changes.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = Some(false);
    }
    close
}

/// "Pin in place" for a widget or List Layout on the grid
/// ([`grid::PINNED`]): never pushed aside or packed.
pub(super) fn pin_checkbox(
    ui: &mut egui::Ui,
    props: &mut serde_json::Map<String, serde_json::Value>,
) {
    let mut pinned = props.get(grid::PINNED).and_then(|v| v.as_bool()) == Some(true);
    if ui
        .checkbox(&mut pinned, "Pin in place")
        .on_hover_text(
            "Never pushed aside by another widget or moved by Pack widgets; \
             it still moves when you drag it",
        )
        .changed()
    {
        if pinned {
            props.insert(grid::PINNED.into(), true.into());
        } else {
            props.remove(grid::PINNED);
        }
    }
}

impl DashboardApp {
    /// Whether a dialog that has to be answered first is open: the
    /// dashboard's shortcuts are off. A new dialog is added here.
    pub(super) fn dialog_open(&self) -> bool {
        self.editing.is_some()
            || self.radio_wizard.is_some()
            || self.confirm_close.is_some()
            || self.file.unsaved_prompt.is_some()
            || self.file.run_prompt
            || self.file.load_problem.is_some()
    }

    /// The NT type of the value `widget` shows: its saved `data_type`, or
    /// for a struct field the type in its `struct_meta`, or else the type
    /// the server announced for its topic, or for a table (a chooser) its
    /// `.type` (`String Chooser`). `None` if none of those is known.
    pub(super) fn value_type(&self, widget: &WidgetContainer) -> Option<String> {
        let saved = |v: Option<&serde_json::Value>| v?.as_str().map(str::to_owned);
        if let Some(ty) = saved(widget.properties.get(props::DATA_TYPE)) {
            return Some(ty);
        }
        if widget.struct_meta().is_some() {
            return saved(
                widget
                    .properties
                    .get("struct_meta")
                    .and_then(|m| m.get("type")),
            );
        }
        let name = widget.topic()?;
        if let Some(topic) = self.nt.client()?.topic(name) {
            return Some(topic.ty.to_string());
        }
        // A table: its `.type`.
        let table_type = format!("{}/.type", name.trim_end_matches('/'));
        self.nt
            .topics()
            .into_iter()
            .find(|t| *t.name == *table_type)
            .and_then(|t| match t.value?.value {
                nt4::Value::String(ty) => Some(ty),
                _ => None,
            })
    }

    /// The settings dialog for a widget or List Layout, while one is open.
    /// Changes show on the grid as they're made; Cancel or Esc puts things
    /// back as they were, and the whole visit is one step for undo.
    pub(super) fn widget_dialog(&mut self, ctx: &egui::Context) {
        match self.editing {
            Some(Editing::Widget { .. }) => self.single_widget_dialog(ctx),
            Some(Editing::List { .. }) => self.list_dialog(ctx),
            None => {}
        }
    }

    /// Every topic on the server, as (full name, NT type), for settings
    /// that refer to other topics.
    pub(super) fn topic_list(&self) -> Vec<(String, String)> {
        self.nt
            .topics()
            .into_iter()
            .map(|t| (t.name.to_string(), t.ty.to_string()))
            .collect()
    }

    /// The unit robot code gives `widget`'s topic, if it does.
    pub(super) fn topic_unit(&self, widget: &WidgetContainer) -> Option<&str> {
        let units = self.nt.units()?;
        units.get(widget.topic()?).map(String::as_str)
    }

    /// The type and struct field info for `widget`'s settings.
    pub(super) fn value_facts(
        &self,
        widget: &WidgetContainer,
    ) -> (Option<String>, Option<FieldInfo>) {
        let field = widget.struct_meta().and_then(|meta| {
            structs::field_info(self.nt.structs()?, &meta.schema_name, &meta.path)
        });
        (self.value_type(widget), field)
    }

    /// An enum `widget`'s states now and where it writes them, for its
    /// Deck key's rows (C7); `None` for other widgets.
    fn enum_states(&self, widget: &WidgetContainer) -> Option<EnumStates> {
        if !crate::deck::action::has_enum(&widget.widget_type) {
            return None;
        }
        let topics = self.nt.topics();
        let values: std::collections::HashMap<&str, &nt4::Value> = topics
            .iter()
            .filter_map(|t| Some((&*t.name, &t.value.as_ref()?.value)))
            .collect();
        let states = crate::deck::action::enum_choices(widget, &values).unwrap_or_default();
        let has = |t: &str| topics.iter().any(|x| &*x.name == t);
        let sends_to = crate::widgets::builtin::enums::sends_to(widget, &has)
            .and_then(|(topic, ty)| Some((topic, ty?.to_string())));
        Some(EnumStates { states, sends_to })
    }

    /// The settings of a widget on the grid.
    pub(super) fn single_widget_dialog(&mut self, ctx: &egui::Context) {
        let Some(Editing::Widget { tab, index, .. }) = self.editing else {
            return;
        };
        let Some(widget) = self.widget_at(tab, index) else {
            self.editing = None;
            return;
        };
        let (nt_type, field) = self.value_facts(widget);
        let unit = self.topic_unit(widget).map(str::to_owned);
        let topics = self.topic_list();
        let enum_states = self.enum_states(widget);
        let deck = self
            .layout
            .tabs
            .get(tab)
            .is_some_and(|t| t.deck_model().is_some());
        let deck_tabs: Vec<String> = crate::deck::choice::deck_tabs(&self.layout)
            .into_iter()
            .map(|i| self.layout.tabs[i].name.clone())
            .collect();
        let mut tints = self
            .layout
            .tabs
            .get(tab)
            .map(crate::deck::tint::tints)
            .unwrap_or_default();
        let tints_were = tints.clone();
        let Some(widget) = self
            .layout
            .tabs
            .get_mut(tab)
            .and_then(|t| t.grid_layout.containers.get_mut(index))
        else {
            return;
        };
        let close = widget_window(
            ctx,
            "Widget settings",
            widget,
            ValueInfo {
                nt_type: nt_type.as_deref(),
                field: field.as_ref(),
                topics: &topics,
                unit: unit.as_deref(),
                units: self.nt.units(),
            },
            WidgetIn::Grid {
                deck: deck.then(|| DeckKey {
                    tabs: &deck_tabs,
                    enum_states,
                }),
            },
            Preview {
                on: if deck {
                    &mut self.preview_locked_deck
                } else {
                    &mut self.preview_locked
                },
                deck,
            },
            &mut tints,
        );
        match close {
            Some(true) => self.editing = None,
            Some(false) => match self.editing.take() {
                Some(Editing::Widget { new: true, .. }) => {
                    self.layout.tabs[tab].grid_layout.containers.remove(index);
                    self.selected = None;
                }
                Some(Editing::Widget { original, .. }) => *widget = original,
                _ => {}
            },
            None => {}
        }
        self.keep_tints(tab, tints_were, tints, close);
    }

    /// Keeps a settings dialog's changes to Deck tab `tab`'s Radio group
    /// tints (`now`, from `was` before this frame), remembering how they were
    /// when it first changed them; on Cancel (`close` is `Some(false)`) puts
    /// those back, and once it closes forgets them.
    fn keep_tints(
        &mut self,
        tab: usize,
        was: serde_json::Map<String, serde_json::Value>,
        now: serde_json::Map<String, serde_json::Value>,
        close: Option<bool>,
    ) {
        if now != was {
            if self.tints_before.is_none() {
                self.tints_before = Some((tab, was));
            }
            if let Some(t) = self.layout.tabs.get_mut(tab) {
                crate::deck::tint::set_tints(t, now);
            }
        }
        if close.is_some()
            && let Some((t, before)) = self.tints_before.take()
            && close == Some(false)
            && let Some(t) = self.layout.tabs.get_mut(t)
        {
            crate::deck::tint::set_tints(t, before);
        }
    }

    /// The widget at `index` in tab `tab`'s `containers`.
    pub(super) fn widget_at(&self, tab: usize, index: usize) -> Option<&WidgetContainer> {
        self.layout.tabs.get(tab)?.grid_layout.containers.get(index)
    }

    /// The settings of a List Layout: its title, label position and
    /// children. A child's Edit… shows that child's widget settings in the
    /// same dialog; its Done or Cancel comes back to the list.
    pub(super) fn list_dialog(&mut self, ctx: &egui::Context) {
        let Some(Editing::List {
            tab, index, child, ..
        }) = &self.editing
        else {
            return;
        };
        let (tab, index, child) = (*tab, *index, child.as_ref().map(|(c, _)| *c));
        let deck = self
            .layout
            .tabs
            .get(tab)
            .is_some_and(|t| t.deck_model().is_some());
        let Some(list) = self
            .layout
            .tabs
            .get(tab)
            .and_then(|t| t.grid_layout.layouts.get(index))
        else {
            self.editing = None;
            return;
        };

        // A child's settings, inside the list's dialog.
        if let Some(c) = child {
            let Some(widget) = list.children.get(c) else {
                self.close_child();
                return;
            };
            let (nt_type, field) = self.value_facts(widget);
            let unit = self.topic_unit(widget).map(str::to_owned);
            let topics = self.topic_list();
            let heading = format!("{}: {}", list.title, widget.title);
            let enum_states = self.enum_states(widget);
            let key_tabs: Option<Vec<String>> = (deck && group::on_keys(list)).then(|| {
                crate::deck::choice::deck_tabs(&self.layout)
                    .into_iter()
                    .map(|i| self.layout.tabs[i].name.clone())
                    .collect()
            });
            let shared = group::shared_note(list, widget).map(|got| Shared {
                note: format!(
                    "Set by the {}: {got}.",
                    if group::is_group(list) {
                        "group"
                    } else {
                        "list"
                    }
                ),
                keys: group::controlled_keys(list),
            });
            let mut tints = self
                .layout
                .tabs
                .get(tab)
                .map(crate::deck::tint::tints)
                .unwrap_or_default();
            let tints_were = tints.clone();
            let Some(widget) = self
                .layout
                .tabs
                .get_mut(tab)
                .and_then(|t| t.grid_layout.layouts.get_mut(index))
                .and_then(|l| l.children.get_mut(c))
            else {
                return;
            };
            let close = widget_window(
                ctx,
                &heading,
                widget,
                ValueInfo {
                    nt_type: nt_type.as_deref(),
                    field: field.as_ref(),
                    topics: &topics,
                    unit: unit.as_deref(),
                    units: self.nt.units(),
                },
                WidgetIn::Layout(
                    shared.as_ref(),
                    key_tabs
                        .as_deref()
                        .map(|tabs| DeckKey { tabs, enum_states }),
                ),
                Preview {
                    on: if deck {
                        &mut self.preview_locked_deck
                    } else {
                        &mut self.preview_locked
                    },
                    deck,
                },
                &mut tints,
            );
            self.keep_tints(tab, tints_were, tints, close);
            let Some(widget) = self
                .layout
                .tabs
                .get_mut(tab)
                .and_then(|t| t.grid_layout.layouts.get_mut(index))
                .and_then(|l| l.children.get_mut(c))
            else {
                return;
            };
            match close {
                Some(true) => self.close_child(),
                Some(false) => {
                    if let Some(Editing::List {
                        child: Some((_, original)),
                        ..
                    }) = &self.editing
                    {
                        *widget = original.clone();
                    }
                    self.close_child();
                }
                None => {}
            }
            return;
        }

        let Some(list) = self
            .layout
            .tabs
            .get_mut(tab)
            .and_then(|t| t.grid_layout.layouts.get_mut(index))
        else {
            return;
        };
        let mut close = None;
        let mut action = None;
        let heading = if crate::widgets::group::is_group(list) {
            "Group settings"
        } else {
            "List settings"
        };
        show_settings(ctx, "list_settings", heading, |ui, part| match part {
            Part::Top => {}
            Part::Body => {
                if crate::widgets::group::is_group(list) {
                    crate::widgets::group::settings(ui, list);
                } else {
                    action = list_layout::settings(ui, list);
                }
                // Apart from the rows for the widgets inside: it's the layout's own.
                ui.separator();
                pin_checkbox(ui, &mut list.properties);
            }
            Part::Bottom => {
                ui.horizontal(|ui| {
                    if ui.button("Done").clicked() {
                        close = Some(true);
                    }
                    if ui.button("Cancel").on_hover_text("Esc").clicked() {
                        close = Some(false);
                    }
                });
            }
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = Some(false);
        }
        if let Some(list_layout::ListAction::EditChild(c)) = action
            && let Some(widget) = list.children.get(c)
            && let Some(Editing::List { child, .. }) = &mut self.editing
        {
            *child = Some((c, widget.clone()));
        }
        match close {
            Some(true) => self.editing = None,
            Some(false) => {
                if let Some(Editing::List { original, .. }) = self.editing.take() {
                    *list = *original;
                }
            }
            None => {}
        }
    }

    /// The open tab's List Layouts (`groups` false) or Groups (true), in
    /// order, for a menu: each one's index in the tab's `layouts`, and its
    /// title, with a number added where two share one ("List Layout (2)").
    pub(super) fn layout_names(&self, groups: bool) -> Vec<(usize, String)> {
        let Some(tab) = self.layout.tabs.get(self.current_tab) else {
            return Vec::new();
        };
        let picked: Vec<(usize, &str)> = tab
            .grid_layout
            .layouts
            .iter()
            .enumerate()
            .filter(|(_, l)| crate::widgets::group::is_group(l) == groups)
            .map(|(i, l)| (i, l.title.as_str()))
            .collect();
        let titles: Vec<&str> = picked.iter().map(|(_, t)| *t).collect();
        picked
            .iter()
            .map(|(i, _)| *i)
            .zip(list_layout::numbered(&titles))
            .collect()
    }

    /// Leave a child's settings and go back to its list's.
    /// Close a list child's settings: back to the list's, or (opened by
    /// double-clicking the child) close the dialog.
    pub(super) fn close_child(&mut self) {
        match &mut self.editing {
            Some(Editing::List {
                child_only: true, ..
            }) => self.editing = None,
            Some(Editing::List { child, .. }) => *child = None,
            _ => {}
        }
    }

    /// The "close this tab?" question, while one is open.
    pub(super) fn close_dialog(&mut self, ctx: &egui::Context) {
        let Some(i) = self.confirm_close else { return };
        let Some(tab) = self.layout.tabs.get(i) else {
            self.confirm_close = None;
            return;
        };
        let name = tab.name.clone();
        let widgets = tab.grid_layout.containers.len() + tab.grid_layout.layouts.len();
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("confirm_close_tab")).show(ctx, |ui| {
            ui.heading(format!("Close \"{name}\"?"));
            ui.label(format!(
                "Its {widgets} widget{} will be removed.",
                if widgets == 1 { "" } else { "s" }
            ));
            ui.horizontal(|ui| {
                if ui.button("Close tab").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => self.run_tab_action(TabAction::Close(i)),
            Some(false) => self.confirm_close = None,
            None if modal.should_close() => self.confirm_close = None,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use eframe::egui::{Event, PointerButton, Pos2, RawInput, Rect};

    /// One frame showing a settings dialog, with `events`; returns where
    /// the dialog is.
    fn frame(ctx: &egui::Context, events: Vec<Event>) -> Rect {
        frame_on(ctx, egui::vec2(1200.0, 900.0), events, 1)
    }

    /// One frame showing a settings dialog of `rows` rows on a window of
    /// `size`, with `events`; returns where the dialog is.
    fn frame_on(ctx: &egui::Context, size: egui::Vec2, events: Vec<Event>, rows: usize) -> Rect {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            show_settings(&ctx, "test_settings", "Settings", |ui, part| {
                if part == Part::Body {
                    for _ in 0..rows {
                        ui.label("A setting");
                    }
                }
            });
        });
        output.textures_delta.clear();
        ctx.memory(|m| m.area_rect(egui::Id::unique("test_settings")))
            .expect("the dialog was drawn")
    }

    #[test]
    fn settings_dialogs_can_be_dragged_out_of_the_way() {
        let ctx = egui::Context::default();
        // A few frames to settle on its size.
        for _ in 0..4 {
            frame(&ctx, vec![]);
        }
        let start = frame(&ctx, vec![]);
        // It starts in the middle of the window (centered on its first
        // frame's size, a point off once settled).
        assert!(
            (start.center() - Pos2::new(600.0, 450.0)).length() <= 2.0,
            "{start:?}"
        );
        // Drag its title bar 150 points right.
        let grab = Pos2::new(start.center().x, start.min.y + 8.0);
        let press = |down| Event::PointerButton {
            pos: grab,
            button: PointerButton::Primary,
            pressed: down,
            modifiers: Default::default(),
        };
        frame(&ctx, vec![Event::PointerMoved(grab), press(true)]);
        for step in 1..=10 {
            let at = grab + egui::vec2(15.0 * step as f32, 0.0);
            frame(&ctx, vec![Event::PointerMoved(at)]);
        }
        frame(&ctx, vec![press(false)]);
        let moved = frame(&ctx, vec![]);
        assert!(
            (moved.min.x - start.min.x - 150.0).abs() < 2.0,
            "{start:?} -> {moved:?}"
        );
        // Only sideways (egui rounds to half points).
        assert!(
            (moved.min.y - start.min.y).abs() <= 1.0,
            "{start:?} -> {moved:?}"
        );
    }

    #[test]
    fn a_settings_dialog_fits_a_small_window_and_scrolls_its_settings() {
        let ctx = egui::Context::default();
        let small = egui::vec2(640.0, 400.0);
        let mut at = Rect::NOTHING;
        for _ in 0..5 {
            at = frame_on(&ctx, small, vec![], 200);
        }
        let screen = Rect::from_min_size(Pos2::ZERO, small);
        assert!(screen.contains_rect(at), "{at:?}");
        // Its 200 rows, thousands of points tall, scroll inside it.
        assert!(
            at.height() <= small.y - 2.0 * SETTINGS_MARGIN + 1.0,
            "{at:?}"
        );
    }

    #[test]
    fn resizing_a_settings_dialog_from_its_corner_leaves_its_other_sides_still() {
        let ctx = egui::Context::default();
        let size = egui::vec2(1600.0, 1200.0);
        for _ in 0..5 {
            frame_on(&ctx, size, vec![], 10);
        }
        let start = frame_on(&ctx, size, vec![], 10);
        let grab = start.max - egui::vec2(3.0, 3.0);
        let press = |down| Event::PointerButton {
            pos: grab,
            button: PointerButton::Primary,
            pressed: down,
            modifiers: Default::default(),
        };
        frame_on(&ctx, size, vec![Event::PointerMoved(grab)], 10);
        frame_on(&ctx, size, vec![press(true)], 10);
        // Narrower and a little taller, a frame at a time: the left and top
        // edges never move (centered on its middle, they jiggled).
        let mut last = start;
        for step in 1..=12 {
            let at = grab + egui::vec2(-8.0 * step as f32, 2.0 * step as f32);
            let now = frame_on(&ctx, size, vec![Event::PointerMoved(at)], 10);
            assert_eq!(now.min, start.min, "step {step}: {now:?}");
            assert!(
                now.width() <= last.width(),
                "step {step}: {last:?} -> {now:?}"
            );
            last = now;
        }
        frame_on(&ctx, size, vec![press(false)], 10);
        assert!(last.width() < start.width() - 80.0, "{start:?} -> {last:?}");
        assert_eq!(frame_on(&ctx, size, vec![], 10).min, start.min);
    }
}
