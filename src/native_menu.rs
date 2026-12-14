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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// Limite máximo da fila de eventos de menu (issue #64).
///
/// Sem limite, uma janela suspensa ou uma enxurrada de eventos faria a fila
/// crescer indefinidamente (memória). Quando cheia, `try_push` descarta o
/// evento novo **com log** — nunca silenciosamente — e a aplicação continua
/// drenando no `update`.
pub const MAX_FILA_MENU: usize = 1024;

/// Eventos descartados (fila cheia ou trava indisponível), desde o início.
static DESCARTADOS: AtomicU64 = AtomicU64::new(0);

/// Total de eventos descartados (métrica do #64); só testes leem (#131).
#[cfg(test)]
pub fn descartados() -> u64 {
    DESCARTADOS.load(Ordering::Relaxed)
}

/// Zera a métrica (diagnóstico/testes).
#[cfg(test)]
pub fn zerar_descartados() {
    DESCARTADOS.store(0, Ordering::Relaxed);
}

fn eventos() -> &'static Mutex<Vec<MenuEvent>> {
    static EVENTOS: OnceLock<Mutex<Vec<MenuEvent>>> = OnceLock::new();
    EVENTOS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Insere respeitando o limite máximo (`try_push`, issue #64).
///
/// Devolve `true` se inserido; `false` se a fila estava cheia (evento
/// descartado com log). Nunca cresce além de [`MAX_FILA_MENU`].
pub fn try_push(fila: &mut Vec<MenuEvent>, event: MenuEvent) -> bool {
    if fila.len() >= MAX_FILA_MENU {
        DESCARTADOS.fetch_add(1, Ordering::Relaxed);
        eprintln!(
            "muda: fila de eventos cheia ({}), descartando evento {:?}",
            fila.len(),
            event.id()
        );
        return false;
    }
    fila.push(event);
    true
}

/// Adquire a trava tratando *poisoning* (issue #64).
///
/// Se uma thread entrou em pânico segurando o `Mutex`, o estado protegido
/// pode estar inconsistente, mas a fila `Vec` continua legível. Em vez de
/// descartar silenciosamente (comportamento anterior com `if let Ok` /
/// `unwrap_or_default`), registramos o poisoning, recuperamos o conteúdo
/// interno (`PoisonError::into_inner`) e limpamos a marca
/// (`Mutex::clear_poison`). Eventos **não** são perdidos por poisoning.
fn travar_fila() -> MutexGuard<'static, Vec<MenuEvent>> {
    let mutex = eventos();
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            eprintln!(
                "muda: mutex da fila de eventos envenenado (poisoning); recuperando conteudo e limpando marca"
            );
            let guard = poisoned.into_inner();
            mutex.clear_poison();
            guard
        }
    }
}

pub fn install_event_handler() {
    muda::MenuEvent::set_event_handler(Some(Arc::new(|event| {
        // `try_lock` no callback (#64): nunca bloqueia a thread do menu. Se a
        // fila estiver em uso, o evento é descartado com métrica e log; o
        // `update` seguinte drena o que já está na fila.
        match eventos().try_lock() {
            Ok(mut fila) => {
                try_push(&mut fila, event);
            }
            Err(std::sync::TryLockError::Poisoned(poisoned)) => {
                eprintln!(
                    "muda: mutex da fila envenenado no callback; recuperando conteudo e limpando marca"
                );
                let mut fila = poisoned.into_inner();
                eventos().clear_poison();
                try_push(&mut fila, event);
            }
            Err(std::sync::TryLockError::WouldBlock) => {
                DESCARTADOS.fetch_add(1, Ordering::Relaxed);
                eprintln!("muda: fila ocupada; descartando evento {:?}", event.id());
            }
        }
    })));
}

pub fn drain_events() -> Vec<MenuEvent> {
    let mut fila = travar_fila();
    std::mem::take(&mut *fila)
}

/// Remove o handler global do `muda` no shutdown/drop (issue #64).
///
/// `set_event_handler(None)` restaura o canal padrão do `muda` e evita
/// chamadas a um handler órfão após o app sair. Idempotente.
pub fn shutdown() {
    muda::MenuEvent::set_event_handler(None);
    // Não propaga poisoning no shutdown: apenas tenta esvaziar a fila.
    if let Ok(mut fila) = eventos().lock() {
        fila.clear();
    }
}

pub fn ctrl(key: Code) -> Accelerator {
    Accelerator::new(Modifiers::CONTROL, key)
}

pub fn ctrl_shift(key: Code) -> Accelerator {
    Accelerator::new(Modifiers::CONTROL | Modifiers::SHIFT, key)
}

