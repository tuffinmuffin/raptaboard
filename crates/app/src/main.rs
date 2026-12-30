//! Start raptaboard. Settings come from the command line, then
//! `./.raptaboard/settings.toml`, then `~/.raptaboard/settings.toml`, then
//! defaults (see `raptaboard::settings`). A path opens an Elastic layout:
//!
//! ```text
//! cargo run -p raptaboard -- --address sim path/to/layout.json
//! cargo run -p raptaboard -- --help
//! ```
//!
//! Release builds on Windows are window programs: no console window opens
//! beside the dashboard (so startup notes print nothing there; debug builds
//! still have the console). `raptaboard packs …`, `deck`, `widgets`, `--help`
//! and `--version` print to the terminal they were typed in.
//!
//! `raptaboard plugin dev <folder>` opens the plugin sandbox instead of the
//! dashboard (see `raptaboard::sandbox`).

// A Windows release build opens no console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use raptaboard::cli::{self, StartupOptions};
use raptaboard::run_log::{self, Kind};
use raptaboard::{packs_cli, settings, startup_error};
use std::process::ExitCode;

fn main() -> ExitCode {
    match start() {
        Ok(()) => {
            run_log::end();
            ExitCode::SUCCESS
        }
        Err(e) => {
            let message = startup_error::for_error(&e);
            run_log::note(format!("couldn't go on: {e}"));
            // It says so itself: nothing more to tell at the next start.
            run_log::end();
            startup_error::show(&message);
            ExitCode::FAILURE
        }
    }
}

