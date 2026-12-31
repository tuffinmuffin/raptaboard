//! The raptaboard desktop app.
//!
//! The window ([`ui`]) shows a layout's tabs on a snap grid ([`grid`],
//! [`tabs`]), connected to the robot over NetworkTables ([`nt`]), with a
//! tree of every topic ([`tree`]). Widgets ([`widgets`]) are built in or
//! WebAssembly plugins ([`plugins`]); content packs ([`content`]) add
//! sounds and plugins. A Stream Deck shows a Deck tab on its keys
//! ([`deck`]), and a tab can pop out into a window of its own
//! ([`window_link`]). `docs/spec.md` is the plan, `docs/streamdeck.md` the
//! Stream Deck's.

pub mod alert_history;
pub mod app_icon;
pub mod binding;
pub mod cameras;
pub mod checkout_check;
pub mod checkout_desk;
pub mod checkout_runs;
pub mod cli;
pub mod connection;
pub mod content;
pub mod crash;
pub mod credits;
pub mod deck;
pub mod driver_station;
pub mod edit;
pub mod fields;
pub mod grid;
pub mod images;
pub mod input_log;
pub mod json_schema;
pub mod layout_file;
pub mod nt;
pub mod pack_folder;
pub mod packs_cli;
pub mod plugins;
pub mod problem_report;
pub mod quit;
pub mod robot_requests;
pub mod run_log;
pub mod sampling;
pub mod sandbox;
pub mod settings;
pub mod sound;
pub mod startup_error;
pub mod state_sounds;
pub mod tabler;
pub mod tabs;
pub mod traces;
pub mod trails;
pub mod tree;
pub mod types;
pub mod ui;
pub mod upgrade;
pub mod whole_file;
pub mod widgets;
pub mod window_link;
