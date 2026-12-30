//! Command-line options, read with `clap` ([`Args`]). They override the
//! settings files for one run and are never saved, except that a layout
//! opened is remembered as the last layout (see [`crate::settings`]).
//!
//! ```text
//! raptaboard [--team N] [--address ds|team|mdns|wifi|sim|<host>] [--port N] [--alerts-port N] [--hide-tree] [layout.json]
//! raptaboard --help
//! raptaboard packs list|install|update|remove|sources …   (see crate::packs_cli)
//! raptaboard plugin dev <folder> [--topic <path>]       (see crate::sandbox)
//! raptaboard checkout check <files> | --address sim     (see crate::checkout_check)
//! ```

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::connection::AddressMode;
use crate::settings::{self, Loaded, Settings};

/// What can be given on the command line. Each option overrides the
/// settings files for this run only.
#[derive(Debug, Clone, PartialEq, Eq, Parser)]
#[command(
    name = "raptaboard",
    version,
    about = "An FRC driver dashboard.",
    after_help = "Settings are also read from ./.raptaboard/settings.toml, then \
                  ~/.raptaboard/settings.toml (made on the first run). Options given here win \
                  for this run and aren't saved."
)]
pub struct Args {
    /// Team number (none until set here or in settings).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=99999))]
    pub team: Option<u32>,
    /// Where the robot is: ds, team, mdns, wifi, sim, or a host name or IP.
    ///
    ///   ds     ask the Driver Station on this computer
    ///   team   10.TE.AM.2 from the team number
    ///   mdns   SystemCore over mDNS (robot.local)
    ///   wifi   SystemCore's own WiFi (172.30.0.1)
    ///   sim    the simulator on this computer (localhost)
    ///   any other value is used as a host name or IP
    #[arg(long, value_name = "WHERE", verbatim_doc_comment)]
    pub address: Option<String>,
    /// NetworkTables server port (5810 for robot code; SystemCore's own
    /// server is 6810).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..))]
    pub port: Option<u16>,
    /// SystemCore's own server's port, where WPILib 2027's alerts are read
    /// from, on the same address (6810).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..))]
    pub alerts_port: Option<u16>,
    /// Start with the NetworkTables tree panel hidden.
    #[arg(long)]
    pub hide_tree: bool,
    /// Load a widget plugin from this folder (its plugin.toml and
    /// widget.wasm), for this run; may be given more than once. The plugin
    /// is loaded again whenever its .wasm changes, for developing one.
    #[arg(long = "plugin", value_name = "FOLDER")]
    pub plugins: Vec<PathBuf>,
    /// An Elastic layout file to open. If it doesn't exist yet, the app
    /// starts with an empty layout and Save writes it there.
    #[arg(value_name = "LAYOUT.json")]
    pub layout: Option<PathBuf>,
    /// Something to do instead of opening the dashboard.
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// What raptaboard can do instead of opening the dashboard.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// List, install, update and remove content packs (extra sounds, and
    /// later plugins), without opening the window.
    #[command(subcommand)]
    Packs(crate::packs_cli::Packs),
    /// Develop widget plugins.
    #[command(subcommand)]
    Plugin(PluginCommand),
    /// List the Stream Decks plugged in: model, keys, serial number and
    /// firmware, and whether Elgato's Stream Deck app is running.
    Deck,
    /// List every widget and its settings, by the names layout files use:
    /// for programs that write layouts.
    Widgets {
        /// As JSON, with the topics each widget shows and the Stream Deck
        /// models.
        #[arg(long)]
        json: bool,
    },
    /// Check the checklists and pages robot code makes.
    #[command(subcommand)]
    Checkout(CheckoutCommand),
    /// A popped-out tab's window, started by the main window (which sends
    /// it what to show on its input): not for typing.
    #[command(hide = true)]
    Window,
    /// Print a crash file with the names of the functions in it. Needs the
    /// debug file of the same build beside the program (`crate::crash`).
    #[command(hide = true)]
    ReadCrash {
        /// The crash file, from `.raptaboard/logs` or a problem report.
        #[arg(value_name = "FILE")]
        file: PathBuf,
    },
}

/// Runs `deck`: prints the Stream Decks plugged in. Returns the exit code:
/// 0, or 1 if USB couldn't be opened.
pub fn run_deck(program: &str) -> i32 {
    match raptaboard_deck::hid::HidUsb::new() {
        Ok(mut usb) => {
            print!("{}", raptaboard_deck::list::list(&mut usb).report());
            0
        }
        Err(e) => {
            eprintln!("{program}: can't look for Stream Decks: {}", e.0);
            1
        }
    }
}

