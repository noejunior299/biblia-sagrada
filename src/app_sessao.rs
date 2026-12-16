//! Sessão persistida entre execuções (#55; extraído do `app.rs` no #150).

use std::path::PathBuf;

use crate::app::Pagina;

/// Estado de sessão persistido entre execuções (#55).
///
/// Salvo em `eframe::App::save` (via `eframe::Storage`) e, para funcionar sem a
/// feature `persistence` do eframe, também em um JSON próprio. Lido no startup.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessaoSalva {
    #[serde(default)]
    pub pagina: Pagina,
    #[serde(default)]
    pub versiculo_sel: Option<i32>,
    /// Rolagem `[x, y]` da área central (#18/#55).
    #[serde(default)]
    pub rolagem: [f32; 2],
    /// Barra lateral recolhida (#42/#55).
    #[serde(default)]
    pub sidebar_recolhida: bool,
}

impl Default for SessaoSalva {
    fn default() -> Self {
        Self {
            pagina: Pagina::Inicio,
            versiculo_sel: None,
            rolagem: [0.0, 0.0],
            sidebar_recolhida: false,
        }
    }
}

/// Chave de `eframe::Storage` para a sessão (#55).
pub const SESSAO_KEY: &str = "biblia-sagrada.sessao";

/// Caminho do JSON próprio de sessão (fallback sem feature `persistence`).
pub(crate) fn caminho_sessao() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("biblia-sagrada").join("sessao-55.json"))
}

/// `eframe::Storage` em arquivo JSON, usado no `on_exit` quando o eframe não
/// provê armazenamento (feature `persistence` desligada).
pub(crate) struct ArquivoStorage {
    caminho: Option<PathBuf>,
    dados: std::collections::BTreeMap<String, String>,
}

impl ArquivoStorage {
    pub(crate) fn carregar(caminho: Option<PathBuf>) -> Self {
        let dados = caminho
            .as_ref()
            .and_then(|c| std::fs::read_to_string(c).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self { caminho, dados }
    }
}

impl eframe::Storage for ArquivoStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.dados.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.dados.insert(key.to_owned(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.dados.remove(key);
    }
    fn flush(&mut self) {
        if let Some(caminho) = &self.caminho {
            if let Some(pai) = caminho.parent() {
                let _ = std::fs::create_dir_all(pai);
            }
            if let Ok(json) = serde_json::to_string_pretty(&self.dados) {
                let _ = std::fs::write(caminho, json);
            }
        }
    }
}

/// Lê a sessão salva (chave `SESSAO_KEY`) de qualquer `eframe::Storage`.
fn ler_sessao(storage: &dyn eframe::Storage) -> Option<SessaoSalva> {
    storage
        .get_string(SESSAO_KEY)
        .and_then(|s| serde_json::from_str(&s).ok())
}

/// Sessão a restaurar no startup (#55): eframe storage (feature `persistence`)
/// ou, como fallback, o JSON próprio gravado em `on_exit`.
pub(crate) fn sessao_restaurada(cc: &eframe::CreationContext<'_>) -> Option<SessaoSalva> {
    cc.storage
        .and_then(ler_sessao)
        .or_else(|| ler_sessao(&ArquivoStorage::carregar(caminho_sessao())))
}
