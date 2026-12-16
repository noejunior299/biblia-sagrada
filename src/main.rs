mod a11y;
mod app;
mod app_sessao;
// A camada de dados é a API pública do contrato de migração
// (docs/rust-api-contract.md): modelos, campos e variantes fazem parte do
// contrato mesmo quando a UI ainda não consome tudo. O allow fica escopado
// a este módulo — app/ui/a11y/theme/native_menu seguem limpos sem ele (#131).
#[allow(dead_code)]
mod data;
mod i18n;
mod native_menu;
mod theme;
mod ui;
mod util;

use app::BibliaApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    // #38/#42: um menu nativo (`muda`) exigiria substituir o event loop do
    // eframe: `CreationContext::raw_window_handle` é `pub(crate)` na 0.31 e
    // anexar menus ao handle bruto exige `unsafe` (proibido neste crate).
    // A barra egui, o menu Arquivo/Navegação e os aceleradores de plataforma
    // (Ctrl+N, Ctrl+F, Ctrl+Shift+A, Ctrl+Shift+T, F11, Ctrl+Q) ficam em
    // `BibliaApp`; a tela cheia usa `ViewportCommand::Fullscreen`.
    // #55/#123: persistência de janela do eframe. A feature `persistence`
    // está ligada no Cargo.toml: `persist_window` restaura tamanho e posição
    // e `persistence_path` guarda o RON ao lado do banco do app.
    let persistencia = dirs::data_local_dir().map(|d| d.join("biblia-sagrada").join("eframe"));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bíblia Sagrada")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([820.0, 600.0])
            .with_icon(window_icon()),
        persist_window: true,
        persistence_path: persistencia,
        ..Default::default()
    };

    eframe::run_native(
        "Bíblia Sagrada",
        options,
        Box::new(|cc| {
            // #19: nunca deixe `run_native` falhar em silêncio. O app normal
            // já sobrevive a um banco inacessível (modo temporário); se ainda
            // assim houver falha irrecuperável, mostramos uma janela real com
            // a mensagem e uma saída explícita.
            match BibliaApp::new(cc) {
                Ok(app) => Ok(Box::new(app) as Box<dyn eframe::App>),
                Err(erro) => {
                    eprintln!("Bíblia Sagrada: falha ao iniciar: {erro}");
                    Ok(Box::new(FalhaInicial {
                        mensagem: format!(
                            "Não foi possível iniciar o aplicativo.\n\n{erro}\n\n\
                             Verifique o diretório de dados do usuário e tente novamente."
                        ),
                    }) as Box<dyn eframe::App>)
                }
            }
        }),
    )
}

/// Janela de última linha quando nem o banco temporário pode ser criado (#19).
struct FalhaInicial {
    mensagem: String,
}

impl eframe::App for FalhaInicial {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.label(
                    egui::RichText::new("Não foi possível iniciar o aplicativo")
                        .size(22.0)
                        .strong(),
                );
                ui.add_space(18.0);
                ui.set_max_width(560.0);
                ui.label(&self.mensagem);
                ui.add_space(22.0);
                if ui.button("Sair").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }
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