/// Runs `widgets`: prints the catalog of widgets and their settings.
/// Returns the exit code, 0.
pub fn run_widgets(json: bool) -> i32 {
    if json {
        println!("{:#}", crate::widgets::catalog::catalog());
    } else {
        print!("{}", crate::widgets::catalog::listing());
    }
    0
}

/// `raptaboard checkout …`: for whoever writes checklists in robot code.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum CheckoutCommand {
    /// Find mistakes in checklists, pages and menus from robot code: in
    /// JSON files, or on a running robot or sim (--address sim), where it
    /// also finds topics nothing publishes. Exits with 1 if there are any.
    Check(crate::checkout_check::Check),
}

/// Runs `checkout …`, printing what it finds. `settings` has the team and
/// port to use if none are given. Returns the exit code
/// ([`crate::checkout_check::run`]).
pub fn run_checkout(command: &CheckoutCommand, settings: &Settings) -> i32 {
    let CheckoutCommand::Check(check) = command;
    let (said, code) = crate::checkout_check::run(check, settings.team, settings.port);
    print!("{said}");
    code
}

/// `raptaboard plugin …`: for developing widget plugins.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum PluginCommand {
    /// Try a plugin in a sandbox: the dashboard with only that plugin's
    /// widget and a NetworkTables server of its own, serving its sample
    /// values (plugin.toml's sandbox section) for you to change, add and remove.
    /// The widget restarts whenever the plugin's .wasm is rebuilt. Nothing
    /// is saved. With --address, it shows the robot or sim instead.
    Dev {
        /// The plugin's folder: plugin.toml, and widget.wasm (or its cargo
        /// build in ../target/wasm32-wasip2/release/).
        #[arg(value_name = "FOLDER")]
        folder: PathBuf,
        /// With --address: the robot or sim's topic or table to show.
        #[arg(long, value_name = "PATH")]
        topic: Option<String>,
    },
}

impl Args {
    /// The settings these options give: only the ones set.
    pub fn settings(&self) -> Settings {
        Settings {
            team: self.team,
            address: self.address.clone(),
            port: self.port,
            alerts_port: self.alerts_port,
            show_tree: self.hide_tree.then_some(false),
            layout: self.layout.as_deref().map(absolute),
            ..Default::default()
        }
    }
}

/// What the app starts with: every setting resolved, and where changes
/// are saved.
#[derive(Debug, Clone, PartialEq)]
pub struct StartupOptions {
    /// Layout file to open, if any.
    pub layout_path: Option<String>,
    /// The tab last open in it, by name and position (see
    /// [`settings::pick_tab`]).
    pub tab: Option<String>,
    /// See [`StartupOptions::tab`].
    pub tab_index: Option<usize>,
    /// FRC team number; 0 if none has been set.
    pub team: u32,
    /// How to find the robot.
    pub mode: AddressMode,
    /// Host for [`AddressMode::Custom`]; empty otherwise.
    pub custom_address: String,
    /// NetworkTables server port.
    pub port: u16,
    /// Read alerts from SystemCore's own server too
    /// ([`settings::Settings::systemcore_alerts`]).
    pub systemcore_alerts: bool,
    /// SystemCore's own server's port ([`settings::Settings::alerts_port`]).
    pub alerts_port: u16,
    /// Show the NetworkTables tree panel at startup.
    pub show_tree: bool,
    /// Start with the layout locked.
    pub locked: bool,
    /// Play a tone when a widget's value can't be sent.
    pub alert_sound: bool,
    /// How many events the alert history keeps.
    pub alert_history: usize,
    /// Alerts the history doesn't record, by text they contain.
    pub alert_history_ignore: Vec<String>,
    /// Content pack sources added (catalog URLs), beside the official one.
    pub content_sources: Vec<String>,
    /// How often to check for content updates, in minutes; 0 for never.
    pub content_check_minutes: u32,
    /// The official source's pre-release packs too.
    pub content_prereleases: bool,
    /// The Stream Deck's slowest refresh, in milliseconds
    /// ([`settings::Settings::deck_refresh_ms`]).
    pub deck_refresh_ms: u32,
    /// The Stream Deck's brightness, 0 to 100 percent
    /// ([`settings::Settings::deck_brightness`]).
    pub deck_brightness: u8,
    /// The robot's checklists open in a window of their own
    /// ([`settings::Settings::checklists_in_window`]).
    pub checklists_in_window: bool,
    /// Whether a checklist's run ends when its fingerprint changes
    /// ([`settings::Settings::checklist_fingerprint`]).
    pub checklist_fingerprint: bool,
    /// The robot's pages show as tabs ([`settings::Settings::robot_pages`]).
    pub robot_pages: bool,
    /// What the top bar shows ([`settings::BarParts`]).
    pub bar: settings::BarParts,
    /// That window's size and place, if it has been open before.
    pub checklist_window: Option<settings::Window>,
    /// Where content packs are installed (`~/.raptaboard/content`); `None`
    /// for none at all (tests, or no home folder): no packs, and nothing
    /// downloaded.
    pub content_dir: Option<std::path::PathBuf>,
    /// Where checklist runs are saved (`~/.raptaboard/checkouts`); `None`
    /// keeps none, as in tests.
    pub checkouts_dir: Option<std::path::PathBuf>,
    /// Where the runs' logs are (`~/.raptaboard/logs`); `None` for none.
    pub logs_dir: Option<std::path::PathBuf>,
    /// The earlier runs that were cut short, to tell about.
    pub cut_short: Vec<crate::run_log::CutShort>,
    /// The settings file changes go to.
    pub store: settings::Store,
    /// Things to tell the user at startup, such as a settings file that
    /// couldn't be read.
    pub notes: Vec<String>,
}