/// Everything `main` does, up to the window closing. An error is a window
/// that couldn't open.
fn start() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(all(windows, not(debug_assertions)))]
    let in_terminal = prints(&args) && raptaboard_win_console::attach_parent();
    // Bad options, --help and --version print and exit here.
    let cli::Parsed {
        settings: given,
        command,
        plugins,
    } = cli::parse_all(args).unwrap_or_else(|e| {
        // No terminal to print the mistake to.
        #[cfg(all(windows, not(debug_assertions)))]
        if e.use_stderr() && !in_terminal {
            startup_error::show(&startup_error::for_options(&e.to_string()));
        }
        e.exit()
    });
    // The sandbox shows the robot or sim only when told where it is.
    let address_given = given.address.is_some();
    let start = std::env::current_dir().ok();
    let home = std::env::home_dir();
    let loaded = settings::load(given, start.as_deref(), home.as_deref());
    // A run with a window keeps a log. The sandbox is for plugin writers, who
    // see it all on the terminal.
    let logs_dir = home
        .as_deref()
        .map(|h| h.join(settings::DIR_NAME).join(run_log::DIR_NAME));
    let cut_short = match (&logs_dir, &command) {
        (Some(dir), None) => run_log::start(dir, Kind::Main),
        (Some(dir), Some(cli::Command::Window)) => run_log::start(dir, Kind::Window),
        _ => Vec::new(),
    };
    for note in &loaded.notes {
        run_log::note(note);
    }
    if let Some(cli::Command::ReadCrash { file }) = &command {
        std::process::exit(raptaboard::crash::read_file(file));
    }
    if let Some(cli::Command::Deck) = command {
        std::process::exit(cli::run_deck("raptaboard"));
    }
    if let Some(cli::Command::Widgets { json }) = command {
        std::process::exit(cli::run_widgets(json));
    }
    if let Some(cli::Command::Checkout(checkout)) = &command {
        std::process::exit(cli::run_checkout(checkout, &loaded.settings));
    }
    if let Some(cli::Command::Packs(packs)) = command {
        let sources = loaded.settings.content_sources.clone().unwrap_or_default();
        let prereleases = loaded.settings.content_prereleases.unwrap_or(false);
        let code = packs_cli::run_in_home(
            "raptaboard",
            &packs,
            sources,
            prereleases,
            home.as_deref(),
            &mut ask,
        );
        std::process::exit(code);
    }
    // From here on it opens a window.
    startup_error::catch_panics();
    if let Some(home) = &home {
        raptaboard::plugins::set_data_dir(
            home.join(settings::DIR_NAME)
                .join(raptaboard::plugins::DATA_DIR_NAME),
        );
    }
    if let Some(cli::Command::Window) = command {
        let mut options = StartupOptions::from(loaded);
        options.content_dir = home.as_deref().map(|h| {
            h.join(settings::DIR_NAME)
                .join(raptaboard::content::DIR_NAME)
        });
        options.checkouts_dir = checkouts_dir(home.as_deref());
        return run_window(options);
    }
    let sandbox = match command {
        Some(cli::Command::Plugin(cli::PluginCommand::Dev { folder, topic })) => {
            Some(open_sandbox(&folder, topic.as_deref(), address_given))
        }
        _ => None,
    };
    for folder in &plugins {
        match raptaboard::plugins::load(folder) {
            Ok(name) => run_log::note(format!("loaded {name} from {}", folder.display())),
            Err(e) => run_log::note(format!("plugin not loaded: {e}")),
        }
    }
    let window = loaded.settings.window;
    let mut options = StartupOptions::from(loaded);
    options.content_dir = home.as_deref().map(|h| {
        h.join(settings::DIR_NAME)
            .join(raptaboard::content::DIR_NAME)
    });
    options.checkouts_dir = checkouts_dir(home.as_deref());
    options.logs_dir = logs_dir;
    options.cut_short = cut_short;
    if sandbox.is_some() {
        // The sandbox changes the address and the layout: none of it is saved,
        // and no packs are offered or loaded.
        options.store.file = None;
        options.content_dir = None;
        options.checkouts_dir = None;
        options.logs_dir = None;
        options.layout_path = None;
    }

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("raptaboard")
        .with_icon(raptaboard::app_icon::window_icon())
        .with_inner_size(window.map_or([1280.0, 720.0], |w| [w.width, w.height]));
    if let Some(w) = window
        && let (Some(x), Some(y)) = (w.x, w.y)
    {
        viewport = viewport.with_position([x, y]);
    }
    let native = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "raptaboard",
        native,
        Box::new(move |cc| {
            note_graphics(cc);
            let mut app = raptaboard::ui::DashboardApp::new(options)?;
            match sandbox {
                Some(sandbox) => app.open_sandbox(sandbox),
                None => {
                    // A Stream Deck shows the layout's Deck tab.
                    app.start_deck(&cc.egui_ctx);
                    // Popped-out tabs open as programs of their own.
                    app.launch_windows_with(Box::new(window_launch(
                        plugins.clone(),
                        home.as_deref(),
                    )));
                }
            }
            Ok(Box::new(app))
        }),
    )
}

/// Which graphics the window is drawn with, for the log: a driver is a likely
/// cause of a crash.
fn note_graphics(cc: &eframe::CreationContext) {
    if let Some(state) = &cc.wgpu_render_state {
        let info = state.adapter.get_info();
        run_log::note(format!(
            "graphics: {} ({:?}, {:?}) {} {}",
            info.name, info.backend, info.device_type, info.driver, info.driver_info
        ));
    }
}

/// Where checklist runs are saved.
fn checkouts_dir(home: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    let dir = home?.join(settings::DIR_NAME);
    Some(dir.join(raptaboard::checkout_runs::DIR_NAME))
}

/// How popped-out tabs' windows start: this program run again, on macOS
/// under each tab's name (the Dock's and menu bar's name for it).
fn window_launch(
    plugins: Vec<std::path::PathBuf>,
    home: Option<&std::path::Path>,
) -> raptaboard::ui::pop_out::ProcessLaunch {
    use raptaboard::ui::pop_out::{NAMES_DIR, ProcessLaunch};
    let launch = ProcessLaunch::new(plugins);
    match home {
        Some(home) if cfg!(target_os = "macos") => {
            launch.named_in(home.join(settings::DIR_NAME).join(NAMES_DIR))
        }
        _ => launch,
    }
}

