#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod models;
mod theme;
mod tools;
mod widgets;
mod worker;

fn app_icon() -> egui::IconData {
    match image::load_from_memory(include_bytes!("../assets/icon.ico")) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (width, height) = (rgba.width(), rgba.height());
            egui::IconData {
                rgba: rgba.into_raw(),
                width,
                height,
            }
        }
        Err(_) => egui::IconData::default(),
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bydlo")
            .with_decorations(false)
            .with_inner_size([980.0, 680.0])
            .with_min_inner_size([760.0, 520.0])
            .with_icon(std::sync::Arc::new(app_icon()))
            .with_transparent(true),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Bydlo",
        options,
        Box::new(|cc| {
            #[cfg(windows)]
            {
                let _ = window_vibrancy::apply_mica(cc, Some(true))
                    .or_else(|_| window_vibrancy::apply_acrylic(cc, None));
            }
            Ok(Box::new(app::BydloApp::new(cc)))
        }),
    )
}
