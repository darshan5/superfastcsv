//! The folder view: a tree of the folders the user added, on the left.
//! Double-click a file to open it; right-click for more. Folders are read
//! when expanded, so large trees cost nothing until opened.

use std::path::{Path, PathBuf};

use egui::{RichText, Ui};

use crate::app::App;

/// Files that open as tables; others are listed dimmed.
const DELIMITED: &[&str] = &["csv", "tsv", "txt", "tab", "psv", "dsv", "dat"];
/// Entries shown per folder, so a huge folder can't stall a frame.
const MAX_ENTRIES: usize = 2000;

enum Action {
    Open(PathBuf),
    Reveal(PathBuf),
    CopyPath(PathBuf),
    RemoveRoot(usize),
}

impl App {
    pub fn folder_pane(&mut self, ui: &mut Ui) {
        let mut act = None;
        ui.horizontal(|ui| {
            ui.strong("Folders");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Hide (Ctrl+B)").clicked() {
                    self.settings.show_folders = false;
                }
                if ui.small_button("+").on_hover_text("Add folder").clicked()
                    && let Some(d) = rfd::FileDialog::new().pick_folder()
                {
                    self.add_folder(&d);
                }
            });
        });
        ui.separator();
        let current = self.tab().doc.path.clone();
        if self.settings.folders.is_empty() {
            ui.label(RichText::new("No folders yet.").weak());
            if ui.button("Open Folder…").clicked()
                && let Some(d) = rfd::FileDialog::new().pick_folder()
            {
                self.add_folder(&d);
            }
            if let Some(dir) = current.as_deref().and_then(Path::parent)
                && ui.button("Add this file's folder").clicked()
            {
                self.add_folder(dir);
            }
            ui.label(
                RichText::new("You can also drop a folder on the window.")
                    .weak()
                    .small(),
            );
            return;
        }
        egui::ScrollArea::both()
            .id_salt("folder_tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, root) in self.settings.folders.iter().enumerate() {
                    let p = PathBuf::from(root);
                    let name = p
                        .file_name()
                        .map_or_else(|| root.clone(), |n| n.to_string_lossy().to_string());
                    let r = egui::CollapsingHeader::new(RichText::new(name).strong())
                        .id_salt(("folder_root", root))
                        .default_open(true)
                        .show(ui, |ui| dir_tree(ui, &p, 0, current.as_deref(), &mut act));
                    r.header_response.on_hover_text(root).context_menu(|ui| {
                        if ui.button(reveal_label()).clicked() {
                            act = Some(Action::Reveal(p.clone()));
                            ui.close();
                        }
                        if ui.button("Copy Path").clicked() {
                            act = Some(Action::CopyPath(p.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Remove from Folder View").clicked() {
                            act = Some(Action::RemoveRoot(i));
                            ui.close();
                        }
                    });
                }
            });
        match act {
            Some(Action::Open(p)) => self.open_path(&p),
            Some(Action::Reveal(p)) => crate::app::reveal(&p),
            Some(Action::CopyPath(p)) => ui.ctx().copy_text(p.display().to_string()),
            Some(Action::RemoveRoot(i)) => {
                self.settings.folders.remove(i);
            }
            None => {}
        }
    }
}

fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Reveal in Finder"
    } else {
        "Show in Explorer"
    }
}

fn dir_tree(ui: &mut Ui, dir: &Path, depth: usize, current: Option<&Path>, act: &mut Option<Action>) {
    if depth > 24 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        ui.label(RichText::new("(can't read folder)").weak());
        return;
    };
    let mut entries: Vec<(bool, String, PathBuf)> = rd
        .flatten()
        .map(|e| {
            let p = e.path();
            (p.is_dir(), e.file_name().to_string_lossy().to_string(), p)
        })
        .filter(|(_, n, _)| !n.starts_with('.'))
        .collect();
    // Folders first, then names without regard to case.
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    let total = entries.len();
    for (is_dir, name, path) in entries.into_iter().take(MAX_ENTRIES) {
        if is_dir {
            egui::CollapsingHeader::new(format!("{name}/"))
                .id_salt(&path)
                .default_open(false)
                .show(ui, |ui| dir_tree(ui, &path, depth + 1, current, act));
            continue;
        }
        let delimited = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| DELIMITED.contains(&e.to_ascii_lowercase().as_str()));
        let text = RichText::new(format!("   {name}"));
        let text = if delimited { text } else { text.weak() };
        let r = ui
            .selectable_label(current == Some(path.as_path()), text)
            .on_hover_text(format!("{}\nDouble-click to open", path.display()));
        if r.double_clicked() {
            *act = Some(Action::Open(path.clone()));
        }
        r.context_menu(|ui| {
            if ui.button("Open").clicked() {
                *act = Some(Action::Open(path.clone()));
                ui.close();
            }
            ui.separator();
            if ui.button(reveal_label()).clicked() {
                *act = Some(Action::Reveal(path.clone()));
                ui.close();
            }
            if ui.button("Copy Path").clicked() {
                *act = Some(Action::CopyPath(path.clone()));
                ui.close();
            }
        });
    }
    if total > MAX_ENTRIES {
        ui.label(RichText::new(format!("… {} more", total - MAX_ENTRIES)).weak());
    }
}