impl Default for StartupOptions {
    /// The defaults, with nowhere to save: no team (0), robot found by team
    /// number, port 5810, tree shown, no layout.
    fn default() -> Self {
        StartupOptions::from(Loaded {
            settings: settings::defaults(),
            ..Default::default()
        })
    }
}

impl From<Loaded> for StartupOptions {
    fn from(loaded: Loaded) -> Self {
        let s = loaded.settings.or(settings::defaults());
        let (mode, custom_address) =
            AddressMode::from_keyword(s.address.as_deref().unwrap_or("team"));
        StartupOptions {
            layout_path: s.layout,
            tab: s.tab,
            tab_index: s.tab_index,
            team: s.team.unwrap_or(0),
            mode,
            custom_address,
            port: s.port.unwrap_or(nt4::proto::ROBOT_CODE_PORT),
            systemcore_alerts: s.systemcore_alerts.unwrap_or(true),
            alerts_port: s
                .alerts_port
                .unwrap_or(crate::types::alerts::SYSTEMCORE_PORT),
            show_tree: s.show_tree.unwrap_or(true),
            locked: s.locked.unwrap_or(false),
            alert_sound: s.alert_sound.unwrap_or(true),
            alert_history: s
                .alert_history
                .unwrap_or(crate::alert_history::DEFAULT_CAPACITY),
            alert_history_ignore: s.alert_history_ignore.unwrap_or_default(),
            content_sources: s.content_sources.unwrap_or_default(),
            content_check_minutes: s.content_check_minutes.unwrap_or(60),
            content_prereleases: s.content_prereleases.unwrap_or(false),
            deck_refresh_ms: s
                .deck_refresh_ms
                .unwrap_or(settings::DEFAULT_DECK_REFRESH_MS)
                .clamp(
                    *settings::DECK_REFRESH_RANGE_MS.start(),
                    *settings::DECK_REFRESH_RANGE_MS.end(),
                ),
            deck_brightness: s
                .deck_brightness
                .unwrap_or(raptaboard_deck::DEFAULT_BRIGHTNESS)
                .min(100),
            checklists_in_window: s.checklists_in_window.unwrap_or(true),
            checklist_fingerprint: s.checklist_fingerprint.unwrap_or(true),
            robot_pages: s.robot_pages.unwrap_or(false),
            bar: settings::BarParts {
                connection: s.bar_connection.unwrap_or(true),
                deck: s.bar_deck.unwrap_or(true),
                robot: s.bar_robot.unwrap_or(true),
            },
            checklist_window: s.checklist_window,
            // main.rs sets it: the settings files don't say where.
            content_dir: None,
            checkouts_dir: None,
            logs_dir: None,
            cut_short: Vec::new(),
            store: loaded.store,
            notes: loaded.notes,
        }
    }
}

/// Read the options from the arguments after the program name. Only the
/// options given are set; the rest come from the settings files. A bad
/// option, `--help` and `--version` come back as clap's error, which knows
/// how to print itself and which exit code to use.
///
/// ```
/// use raptaboard::cli::parse;
/// let given = parse(["--address", "sim", "layout.json"].map(String::from)).unwrap();
/// assert_eq!(given.address.as_deref(), Some("sim"));
/// assert_eq!(given.team, None);
/// assert!(given.layout.unwrap().ends_with("layout.json"));
/// ```
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Settings, clap::Error> {
    Ok(parse_command(args)?.0)
}

