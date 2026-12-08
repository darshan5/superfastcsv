//! Fonts come from the system rather than being bundled (keeps the exe
//! small): the platform's UI face, its monospace face for cells, then
//! fallbacks for symbols and CJK text found in CSV data.

use std::sync::Arc;

/// (name, candidate files, first found wins)
fn faces() -> Vec<(&'static str, &'static [&'static str])> {
    if cfg!(windows) {
        vec![
            (
                "ui",
                &["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\arial.ttf"][..],
            ),
            (
                "mono",
                &["C:\\Windows\\Fonts\\consola.ttf", "C:\\Windows\\Fonts\\cour.ttf"][..],
            ),
            ("symbols", &["C:\\Windows\\Fonts\\seguisym.ttf"][..]),
            (
                "cjk",
                &[
                    "C:\\Windows\\Fonts\\msyh.ttc",
                    "C:\\Windows\\Fonts\\YuGothM.ttc",
                    "C:\\Windows\\Fonts\\malgun.ttf",
                ][..],
            ),
        ]
    } else if cfg!(target_os = "macos") {
        vec![
            (
                "ui",
                &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc"][..],
            ),
            (
                "mono",
                &["/System/Library/Fonts/SFNSMono.ttf", "/System/Library/Fonts/Menlo.ttc"][..],
            ),
            ("symbols", &["/System/Library/Fonts/Apple Symbols.ttf"][..]),
            (
                "cjk",
                &[
                    "/System/Library/Fonts/PingFang.ttc",
                    "/System/Library/Fonts/Hiragino Sans GB.ttc",
                ][..],
            ),
        ]
    } else {
        vec![
            ("ui", &["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"][..]),
            ("mono", &["/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"][..]),
            ("symbols", &[][..]),
            ("cjk", &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"][..]),
        ]
    }
}

/// Installs the system fonts. Missing faces are skipped; with none at all,
/// egui's empty defaults stay (text then shows as boxes, so say so).
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::empty();
    let mut found = Vec::new();
    for (name, paths) in faces() {
        if let Some(bytes) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts
                .font_data
                .insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
            found.push(name);
        }
    }
    if found.is_empty() {
        eprintln!("superfastcsv: no system fonts found");
        return;
    }
    let has = |n: &str| found.contains(&n);
    let order = |first: &str, second: &str| -> Vec<String> {
        [first, second, "symbols", "cjk"]
            .into_iter()
            .filter(|n| has(n))
            .map(String::from)
            .collect()
    };
    fonts
        .families
        .insert(egui::FontFamily::Proportional, order("ui", "mono"));
    fonts.families.insert(egui::FontFamily::Monospace, order("mono", "ui"));
    ctx.set_fonts(fonts);
}
