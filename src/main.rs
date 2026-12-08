#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! superfastcsv: a fast CSV editor.

mod app;
mod cli;
mod commands;
mod config;
mod csv;
mod doc;
mod folders;
mod fonts;
mod fsio;
mod grid;
mod ops;
mod ui;
mod update;

use std::path::PathBuf;

impl eframe::App for app::App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }
}

/// Lets a headless command print to the console it was started from (the
/// app is a GUI program on Windows).
fn attach_console() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        // ATTACH_PARENT_PROCESS
        unsafe {
            AttachConsole(u32::MAX);
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| cli::is_command(a)) {
        attach_console();
        std::process::exit(cli::run(&args));
    }
    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        attach_console();
        println!("superfastcsv {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let files: Vec<PathBuf> = args
        .iter()
        .filter(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .collect();

    let viewport = egui::ViewportBuilder::default()
        .with_title(ui::APP_NAME)
        .with_inner_size([1200.0, 780.0])
        .with_min_inner_size([480.0, 320.0])
        .with_drag_and_drop(true)
        .with_icon(app_icon());
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        ui::APP_NAME,
        options,
        Box::new(move |cc| {
            fonts::install(&cc.egui_ctx);
            Ok(Box::new(app::App::new(files)))
        }),
    )
}

/// The window and taskbar icon: the same artwork as the .app and .exe
/// icons (scripts/make-icon.py).
fn app_icon() -> egui::IconData {
    let png = include_bytes!("../assets/icon-256.png");
    eframe::icon_data::from_png_bytes(png).unwrap_or_default()
}
