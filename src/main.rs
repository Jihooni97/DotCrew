//! DotCrew shows what AI coding agents are doing and when it is your turn.

// Without this, Windows opens a black window next to the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod accounts;
mod app;
mod ask;
mod board;
mod budget;
mod card;
mod changes;
mod chat;
mod claude_link;
mod codex_link;
mod codex_say;
mod cowork;
mod crew;
mod day;
mod edits;
mod facts;
mod full;
mod grown;
mod guide;
mod hand;
mod hotkey;
mod hush;
mod icons;
mod install;
mod jump;
mod keep;
mod left;
mod lesson;
mod limits;
mod line;
mod menubar;
mod news;
mod notify;
mod order;
mod paste;
mod pages;
mod panes;
mod past;
mod peek;
mod pick;
mod pixels;
mod prices;
mod reading;
mod review;
mod room;
mod screen;
mod send;
mod side;
mod ui;
mod monitor;
mod search;
mod seen;
mod services;
mod settings;
mod signed;
mod still;
mod table;
mod talk;
mod term;
mod theme;
mod todo;
mod transcript;
mod turn;
mod updates;
/// Windows has a window of its own for this and hands over no news.
#[cfg_attr(windows, allow(dead_code))]
mod voice;
mod web;
mod wsl;

#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
mod os;
#[cfg(windows)]
#[path = "win/mod.rs"]
mod os;

use std::path::PathBuf;

