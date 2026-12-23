mod accounts;
mod app;
mod claude_link;
mod cowork;
mod crew;
mod icons;
mod limits;
mod menubar;
mod news;
mod notify;
mod pages;
mod panel;
mod pixels;
mod prices;
mod ui;
mod monitor;
mod services;
mod settings;
mod theme;
mod transcript;
mod turn;
mod updates;

use std::path::PathBuf;

/// Dock icon while the app runs: the chosen pixel character. The bundle itself has assets/DotCrew.icns.
fn app_icon() -> egui::IconData {
    let img = pixels::tile(settings::Settings::load().pixel, 512, true);
    egui::IconData { rgba: img.rgba, width: img.w as u32, height: img.h as u32 }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            screenshot = Some(PathBuf::from(&args[i + 1]));
            i += 1;
        } else if args[i] == "--export-icon" && i + 1 < args.len() {
            // Used by scripts/make-icon.sh to build the bundle's icon.
            let png = pixels::png(&pixels::tile(pixels::Pixel::default(), 1024, true)).expect("icon image");
            std::fs::write(&args[i + 1], png).expect("write the icon");
            return Ok(());
        } else if args[i] == "--screenshot-card" && i + 1 < args.len() {
            // The card under the menu bar item, without opening it.
            std::fs::write(&args[i + 1], menubar::picture().expect("a picture")).expect("write the picture");
            return Ok(());
        } else if args[i] == "--limits" {
            let input = std::io::read_to_string(std::io::stdin()).unwrap_or_default();
            limits::take_status_line(&input, args.iter().any(|a| a == "--show"));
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
            // macOS answers on another thread.
            std::thread::sleep(std::time::Duration::from_secs(2));
            println!("{}", if notify::blocked() { "blocked by macOS" } else { "sent" });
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
    if shot_mode {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    let mut options = eframe::NativeOptions {
        viewport,
        persist_window: !shot_mode,
        ..Default::default()
    };

    #[cfg(target_os = "macos")]
    if shot_mode {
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
            // The design is dark only, so keep the title bar dark on a light Mac as well.
            cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark));
            Ok(Box::new(app::DeckApp::new(cc, screenshot)))
        }),
    )
}
