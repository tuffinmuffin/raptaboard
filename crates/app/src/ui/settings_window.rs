//! The ⚙ Settings window (on pages, [`SettingsPage`]: robot connection; sound, what the top
//! bar shows, the robot state's border and e-stop pop-up; what robot code may do; the Stream
//! Deck's refresh and brightness; content packs) and the "About and
//! licenses" window it opens: raptaboard's version and license, where the
//! built-in sounds, images and fields came from, and every Rust crate it's
//! built from with its license (from [`crate::credits`]).

use std::sync::LazyLock;

use eframe::egui;

use crate::connection::AddressMode;
use crate::credits;
use crate::images;

use super::DashboardApp;

/// raptaboard's icon, at the top of the About window.
const ICON: images::Source = images::Source::BuiltIn("raptaboard.svg", crate::app_icon::SVG);
/// How wide and high it is there.
const ABOUT_ICON: f32 = 96.0;
/// The links beside it: their names and where they go.
const ABOUT_LINKS: [(&str, &str); 3] = [
    ("raptacon.org", "https://raptacon.org"),
    ("Raptacon on GitHub", "https://github.com/Raptacon"),
    ("raptaboard on GitHub", env!("CARGO_PKG_REPOSITORY")),
];

/// Which part of the About window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum AboutPage {
    /// The version and raptaboard's own license.
    #[default]
    Raptaboard,
    /// The built-in sounds, images and fields.
    Media,
    /// The privacy policy.
    Privacy,
    /// The Rust crates, with their licenses.
    Crates,
    /// The crates' full license texts.
    Texts,
}

/// A page of the Settings window, picked by the tabs along its top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SettingsPage {
    /// Where the robot is.
    #[default]
    Connection,
    /// The sound, the top bar, and the robot's state around the window.
    Window,
    /// What robot code may do, and its checklists.
    RobotCode,
    /// The Stream Deck's refresh, brightness and tab.
    StreamDeck,
    /// Content packs.
    Packs,
}

impl SettingsPage {
    /// Every page, in the tabs' order.
    const ALL: [SettingsPage; 5] = [
        SettingsPage::Connection,
        SettingsPage::Window,
        SettingsPage::RobotCode,
        SettingsPage::StreamDeck,
        SettingsPage::Packs,
    ];

    /// Its tab's name.
    pub(super) fn name(self) -> &'static str {
        match self {
            SettingsPage::Connection => "Connection",
            SettingsPage::Window => "Window",
            SettingsPage::RobotCode => "Robot code",
            SettingsPage::StreamDeck => "Stream Deck",
            SettingsPage::Packs => "Content packs",
        }
    }
}

/// The gear's windows: which are open, and what's picked in them.
#[derive(Default)]
pub(super) struct GearWindows {
    /// The Settings window is open.
    pub settings: bool,
    /// The Settings window's page, which stays picked for this run.
    pub settings_page: SettingsPage,
    /// The About and licenses window is open.
    pub about: bool,
    /// The About window's page.
    pub page: AboutPage,
    /// The filter typed above the crate list.
    pub crate_filter: String,
}

/// How far down the Settings window opens, in points: below the settings
/// bar and the tab bar.
pub(super) const SETTINGS_TOP: f32 = 96.0;

/// The Settings window's title, edges, tabs and last row, in points, around
/// its page.
const SETTINGS_FRAME: f32 = 124.0;

/// The full license texts, a line at a time, for drawing only the lines shown.
static TEXT_LINES: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| credits::THIRD_PARTY_LICENSES.lines().collect());

impl DashboardApp {
    /// The ⚙ button that opens the Settings window.
    pub(super) fn gear_button(&mut self, ui: &mut egui::Ui) {
        if ui
            .selectable_label(self.gear.settings, "⚙")
            .on_hover_text(
                "Settings: robot connection, window, Stream Deck, content packs, licenses",
            )
            .clicked()
        {
            self.gear.settings = !self.gear.settings;
        }
    }