/// Read the command line: its settings, and the command given instead of
/// opening the dashboard, if any.
///
/// ```
/// use raptaboard::cli::{parse_command, Command};
/// use raptaboard::packs_cli::Packs;
/// let (_, command) = parse_command(["packs", "remove", "fan-clips"].map(String::from)).unwrap();
/// assert_eq!(command, Some(Command::Packs(Packs::Remove { ids: vec!["fan-clips".into()] })));
/// let (_, command) = parse_command(["layout.json"].map(String::from)).unwrap();
/// assert_eq!(command, None);
/// ```
pub fn parse_command(
    args: impl IntoIterator<Item = String>,
) -> Result<(Settings, Option<Command>), clap::Error> {
    let parsed = parse_all(args)?;
    Ok((parsed.settings, parsed.command))
}

/// Everything the command line gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    /// The settings it gives.
    pub settings: Settings,
    /// A command to run instead of opening the dashboard.
    pub command: Option<Command>,
    /// Plugin folders to load for this run (`--plugin`).
    pub plugins: Vec<PathBuf>,
}

/// Read the whole command line.
///
/// ```
/// use raptaboard::cli::parse_all;
/// let parsed = parse_all(["--plugin", "a", "--plugin", "b"].map(String::from)).unwrap();
/// assert_eq!(parsed.plugins.len(), 2);
/// ```
pub fn parse_all(args: impl IntoIterator<Item = String>) -> Result<Parsed, clap::Error> {
    let args = std::iter::once("raptaboard".to_owned()).chain(args);
    let args = Args::try_parse_from(args)?;
    Ok(Parsed {
        settings: args.settings(),
        plugins: args.plugins.clone(),
        command: args.command,
    })
}

