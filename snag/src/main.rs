#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod bootstrap;
mod clipboard;
mod festive;
mod filmstrip;
mod history;
mod icon;
mod installer;
mod instance;
mod jobs;
mod motion;
mod native;
mod net;
mod notify;
mod probe;
mod remux;
mod selfupdate;
mod settings;
mod shortcut;
mod theme;
mod tray;
mod ui;
mod updater;
mod util;
mod window;
mod youtube;
mod ytdlp;

use eframe::egui;

/// `snag --version` says which Snag this is and how it was installed, which
/// is also how it will update itself.
fn version_and_exit() -> bool {
    if !std::env::args()
        .skip(1)
        .any(|a| a == "--version" || a == "-V")
    {
        return false;
    }
    println!(
        "snag {} ({})",
        selfupdate::current_version(),
        selfupdate::detect_install_kind().label()
    );
    true
}

/// `snag --print-command <link>` prints the yt-dlp invocation the current
/// settings would produce, one argument per line, and exits. `--mode=` and
/// `--format=` stand in for the save screen's choices. Useful for
/// checking what Snag is actually doing without starting a download.
fn print_command_and_exit() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(pos) = args.iter().position(|a| a == "--print-command") else {
        return false;
    };
    let url = args.get(pos + 1).map(String::as_str).unwrap_or("<link>");
    let (settings, _) = settings::Settings::load();
    let mode = match args.iter().find_map(|a| a.strip_prefix("--mode=")) {
        Some("audio") => settings::Mode::Audio,
        Some("mute") => settings::Mode::Mute,
        _ => settings::Mode::Auto,
    };
    // `--format=mkv` or `--format=flac`: what the save screen's format row
    // sets for one download.
    let mut overrides = jobs::JobOverrides::default();
    if let Some(format) = args.iter().find_map(|a| a.strip_prefix("--format=")) {
        overrides.container = settings::Container::ALL
            .iter()
            .copied()
            .find(|c| c.label() == format);
        overrides.audio_format = settings::AudioFormat::ALL
            .iter()
            .copied()
            .find(|f| f.label() == format);
    }
    // Written without println!, which panics when the reader goes away
    // early, as `snag --print-command <link> | head` does.
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", settings.ytdlp_bin());
    for arg in ytdlp::build_args(url, mode, overrides, &settings) {
        if writeln!(out, "{arg}").is_err() {
            break;
        }
    }
    true
}