    /// The Settings and About windows, while open.
    pub(super) fn gear_windows(&mut self, ctx: &egui::Context) {
        let mut open = self.gear.settings;
        // Top right, below the bars, so it doesn't cover the ⚙ that
        // closes it or the bar's other buttons.
        let corner = egui::pos2(ctx.content_rect().max.x - 16.0, SETTINGS_TOP);
        egui::Window::new("Settings")
            .id(egui::Id::unique("settings_window"))
            .default_pos(corner)
            .pivot(egui::Align2::RIGHT_TOP)
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for page in SettingsPage::ALL {
                        ui.selectable_value(&mut self.gear.settings_page, page, page.name());
                    }
                });
                ui.separator();
                // Scrolls when the window is short, as above the Driver Station.
                let room = ctx.content_rect().height() - SETTINGS_TOP - SETTINGS_FRAME;
                egui::ScrollArea::vertical()
                    // It would stop short of its contents otherwise.
                    .min_scrolled_height(room.max(120.0))
                    .max_height(room.max(120.0))
                    .show(ui, |ui| self.settings_page(ui));
                ui.separator();
                if ui.button("About and licenses…").clicked() {
                    self.gear.about = true;
                }
            });
        self.gear.settings &= open;
        let mut open = self.gear.about;
        egui::Window::new("About and licenses")
            .id(egui::Id::unique("about_window"))
            .open(&mut open)
            .default_size([620.0, 480.0])
            .collapsible(false)
            .show(ctx, |ui| self.about_contents(ui));
        self.gear.about &= open;
    }

    /// The open page of the Settings window.
    fn settings_page(&mut self, ui: &mut egui::Ui) {
        match self.gear.settings_page {
            SettingsPage::Connection => self.connection_settings(ui),
            SettingsPage::Window => self.look_settings(ui),
            SettingsPage::RobotCode => self.robot_code_settings(ui),
            SettingsPage::StreamDeck => self.stream_deck_settings(ui),
            SettingsPage::Packs => self.pack_settings(ui),
        }
    }

    /// Where the robot is.
    fn connection_settings(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("connection_settings")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Team");
                // 0 is "no team yet", shown blank.
                ui.add(
                    egui::DragValue::new(&mut self.address.team)
                        .range(0..=99999)
                        .custom_formatter(|n, _| {
                            if n == 0.0 {
                                String::new()
                            } else {
                                n.to_string()
                            }
                        })
                        .custom_parser(|text| {
                            let text = text.trim();
                            if text.is_empty() {
                                Some(0.0)
                            } else {
                                text.parse().ok()
                            }
                        })
                        .min_decimals(0)
                        .max_decimals(0),
                )
                .on_hover_text("Your FRC team number, for finding the robot at 10.TE.AM.2");
                ui.end_row();

                ui.label("Server");
                // Named for screen readers; on screen the choices say what it is.
                egui::ComboBox::from_id_salt("address_mode")
                    .selected_text(self.address.mode.label())
                    .show_ui(ui, |ui| {
                        for mode in AddressMode::ALL {
                            ui.selectable_value(&mut self.address.mode, mode, mode.label());
                        }
                    })
                    .response
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::accesskit::Role::ComboBox,
                            true,
                            "Robot address",
                        )
                    });
                ui.end_row();

                if self.address.mode == AddressMode::Custom {
                    ui.label("Address");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.address.custom)
                            .hint_text("Host name or IP address"),
                    )
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::accesskit::Role::TextInput,
                            true,
                            "Server address",
                        )
                    });
                    ui.end_row();
                }

                ui.label("Port");
                ui.add(egui::DragValue::new(&mut self.address.port).range(1..=65535))
                    .on_hover_text(format!(
                        "The NetworkTables server's port; robots use {}",
                        nt4::proto::ROBOT_CODE_PORT
                    ));
                ui.end_row();

                // WPILib 2027's alerts are on SystemCore's own server, a
                // second connection to the same address.
                let name = ui.label("SystemCore alerts").id;
                ui.checkbox(&mut self.address.systemcore_alerts, "Read them too")
                    .labelled_by(name)
                    .on_hover_text(
                        "WPILib 2027 robots put their alerts on SystemCore's own server, not robot code's: \
                         a second, read-only connection to the same address. Not needed for a 2026 robot.",
                    );
                ui.end_row();

                let name = ui.label("Alerts port").id;
                ui.add_enabled(
                    self.address.systemcore_alerts,
                    egui::DragValue::new(&mut self.address.alerts_port).range(1..=65535),
                )
                .labelled_by(name)
                .on_hover_text(format!(
                    "SystemCore's own server's port; SystemCore uses {}",
                    crate::types::alerts::SYSTEMCORE_PORT
                ));
                ui.end_row();
            });
    }

    /// The sound, the top bar, and the robot's state around the window.
    fn look_settings(&mut self, ui: &mut egui::Ui) {
        ui.strong("Sound");
        ui.checkbox(&mut self.alert_sound, "Play tones and clips")
            .on_hover_text(
                "A failed send's tone and the Alerts widget's sounds. The bell in the bar does the same.",
            );
        ui.separator();
        ui.strong("Top bar");
        ui.checkbox(
            &mut self.bar.connection,
            "Address and topics while connected",
        )
        .on_hover_text(
            "Off, only the green dot shows while connected: point at it for the rest. \
                 Not connected, the bar still says why.",
        );
        ui.checkbox(&mut self.bar.deck, "Stream Deck's tab")
            .on_hover_text(
                "The Deck: dropdown and Follow robot. Off, the deck works the same, and its \
                 keys and the robot can still switch its tab.",
            );
        ui.checkbox(&mut self.bar.robot, "Robot menus")
            .on_hover_text("Menus, checkboxes and labels robot code puts in the bars.");
        ui.separator();
        ui.strong("Robot state");
        // Kept in the layout file, so saved with it, but a setting, not an
        // edit: undo and redo leave it alone.
        let kept = super::robot_state_view::Look::of(&self.layout);
        let mut look = kept.clone();
        super::robot_state_view::settings_rows(ui, &mut look);
        if look != kept {
            self.history
                .set_everywhere(&mut self.layout, |l| look.write_to(l));
            self.robot.look = look;
        }
    }

    /// What robot code may do, and its checklists.
    fn robot_code_settings(&mut self, ui: &mut egui::Ui) {
        ui.strong("Tabs and notifications");
        self.robot_code_rows(ui);
        ui.separator();
        ui.strong("Checklists");
        ui.checkbox(
            &mut self.checklists.desk.check_fingerprint,
            "End a run when the checklist's fingerprint changes",
        )
        .on_hover_text(
            "The fingerprint changes when anything in the checklist does. Turn this off if your \
             robot code puts text in it that's different each time, such as a time. A run \
             still ends when the checklist's version or the robot's code changes.",
        );
    }

    /// The Stream Deck's refresh, brightness and tab.
    fn stream_deck_settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Refresh at least every");
            ui.add(
                egui::DragValue::new(&mut self.deck_out.refresh_ms)
                    .range(crate::settings::DECK_REFRESH_RANGE_MS)
                    .suffix(" ms"),
            )
            .on_hover_text(
                "How soon a changed value shows on the deck's keys, also with the window \
                 minimized or behind others. Lower is more responsive and uses more CPU while \
                 a deck is connected.",
            )
            .widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::SpinButton,
                    true,
                    "Stream Deck refresh, milliseconds",
                )
            });
        });
        ui.horizontal(|ui| {
            let name = ui.label("Brightness").id;
            let mut percent = self.deck_out.brightness;
            let changed = ui
                .add(egui::Slider::new(&mut percent, 0..=100).suffix(" %"))
                .labelled_by(name)
                .on_hover_text(
                    "The deck's screen brightness. Lower is easier on the eyes in a dark \
                     pit; full is easiest to read under bright arena lights.",
                )
                .changed();
            if changed {
                self.set_deck_brightness(percent);
            }
        });
        // On a row of its own: beside the refresh, egui squeezed it against
        // the window's edge on a small screen.
        self.deck_topic_row(ui);
    }

    /// Content packs: the check for updates, and their window.
    fn pack_settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Check for updates every");
            ui.add(
                egui::DragValue::new(&mut self.content_check_minutes)
                    .range(0..=24 * 60)
                    .suffix(" min"),
            )
            .on_hover_text(
                "How often to look for new content packs and updates, only while the robot \
                 isn't enabled. 0 never checks.",
            )
            .widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::SpinButton,
                    true,
                    "Content update check, minutes",
                )
            });
            if self.content_check_minutes == 0 {
                ui.weak("(never)");
            }
        });
        ui.horizontal(|ui| {
            if ui
                .button("Content packs…")
                .on_hover_text("Download sound packs, such as the IT Crowd clips")
                .clicked()
            {
                self.packs.open = true;
            }
        });
    }

    fn about_contents(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (page, label) in [
                (AboutPage::Raptaboard, "raptaboard"),
                (AboutPage::Media, "Sounds, images, fields"),
                (AboutPage::Privacy, "Privacy"),
                (AboutPage::Crates, "Rust crates"),
                (AboutPage::Texts, "License texts"),
            ] {
                ui.selectable_value(&mut self.gear.page, page, label);
            }
        });
        ui.separator();
        match self.gear.page {
            AboutPage::Raptaboard => about_raptaboard(ui),
            AboutPage::Media => {
                let packs = self.content.as_ref().map(|c| c.installed.as_slice());
                about_media(ui, packs.unwrap_or_default());
            }
            AboutPage::Privacy => about_privacy(ui),
            AboutPage::Crates => about_crates(ui, &mut self.gear.crate_filter),
            AboutPage::Texts => about_texts(ui),
        }
    }
}