/// `path` made absolute against the current folder, so a remembered layout
/// still opens when raptaboard starts somewhere else.
fn absolute(path: &std::path::Path) -> String {
    std::path::absolute(path)
        .unwrap_or_else(|_| path.to_owned())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use clap::error::ErrorKind;

    #[test]
    fn deck_lists_the_decks_and_takes_nothing_else() {
        let (_, command) = parse_command(args(&["deck"])).unwrap();
        assert_eq!(command, Some(Command::Deck));
        assert!(parse_command(args(&["deck", "mk2"])).is_err());
    }

    #[test]
    fn checkout_check_takes_files_or_an_address() {
        let check = |rest: &[&str]| {
            let all = [&["checkout", "check"], rest].concat();
            parse_command(args(&all)).map(|(_, command)| command)
        };
        let Ok(Some(Command::Checkout(CheckoutCommand::Check(c)))) = check(&["a.json", "lists"])
        else {
            panic!("not read");
        };
        assert_eq!(c.files, [PathBuf::from("a.json"), "lists".into()]);
        let Ok(Some(Command::Checkout(CheckoutCommand::Check(c)))) =
            check(&["--address", "team", "--team", "3200", "--strict"])
        else {
            panic!("not read");
        };
        assert_eq!(
            (c.address.as_deref(), c.team, c.strict),
            (Some("team"), Some(3200), true)
        );
        // One or the other.
        for wrong in [
            &[][..],
            &["a.json", "--address", "sim"],
            &["a.json", "--port", "1"],
        ] {
            assert!(check(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn plugin_dev_takes_a_folder_and_a_topic() {
        let (_, command) = parse_command(args(&[
            "plugin",
            "dev",
            "plugins/topic-test",
            "--topic",
            "/SmartDashboard/x",
        ]))
        .unwrap();
        assert_eq!(
            command,
            Some(Command::Plugin(PluginCommand::Dev {
                folder: "plugins/topic-test".into(),
                topic: Some("/SmartDashboard/x".into()),
            }))
        );
        // The dashboard's own options still come first.
        let (settings, command) =
            parse_command(args(&["--address", "sim", "plugin", "dev", "f"])).unwrap();
        assert_eq!(settings.address.as_deref(), Some("sim"));
        assert!(matches!(
            command,
            Some(Command::Plugin(PluginCommand::Dev { topic: None, .. }))
        ));
        assert!(
            parse_command(args(&["plugin", "dev"])).is_err(),
            "needs a folder"
        );
    }

    #[test]
    fn systemcore_alerts_are_on_at_6810_unless_set_otherwise() {
        let start = StartupOptions::default();
        assert!(start.systemcore_alerts);
        assert_eq!(start.alerts_port, 6810);
        // The settings file turns them off or moves them.
        let file = settings::Settings::from_toml("systemcore_alerts = false\nalerts_port = 6811\n")
            .unwrap();
        let start = StartupOptions::from(Loaded {
            settings: file,
            ..Default::default()
        });
        assert!(!start.systemcore_alerts);
        assert_eq!(start.alerts_port, 6811);
        // The command line moves them for one run.
        let (settings, _) = parse_command(args(&["--alerts-port", "6900"])).unwrap();
        assert_eq!(settings.alerts_port, Some(6900));
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_options_are_well_formed() {
        // clap checks the definition itself: names, values, help.
        use clap::CommandFactory;
        Args::command().debug_assert();
    }

    #[test]
    fn no_arguments_sets_nothing() {
        assert_eq!(parse(args(&[])).unwrap(), Settings::default());
        // Which leaves the defaults.
        let start = StartupOptions::default();
        assert_eq!((start.team, start.port, start.show_tree), (0, 5810, true));
        assert_eq!(start.mode, AddressMode::TeamNumber);
    }

    #[test]
    fn hide_tree() {
        assert_eq!(
            parse(args(&["--hide-tree"])).unwrap().show_tree,
            Some(false)
        );
    }

    #[test]
    fn port_is_checked() {
        assert_eq!(parse(args(&["--port", "6810"])).unwrap().port, Some(6810));
        for bad in ["0", "70000", "x"] {
            assert!(parse(args(&["--port", bad])).is_err(), "{bad}");
        }
    }

    #[test]
    fn team_and_address_words() {
        let given = parse(args(&["--team", "254", "--address", "mdns"])).unwrap();
        assert_eq!(
            (given.team, given.address.as_deref()),
            (Some(254), Some("mdns"))
        );
        let start = StartupOptions::from(Loaded {
            settings: given,
            ..Default::default()
        });
        assert_eq!((start.team, start.mode), (254, AddressMode::SystemCoreMdns));
        for (word, mode) in [
            ("ds", AddressMode::DriverStation),
            ("team", AddressMode::TeamNumber),
            ("wifi", AddressMode::SystemCoreWifi),
            ("sim", AddressMode::Localhost),
            ("localhost", AddressMode::Localhost),
        ] {
            assert_eq!(AddressMode::from_keyword(word).0, mode);
            // Every mode reads back from its own word.
            assert_eq!(AddressMode::from_keyword(&mode.keyword("")).0, mode);
        }
    }

    #[test]
    fn the_deck_refresh_is_read_and_kept_in_range() {
        let start = |ms: Option<u32>| {
            StartupOptions::from(Loaded {
                settings: settings::Settings {
                    deck_refresh_ms: ms,
                    ..Default::default()
                },
                ..Default::default()
            })
            .deck_refresh_ms
        };
        assert_eq!(start(None), settings::DEFAULT_DECK_REFRESH_MS);
        assert_eq!(start(Some(100)), 100);
        assert_eq!(start(Some(5)), 33, "no faster than the deck's frames");
        assert_eq!(start(Some(60_000)), 1000);
        let toml: settings::Settings = toml::from_str("deck_refresh_ms = 50").unwrap();
        assert_eq!(toml.deck_refresh_ms, Some(50));
    }

    #[test]
    fn other_address_is_a_custom_host() {
        let given = parse(args(&["--address", "10.0.0.5"])).unwrap();
        let start = StartupOptions::from(Loaded {
            settings: given,
            ..Default::default()
        });
        assert_eq!(start.mode, AddressMode::Custom);
        assert_eq!(start.custom_address, "10.0.0.5");
    }

    #[test]
    fn layout_paths_are_made_absolute() {
        let given = parse(args(&["layouts/match.json"])).unwrap();
        let path = PathBuf::from(given.layout.unwrap());
        assert!(path.is_absolute());
        assert!(path.ends_with("layouts/match.json"));
    }

    #[test]
    fn mistakes_and_help_are_reported() {
        let kind = |list: &[&str]| parse(args(list)).unwrap_err().kind();
        assert_eq!(kind(&["--help"]), ErrorKind::DisplayHelp);
        assert_eq!(kind(&["--version"]), ErrorKind::DisplayVersion);
        for bad in [
            &["--team"][..],
            &["--team", "abc"],
            &["--team", "0"],
            &["--address"],
            &["--bogus"],
            &["a.json", "b.json"],
        ] {
            assert!(parse(args(bad)).is_err(), "{bad:?} should fail");
        }
    }
}
