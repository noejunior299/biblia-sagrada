//! Menu nativo da plataforma via `muda` (#38).
//!
//! - **Windows**: `init_for_hwnd` (`unsafe`, contido neste módulo).
//! - **macOS**: `init_for_nsapp` (seguro).
//! - **Linux**: o eframe usa X11/Wayland sob `winit`, não uma `gtk::Window`;
//!   `muda` não consegue anexar à janela, então mantém-se a barra egui.
//!
//! O app continua funcional em todas as plataformas; `native_menu_active`
//! indica se o menu egui deve ser escondido.

use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
#[cfg(windows)]
use raw_window_handle::HasWindowHandle;
#[cfg(windows)]
use raw_window_handle::RawWindowHandle;
use std::sync::{Arc, Mutex, OnceLock};

fn eventos() -> &'static Mutex<Vec<MenuEvent>> {
    static EVENTOS: OnceLock<Mutex<Vec<MenuEvent>>> = OnceLock::new();
    EVENTOS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn install_event_handler() {
    muda::MenuEvent::set_event_handler(Some(Arc::new(|event| {
        if let Ok(mut fila) = eventos().lock() {
            fila.push(event);
        }
    })));
}

pub fn drain_events() -> Vec<MenuEvent> {
    eventos()
        .lock()
        .map(|mut f| std::mem::take(&mut *f))
        .unwrap_or_default()
}

pub fn ctrl(key: Code) -> Accelerator {
    Accelerator::new(Modifiers::CONTROL, key)
}

pub fn ctrl_shift(key: Code) -> Accelerator {
    Accelerator::new(Modifiers::CONTROL | Modifiers::SHIFT, key)
}

pub fn sem_tecla() -> Option<Accelerator> {
    None
}