pub fn build_menu() -> Menu {
    let menu = Menu::new();

    // #137: montar o menu registrava cada falha em silêncio (`let _ =`).
    // Agora toda falha de `append` vira diagnóstico no log.
    macro_rules! append {
        ($menu:expr, $item:expr) => {
            if let Err(erro) = $menu.append(&$item) {
                eprintln!("Bíblia Sagrada: falha ao montar o menu nativo: {erro}");
            }
        };
    }

    // ---- Arquivo ----
    let arquivo = Submenu::new("Arquivo", true);
    append!(
        arquivo,
        MenuItem::with_id(
            "nova_anotacao",
            "Nova anotação",
            true,
            Some(ctrl(Code::KeyN)),
        )
    );
    append!(arquivo, PredefinedMenuItem::separator());
    append!(
        arquivo,
        MenuItem::with_id(
            "imprimir",
            "Imprimir capítulo",
            true,
            Some(ctrl(Code::KeyP)),
        )
    );
    append!(
        arquivo,
        MenuItem::with_id("compartilhar", "Compartilhar versículo", true, None,)
    );
    append!(arquivo, PredefinedMenuItem::separator());
    append!(
        arquivo,
        MenuItem::with_id("exportar", "Exportar…", true, None)
    );
    append!(
        arquivo,
        MenuItem::with_id("importar", "Importar…", true, None)
    );
    append!(arquivo, PredefinedMenuItem::separator());
    append!(
        arquivo,
        MenuItem::with_id("sair", "Sair", true, Some(ctrl(Code::KeyQ)),)
    );
    append!(menu, arquivo);

    // ---- Editar ----
    let editar = Submenu::new("Editar", true);
    append!(
        editar,
        MenuItem::with_id("copiar", "Copiar versículo", true, Some(ctrl(Code::KeyC)),)
    );
    append!(menu, editar);

    // ---- Visualizar ----
    let visualizar = Submenu::new("Visualizar", true);
    append!(
        visualizar,
        MenuItem::with_id("tema", "Alternar tema", true, Some(ctrl_shift(Code::KeyT)),)
    );
    append!(
        visualizar,
        MenuItem::with_id(
            "fonte_mais",
            "Aumentar fonte",
            true,
            Some(ctrl(Code::Equal)),
        )
    );
    append!(
        visualizar,
        MenuItem::with_id(
            "fonte_menos",
            "Diminuir fonte",
            true,
            Some(ctrl(Code::Minus)),
        )
    );
    append!(
        visualizar,
        MenuItem::with_id(
            "fonte_padrao",
            "Fonte padrão",
            true,
            Some(ctrl(Code::Digit0)),
        )
    );
    append!(visualizar, PredefinedMenuItem::separator());
    append!(
        visualizar,
        MenuItem::with_id(
            "tela_cheia",
            "Tela cheia",
            true,
            Some(Accelerator::new(Modifiers::empty(), Code::F11)),
        )
    );
    append!(
        visualizar,
        MenuItem::with_id("modo_foco", "Modo foco", true, None)
    );
    append!(
        visualizar,
        MenuItem::with_id("sidebar", "Recolher/mostrar barra lateral", true, None,)
    );
    append!(menu, visualizar);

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
        append!(navegacao, MenuItem::with_id(id, rotulo, true, None));
    }
    append!(navegacao, PredefinedMenuItem::separator());
    append!(
        navegacao,
        MenuItem::with_id(
            "referencia",
            "Ir para referência…",
            true,
            Some(ctrl(Code::KeyG)),
        )
    );
    append!(
        navegacao,
        MenuItem::with_id("versiculo_dia", "Versículo do dia", true, None,)
    );
    // Navegação geral
    append!(navegacao, PredefinedMenuItem::separator());
    append!(
        navegacao,
        MenuItem::with_id("nav_busca", "Buscar…", true, Some(ctrl(Code::KeyF)),)
    );
    append!(
        navegacao,
        MenuItem::with_id(
            "nav_anotacao",
            "Nova anotação (nav)",
            true,
            Some(ctrl_shift(Code::KeyA)),
        )
    );
    append!(menu, navegacao);

    // ---- Ajuda ----
    let ajuda = Submenu::new("Ajuda", true);
    append!(ajuda, MenuItem::with_id("atalhos", "Atalhos", true, None));
    append!(ajuda, MenuItem::with_id("sobre", "Sobre", true, None));
    append!(menu, ajuda);

    menu
}

pub struct NativeMenu {
    // Lido só nos targets windows/macOS (init_for_hwnd/init_for_nsapp);
    // no Linux o fallback egui nunca toca o menu nativo (#131).
    #[allow(dead_code)]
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

/// Garante `set_event_handler(None)` ao descartar o menu (issue #64).
impl Drop for NativeMenu {
    fn drop(&mut self) {
        shutdown();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// #64: limite da fila, métrica de descarte, poisoning e drenagem.
    #[test]
    fn fila_limite_descarte_poisoning_e_drenagem() {
        drain_events(); // estado limpo
        zerar_descartados();

        {
            let mut fila = travar_fila();
            for i in 0..(MAX_FILA_MENU + 2) {
                try_push(
                    &mut fila,
                    MenuEvent {
                        id: muda::MenuId::new(format!("t{i}")),
                    },
                );
            }
            assert_eq!(fila.len(), MAX_FILA_MENU);
        }
        assert_eq!(descartados(), 2);
        assert_eq!(drain_events().len(), MAX_FILA_MENU);

        // Poisoning: recupera o conteúdo e limpa a marca.
        let mutex = eventos();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = mutex.lock().unwrap();
            panic!("envenena de propósito");
        }));
        assert!(travar_fila().is_empty());
    }
}
