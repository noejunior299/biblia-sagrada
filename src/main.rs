// Alguns tipos e métodos da camada de dados fazem parte da API pública da
// migração e serão usados por telas/exportações seguintes.
#![allow(dead_code)]

mod app;
mod data;
mod theme;
mod ui;
mod util;

use app::BibliaApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bíblia Sagrada")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([820.0, 600.0])
            .with_icon(window_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "Bíblia Sagrada",
        options,
        Box::new(|cc| {
            let app = BibliaApp::new(cc)
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })?;
            Ok(Box::new(app))
        }),
    )
}

fn window_icon() -> egui::IconData {
    let bytes = include_bytes!("../assets/icon-256.png");
    let img = match image::load_from_memory(bytes) {
        Ok(img) => img,
        Err(_) => return egui::IconData::default(),
    };
    let rgba = img.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    }
}
