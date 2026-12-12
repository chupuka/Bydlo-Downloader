#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod models;
mod theme;
mod tools;
mod widgets;
mod worker;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bydlo — менеджер загрузок")
            .with_decorations(false)
            .with_inner_size([980.0, 680.0])
            .with_min_inner_size([760.0, 520.0])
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