fn about_raptaboard(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (area, icon) =
            ui.allocate_exact_size(egui::Vec2::splat(ABOUT_ICON), egui::Sense::hover());
        icon.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Image, true, "raptaboard's icon")
        });
        if let Some(texture) = images::texture(ui.ctx(), &ICON) {
            egui::Image::new(&texture).paint_at(ui, area);
        }
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.heading(format!("raptaboard {}", env!("CARGO_PKG_VERSION")));
            ui.label("An FRC driver dashboard by Team 3200, Raptacon.");
            for (name, link) in ABOUT_LINKS {
                ui.hyperlink_to(name, link).on_hover_text(link);
            }
        });
    });
    ui.add_space(6.0);
    ui.label(
        "raptaboard is under the MIT license below. It includes sounds, images and fields \
         from others, and is built from open-source Rust crates; the other pages say where \
         each came from and its license.",
    );
    ui.add_space(6.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.monospace(credits::LICENSE);
    });
}

fn about_privacy(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label("Also online:");
        ui.hyperlink(credits::PRIVACY_URL);
    });
    ui.separator();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for block in credits::policy_blocks(credits::PRIVACY) {
            match block {
                credits::PolicyBlock::Title(t) => {
                    ui.heading(t);
                }
                credits::PolicyBlock::Heading(h) => {
                    ui.add_space(6.0);
                    ui.strong(h);
                }
                credits::PolicyBlock::Paragraph(p) => {
                    ui.label(p);
                }
                credits::PolicyBlock::Subheading(h) => {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(h).strong().italics());
                }
                credits::PolicyBlock::Item(i) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("•");
                        ui.label(i);
                    });
                }
                credits::PolicyBlock::SubItem(i) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(16.0);
                        ui.label("◦");
                        ui.label(i);
                    });
                }
            }
        }
    });
}