/// Dock icon while the app runs: the chosen pixel character. The bundle itself has assets/DotCrew.icns.
fn app_icon() -> egui::IconData {
    let img = pixels::tile(settings::Settings::load().pixel, 512, true);
    egui::IconData { rgba: img.rgba, width: img.w as u32, height: img.h as u32 }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut updated = false;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            screenshot = Some(PathBuf::from(&args[i + 1]));
            i += 1;
        } else if args[i] == "--version" {
            println!("{}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        } else if args[i] == install::UPDATED {
            updated = true;
        } else if args[i] == "--export-icon" && i + 1 < args.len() {
            #[cfg(not(windows))]
            if args[i + 1].ends_with(".ico") {
                // The icon of the Windows program, kept in assets.
                std::fs::write(&args[i + 1], pixels::ico(pixels::Pixel::default()).expect("icon image")).expect("write the icon");
                return Ok(());
            }
            // Used by scripts/make-icon.sh to build the bundle's icon.
            let png = pixels::png(&pixels::tile(pixels::Pixel::default(), 1024, true)).expect("icon image");
            std::fs::write(&args[i + 1], png).expect("write the icon");
            return Ok(());
        } else if args[i] == "--screenshot-card" && i + 1 < args.len() {
            // The card under the menu bar item, or the Windows taskbar icon in all sizes, without opening it.
            std::fs::write(&args[i + 1], menubar::picture().expect("a picture")).expect("write the picture");
            return Ok(());
        } else if args[i] == "--screenshot-lessons" && i + 1 < args.len() {
            // The moving pictures of the first steps at some moments, for "mac" or "win". Only for development.
            #[cfg(debug_assertions)]
            {
                let sheet = lesson::sheet(pixels::Pixel::default(), args.get(i + 2).is_some_and(|s| s == "win"));
                std::fs::write(&args[i + 1], pixels::png(&sheet).expect("a picture")).expect("write the picture");
            }
            return Ok(());
        } else if args[i] == "--screenshot-board" && i + 1 < args.len() {
            // The card of the Windows icon at a scale such as 1.5, also on a Mac. Only for development.
            #[cfg(debug_assertions)]
            {
                let scale = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(1.0);
                std::fs::write(&args[i + 1], board::png(&menubar::current().entries, scale).expect("a picture")).expect("write the picture");
            }
            return Ok(());
        } else if cfg!(debug_assertions) && args[i] == "--screenshot-day" && i + 1 < args.len() {
            // The picture of a made-up day, for the web page.
            #[cfg(debug_assertions)]
            {
                let (projects, waited) = day::demo();
                let (mut waited, mut snap) = (waited, monitor::Snapshot::default());
                snap.stats.day = projects;
                day::demo_week(&mut snap.stats, &mut waited);
                let day = if std::env::var_os("DOTCREW_WEEK").is_some() { day::Day::week(&snap, &waited) } else { day::Day::new(&snap, &waited) };
                let lang = if std::env::var_os("DOTCREW_LANG").is_some_and(|l| l == "en") { settings::Lang::En } else { settings::Lang::Ko };
                let img = day.picture(lang, true, room::Decor { season: room::Season::now(), stage: grown::FULL }, crew::number);
                std::fs::write(&args[i + 1], pixels::png(&img).expect("a picture")).expect("write the picture");
            }
            return Ok(());
        } else if args[i] == "--limits" {
            let input = std::io::read_to_string(std::io::stdin()).unwrap_or_default();
            limits::take_status_line(&input, args.iter().any(|a| a == "--show"));
            #[cfg(windows)]
            if let Some([_, folder, old]) = args.iter().position(|a| a == "--then").and_then(|t| args.get(t..t + 3)) {
                std::process::exit(claude_link::go_on(folder, old, &input));
            }
            return Ok(());
        } else if args[i] == "--ask" || args[i] == "--ask-codex" {
            // Started by the agent when it needs a permission. Says nothing unless the person clicked.
            let input = std::io::read_to_string(std::io::stdin()).unwrap_or_default();
            if let Some(answer) = if args[i] == "--ask" { ask::wait(&input) } else { ask::wait_codex(&input) } {
                println!("{answer}");
            }
            return Ok(());
        } else if args[i] == "--leave" {
            // For the setup program, before it removes the app.
            #[cfg(windows)]
            os::install::leave();
            return Ok(());
        } else if cfg!(all(debug_assertions, target_os = "macos")) && args[i] == "--hear" {
            // What a chat would hear for some seconds, without a window. Needs the bundle, see scripts/bundle.sh.
            #[cfg(all(debug_assertions, target_os = "macos"))]
            os::hear::report(args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(10));
            return Ok(());
        } else if args[i] == "--newest" {
            match updates::report() {
                Ok(text) => println!("{text}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
            return Ok(());
        } else if args[i] == "--ask-claude" {
            println!("{}", limits::report());
            return Ok(());
        } else if args[i] == "--connect-claude" || args[i] == "--disconnect-claude" {
            // Claude Code then also passes on its limits through its status line.
            match claude_link::set(args[i] == "--connect-claude") {
                Ok(()) => println!("done"),
                Err(e) => eprintln!("nothing was changed: {e}"),
            }
            return Ok(());
        } else if args[i] == "--connect-asks" || args[i] == "--disconnect-asks" {
            // The switch in the settings does the same: Claude Code hands over its permission questions.
            match claude_link::set_asking(args[i] == "--connect-asks") {
                Ok(()) => println!("done"),
                Err(e) => eprintln!("nothing was changed: {e}"),
            }
            return Ok(());
        } else if args[i] == "--connect-codex" || args[i] == "--disconnect-codex" {
            // Codex hands over its permission questions, once the person has told it to trust the hook.
            match codex_link::set(args[i] == "--connect-codex", settings::Settings::load().language == settings::Lang::Ko) {
                Ok(()) => println!("done"),
                Err(e) => eprintln!("nothing was changed: {e}"),
            }
            return Ok(());
        } else if args[i] == "--connect-send" || args[i] == "--disconnect-send" {
            // Sessions of Claude Code that start from now on take what is written in the window.
            match send::set(args[i] == "--connect-send") {
                Ok(()) => println!("done"),
                Err(e) => eprintln!("nothing was changed: {e}"),
            }
            return Ok(());
        } else if args[i] == "--go-to" && i + 1 < args.len() {
            // What a click on a waiting session does, for the process of an agent.
            let there = args[i + 1].parse().is_ok_and(|pid| os::jump::go(pid, ""));
            std::process::exit(if there { 0 } else { 1 });
        } else if args[i] == "--where" && i + 2 < args.len() {
            // The programs that show this process or a Codex in this folder, and the one that the person uses now.
            println!("{:?}\n{:?}", jump::places(args[i + 1].parse().unwrap_or(0), &args[i + 2]), os::jump::front());
            return Ok(());
        } else if args[i] == "--test-notification" {
            // Looks like a finished session. Run the binary inside the installed app, or it cannot
            // send under its own name. A folder after it is what a click opens.
            let sound = settings::Settings::load().sound_done;
            let note = notify::Note {
                id: "test".into(),
                title: "DotCrew".into(),
                subtitle: "Claude 작업 완료".into(),
                opens: args.get(i + 1).cloned().unwrap_or_default(),
                body: notify::summary("**테스트 알림** 잘 도착했어요. 이 문장은 보이지 않아야 해요."),
            };
            notify::send(note, sound);
            // The system answers on another thread.
            std::thread::sleep(std::time::Duration::from_secs(2));
            println!("{}", if notify::blocked() { "blocked by the system" } else { "sent" });
            return Ok(());
        }
        i += 1;
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("DotCrew")
        .with_icon(app_icon())
        .with_inner_size([980.0, 660.0])
        .with_min_inner_size([760.0, 520.0]);

    let shot_mode = screenshot.is_some();
    #[cfg(windows)]
    if !shot_mode && !os::start(updated) {
        return Ok(());
    }
    if shot_mode {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    // Tries on a screen where nobody works, without taking the keyboard: DOTCREW_AT="40,1480", from the top left of the main screen.
    #[cfg(debug_assertions)]
    let place: Option<[f32; 2]> = std::env::var("DOTCREW_AT").ok().and_then(|at| at.split_once(',').and_then(|(x, y)| Some([x.parse().ok()?, y.parse().ok()?])));
    #[cfg(not(debug_assertions))]
    let place: Option<[f32; 2]> = None;
    if let Some(at) = place {
        viewport = viewport.with_position(at).with_active(false).with_window_level(egui::WindowLevel::AlwaysOnTop);
    }

    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut options = eframe::NativeOptions {
        viewport,
        persist_window: !shot_mode && place.is_none(),
        ..Default::default()
    };

    #[cfg(target_os = "macos")]
    if shot_mode || place.is_some() {
        use winit::platform::macos::EventLoopBuilderExtMacOS;
        options.event_loop_builder = Some(Box::new(|b| {
            b.with_activate_ignoring_other_apps(false);
        }));
    }

    eframe::run_native(
        "DotCrew",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            // Pictures of another size, whatever size the window had last.
            #[cfg(debug_assertions)]
            if let Some((w, h)) = std::env::var("DOTCREW_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))) {
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
            }
            // As on a screen with fewer pixels.
            #[cfg(debug_assertions)]
            if let Some(scale) = std::env::var("DOTCREW_SCALE").ok().and_then(|s| s.parse().ok()) {
                cc.egui_ctx.set_pixels_per_point(scale);
            }
            Ok(Box::new(app::DeckApp::new(cc, screenshot, updated)))
        }),
    )
}