/// `snag --install-ytdlp [dir] [--from <file>]` downloads the current yt-dlp
/// release (or installs the file given) and exits, which is the setup
/// screen's install step without the window.
fn install_ytdlp_and_exit() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(pos) = args.iter().position(|a| a == "--install-ytdlp") else {
        return false;
    };

    let dir = args
        .get(pos + 1)
        .filter(|a| !a.starts_with("--"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(bootstrap::managed_bin_dir);
    // `--from <file>`: a yt-dlp downloaded by hand rather than from GitHub.
    let source = args
        .iter()
        .position(|a| a == "--from")
        .and_then(|i| args.get(i + 1))
        .map(|f| installer::Source::File(std::path::PathBuf::from(f)))
        .unwrap_or(installer::Source::Github);

    net::set_proxy(&settings::Settings::load().0.network.proxy);
    installer::ELEVATION_ALLOWED.store(false, std::sync::atomic::Ordering::Relaxed);
    println!("installing into {}", dir.display());
    let (tx, rx) = std::sync::mpsc::channel();
    installer::install(dir, source, tx, || {});

    let mut last_pct = u64::MAX;
    while let Ok(ev) = rx.recv() {
        match ev {
            installer::InstallEvent::Log(l) => println!("{l}"),
            installer::InstallEvent::State(st) => match st {
                installer::InstallState::Downloading { got, total } if total > 0 => {
                    let pct = got * 100 / total;
                    if pct != last_pct {
                        last_pct = pct;
                        println!("{pct}% ({got} / {total} bytes)");
                    }
                }
                installer::InstallState::Verifying => println!("verifying"),
                installer::InstallState::Done { path, version } => {
                    println!("installed yt-dlp {version} at {}", path.display());
                    break;
                }
                installer::InstallState::Failed(e) => {
                    eprintln!("failed: {e}");
                    // Non-zero, so a copy of Snag that ran this with
                    // administrator permission can tell it did not work.
                    std::process::exit(1);
                }
                _ => {}
            },
        }
    }
    true
}

/// `snag --notify-test` sends one desktop notification and reports whether the
/// desktop accepted it. Notifications are the one feature that can fail
/// silently on someone else's machine, so there is a way to check.
fn notify_test_and_exit() -> bool {
    if !std::env::args().any(|a| a == "--notify-test") {
        return false;
    }
    notify::register();
    // A shortcut made just now takes the shell a moment to notice.
    std::thread::sleep(std::time::Duration::from_secs(2));
    let ok = notify::send(
        "Download finished",
        "This is what a finished download looks like.",
        true,
    );
    // Windows drops a toast whose sender is gone before it is drawn, so this
    // stays alive long enough to be one.
    std::thread::sleep(std::time::Duration::from_secs(3));
    println!(
        "notification accepted by the desktop: {ok}{}",
        if ok {
            ". if nothing appeared, check focus assist and the app's entry under system > notifications."
        } else {
            " (the desktop refused it)"
        }
    );
    true
}

/// A link passed on the command line, so `snag <url>` fills the box ready to
/// go. This is also what a future "open with Snag" or notification click would
/// use.
fn startup_url() -> Option<String> {
    std::env::args().skip(1).find_map(|a| {
        if util::looks_like_url(&a) {
            Some(a)
        } else {
            instance::link_from_snag_url(&a)
        }
    })
}

/// `snag <url> --download` starts it straight away rather than waiting to be
/// told, which is what a browser integration or an "open with Snag" would want.
///
/// Never for a `snag://` link. Any web page can ask the browser to open one,
/// so those only fill the box, and the download is still the user's click.
fn startup_should_download() -> bool {
    std::env::args().any(|a| a == "--download")
        && !std::env::args().any(|a| a.trim().starts_with("snag:"))
}

/// Should this launch hand itself to a Snag already running? Not when a
/// screen or a preset was asked for by name: those are for scripts and
/// tests, which mean this copy.
fn hand_over_to_running() -> bool {
    !std::env::args().any(|a| a.starts_with("--view=") || a.starts_with("--preset="))
        && instance::hand_over(
            startup_url(),
            startup_should_download(),
            !std::env::args().any(|a| a == "--tray"),
        )
}

/// `snag --preset=<name>` starts with that saved preset in force, so a
/// shortcut or a script can ask for "the music one" without knowing what
/// settings that means today.
fn startup_preset() -> Option<String> {
    std::env::args().find_map(|a| a.strip_prefix("--preset=").map(str::to_string))
}

/// `snag --view=<name>` opens straight to a screen instead of the link box.
fn startup_view() -> Option<app::View> {
    std::env::args()
        .find_map(|a| a.strip_prefix("--view=").map(str::to_string))
        .and_then(|v| match v.as_str() {
            "home" | "save" => Some(app::View::Home),
            "queue" => Some(app::View::Queue),
            "remux" => Some(app::View::Remux),
            "history" => Some(app::View::History),
            "settings" => Some(app::View::Settings),
            "updates" => Some(app::View::Updates),
            "about" => Some(app::View::About),
            _ => None,
        })
}

/// Is this launch one that belongs in the tray rather than on screen?
///
/// `snag --tray` says so outright, which is what the autostart shortcut
/// passes, and so does the setting.
///
/// Asked before the window is built, because a window that is going to the
/// tray should never be drawn at all.
fn starting_in_tray(settings: &settings::Settings) -> bool {
    app::launched_into_tray(settings) && window::can_hide()
}

/// Give Snag the terminal it was started from, for the command-line modes.
///
/// A release build on Windows is a window app, which Windows starts with no
/// console at all, so everything those modes printed went nowhere and
/// `snag --version` looked like it did nothing. Attaching to the parent's
/// console, when there is one, is what makes the output show up. A normal
/// launch is left alone, so no console window ever appears beside Snag.
fn attach_console() {
    #[cfg(windows)]
    {
        // The arguments that make Snag a command-line tool, not a window.
        const CONSOLE_ARGS: [&str; 5] = [
            "--version",
            "-V",
            "--print-command",
            "--install-ytdlp",
            "--notify-test",
        ];
        if !std::env::args()
            .skip(1)
            .any(|a| CONSOLE_ARGS.contains(&a.as_str()))
        {
            return;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(process: u32) -> i32;
        }
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        // Fails harmlessly when there is no parent console, or when the
        // output is already going somewhere (a pipe or a file).
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// The confession file, carried inside every Snag. It does nothing, as it says
/// itself. A reference to the Windows XP Service Pack 1 source code leak that
/// surfaced on September 24, 2020.
static POO: &[u8] = include_bytes!("poo.txt");

fn main() -> eframe::Result<()> {
    // Looked at once, or the compiler notices nobody reads it and leaves it out.
    std::hint::black_box(POO);

    // The browser starting Snag's helper for the extension: answer it and
    // go, before anything that touches the window, the console or stdout.
    if native::is_host_launch() {
        native::run_host();
        return Ok(());
    }
    attach_console();
    // Before any window exists, so the taskbar files Snag's under its pin.
    notify::claim_app_id();
    if version_and_exit()
        || print_command_and_exit()
        || install_ytdlp_and_exit()
        || notify_test_and_exit()
    {
        return Ok(());
    }

    // One Snag at a time: a link opened while Snag runs goes to that one.
    if hand_over_to_running() {
        return Ok(());
    }

    // A previous self-update leaves the old binary beside us; it can only be
    // deleted once it is no longer the running process.
    selfupdate::clean_stale_binary();

    // Read once, here, and handed to the app. Reading them again in the app
    // used to lose a corrupt file's warning: the first read set the broken
    // file aside, the second found nothing, and Snag quietly started first-run
    // setup over again.
    let (settings, load_warning) = settings::Settings::load();
    net::set_proxy(&settings.network.proxy);

    // On Linux, X11 when Snag may need to hide in the tray, since a Wayland
    // window cannot be hidden. Decided first: it is what can_hide answers.
    #[cfg(target_os = "linux")]
    let event_loop_builder: Option<eframe::EventLoopBuilderHook> = window::prefer_x11(
        settings.background.run_in_background || app::launched_into_tray(&settings),
    )
    .then(|| -> eframe::EventLoopBuilderHook {
        Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11();
        })
    });
    #[cfg(not(target_os = "linux"))]
    let event_loop_builder = None;

    // Going to the tray: the window is created invisible and put straight
    // into the tray by the watcher below, so it is never seen on screen.
    let to_tray = starting_in_tray(&settings);
    if to_tray {
        window::park_in_tray();
    }

    let renderer = chosen_renderer();
    let options = eframe::NativeOptions {
        renderer,
        event_loop_builder,
        viewport: egui::ViewportBuilder::default()
            .with_title("Snag")
            .with_inner_size([980.0, 660.0])
            .with_min_inner_size([720.0, 480.0])
            .with_app_id("io.github.EmreO33.Snag")
            .with_icon(icon::icon_data().unwrap_or_default())
            .with_visible(!to_tray),
        centered: true,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Snag",
        options,
        Box::new(move |cc| {
            let mut app = app::SnagApp::new(cc, settings, load_warning);
            // Only now, with a window that works: a launch that fails to
            // draw and starts again with another renderer must not find its
            // own earlier self in the way.
            app.listen_for_later_launches(&cc.egui_ctx);
            instance::claim_snag_links();
            native::register();
            // Before the link is queued, so the download is shaped by it.
            if let Some(name) = startup_preset() {
                if !app.apply_preset_named(&name) {
                    app.toast(format!("no preset called {name}"), true);
                }
            }
            if let Some(url) = startup_url() {
                app.url_input = url;
                if startup_should_download() {
                    app.enqueue_current();
                }
            }
            if let Some(v) = startup_view() {
                app.view = v;
            }
            Ok(Box::new(app))
        }),
    );

    if let Err(e) = &result {
        // A window loop cannot be built twice in one process, so the second
        // attempt is a second process.
        #[cfg(windows)]
        {
            if renderer == eframe::Renderer::Glow && opengl_failed(e) {
                // Every later launch goes straight to Direct3D 12, rather
                // than spending seconds finding out again that OpenGL fails.
                remember_d3d12(true);
                if relaunch_with(D3D12) {
                    return Ok(());
                }
            }
            // Direct3D 12 failed where it was only remembered, not just
            // found to be needed: forget it and start over the usual way,
            // OpenGL first, which may be what works on this PC now.
            if renderer == eframe::Renderer::Wgpu
                && matches!(e, eframe::Error::Wgpu(_))
                && std::env::var_os(RENDERER_ENV).is_none()
            {
                remember_d3d12(false);
                if relaunch_with(OPENGL) {
                    return Ok(());
                }
            }
        }
        startup_failed(e);
    }
    result
}

/// What a copy of Snag started again after its first renderer failed is told
/// to draw with.
#[cfg(windows)]
const RENDERER_ENV: &str = "SNAG_RENDERER";
#[cfg(windows)]
const D3D12: &str = "d3d12";
#[cfg(windows)]
const OPENGL: &str = "opengl";

/// The note, in Snag's settings folder, that OpenGL failed on this PC.
#[cfg(windows)]
const RENDERER_NOTE: &str = "renderer.txt";

/// OpenGL, unless this is a copy started because OpenGL would not work, or
/// this version of Snag has already found that it does not. OpenGL first
/// because it starts faster and is what Snag has always used.
fn chosen_renderer() -> eframe::Renderer {
    #[cfg(windows)]
    {
        match std::env::var_os(RENDERER_ENV) {
            Some(v) if v == D3D12 => return eframe::Renderer::Wgpu,
            Some(v) if v == OPENGL => return eframe::Renderer::Glow,
            _ => {}
        }
        if remembers_d3d12() {
            return eframe::Renderer::Wgpu;
        }
    }
    eframe::Renderer::Glow
}

/// What the note says when this version found OpenGL failing. The version is
/// in it so that an update tries OpenGL once more: a driver installed since
/// may have fixed it.
#[cfg(windows)]
fn renderer_note_text() -> String {
    format!("{D3D12} {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(windows)]
fn remembers_d3d12() -> bool {
    std::fs::read_to_string(bootstrap::config_dir().join(RENDERER_NOTE))
        .is_ok_and(|t| t.trim() == renderer_note_text())
}

/// Write the note, or remove it. Failing to is harmless: Snag finds out again.
#[cfg(windows)]
fn remember_d3d12(yes: bool) {
    let dir = bootstrap::config_dir();
    let path = dir.join(RENDERER_NOTE);
    if yes {
        // On a first launch the settings folder is not there yet: setup
        // makes it only when it finishes, and this note is needed before.
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(path, renderer_note_text());
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// Whether Snag stopped because OpenGL could not start, rather than for any
/// reason a second try would not fix.
#[cfg(windows)]
fn opengl_failed(e: &eframe::Error) -> bool {
    matches!(
        e,
        eframe::Error::Glutin(_) | eframe::Error::NoGlutinConfigs(..) | eframe::Error::OpenGL(_)
    )
}

/// Start Snag again, with the same arguments, drawing with `renderer`.
#[cfg(windows)]
fn relaunch_with(renderer: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env(RENDERER_ENV, renderer)
        .spawn()
        .is_ok()
}

/// Snag could not open its window at all. Without a window there is nowhere
/// to say so, and a release build has no console, so on Windows say it in a
/// message box: otherwise clicking Snag just seems to do nothing.
fn startup_failed(e: &eframe::Error) {
    let text = format!(
        "Snag could not open its window.\n\n{e}\n\nThis usually means the graphics driver is missing or out of date. Updating it from the PC or graphics card maker's site normally fixes it."
    );
    eprintln!("{text}");
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        const MB_ICONERROR: u32 = 0x10;
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (text, caption) = (wide(&text), wide("Snag"));
        unsafe {
            MessageBoxW(0, text.as_ptr(), caption.as_ptr(), MB_ICONERROR);
        }
    }
}