fn about_media(ui: &mut egui::Ui, packs: &[crate::content::Installed]) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        for m in credits::MEDIA {
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.strong(format!("{}: {}", m.kind, m.what));
                ui.weak(m.files.join(", "));
                ui.label(format!("From {}", m.source));
                ui.horizontal(|ui| {
                    ui.label("License:");
                    match m.link {
                        Some(link) => {
                            ui.hyperlink_to(m.license, link);
                        }
                        None => {
                            ui.label(m.license);
                        }
                    }
                });
                if !m.note.is_empty() {
                    ui.label(m.note);
                }
            });
        }
        ui.collapsing("WPILib's license (the field)", |ui| {
            ui.monospace(credits::WPILIB_LICENSE);
        });
        if !packs.is_empty() {
            ui.separator();
            ui.strong("Content packs installed");
        }
        for pack in packs.iter().map(|i| &i.pack) {
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.strong(&pack.name);
                ui.label(format!("License: {}", pack.license));
                ui.collapsing("Credits and license", |ui| ui.label(&pack.credits));
            });
        }
    });
}

fn about_crates(ui: &mut egui::Ui, filter: &mut String) {
    let crates = credits::crates();
    ui.label(format!(
        "raptaboard is built from {} Rust crates. Their licenses:",
        crates.len()
    ));
    ui.horizontal_wrapped(|ui| {
        for (license, n) in credits::license_counts() {
            ui.weak(format!("{license} ({n})"));
        }
    });
    ui.add(
        egui::TextEdit::singleline(filter)
            .hint_text("Find a crate or license")
            .desired_width(f32::INFINITY),
    );
    let needle = filter.to_lowercase();
    let shown: Vec<_> = crates
        .iter()
        .filter(|c| {
            needle.is_empty()
                || c.name.to_lowercase().contains(&needle)
                || c.license.to_lowercase().contains(&needle)
        })
        .collect();
    let row = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, row, shown.len(), |ui, range| {
            for c in &shown[range] {
                ui.horizontal(|ui| {
                    let name = format!("{} {}", c.name, c.version);
                    if c.repository.is_empty() {
                        ui.label(name);
                    } else {
                        ui.hyperlink_to(name, c.repository);
                    }
                    ui.weak(c.license);
                });
            }
        });
}

fn about_texts(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label("Every license text the crates ship, and the standard texts for the rest.");
        if ui.button("Copy all").clicked() {
            ui.ctx().copy_text(credits::THIRD_PARTY_LICENSES.to_owned());
        }
    });
    let lines = &*TEXT_LINES;
    let row = ui.text_style_height(&egui::TextStyle::Monospace);
    egui::ScrollArea::both()
        .auto_shrink(false)
        .show_rows(ui, row, lines.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for line in &lines[range] {
                ui.monospace(*line);
            }
        });
}