pub fn build_menu() -> Menu {
    let menu = Menu::new();

    // ---- Arquivo ----
    let arquivo = Submenu::new("Arquivo", true);
    let _ = arquivo.append(&MenuItem::with_id(
        "nova_anotacao",
        "Nova anotação",
        true,
        Some(ctrl(Code::KeyN)),
    ));
    let _ = arquivo.append(&PredefinedMenuItem::separator());
    let _ = arquivo.append(&MenuItem::with_id(
        "imprimir",
        "Imprimir capítulo",
        true,
        Some(ctrl(Code::KeyP)),
    ));
    let _ = arquivo.append(&MenuItem::with_id(
        "compartilhar",
        "Compartilhar versículo",
        true,
        None,
    ));
    let _ = arquivo.append(&PredefinedMenuItem::separator());
    let _ = arquivo.append(&MenuItem::with_id("exportar", "Exportar…", true, None));
    let _ = arquivo.append(&MenuItem::with_id("importar", "Importar…", true, None));
    let _ = arquivo.append(&PredefinedMenuItem::separator());
    let _ = arquivo.append(&MenuItem::with_id(
        "sair",
        "Sair",
        true,
        Some(ctrl(Code::KeyQ)),
    ));
    let _ = menu.append(&arquivo);

    // ---- Editar ----
    let editar = Submenu::new("Editar", true);
    let _ = editar.append(&MenuItem::with_id(
        "copiar",
        "Copiar versículo",
        true,
        Some(ctrl(Code::KeyC)),
    ));
    let _ = menu.append(&editar);

    // ---- Visualizar ----
    let visualizar = Submenu::new("Visualizar", true);
    let _ = visualizar.append(&MenuItem::with_id(
        "tema",
        "Alternar tema",
        true,
        Some(ctrl_shift(Code::KeyT)),
    ));
    let _ = visualizar.append(&MenuItem::with_id(
        "fonte_mais",
        "Aumentar fonte",
        true,
        Some(ctrl(Code::Equal)),
    ));
    let _ = visualizar.append(&MenuItem::with_id(
        "fonte_menos",
        "Diminuir fonte",
        true,
        Some(ctrl(Code::Minus)),
    ));
    let _ = visualizar.append(&MenuItem::with_id(
        "fonte_padrao",
        "Fonte padrão",
        true,
        Some(ctrl(Code::Digit0)),
    ));
    let _ = visualizar.append(&PredefinedMenuItem::separator());
    let _ = visualizar.append(&MenuItem::with_id(
        "tela_cheia",
        "Tela cheia",
        true,
        Some(Accelerator::new(Modifiers::empty(), Code::F11)),
    ));
    let _ = visualizar.append(&MenuItem::with_id("modo_foco", "Modo foco", true, None));
    let _ = visualizar.append(&MenuItem::with_id(
        "sidebar",
        "Recolher/mostrar barra lateral",
        true,
        None,
    ));
    let _ = menu.append(&visualizar);

    // ---- Navegação ----
    let navegacao = Submenu::new("Navegação", true);
    let paginas = [
        ("inicio", "Início"),
        ("biblia", "Bíblia"),
        ("busca", "Buscar"),
        ("favoritos", "Favoritos"),
        ("anotacoes", "Anotações"),
        ("historico", "Histórico"),
        ("configuracoes", "Configurações"),
    ];
    for (id, rotulo) in paginas {
        let _ = navegacao.append(&MenuItem::with_id(id, rotulo, true, None));
    }
    let _ = navegacao.append(&PredefinedMenuItem::separator());
    let _ = navegacao.append(&MenuItem::with_id(
        "referencia",
        "Ir para referência…",
        true,
        Some(ctrl(Code::KeyG)),
    ));
    let _ = navegacao.append(&MenuItem::with_id(
        "versiculo_dia",
        "Versículo do dia",
        true,
        None,
    ));
    // Navegação geral
    let _ = navegacao.append(&PredefinedMenuItem::separator());
    let _ = navegacao.append(&MenuItem::with_id(
        "nav_busca",
        "Buscar…",
        true,
        Some(ctrl(Code::KeyF)),
    ));
    let _ = navegacao.append(&MenuItem::with_id(
        "nav_anotacao",
        "Nova anotação (nav)",
        true,
        Some(ctrl_shift(Code::KeyA)),
    ));
    let _ = menu.append(&navegacao);

    // ---- Ajuda ----
    let ajuda = Submenu::new("Ajuda", true);
    let _ = ajuda.append(&MenuItem::with_id("atalhos", "Atalhos", true, None));
    let _ = ajuda.append(&MenuItem::with_id("sobre", "Sobre", true, None));
    let _ = menu.append(&ajuda);

    menu
}

pub struct NativeMenu {
    pub menu: Menu,
    pub active: bool,
}

impl NativeMenu {
    pub fn new() -> Self {
        install_event_handler();
        Self {
            menu: build_menu(),
            active: false,
        }
    }

    /// Anexa a janela. `frame` fornece o handle nativo.
    pub fn init_for_frame(&mut self, frame: &eframe::Frame) -> Result<(), String> {
        #[cfg(windows)]
        {
            if let Ok(handle) = frame.window_handle() {
                if let RawWindowHandle::Win32(h) = handle.as_raw() {
                    init_for_hwnd(&self.menu, h.hwnd.get())?;
                    self.active = true;
                    return Ok(());
                }
            }
            Err("handle Win32 indisponível".to_string())
        }

        #[cfg(target_os = "macos")]
        {
            let _ = frame;
            self.menu.init_for_nsapp();
            self.active = true;
            Ok(())
        }

        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = frame;
            // Sem gtk::Window nativa no winit/Linux: mantém fallback egui.
            self.active = false;
            Ok(())
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn init_for_hwnd(menu: &Menu, hwnd: isize) -> Result<(), String> {
    // SAFETY: `hwnd` vem de `frame.window_handle()` (janela válida e viva);
    // `muda` é chamado na thread principal; o `Menu` permanece vivo no app.
    unsafe { menu.init_for_hwnd(hwnd).map_err(|e| e.to_string()) }
}

impl Default for NativeMenu {
    fn default() -> Self {
        Self::new()
    }
}