/// A popped-out tab's window (`raptaboard window`, started by the main
/// window): what to show comes on standard input, and when that ends (the
/// main window closed) this program ends too.
fn run_window(options: StartupOptions) -> eframe::Result {
    use raptaboard::window_link;
    let mut input = std::io::BufReader::new(std::io::stdin());
    let Ok(showing) = window_link::first_showing(&mut input) else {
        eprintln!("raptaboard: `raptaboard window` is started by the main window");
        run_log::end();
        std::process::exit(2);
    };
    // Its own button on the Windows taskbar, apart from the main window's.
    raptaboard_win_console::set_app_id(&window_link::app_id(&showing.tab));
    let native = eframe::NativeOptions {
        viewport: raptaboard::ui::window_viewport(&showing),
        ..Default::default()
    };
    eframe::run_native(
        "raptaboard window",
        native,
        Box::new(move |cc| {
            note_graphics(cc);
            // The log ends well also when the terminal's Ctrl+C ends it.
            raptaboard::quit::when_told_to(|| {});
            let wake = cc.egui_ctx.clone();
            let from = window_link::receive(
                Box::new(input),
                Box::new(move || wake.request_repaint()),
                // The main window is gone: so is this one.
                Box::new(|| {
                    run_log::end();
                    std::process::exit(0)
                }),
            );
            let app = raptaboard::ui::DashboardApp::new_window(
                options,
                showing,
                Box::new(std::io::stdout()),
                from,
            )?;
            Ok(Box::new(app))
        }),
    )
}

/// Load the plugin in `folder` for the sandbox and start it: with a server
/// of its own, or showing `topic` on the robot or sim when an address was
/// given. Exits, saying why, if the plugin can't be loaded.
fn open_sandbox(
    folder: &std::path::Path,
    topic: Option<&str>,
    address_given: bool,
) -> raptaboard::sandbox::Sandbox {
    let fail = |e: String| -> ! {
        eprintln!("raptaboard: plugin not loaded: {e}");
        std::process::exit(1);
    };
    let name = raptaboard::plugins::load(folder).unwrap_or_else(|e| fail(e));
    let Some(ty) = raptaboard::plugins::find(&name) else {
        fail(format!("{name} isn't loaded"));
    };
    let manifest = ty.manifest();
    eprintln!("raptaboard: sandbox for {name} from {}", folder.display());
    if address_given {
        return raptaboard::sandbox::Sandbox::bound_to(&manifest, topic);
    }
    raptaboard::sandbox::Sandbox::start(&manifest)
        .unwrap_or_else(|e| fail(format!("the sandbox's server didn't start: {e}")))
}

/// Ask a question on the terminal, for `raptaboard packs`.
#[cfg(not(all(windows, not(debug_assertions))))]
fn ask(question: &str) -> bool {
    packs_cli::ask_terminal(question)
}

/// A Windows release build can't ask: its terminal doesn't wait for a
/// window program, and goes on reading the keyboard itself. It says to
/// use raptaboard-cli (a console program, which can) or --yes.
#[cfg(all(windows, not(debug_assertions)))]
fn ask(_question: &str) -> bool {
    println!("(raptaboard.exe can't ask in a terminal: use raptaboard-cli, or add --yes)");
    false
}

/// Whether these arguments print rather than open the window.
#[cfg(all(windows, not(debug_assertions)))]
fn prints(args: &[String]) -> bool {
    args.iter().any(|a| {
        matches!(
            a.as_str(),
            "packs"
                | "deck"
                | "widgets"
                | "checkout"
                | "read-crash"
                | "--help"
                | "-h"
                | "help"
                | "--version"
                | "-V"
        )
    })
}
