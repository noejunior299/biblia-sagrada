//! Estado global e comportamentos do aplicativo.

use crate::app_sessao::{
    caminho_sessao, sessao_restaurada, ArquivoStorage, SessaoSalva, SESSAO_KEY,
};
use crate::data::models::{
    BibliaError, Configuracoes, EscopoBusca, EstadoImportacao, FamiliaFonte, Paginacao,
    ResultadoBusca, TamanhoFonte, Tema, LIMITE_BUSCA_MAXIMO,
};
use crate::data::service::SqliteBibliaService;
use crate::i18n::pt;
use crate::{theme, ui, util};
use eframe::egui;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Converte o estado da importação no par `(atual, total)` usado pelo overlay.
fn progresso_de(estado: &EstadoImportacao) -> Option<(usize, usize)> {
    match estado {
        EstadoImportacao::EmAndamento { atual, total } => Some((*atual, *total)),
        EstadoImportacao::Concluido => None,
    }
}

/// Caminho usado para avisar o usuário onde o banco deveria estar.
fn caminho_banco() -> String {
    match dirs::data_local_dir() {
        Some(dir) => dir
            .join("biblia-sagrada")
            .join("biblia.db")
            .display()
            .to_string(),
        None => "<diretório local de dados indisponível>".to_owned(),
    }
}

/// Pasta inicial dos diálogos de arquivo (#147): Documentos (ou o home).
fn pasta_padrao_dialogos() -> Option<PathBuf> {
    dirs::document_dir().or_else(dirs::home_dir)
}

/// Nome padrão datado para exportações (#147) — o usuário vê (e pode trocar)
/// antes de salvar, então nada é sobrescrito às cegas.
fn nome_exportacao_padrao(extensao: &str) -> String {
    format!(
        "biblia-sagrada-export-{}.{}",
        chrono::Local::now().format("%Y-%m-%d"),
        extensao
    )
}

/// Diálogo "salvar" de exportação (#147): `None` = usuário cancelou.
pub(crate) fn dialogo_salvar_exportacao(extensao: &str, rotulo_filtro: &str) -> Option<PathBuf> {
    let mut dialogo = rfd::FileDialog::new()
        .set_title("Exportar dados da Bíblia Sagrada")
        .add_filter(rotulo_filtro, &[extensao])
        .set_file_name(nome_exportacao_padrao(extensao));
    if let Some(pasta) = pasta_padrao_dialogos() {
        dialogo = dialogo.set_directory(pasta);
    }
    dialogo.save_file()
}

/// Diálogo "abrir" de importação (#147): `None` = usuário cancelou.
fn dialogo_abrir_importacao() -> Option<PathBuf> {
    let mut dialogo = rfd::FileDialog::new()
        .set_title("Importar dados da Bíblia Sagrada")
        .add_filter("Exportação da Bíblia Sagrada (JSON)", &["json"]);
    if let Some(pasta) = pasta_padrao_dialogos() {
        dialogo = dialogo.set_directory(pasta);
    }
    dialogo.pick_file()
}

/// Diálogo "abrir" de pacote de tradução (#191): `None` = cancelado.
pub(crate) fn dialogo_abrir_pacote_traducao() -> Option<PathBuf> {
    let mut dialogo = rfd::FileDialog::new()
        .set_title("Importar pacote de tradução")
        .add_filter("Pacote de tradução (JSON)", &["json"]);
    if let Some(pasta) = pasta_padrao_dialogos() {
        dialogo = dialogo.set_directory(pasta);
    }
    dialogo.pick_file()
}

/// Texto falado do capítulo (#154): título + versículos numerados (função pura).
pub(crate) fn texto_para_leitura(
    nome_livro: &str,
    capitulo: i32,
    versiculos: &[crate::data::models::Versiculo],
) -> String {
    let mut texto = format!("{nome_livro}, capítulo {capitulo}. ");
    for versiculo in versiculos {
        texto.push_str(&format!(
            "Versículo {}: {}. ",
            versiculo.numero, versiculo.texto
        ));
    }
    texto
}

/// Inicia a ferramenta de fala do sistema com `texto` via stdin/argumento (#154).
///
/// Linux: `espeak-ng`/`espeak` (primeira que existir). macOS: `say`.
/// Windows: SAPI via PowerShell. Sem nenhuma, devolve o erro do spawn para a
/// UI avisar — nunca trava nem derruba o app.
fn iniciar_fala(texto: &str) -> std::io::Result<std::process::Child> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    #[cfg(target_os = "macos")]
    {
        return Command::new("say").arg(texto).stdin(Stdio::null()).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let mut filho = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "$t=[Console]::In.ReadToEnd(); Add-Type -AssemblyName System.Speech; \
                 (New-Object System.Speech.Synthesis.SpeechSynthesizer).Speak($t)",
            ])
            .stdin(Stdio::piped())
            .spawn()?;
        if let Some(mut entrada) = filho.stdin.take() {
            if let Err(erro) = entrada.write_all(texto.as_bytes()) {
                let _ = filho.kill();
                return Err(erro);
            }
        }
        return Ok(filho);
    }
    #[allow(unreachable_code)]
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let mut ultimo_erro: Option<std::io::Error> = None;
        for programa in ["espeak-ng", "espeak"] {
            match Command::new(programa)
                .arg("--stdin")
                .stdin(Stdio::piped())
                .spawn()
            {
                Ok(mut filho) => {
                    if let Some(mut entrada) = filho.stdin.take() {
                        if let Err(erro) = entrada.write_all(texto.as_bytes()) {
                            ultimo_erro = Some(erro);
                            let _ = filho.kill();
                            continue;
                        }
                    }
                    return Ok(filho);
                }
                Err(erro) => ultimo_erro = Some(erro),
            }
        }
        Err(ultimo_erro.unwrap_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "nenhuma ferramenta de fala encontrada (instale espeak-ng)",
            )
        }))
    }
}

/// Mensagem acionável para o overlay de falha de abertura do banco (#19).
fn mensagem_erro_banco(erro: &BibliaError) -> String {
    format!(
        "Não foi possível abrir o banco de dados em {}.\n\n\
         Causa provável: {}\n\n\
         Verifique se o diretório existe e se você tem permissão de leitura e escrita. \
         Se o arquivo estiver corrompido, faça backup e remova-o para que um novo seja criado.\n\n\
         O aplicativo continuará em modo temporário (memória): favoritos e anotações \
         não serão salvos nesta sessão.",
        caminho_banco(),
        erro
    )
}

/// Detecta `prefers-reduced-motion` do SO sem dependências extras (#97).
///
/// Em Linux consulta `enable-animations` do GNOME; no macOS, a chave de
/// animações do sistema. Falha/ausência = movimento permitido.
fn detectar_reduce_motion_sistema() -> bool {
    #[cfg(target_os = "linux")]
    {
        if let Ok(saida) = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output()
        {
            let valor = String::from_utf8_lossy(&saida.stdout).to_ascii_lowercase();
            if valor.contains("false") {
                return true;
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(saida) = std::process::Command::new("defaults")
            .args(["read", "-g", "NSAutomaticWindowAnimationsEnabled"])
            .output()
        {
            let valor = String::from_utf8_lossy(&saida.stdout).to_ascii_lowercase();
            if valor.trim() == "0" {
                return true;
            }
        }
    }

    false
}

/// Detecta `prefers-color-scheme` sem dependências extras (#20).
///
/// Falhas (comando ausente, chave inexistente, ambiente headless) são tratadas
/// silenciosamente como tema claro — o padrão do aplicativo.
fn detectar_tema_sistema() -> Tema {
    #[cfg(target_os = "linux")]
    {
        if let Ok(saida) = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "color-scheme"])
            .output()
        {
            let valor = String::from_utf8_lossy(&saida.stdout).to_ascii_lowercase();
            if valor.contains("dark") {
                return Tema::Escuro;
            }
            if valor.contains("light") || valor.contains("default") {
                return Tema::Claro;
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(saida) = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
        {
            let valor = String::from_utf8_lossy(&saida.stdout).to_ascii_lowercase();
            if valor.contains("dark") {
                return Tema::Escuro;
            }
            // No macOS, a ausência da chave AppleInterfaceStyle significa claro.
            return Tema::Claro;
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(saida) = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .output()
        {
            let valor = String::from_utf8_lossy(&saida.stdout);
            if valor.contains("0x0") {
                return Tema::Escuro;
            }
            if valor.contains("0x1") {
                return Tema::Claro;
            }
        }
    }

    Tema::Claro
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Pagina {
    #[default]
    Inicio,
    Biblia,
    Busca,
    Favoritos,
    Anotacoes,
    Configuracoes,
    /// Histórico de capítulos e versículos visitados (#30).
    Historico,
    /// Página limpa do versículo do dia, pronta para ler capítulo e compartilhar.
    VersiculoDia,
    /// Planos de leitura com progresso (#59).
    Planos,
}

impl Pagina {
    fn from_env(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "inicio" | "início" | "home" => Some(Self::Inicio),
            "biblia" | "bíblia" | "leitura" | "bible" => Some(Self::Biblia),
            "busca" | "buscar" | "search" => Some(Self::Busca),
            "favoritos" | "favorites" => Some(Self::Favoritos),
            "anotacoes" | "anotações" | "notes" => Some(Self::Anotacoes),
            "configuracoes" | "configurações" | "settings" => Some(Self::Configuracoes),
            "historico" | "histórico" | "history" => Some(Self::Historico),
            "versiculo_dia" | "versículo-do-dia" | "versiculo-do-dia" => Some(Self::VersiculoDia),
            "planos" | "planos-de-leitura" | "plans" => Some(Self::Planos),
            _ => None,
        }
    }
}

/// Duração do destaque ao centralizar um versículo (#175).
pub const DESTAQUE_VERSICULO_DURACAO: Duration = Duration::from_secs(3);

/// `true` enquanto o destaque temporário (#175) deve ser desenhado.
pub fn destaque_ainda_ativo(desde: Instant, agora: Instant) -> bool {
    agora.duration_since(desde) < DESTAQUE_VERSICULO_DURACAO
}

/// Versículo alvo das setas ↑/↓ (#182).
///
/// Para frente: sem seleção → primeiro; com seleção → seguinte (para no
/// último). Para trás: sem seleção → último; com seleção → anterior (para
/// no primeiro). Seleção fora da lista cai para primeiro/último.
pub fn proximo_versiculo_selecionado(
    atual: Option<i32>,
    numeros: &[i32],
    para_frente: bool,
) -> Option<i32> {
    let primeiro = *numeros.first()?;
    let ultimo = *numeros.last()?;
    match atual {
        None => Some(if para_frente { primeiro } else { ultimo }),
        Some(n) => match numeros.iter().position(|x| *x == n) {
            Some(i) if para_frente => Some(numeros[(i + 1).min(numeros.len() - 1)]),
            Some(i) => Some(numeros[i.saturating_sub(1)]),
            None => Some(if para_frente { primeiro } else { ultimo }),
        },
    }
}

/// Raio da janela de renderização do capítulo (#176): ±40 versículos.
pub const JANELA_VERSICULOS_RAIO: usize = 40;

/// Ajusta o início da janela renderizada (#176) para conter a seleção.
pub fn janela_ajustada(inicio: usize, selecionado: Option<usize>, total: usize) -> usize {
    if total == 0 {
        return 0;
    }
    let max_inicio = total - 1;
    let mut ini = inicio.min(max_inicio);
    if let Some(sel) = selecionado {
        let diametro = 2 * JANELA_VERSICULOS_RAIO + 1;
        if sel < ini {
            ini = sel;
        } else if sel >= ini + diametro {
            ini = sel.saturating_sub(JANELA_VERSICULOS_RAIO);
        }
    }
    ini.min(max_inicio)
}

#[derive(Debug, Clone)]
pub struct EditorAnotacao {
    pub versiculo_id: i64,
    pub id: Option<i64>,
    pub titulo: String,
    pub conteudo: String,
}

/// Cache do versículo do dia (#127): `(versão dos dados, dia ISO, valor)`.
type CacheVersiculoDia = Option<(
    u64,
    String,
    Option<(crate::data::models::Versiculo, String)>,
)>;

pub struct BibliaApp {
    pub db: SqliteBibliaService,
    pub pagina: Pagina,
    pub tema: Tema,
    pub tamanho_fonte: TamanhoFonte,
    pub familia_fonte: FamiliaFonte,
    pub mostrar_numeros: bool,
    pub livros: Vec<crate::data::models::Livro>,
    pub livro_idx: usize,
    pub capitulo: i32,
    pub versiculo_sel: Option<i32>,
    pub versiculos: Vec<crate::data::models::Versiculo>,
    /// Capítulo aberto marcado como lido (#90); sincroniza com os planos.
    pub capitulo_lido: bool,
    pub favoritos_ids: std::collections::HashSet<i64>,
    /// Marcadores por trecho do capítulo atual (#108).
    pub marcadores_trecho: Vec<crate::data::models::MarcadorTrecho>,
    pub busca_termo: String,
    pub busca_resultados: Vec<ResultadoBusca>,
    pub busca_livro: Option<i64>,
    pub busca_testamento: Option<crate::data::models::Testamento>,
    /// Modo de combinação dos termos (#96): todas, frase ou próximas.
    pub busca_modo: crate::data::models::ModoBusca,
    /// Janela (tokens) para `PalavrasProximas` (#96).
    pub busca_distancia: u32,
    /// Tecla do próximo capítulo (#97), remapeável e persistida.
    pub atalho_proximo_capitulo: egui::Key,
    /// Tecla do capítulo anterior (#97).
    pub atalho_capitulo_anterior: egui::Key,
    pub busca_executada: bool,
    /// Página atual 1-based (#60 paginação).
    pub busca_pagina: u32,
    /// Itens por página (#60; `LIMITE_BUSCA_PADRAO`, configurável, 0=sem limite).
    pub busca_limite: u32,
    /// Total de resultados sem aplicar paginação (#60).
    pub busca_total: i64,
    /// Total de páginas (#60).
    pub busca_total_paginas: u32,
    /// Escopo opcional incluindo `anotacoes`/`favoritos` (#60).
    pub busca_escopo: EscopoBusca,
    pub busca_pendente: Option<Instant>,
    pub favoritos: Vec<crate::data::models::Favorito>,
    pub favoritos_termo: String,
    pub anotacoes: Vec<crate::data::models::Anotacao>,
    pub anotacoes_termo: String,
    pub editor: Option<EditorAnotacao>,
    pub seletor_livros: bool,
    pub status: Option<(String, Instant)>,
    pub sobre: bool,
    pub atalhos: bool,
    pub erro_inicial: Option<String>,
    /// Menu nativo da plataforma (#38); `active` indica ocultar o menu egui.
    native_menu: crate::native_menu::NativeMenu,
    native_menu_iniciado: bool,
    /// `prefers-reduced-motion` (WCAG 2.3.3/2.2.2): desliga animações (#61).
    pub reduce_motion: bool,
    /// Escala global da interface (zoom egui); ≥200% suportado (#61).
    pub escala_global: f32,
    /// Rola até o versículo selecionado só uma vez após navegar; depois rolagem livre.
    pub scroll_pendente: bool,
    /// Destaque temporário do versículo centralizado (#175): `(número, desde)`.
    pub destaque_versiculo: Option<(i32, Instant)>,
    /// Última página anunciada ao leitor de tela (#190); só anuncia na transição.
    pub ultimo_anuncio_pagina: Option<Pagina>,
    /// Último capítulo anunciado (#190): `(livro_id, capítulo)`.
    pub ultimo_anuncio_capitulo: Option<(i64, i32)>,
    /// `Ctrl+K` pede ao campo de busca que assuma o foco (#21).
    pub foco_busca: bool,
    /// Barra lateral recolhida pelo usuário (#42).
    pub sidebar_recolhida: bool,
    /// Modal "Ir para referência" (#44).
    pub dialogo_referencia: bool,
    pub referencia_termo: String,
    /// Referências cruzadas (#57) do versículo aberto no painel por versículo.
    pub referencias_cruzadas: Vec<crate::data::models::ReferenciaCruzada>,
    /// `versiculo_id` com o painel de referências cruzadas aberto; `None` = fechado.
    pub referencias_cruzadas_versiculo: Option<i64>,
    /// Leitura sem barra lateral nem ações (#42).
    pub modo_foco: bool,
    /// Estado de UI que antes vivia em `thread_local!` (#55).
    pub ui: crate::ui::EstadoUi,
    /// Rolagem atual `[x, y]` da área central (#18/#55).
    pub rolagem: egui::Vec2,
    /// Rolagem a reaplicar no próximo frame (restauração de sessão #55).
    rolagem_pendente: Option<egui::Vec2>,
    /// `(livros importados, total de livros)` enquanto a primeira importação
    /// do KJA acontece em segundo plano (#41). `None` = banco pronto.
    pub progresso_importacao: Option<(usize, usize)>,
    /// Ações que dependem de versículos e só rodam depois da importação (#41).
    pos_importacao_backup: bool,
    pos_importacao_notificar: bool,
    /// Resultado efetivo da detecção do tema do SO quando `tema == Sistema`.
    tema_sistema_efetivo: Tema,
    ultima_verificacao_tema: Option<Instant>,
    /// #63: arquivos temporários de PDF de impressão criados nesta sessão,
    /// removidos no shutdown (`on_exit`) para não deixar lixo em `temp_dir`.
    temp_pdfs: Vec<PathBuf>,
    /// #63: id da `ScrollArea` usada no frame anterior, para remover seu estado
    /// de `egui::Memory` quando a rolagem troca (ex.: capítulo da Bíblia).
    ultimo_id_scroll: Option<egui::Id>,
    /// Cache de leituras das telas (#127): versão dos dados + valores por tela.
    cache_versao: u64,
    cache_telas: std::collections::HashMap<&'static str, (u64, Box<dyn std::any::Any + Send>)>,
    /// Versículo do dia cacheado `(versão, dia ISO, valor)` (#127).
    cache_versiculo_dia: CacheVersiculoDia,
    /// Arquivo aguardando confirmação de importação (#121).
    pub importacao_pendente: Option<PathBuf>,
    /// Diálogo "fechar com rascunho não salvo" aberto (#141).
    pub confirmar_fecho: bool,
    /// Usuário já confirmou o descarte do rascunho ao fechar (#141).
    pub fecho_confirmado: bool,
    /// Cores dos favoritos por versículo (#148): lookup O(1) no leitor, sem
    /// varrer a lista de favoritos a cada versículo/frame.
    pub cores_favoritos: std::collections::HashMap<i64, egui::Color32>,
    /// Título atual da janela (#151) — último enviado ao viewport.
    titulo_janela: String,
    /// Última checagem agendada de notificações (#153).
    ultima_checagem_notificacoes: Instant,
    /// Último dia (ISO) em que cada aviso agendado já disparou (#153).
    notificado_versiculo_dia: Option<String>,
    notificado_plano_dia: Option<String>,
    /// Segundos de Bíblia acumulados ainda não gravados (#155).
    tempo_leitura_pendente: u64,
    /// Último tick do relógio de leitura (#155).
    ultimo_tick_leitura: Instant,
    /// Processo de TTS em execução (#154); `None` = nada falando.
    fala_processo: Option<std::process::Child>,
    ctx: egui::Context,
}

impl BibliaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Result<Self, BibliaError> {
        theme::install_fonts(&cc.egui_ctx);

        // #19/#41: abrir o banco nunca deve impedir a criação da janela.
        // `abrir_com_progresso` cria o esquema sem importar os 31.102 versículos;
        // a importação acontece um livro por frame em `update`.
        let (db, estado_importacao, erro_inicial) = match SqliteBibliaService::abrir_com_progresso()
        {
            Ok((db, estado)) => (db, estado, None),
            Err(erro) => {
                let mensagem = mensagem_erro_banco(&erro);
                match SqliteBibliaService::open_in_memory() {
                    Ok(db) => (db, EstadoImportacao::Concluido, Some(mensagem)),
                    Err(segundo_erro) => {
                        return Err(BibliaError::Outro(format!(
                                "{mensagem}\n\nTambém não foi possível iniciar o banco temporário: {segundo_erro}"
                            )));
                    }
                }
            }
        };

        // #53: não mascarar `configuracoes`/`livros`/`historico`. Falhas viram
        // `erro_inicial` visível + status; nunca lista vazia como se não houvesse
        // dados. O app ainda abre para permitir recuperação (#19/#41).
        let mut erro_inicial_dados: Option<String> = None;
        let cfg: Configuracoes = match db.configuracoes() {
            Ok(cfg) => cfg,
            Err(erro) => {
                erro_inicial_dados = Some(format!("falha ao ler configurações: {erro}"));
                Configuracoes::default()
            }
        };
        let progresso_importacao = progresso_de(&estado_importacao);
        let importacao_pendente = progresso_importacao.is_some();
        let livros = match db.livros() {
            Ok(livros) => livros,
            Err(erro) => {
                erro_inicial_dados = Some(format!("falha ao ler livros: {erro}"));
                Vec::new()
            }
        };
        let historico = match db.historico() {
            Ok(historico) => historico,
            Err(erro) => {
                erro_inicial_dados = Some(format!("falha ao ler histórico: {erro}"));
                Vec::new()
            }
        };
        // #138: config importada/corrompida com os dois atalhos iguais
        // deixaria o segundo inalcançável; normaliza para o padrão.
        let atalho_proximo =
            egui::Key::from_name(&cfg.atalho_proximo_capitulo).unwrap_or(egui::Key::ArrowRight);
        let mut atalho_anterior =
            egui::Key::from_name(&cfg.atalho_capitulo_anterior).unwrap_or(egui::Key::ArrowLeft);
        if atalho_anterior == atalho_proximo {
            atalho_anterior = if atalho_proximo == egui::Key::ArrowLeft {
                egui::Key::ArrowRight
            } else {
                egui::Key::ArrowLeft
            };
        }
        let tema_sistema_efetivo = detectar_tema_sistema();
        let status =
            if erro_inicial.is_none() && erro_inicial_dados.is_none() && !importacao_pendente {
                Some(("Banco pronto".to_owned(), Instant::now()))
            } else {
                None
            };

        let mut app = Self {
            db,
            pagina: Pagina::Inicio,
            tema: cfg.tema,
            tamanho_fonte: cfg.tamanho_fonte,
            familia_fonte: cfg.familia_fonte,
            mostrar_numeros: cfg.mostrar_numeros,
            livros,
            livro_idx: 0,
            capitulo: 1,
            versiculo_sel: None,
            versiculos: Vec::new(),
            capitulo_lido: false,
            favoritos_ids: std::collections::HashSet::new(),
            marcadores_trecho: Vec::new(),
            busca_termo: String::new(),
            busca_resultados: Vec::new(),
            busca_livro: None,
            busca_testamento: None,
            busca_modo: crate::data::models::ModoBusca::default(),
            busca_distancia: 5,
            atalho_proximo_capitulo: atalho_proximo,
            atalho_capitulo_anterior: atalho_anterior,
            busca_executada: false,
            busca_pendente: None,
            busca_pagina: 1,
            busca_limite: cfg.busca_limite,
            busca_escopo: crate::data::models::EscopoBusca::from_str(&cfg.busca_escopo),
            busca_total: 0,
            busca_total_paginas: 1,
            favoritos: Vec::new(),
            favoritos_termo: String::new(),
            anotacoes: Vec::new(),
            anotacoes_termo: String::new(),
            editor: None,
            seletor_livros: false,
            status,
            sobre: false,
            atalhos: false,
            erro_inicial: erro_inicial.or(erro_inicial_dados),
            native_menu: crate::native_menu::NativeMenu::new(),
            native_menu_iniciado: false,
            // #97: respeita a preferência do SO além da configuração.
            reduce_motion: cfg.reduce_motion || detectar_reduce_motion_sistema(),
            escala_global: cfg.escala_global.clamp(0.5, 3.0),
            scroll_pendente: false,
            destaque_versiculo: None,
            ultimo_anuncio_pagina: None,
            ultimo_anuncio_capitulo: None,
            foco_busca: false,
            // #55: lido no startup; o valor salvo é restaurado logo após
            // `carregar_capitulo()` na sessão persistida.
            sidebar_recolhida: false,
            dialogo_referencia: false,
            referencia_termo: String::new(),
            referencias_cruzadas: Vec::new(),
            referencias_cruzadas_versiculo: None,
            modo_foco: false,
            ui: crate::ui::EstadoUi::default(),
            rolagem: egui::Vec2::ZERO,
            rolagem_pendente: None,
            progresso_importacao,
            pos_importacao_backup: importacao_pendente && cfg.backup_automatico,
            pos_importacao_notificar: importacao_pendente && cfg.notificacao_versiculo_dia,
            tema_sistema_efetivo,
            ultima_verificacao_tema: Some(Instant::now()),
            temp_pdfs: Vec::new(),
            ultimo_id_scroll: None,
            cache_versao: 0,
            cache_telas: std::collections::HashMap::new(),
            cache_versiculo_dia: None,
            importacao_pendente: None,
            confirmar_fecho: false,
            fecho_confirmado: false,
            cores_favoritos: std::collections::HashMap::new(),
            titulo_janela: String::new(),
            ultima_checagem_notificacoes: Instant::now(),
            notificado_versiculo_dia: None,
            notificado_plano_dia: None,
            tempo_leitura_pendente: 0,
            ultimo_tick_leitura: Instant::now(),
            fala_processo: None,
            ctx: cc.egui_ctx.clone(),
        };

        // Sem importação pendente, restaura a última leitura normalmente.
        // Com importação, isso acontece em `finalizar_importacao()` (#41).
        if !importacao_pendente {
            if let Some(ultimo) = historico.first() {
                if let Some(idx) = app.livros.iter().position(|l| l.id == ultimo.livro_id) {
                    app.livro_idx = idx;
                    app.capitulo = ultimo.capitulo.max(1);
                }
            }
        }

        app.carregar_capitulo_avisando();
        app.recarregar_colecoes_avisando();

        // #55: restaura sessão persistida (página, versículo, rolagem,
        // barra lateral). `sidebar_recolhida` é lido aqui no startup.
        if let Some(sessao) = sessao_restaurada(cc) {
            app.aplicar_sessao(sessao);
        }
        theme::apply(
            &app.ctx,
            app.tema_efetivo(),
            app.tamanho_fonte,
            app.familia_fonte,
            app.reduce_motion,
        );

        // Backup automático e aviso do versículo do dia (#31/#32). Num banco
        // vazio ambos ficam adiados para o fim da importação (#41).
        if !importacao_pendente {
            if cfg.backup_automatico {
                app.fazer_backup();
            }
            if cfg.notificacao_versiculo_dia {
                app.notificar_versiculo_dia();
            }
            if cfg.notificacao_plano {
                app.notificar_plano_do_dia();
            }
        }

        // Modo de demonstração para capturas de tela: dados de exemplo e tela inicial escolhida.
        if std::env::var_os("BIBLIA_DEMO").is_some() {
            if let Ok(tema) = std::env::var("BIBLIA_DEMO_TEMA") {
                match tema.trim().to_ascii_lowercase().as_str() {
                    "claro" | "light" => app.set_tema(Tema::Claro),
                    "escuro" | "dark" => app.set_tema(Tema::Escuro),
                    "vidro" | "glass" => app.set_tema(Tema::Vidro),
                    _ => {}
                }
            }
            app.semear_demo();
            // Captura do modal Sobre (não é uma página navegável).
            if std::env::var_os("BIBLIA_DEMO_SOBRE").is_some() {
                app.sobre = true;
            }
            if let Ok(pagina) = std::env::var("BIBLIA_DEMO_PAGE") {
                if let Some(p) = Pagina::from_env(&pagina) {
                    app.pagina = p;
                }
            }
            if app.pagina == Pagina::Busca {
                app.busca_termo =
                    std::env::var("BIBLIA_DEMO_TERM").unwrap_or_else(|_| "Deus".to_owned());
                app.executar_busca();
            }
            // Abre uma referência específica (ex.: "Sl 117") para capturas.
            if let Ok(referencia) = std::env::var("BIBLIA_DEMO_REFERENCIA") {
                app.abrir_referencia(&referencia);
            }
            // Gera o card PNG para a captura, sem abrir visualizador.
            if std::env::var_os("BIBLIA_DEMO_CARD").is_some() {
                app.gerar_card_versiculo_dia();
            }
        }

        Ok(app)
    }

    /// Backup automático adiado ou imediato (#31).
    fn fazer_backup(&mut self) {
        match self.db.fazer_backup_automatico() {
            Ok(Some(caminho)) => {
                self.set_status(format!("Backup automático em {}", caminho.display()))
            }
            Ok(None) => {}
            Err(_) => self.set_erro("Não foi possível criar o backup automático."),
        }
    }

    /// Aviso in-app + notificação nativa do versículo do dia (#32).
    ///
    /// A notificação é best-effort: em ambiente headless ou sem permissão o
    /// erro é silenciado e o status in-app continua disponível.
    fn notificar_versiculo_dia(&mut self) {
        // `versiculo_dia` não é engolido (#53): erro vira aviso não-bloqueante.
        let versiculo_dia = match self.db.versiculo_dia() {
            Ok(Some(v)) => v,
            // Ok(None): não há versículo do dia — não é erro.
            Ok(None) => return,
            Err(erro) => {
                self.avisar_falha_dados("obter o versículo do dia", &erro);
                return;
            }
        };
        let (versiculo, nome) = versiculo_dia;
        // #153: no máximo um aviso do versículo do dia por data (startup +
        // checagens horárias não repetem).
        let hoje = chrono::Local::now().format("%Y-%m-%d").to_string();
        if self.notificado_versiculo_dia.as_deref() == Some(hoje.as_str()) {
            return;
        }
        self.notificado_versiculo_dia = Some(hoje);
        let referencia = util::referencia(&nome, versiculo.capitulo, versiculo.numero);
        let trecho = util::truncar(&versiculo.texto, 90);
        self.set_status(format!("Versículo do dia: {} — {}", referencia, trecho));
        let texto = format!("{referencia} — {trecho}");
        // Notificação nativa é best-effort, MAS o erro não é `let _ = Result`
        // (#53): sem mascarar, sinalizamos sem sobrescrever o aviso in-app.
        if let Err(erro) = notificar_sistema("Versículo do dia", &texto) {
            eprintln!("Bíblia Sagrada: notificação nativa falhou: {erro}");
        }
    }

    /// Botão "Testar notificação" das Configurações (#109).
    pub fn testar_notificacao(&mut self) {
        match notificar_sistema(
            "Bíblia Sagrada",
            "Notificação de teste: versículo do dia e plano de leitura funcionando.",
        ) {
            Ok(()) => self.set_status("Notificação de teste enviada."),
            Err(erro) => self.set_status(format!(
                "Não foi possível enviar a notificação de teste: {erro}"
            )),
        }
    }

    /// Executa UM passo da importação por frame, sem bloquear a janela (#41).
    fn avancar_importacao(&mut self, ctx: &egui::Context) {
        if self.progresso_importacao.is_none() {
            return;
        }
        match self.db.passo_importacao() {
            Ok(EstadoImportacao::EmAndamento { atual, total }) => {
                self.progresso_importacao = Some((atual, total));
            }
            Ok(EstadoImportacao::Concluido) => {
                self.progresso_importacao = None;
                self.finalizar_importacao();
            }
            Err(erro) => {
                self.progresso_importacao = None;
                self.pos_importacao_backup = false;
                self.pos_importacao_notificar = false;
                self.erro_inicial = Some(mensagem_erro_banco(&erro));
                self.set_erro("Não foi possível concluir a importação da Bíblia.");
            }
        }
        // A janela permanece responsiva enquanto os lotes são importados.
        ctx.request_repaint();
    }

    /// Carrega livros/capítulo e dispara as ações pendentes ao terminar (#41).
    fn finalizar_importacao(&mut self) {
        // #53: `livros`/`historico` não são `unwrap_or_default()`. Em falha,
        // preservamos cache e avisamos; não zeramos como se não houvesse dados.
        match self.db.livros() {
            Ok(livros) => self.livros = livros,
            Err(erro) => self.avisar_falha_dados("carregar os livros", &erro),
        }
        let historico = match self.db.historico() {
            Ok(historico) => historico,
            Err(erro) => {
                self.avisar_falha_dados("carregar o histórico", &erro);
                Vec::new()
            }
        };
        if let Some(ultimo) = historico.first() {
            if let Some(idx) = self.livros.iter().position(|l| l.id == ultimo.livro_id) {
                self.livro_idx = idx;
                self.capitulo = ultimo.capitulo.max(1);
            }
        }
        self.carregar_capitulo_avisando();
        self.recarregar_colecoes_avisando();
        self.set_status("Banco pronto");
        if self.pos_importacao_backup {
            self.fazer_backup();
        }
        if self.pos_importacao_notificar {
            self.notificar_versiculo_dia();
        }
        self.pos_importacao_backup = false;
        self.pos_importacao_notificar = false;
    }

    /// Overlay modal com a fração importada; a janela continua desenhando (#41).
    fn overlay_importacao(&self, ctx: &egui::Context) {
        let Some((atual, total)) = self.progresso_importacao else {
            return;
        };
        let total = total.max(1);
        let fracao = (atual.min(total) as f32 / total as f32).clamp(0.0, 1.0);
        egui::containers::Modal::new(egui::Id::unique("importacao-biblia")).show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.label(
                egui::RichText::new(format!(
                    "Preparando a Bíblia… {}/{}",
                    atual.min(total),
                    total
                ))
                .size(19.0)
                .strong(),
            );
            ui.add_space(12.0);
            ui.add(egui::ProgressBar::new(fracao).show_percentage());
        });
    }

    fn semear_demo(&mut self) {
        // Modo demonstração (BIBLIA_DEMO): nunca `let _ = Result` nem
        // `unwrap_or(0)` (#53); falhas são reportadas.
        let favoritos_vazios = match self.db.favoritos() {
            Ok(v) => v.is_empty(),
            Err(erro) => {
                self.avisar_falha_dados("ler favoritos", &erro);
                false
            }
        };
        if favoritos_vazios {
            match self.db.buscar("Deus", None, None, false) {
                Ok(resultados) => {
                    for r in resultados.iter().take(3) {
                        if let Err(erro) = self.db.toggle_favorito(r.versiculo_id) {
                            self.avisar_falha_dados("semear favorito", &erro);
                        }
                    }
                    if let Some(r) = resultados.first() {
                        if let Err(erro) = self.db.salvar_anotacao(
                            r.versiculo_id,
                            "Reflexão",
                            "A palavra de Deus é lâmpada para os meus pés e luz para o meu caminho.",
                        ) {
                            self.avisar_falha_dados("semear anotação", &erro);
                        }
                    }
                }
                Err(erro) => self.avisar_falha_dados("buscar versículos de exemplo", &erro),
            }
        }
        // Deixe o histórico de versículos visível nas capturas de tela.
        let historico_vazio = match self.db.historico_versiculos() {
            Ok(v) => v.is_empty(),
            Err(erro) => {
                self.avisar_falha_dados("ler histórico de versículos", &erro);
                false
            }
        };
        if historico_vazio {
            match self.db.buscar("Deus", None, None, false) {
                Ok(resultados) => {
                    for r in resultados.iter().take(3) {
                        if let Err(erro) = self.db.registrar_versiculo(r.versiculo_id) {
                            self.avisar_falha_dados("semear histórico", &erro);
                        }
                    }
                }
                Err(erro) => self.avisar_falha_dados("buscar versículos de exemplo", &erro),
            }
        }
        // #58/#59: demo com marcadores, tags e um plano em andamento para as
        // capturas de tela mostrarem a UI completa.
        match self.db.favoritos() {
            Ok(favoritos) => {
                for (i, f) in favoritos.iter().take(3).enumerate() {
                    let cor = ["ouro", "vinho", "oliva"][i % 3];
                    let tag = ["promessa", "oração", "fé"][i % 3];
                    if f.cor.is_none() {
                        if let Err(erro) = self.db.definir_cor_favorito(f.versiculo_id, Some(cor)) {
                            self.avisar_falha_dados("semear marcador", &erro);
                        }
                    }
                    if let Err(erro) = self.db.adicionar_tag_favorito(f.versiculo_id, tag) {
                        self.avisar_falha_dados("semear tag", &erro);
                    }
                }
            }
            Err(erro) => self.avisar_falha_dados("ler favoritos de exemplo", &erro),
        }
        match self.db.plano_por_slug("salmos-proverbios") {
            Ok(Some(plano)) => {
                if plano.inicio.is_none() {
                    if let Err(erro) = self.db.iniciar_plano(plano.id) {
                        self.avisar_falha_dados("semear plano", &erro);
                    }
                }
                match self.db.plano_hoje(plano.id) {
                    Ok(Some(dia)) => {
                        if let Some(item) = dia.itens.first() {
                            if let Err(erro) = self.db.marcar_concluido(
                                plano.id,
                                item.dia,
                                item.livro_id,
                                item.capitulo,
                                true,
                            ) {
                                self.avisar_falha_dados("semear progresso do plano", &erro);
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(erro) => self.avisar_falha_dados("ler o dia do plano", &erro),
                }
            }
            Ok(None) => {}
            Err(erro) => self.avisar_falha_dados("buscar plano de exemplo", &erro),
        }

        // #94: plano custom de exemplo para a captura do editor visual.
        let tem_custom = match self.db.planos() {
            Ok(v) => v.iter().any(|p| !p.embutido),
            Err(erro) => {
                self.avisar_falha_dados("ler planos de exemplo", &erro);
                false
            }
        };
        if !tem_custom {
            match self.db.criar_plano(
                "Meu plano de exemplo",
                Some("Plano custom para demonstração"),
            ) {
                Ok(id) => {
                    for (dia, livro_id, capitulo) in [(1, 1, 1), (2, 1, 2), (3, 19, 1)] {
                        if let Err(erro) = self.db.adicionar_plano_item(id, dia, livro_id, capitulo)
                        {
                            self.avisar_falha_dados("semear item do plano", &erro);
                        }
                    }
                    self.ui.plano_sel = Some(id);
                }
                Err(erro) => self.avisar_falha_dados("semear plano custom", &erro),
            }
        }

        // #103: tag de exemplo na primeira anotação.
        match self.db.anotacoes() {
            Ok(lista) => {
                if let Some(a) = lista.first() {
                    if let Err(erro) = self.db.adicionar_tag_anotacao(a.id, "fé") {
                        self.avisar_falha_dados("semear tag de anotação", &erro);
                    }
                }
            }
            Err(erro) => self.avisar_falha_dados("ler anotações de exemplo", &erro),
        }

        // #108: trecho de exemplo (Gênesis 1:1–3) para as capturas.
        match self.db.marcadores_trecho_todos() {
            Ok(v) => {
                if v.is_empty() {
                    if let Err(erro) = self.db.criar_marcador_trecho(
                        1,
                        1,
                        1,
                        3,
                        Some("ouro"),
                        "A criação de todas as coisas",
                    ) {
                        self.avisar_falha_dados("semear trecho de exemplo", &erro);
                    }
                }
            }
            Err(erro) => self.avisar_falha_dados("ler trechos de exemplo", &erro),
        }

        // #90: capítulo de exemplo marcado como lido (sincroniza com planos).
        if let Some(salmos) = self.livros.iter().find(|l| l.abreviacao == "Sl") {
            if let Err(erro) = self.db.marcar_capitulo_lido(salmos.id, 117, true) {
                self.avisar_falha_dados("semear capítulo lido", &erro);
            }
        }

        self.recarregar_colecoes_avisando();
    }

    /// Tema realmente aplicado: `Sistema` resolve para claro ou escuro (#20).
    /// A UI pode usar este método para escolher a paleta correta.
    pub fn tema_efetivo(&self) -> Tema {
        if self.tema == Tema::Sistema {
            self.tema_sistema_efetivo
        } else {
            self.tema
        }
    }

    /// Versículo selecionado, ou o primeiro do capítulo aberto (#40).
    pub fn versiculo_atual_id(&self) -> Option<i64> {
        self.versiculo_id_selecionado()
    }

    /// Navega para Busca e sinaliza ao campo para pedir foco (#21).
    pub fn abrir_busca(&mut self) {
        self.navegar(Pagina::Busca);
        self.foco_busca = true;
    }

    /// Abre a primeira referência encontrada e registra no histórico (#44).
    pub fn abrir_referencia(&mut self, termo: &str) -> bool {
        let termo = termo.trim();
        if termo.is_empty() {
            self.set_status("Digite uma referência, por exemplo “Gn 1,1” ou “Jo 3:16”.");
            return false;
        }
        match self.db.buscar_por_referencia(termo) {
            Ok(resultados) if !resultados.is_empty() => {
                let primeiro = &resultados[0];
                let referencia = util::referencia(
                    &primeiro.abreviacao,
                    primeiro.capitulo,
                    primeiro.versiculo_numero,
                );
                let id = primeiro.versiculo_id;
                self.dialogo_referencia = false;
                self.abrir_versiculo(id); // registra histórico uma única vez
                self.set_status(format!("Referência aberta: {referencia}"));
                true
            }
            Ok(_) => {
                self.set_status(format!(
                    "Nenhum versículo encontrado para “{termo}”. Tente “Gn 1,1” ou “Jo 3:16”."
                ));
                false
            }
            Err(_) => {
                self.set_erro("Não foi possível consultar referências. Tente novamente.");
                false
            }
        }
    }

    /// Recolhe ou mostra a barra lateral, persistindo a preferência (#42).
    pub fn toggle_sidebar(&mut self) {
        self.sidebar_recolhida = !self.sidebar_recolhida;
        let valor = if self.sidebar_recolhida {
            "true"
        } else {
            "false"
        };
        self.salvar_configuracao(crate::data::models::chaves_config::SIDEBAR_RECOLHIDA, valor);
        // `set_configuracao` tratado (#53)
    }

    /// Modo leitura: sem barra lateral nem barra de menus (#42).
    pub fn toggle_foco(&mut self) {
        self.modo_foco = !self.modo_foco;
    }

    /// Alterna tela cheia usando o estado informado pelo viewport (#42).
    pub fn toggle_fullscreen(&self, ctx: &egui::Context) {
        let atual = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!atual));
    }

    /// Alterna entre claro e escuro (respeitando o tema efetivo do SO) (#21).
    pub fn alternar_tema(&mut self) {
        let proximo = match self.tema_efetivo() {
            Tema::Claro => Tema::Escuro,
            Tema::Escuro => Tema::Claro,
            Tema::Sistema => Tema::Claro,
            Tema::AltoContraste => Tema::Claro,
            // #113: alternar a partir do Vidro volta ao claro.
            Tema::Vidro => Tema::Claro,
        };
        self.set_tema(proximo);
    }

    pub fn navegar(&mut self, pagina: Pagina) {
        // #190: anuncia a página ao leitor de tela só na transição (nunca a
        // cada frame nem em navegações repetidas para a mesma página).
        let mudou = self.pagina != pagina;
        self.pagina = pagina;
        if mudou && self.ultimo_anuncio_pagina != Some(pagina) {
            self.ultimo_anuncio_pagina = Some(pagina);
            let nome = crate::i18n::nome_pagina(pagina);
            crate::a11y::announce(&self.ctx, nome);
        }
        if pagina != Pagina::Busca {
            self.foco_busca = false;
        }
        match pagina {
            Pagina::Biblia => {
                if self.versiculos.is_empty() {
                    self.carregar_capitulo_avisando();
                }
            }
            Pagina::Favoritos | Pagina::Anotacoes => self.recarregar_colecoes_avisando(),
            Pagina::Busca if self.busca_termo.trim().len() >= 3 && !self.busca_executada => {
                self.executar_busca();
            }
            _ => {}
        }
    }

    fn livro_atual(&self) -> Option<&crate::data::models::Livro> {
        self.livros.get(self.livro_idx)
    }

    fn versiculo_id_selecionado(&self) -> Option<i64> {
        let numero = self
            .versiculo_sel
            .or_else(|| self.versiculos.first().map(|v| v.numero))?;
        self.versiculos
            .iter()
            .find(|v| v.numero == numero)
            .map(|v| v.id)
    }

    /// Carrega os versículos do capítulo atual e registra o histórico (#53).
    ///
    /// Erros **não** são mascarados: em vez de `unwrap_or_default()` (lista
    /// vazia como se não houvesse dados), devolvemos `Err(BibliaError)`. O
    /// cache `self.versiculos` anterior é **mantido** em caso de falha de
    /// leitura — nunca sobrescrevemos dados válidos por vazio. Falhas ao
    /// registrar o histórico (`registrar_historico`) também são propagadas,
    /// nunca `let _ = Result`.
    pub fn carregar_capitulo(&mut self) -> Result<(), BibliaError> {
        let Some(livro) = self.livro_atual().cloned() else {
            self.versiculos.clear();
            return Ok(());
        };
        if self.capitulo < 1 {
            self.capitulo = 1;
        }
        if self.capitulo > livro.capitulos_total {
            self.capitulo = livro.capitulos_total;
        }
        let versiculos = self.db.versiculos(livro.id, self.capitulo)?;
        self.versiculos = versiculos;
        if let Some(n) = self.versiculo_sel {
            if n as usize > self.versiculos.len() {
                self.versiculo_sel = None;
            }
        }
        // #125: o intervalo do marcador por trecho é do capítulo anterior;
        // clampar ao tamanho deste capítulo para "Salvar trecho" não falhar
        // com versículo além do fim.
        let maximo = self.versiculos.len().max(1) as i32;
        self.ui.trecho_inicio = self.ui.trecho_inicio.clamp(1, maximo);
        self.ui.trecho_fim = self.ui.trecho_fim.clamp(1, maximo);
        if self.ui.trecho_fim < self.ui.trecho_inicio {
            self.ui.trecho_fim = self.ui.trecho_inicio;
        }
        self.favoritos_ids = self.favoritos.iter().map(|f| f.versiculo_id).collect();
        self.capitulo_lido = self.db.capitulo_lido(livro.id, self.capitulo)?;
        self.marcadores_trecho = self
            .db
            .marcadores_trecho_capitulo(livro.id, self.capitulo)?;
        // Capítulo novo: fecha o painel de referências cruzadas (#57).
        self.referencias_cruzadas_versiculo = None;
        self.referencias_cruzadas.clear();
        // #154: trocar de capítulo interrompe a leitura em voz em andamento.
        self.parar_fala();
        // `registrar_historico` não é `let _ = Result` (#53): propagamos.
        self.db.registrar_historico(livro.id, self.capitulo)?;
        // #127: o histórico mudou; as telas leem do cache na próxima vez.
        self.invalidar_cache_dados();
        // #190/#175: capítulo novo anuncia "Livro C, N versículos" uma única
        // vez e limpa o destaque temporário do capítulo anterior.
        let chave = (livro.id, self.capitulo);
        if self.ultimo_anuncio_capitulo != Some(chave) {
            self.ultimo_anuncio_capitulo = Some(chave);
            self.destaque_versiculo = None;
            crate::a11y::announce(
                &self.ctx,
                &crate::i18n::anuncio_capitulo(&livro.nome, self.capitulo, self.versiculos.len()),
            );
        }
        Ok(())
    }

    /// Conveniência interna (#53): chama `carregar_capitulo` e converte `Err`
    /// em aviso não-bloqueante. Não usa `let _ = Result`.
    pub fn carregar_capitulo_avisando(&mut self) {
        if let Err(erro) = self.carregar_capitulo() {
            self.avisar_falha_dados("carregar o capítulo", &erro);
        }
    }

    /// Aviso não-bloqueante padronizado para falhas de dados (#53).
    ///
    /// Nunca silencia: o usuário vê o que falhou, o que foi preservado e uma
    /// ação sugerida. Não bloqueia a UI nem descarta dados já carregados.
    pub fn avisar_falha_dados(&mut self, contexto: &str, erro: &BibliaError) {
        self.set_status(format!(
            "Não foi possível {contexto}: {erro}. Dados anteriores foram mantidos; tente novamente."
        ));
    }

    /// `set_configuracao` tratado (#53): nunca `let _ = Result`.
    ///
    /// A mudança em memória já foi aplicada pelo chamador; aqui sinalizamos
    /// falha de persistência sem bloquear, sem mascarar. Ação sugerida:
    /// tentar novamente ou verificar permissões do banco.
    fn salvar_configuracao(&mut self, chave: &str, valor: &str) {
        match self.db.set_configuracao(chave, valor) {
            // #127: preferência salva muda o que as telas cacheadas leem.
            Ok(()) => self.invalidar_cache_dados(),
            Err(erro) => self.avisar_falha_dados(&format!("salvar a preferência `{chave}`"), &erro),
        }
    }

    pub fn ir_para(&mut self, livro_id: i64, capitulo: i32, versiculo: Option<i32>) {
        if let Some(idx) = self.livros.iter().position(|l| l.id == livro_id) {
            self.livro_idx = idx;
        }
        self.capitulo = capitulo.max(1);
        self.versiculo_sel = versiculo;
        self.scroll_pendente = versiculo.is_some();
        self.destaque_versiculo = None; // #175: trocar de capítulo limpa o destaque
        self.seletor_livros = false;
        // Navegação fecha o painel de referências cruzadas (#57).
        self.referencias_cruzadas_versiculo = None;
        self.referencias_cruzadas.clear();
        self.carregar_capitulo_avisando();
        // #34: o registro do versículo acontece apenas em `abrir_versiculo`.
        self.navegar(Pagina::Biblia);
    }

    /// Rola até o versículo selecionado e o destaca por alguns segundos (#175).
    pub fn centralizar_versiculo_selecionado(&mut self) {
        if let Some(numero) = self.versiculo_sel {
            self.destaque_versiculo = Some((numero, Instant::now()));
            self.scroll_pendente = true;
        }
    }

    /// Texto completo do capítulo atual (clipboard/TXT, #181).
    pub fn texto_capitulo_atual(&self) -> String {
        let nome = self
            .livro_atual()
            .map(|l| l.nome.clone())
            .unwrap_or_else(|| "Bíblia".to_string());
        let mut texto = format!("{} {}\n", nome, self.capitulo);
        for v in &self.versiculos {
            texto.push_str(&format!("{} {}\n", v.numero, v.texto));
        }
        texto
    }

    /// Salva o capítulo atual em PDF (#181), reutilizando o export do serviço.
    pub fn exportar_capitulo_pdf_atual(
        &self,
        caminho: &std::path::Path,
    ) -> Result<(), BibliaError> {
        let Some(livro) = self.livro_atual() else {
            return Err(BibliaError::Outro(
                "nenhum capítulo aberto para exportar".into(),
            ));
        };
        if self.versiculos.is_empty() {
            return Err(BibliaError::Outro(
                "capítulo vazio; nada para exportar".into(),
            ));
        }
        self.db
            .exportar_capitulo_pdf(livro.id, self.capitulo, caminho)
    }

    /// Descarta todo o tempo de leitura (#180) e invalida o cartão da Início.
    pub fn descartar_tempo_leitura(&mut self) {
        match self.db.descartar_tempo_leitura() {
            Ok(()) => {
                self.invalidar_cache_dados();
                self.set_status("Tempo de leitura descartado.");
            }
            Err(erro) => self.avisar_falha_dados("descartar o tempo de leitura", &erro),
        }
    }

    /// Importa um pacote local de tradução (#191) sem selecioná-lo.
    pub fn importar_pacote_traducao(&mut self, caminho: &std::path::Path) {
        match self.db.importar_pacote_traducao(caminho) {
            Ok(nome) => self.set_status(format!(
                "Tradução importada: {nome}. Escolha-a em Configurações para ler nela; a embutida continua o padrão."
            )),
            Err(erro) => self.set_erro(format!("Não foi possível importar a tradução: {erro}")),
        }
    }

    /// Seleciona a tradução exibida na leitura (#191) e recarrega o capítulo.
    pub fn selecionar_traducao(&mut self, nome: &str) {
        self.salvar_configuracao(crate::data::models::chaves_config::VERSAO_BIBLIA, nome);
        self.carregar_capitulo_avisando();
    }

    /// Abre/fecha o painel por versículo de referências cruzadas (#57).
    pub fn toggle_referencias_cruzadas(&mut self, versiculo_id: i64) {
        if self.referencias_cruzadas_versiculo == Some(versiculo_id) {
            self.referencias_cruzadas_versiculo = None;
            self.referencias_cruzadas.clear();
        } else {
            self.referencias_cruzadas = self
                .db
                .referencias_cruzadas(versiculo_id)
                .unwrap_or_default();
            self.referencias_cruzadas_versiculo = Some(versiculo_id);
        }
    }

    pub fn abrir_versiculo(&mut self, versiculo_id: i64) {
        match self.db.versiculo(versiculo_id) {
            Ok(Some((v, _livro_nome))) => {
                let cap = v.capitulo;
                let num = v.numero;
                // `registrar_versiculo` não é `let _ = Result` (#53): falha é exibida.
                if let Err(erro) = self.db.registrar_versiculo(versiculo_id) {
                    self.avisar_falha_dados("registrar no histórico", &erro);
                }
                self.ir_para(v.livro_id, cap, Some(num));
                // `unwrap_or_default()` virava referência com abreviação vazia (#53).
                let abreviacao = self
                    .livros
                    .get(self.livro_idx)
                    .map(|l| l.abreviacao.clone())
                    .unwrap_or_else(|| "Bíblia".to_owned());
                let referencia = util::referencia(&abreviacao, cap, num);
                self.set_status(format!("Versículo {referencia} aberto"));
            }
            // Separamos "não existe" de "erro de banco" (#53): nunca mascarar.
            Ok(None) => self.set_erro("Não foi possível abrir este versículo."),
            Err(erro) => self.avisar_falha_dados("abrir este versículo", &erro),
        }
    }

    pub fn proximo_capitulo(&mut self) {
        let Some(livro) = self.livro_atual().cloned() else {
            return;
        };
        if self.capitulo < livro.capitulos_total {
            self.capitulo += 1;
            self.versiculo_sel = None;
            self.carregar_capitulo_avisando();
        }
    }

    pub fn capitulo_anterior(&mut self) {
        if self.capitulo > 1 {
            self.capitulo -= 1;
            self.versiculo_sel = None;
            self.carregar_capitulo_avisando();
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        // WCAG 4.1.3: anuncia status para tecnologia assistiva sem roubar foco.
        crate::a11y::announce(&self.ctx, &msg);
        self.status = Some((msg, Instant::now()));
    }

    /// Erro visível + anúncio **assertive** para leitores de tela (WCAG 4.1.3).
    pub fn set_erro(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        crate::a11y::announce_com_nivel(&self.ctx, &msg, egui::accesskit::Live::Assertive);
        self.status = Some((msg, Instant::now()));
    }

    /// Vai para página N (1-based) da busca (#60).
    pub fn set_busca_pagina(&mut self, pagina: u32) {
        self.busca_pagina = pagina.max(1).min(self.busca_total_paginas.max(1));
        self.executar_busca();
    }

    /// Define limite de itens por página (#60); volta para a página 1.
    pub fn set_busca_limite(&mut self, limite: u32) {
        // `0` = sem limite (#60); clampa ao máximo.
        self.busca_limite = limite.min(LIMITE_BUSCA_MAXIMO);
        self.busca_pagina = 1;
        // #96: persiste para a próxima sessão.
        self.salvar_configuracao(
            crate::data::models::chaves_config::BUSCA_LIMITE,
            &self.busca_limite.to_string(),
        );
        self.executar_busca();
    }

    /// Recarrega `favoritos`/`anotacoes` (#53).
    ///
    /// Erros não são mascarados com `unwrap_or_default()`. Em falha, o cache
    /// anterior é preservado e `Err(BibliaError)` é propagado; nada é
    /// sobrescrito por lista vazia. `favoritos_ids` só é recalculado quando a
    /// leitura de favoritos tem sucesso.
    pub fn recarregar_colecoes(&mut self) -> Result<(), BibliaError> {
        let favoritos = self.db.favoritos()?;
        let anotacoes = self.db.anotacoes()?;
        let tags = self.db.tags()?;
        self.favoritos = favoritos;
        self.anotacoes = anotacoes;
        self.ui.tags_disponiveis = tags;
        self.favoritos_ids = self.favoritos.iter().map(|f| f.versiculo_id).collect();
        // #148: mapa versículo→cor para o leitor não varrer favoritos por frame.
        self.cores_favoritos = self
            .favoritos
            .iter()
            .filter_map(|f| {
                f.cor
                    .as_deref()
                    .and_then(theme::cor_marcador)
                    .map(|cor| (f.versiculo_id, cor))
            })
            .collect();
        // #127: coleções novas => leituras cacheadas das telas ficam velhas.
        self.invalidar_cache_dados();
        Ok(())
    }

    /// Conveniência interna (#53): `recarregar_colecoes` + aviso não-bloqueante.
    pub fn recarregar_colecoes_avisando(&mut self) {
        if let Err(erro) = self.recarregar_colecoes() {
            self.avisar_falha_dados("carregar favoritos e anotações", &erro);
        }
    }

    // ---- Cache de telas (#127) ----

    /// Invalida o cache de leituras das telas (#127).
    ///
    /// Chamado em toda mutação relevante (coleções recarregadas, capítulo
    /// aberto/registrado no histórico, preferências salvas, importação).
    pub fn invalidar_cache_dados(&mut self) {
        self.cache_versao = self.cache_versao.wrapping_add(1);
    }

    /// Lê do cache de tela ou consulta o banco uma vez (#127).
    ///
    /// Sem isso, Início/Configurações/Histórico/Versículo do dia/Sobre
    /// executavam várias consultas SQLite a cada frame (inclusive no
    /// movimento do mouse). O valor cached é clonado para a tela.
    pub fn dados_em_cache<T, F>(
        &mut self,
        chave: &'static str,
        carregar: F,
    ) -> Result<T, BibliaError>
    where
        T: Clone + Send + 'static,
        F: FnOnce(&SqliteBibliaService) -> Result<T, BibliaError>,
    {
        if let Some((versao, dados)) = self.cache_telas.get(chave) {
            if *versao == self.cache_versao {
                if let Some(valor) = dados.downcast_ref::<T>() {
                    return Ok(valor.clone());
                }
            }
        }
        let valor = carregar(&self.db)?;
        self.cache_telas
            .insert(chave, (self.cache_versao, Box::new(valor.clone())));
        Ok(valor)
    }

    /// Versículo do dia cacheado por dia + versão dos dados (#127).
    pub fn versiculo_do_dia(
        &mut self,
    ) -> Result<Option<(crate::data::models::Versiculo, String)>, BibliaError> {
        let hoje = chrono::Local::now().format("%Y-%m-%d").to_string();
        if let Some((versao, dia, valor)) = &self.cache_versiculo_dia {
            if *versao == self.cache_versao && *dia == hoje {
                return Ok(valor.clone());
            }
        }
        let valor = self.db.versiculo_dia()?;
        self.cache_versiculo_dia = Some((self.cache_versao, hoje, valor.clone()));
        Ok(valor)
    }

    // ---- Importação confirmada (#120/#121) ----

    /// Reaplica as configurações persistidas ao estado (#120).
    ///
    /// Usado após importar: tema, escala, atalhos, redução de movimento e
    /// escopo da busca passam a refletir o arquivo importado sem reiniciar.
    pub fn recarregar_configuracoes(&mut self) {
        let cfg = match self.db.configuracoes() {
            Ok(cfg) => cfg,
            Err(erro) => {
                self.avisar_falha_dados("recarregar as configurações importadas", &erro);
                return;
            }
        };
        self.tema = cfg.tema;
        self.tamanho_fonte = cfg.tamanho_fonte;
        self.familia_fonte = cfg.familia_fonte;
        self.mostrar_numeros = cfg.mostrar_numeros;
        self.busca_limite = cfg.busca_limite;
        self.busca_escopo = crate::data::models::EscopoBusca::from_str(&cfg.busca_escopo);
        self.reduce_motion = cfg.reduce_motion || detectar_reduce_motion_sistema();
        self.escala_global = cfg.escala_global.clamp(0.5, 3.0);
        let proximo =
            egui::Key::from_name(&cfg.atalho_proximo_capitulo).unwrap_or(egui::Key::ArrowRight);
        let mut anterior =
            egui::Key::from_name(&cfg.atalho_capitulo_anterior).unwrap_or(egui::Key::ArrowLeft);
        // #138: nunca os dois atalhos na mesma tecla (o segundo ficaria morto).
        if anterior == proximo {
            anterior = if proximo == egui::Key::ArrowLeft {
                egui::Key::ArrowRight
            } else {
                egui::Key::ArrowLeft
            };
        }
        self.atalho_proximo_capitulo = proximo;
        self.atalho_capitulo_anterior = anterior;
        self.ctx.set_zoom_factor(self.escala_global);
        theme::apply(
            &self.ctx,
            self.tema_efetivo(),
            self.tamanho_fonte,
            self.familia_fonte,
            self.reduce_motion,
        );
    }

    /// Importação confirmada (#121): backup prévio + importar + recarregar.
    ///
    /// O backup automático é criado **antes** de substituir os dados; se ele
    /// falhar, a importação é abortada com os dados atuais intactos.
    pub fn executar_importacao(&mut self, caminho: &std::path::Path) {
        self.executar_importacao_opcoes(caminho, &crate::data::models::ImportacaoOpcoes::tudo());
    }

    /// Importação seletiva confirmada (#188): backup prévio + importar só
    /// as seções marcadas + recarregar.
    pub fn executar_importacao_seletiva(
        &mut self,
        caminho: &std::path::Path,
        opcoes: &crate::data::models::ImportacaoOpcoes,
    ) {
        self.executar_importacao_opcoes(caminho, opcoes);
    }

    fn executar_importacao_opcoes(
        &mut self,
        caminho: &std::path::Path,
        opcoes: &crate::data::models::ImportacaoOpcoes,
    ) {
        match self.db.fazer_backup_automatico() {
            Ok(Some(backup)) => {
                self.set_status(format!("Backup prévio criado em {}", backup.display()));
            }
            // Sem `biblia.db` em arquivo (banco temporário) não há o que salvar.
            Ok(None) => {}
            Err(erro) => {
                self.set_erro(format!(
                    "Não foi possível criar o backup prévio; nada foi importado. ({erro})"
                ));
                return;
            }
        }
        match self.db.importar_seletivo(caminho, opcoes) {
            Ok(()) => {
                self.recarregar_colecoes_avisando();
                self.recarregar_configuracoes();
                self.invalidar_cache_dados();
                self.set_status(format!("Importado de {}", caminho.display()));
            }
            Err(erro) => {
                self.set_status(format!(
                    "Não foi possível importar {}. Verifique se o arquivo existe e é válido. ({erro})",
                    caminho.display()
                ));
            }
        }
    }

    /// Há rascunho do editor de anotação não salvo? (#141)
    pub fn rascunho_editor_sujo(&self) -> bool {
        match &self.editor {
            Some(editor) => {
                editor.titulo != self.ui.editor_original.0
                    || editor.conteudo != self.ui.editor_original.1
            }
            None => false,
        }
    }

    // ---- Título dinâmico (#151), arquivos soltos (#152), agendamento (#153/#155) ----

    /// Título da janela para a página/posição atual (#151, strings no i18n #184).
    pub fn titulo_janela_atual(&self) -> String {
        let nome = self.livro_atual().map(|l| l.nome.as_str());
        crate::i18n::titulo_janela(self.pagina, nome, self.capitulo)
    }

    /// Envia o título ao viewport só quando ele muda (#151).
    fn atualizar_titulo_janela(&mut self, ctx: &egui::Context) {
        let titulo = self.titulo_janela_atual();
        if titulo != self.titulo_janela {
            self.titulo_janela = titulo.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(titulo));
        }
    }

    /// Arquivos soltos na janela (#152): o primeiro `.json` vira importação
    /// pendente (confirmação + backup do #121); nunca importa direto.
    pub fn receber_arquivos_soltos(&mut self, caminhos: &[PathBuf]) {
        match caminhos.iter().find(|c| {
            c.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        }) {
            Some(caminho) => {
                self.importacao_pendente = Some(caminho.clone());
                self.set_status(
                    "Arquivo recebido para importação. Confirme na janela para substituir os dados.",
                );
            }
            None => {
                self.set_status("Solte um arquivo de exportação .json para importar.");
            }
        }
    }

    /// Grava o tempo de leitura acumulado no banco (#155); em erro, mantém o
    /// acumulado para tentar de novo no próximo flush.
    pub fn despejar_tempo_leitura(&mut self) {
        if self.tempo_leitura_pendente == 0 {
            return;
        }
        match self.db.registrar_tempo_leitura(self.tempo_leitura_pendente) {
            Ok(()) => {
                self.tempo_leitura_pendente = 0;
                // O card da Início lê do cache (#155): gravar invalida a leitura.
                self.invalidar_cache_dados();
            }
            Err(erro) => self.avisar_falha_dados("registrar o tempo de leitura", &erro),
        }
    }

    /// Tick por frame: tempo de leitura (#155) e notificações agendadas (#153).
    fn ticar_leitura_e_notificacoes(&mut self) {
        // #155: conta o tempo com a Bíblia aberta, com teto de 60s por tick
        // (app suspenso/oculto não infla o total).
        let agora = Instant::now();
        let delta = agora
            .duration_since(self.ultimo_tick_leitura)
            .as_secs()
            .min(60);
        self.ultimo_tick_leitura = agora;
        if self.pagina == Pagina::Biblia && self.progresso_importacao.is_none() && delta > 0 {
            self.tempo_leitura_pendente += delta;
            if self.tempo_leitura_pendente >= 60 {
                self.despejar_tempo_leitura();
            }
        }
        // #153: de hora em hora, reavalia os avisos (deduplicados por dia).
        if self.ultima_checagem_notificacoes.elapsed() >= Duration::from_secs(3600) {
            self.ultima_checagem_notificacoes = Instant::now();
            if let Ok(cfg) = self.dados_em_cache("configuracoes", |db| db.configuracoes()) {
                if cfg.notificacao_versiculo_dia {
                    self.notificar_versiculo_dia();
                }
                if cfg.notificacao_plano {
                    self.notificar_plano_do_dia();
                }
            }
        }
    }

    // ---- Leitura em voz alta (TTS, #154) ----

    /// Fala o capítulo atual em voz alta (ferramenta de fala do sistema).
    pub fn ouvir_capitulo(&mut self) {
        let Some(livro) = self.livro_atual().cloned() else {
            self.set_status("Nenhum capítulo aberto para ouvir.");
            return;
        };
        if self.versiculos.is_empty() {
            self.set_status("Nenhum capítulo carregado para ouvir.");
            return;
        }
        let texto = texto_para_leitura(&livro.nome, self.capitulo, &self.versiculos);
        self.falar_texto(&texto);
    }

    /// Inicia a fala de `texto`; sem ferramenta disponível, avisa sem travar.
    pub fn falar_texto(&mut self, texto: &str) {
        self.parar_fala();
        match iniciar_fala(texto) {
            Ok(filho) => {
                self.fala_processo = Some(filho);
                self.set_status("Lendo em voz alta…");
            }
            Err(erro) => self.set_status(format!(
                "Não foi possível iniciar a leitura em voz alta: {erro}"
            )),
        }
    }

    /// Interrompe a fala em curso, se houver.
    pub fn parar_fala(&mut self) {
        if let Some(mut filho) = self.fala_processo.take() {
            if let Err(erro) = filho.kill() {
                eprintln!("Bíblia Sagrada: ao interromper a leitura em voz: {erro}");
            }
            if let Err(erro) = filho.wait() {
                eprintln!("Bíblia Sagrada: ao aguardar a leitura em voz: {erro}");
            }
        }
    }

    /// Há fala em andamento?
    pub fn falando(&self) -> bool {
        self.fala_processo.is_some()
    }

    /// Alterna ouvir/parar (botão do leitor, #154).
    pub fn alternar_fala(&mut self) {
        if self.falando() {
            self.parar_fala();
            self.set_status("Leitura em voz alta interrompida.");
        } else {
            self.ouvir_capitulo();
        }
    }

    /// Limpa o processo quando a fala termina sozinha (#154).
    fn atualizar_fala(&mut self) {
        let terminou = match self.fala_processo.as_mut() {
            Some(filho) => filho.try_wait().is_ok_and(|s| s.is_some()),
            None => false,
        };
        if terminou {
            self.fala_processo = None;
        }
    }

    // ---- Restaurar backup (#146) ----

    /// Restaura o banco de um backup escolhido: valida, (o serviço faz o
    /// backup do estado atual), restaura e recarrega tudo.
    pub fn restaura_backup(&mut self, backup: &std::path::Path) {
        match self.db.restaurar_de_backup(backup) {
            Ok(()) => {
                match self.db.livros() {
                    Ok(livros) => {
                        self.livros = livros;
                        if self.livro_idx >= self.livros.len() {
                            self.livro_idx = 0;
                        }
                    }
                    Err(erro) => self.avisar_falha_dados("recarregar os livros", &erro),
                }
                self.recarregar_configuracoes();
                self.recarregar_colecoes_avisando();
                self.carregar_capitulo_avisando();
                self.invalidar_cache_dados();
                self.set_status("Backup restaurado com sucesso.");
            }
            Err(erro) => self.avisar_falha_dados("restaurar o backup", &erro),
        }
    }

    /// Salva o trecho configurado no painel do leitor (#108).
    pub fn salvar_marcador_trecho_atual(&mut self) {
        let Some(livro) = self.livro_atual().cloned() else {
            self.set_status("Nenhum capítulo aberto para marcar o trecho.");
            return;
        };
        let inicio = self.ui.trecho_inicio;
        let fim = self.ui.trecho_fim;
        let cor = self.ui.trecho_cor.clone();
        let nota = self.ui.trecho_nota.trim().to_string();
        match self.db.criar_marcador_trecho(
            livro.id,
            self.capitulo,
            inicio,
            fim,
            cor.as_deref(),
            &nota,
        ) {
            Ok(_) => {
                self.recarregar_marcadores_trecho();
                self.set_status(format!(
                    "Trecho {} {}:{inicio}–{fim} salvo",
                    livro.abreviacao, self.capitulo
                ));
            }
            Err(erro) => self.avisar_falha_dados("salvar o marcador por trecho", &erro),
        }
    }

    /// Remove um marcador por trecho do capítulo atual (#108).
    pub fn remover_marcador_trecho(&mut self, marcador_id: i64) {
        match self.db.remover_marcador_trecho(marcador_id) {
            Ok(()) => {
                self.recarregar_marcadores_trecho();
                self.set_status("Marcador por trecho removido");
            }
            Err(erro) => self.avisar_falha_dados("remover o marcador por trecho", &erro),
        }
    }

    /// Relê os marcadores por trecho do capítulo atual (#108).
    fn recarregar_marcadores_trecho(&mut self) {
        let Some(livro) = self.livro_atual() else {
            self.marcadores_trecho.clear();
            return;
        };
        let (livro_id, capitulo) = (livro.id, self.capitulo);
        match self.db.marcadores_trecho_capitulo(livro_id, capitulo) {
            Ok(v) => self.marcadores_trecho = v,
            Err(erro) => self.avisar_falha_dados("ler os marcadores por trecho", &erro),
        }
    }

    pub fn toggle_favorito(&mut self, versiculo_id: i64) {
        // `toggle_favorito` não é `let _ = Result` (#53): erro é exibido.
        match self.db.toggle_favorito(versiculo_id) {
            Ok(true) => self.set_status("Salvo entre seus favoritos"),
            Ok(false) => self.set_status("Removido dos favoritos"),
            Err(erro) => self.set_status(format!(
                "Não foi possível alterar os favoritos. Tente novamente. ({erro})"
            )),
        }
        // Falha ao reler favoritos não zera `favoritos_ids` silenciosamente (#53).
        match self.db.favoritos() {
            Ok(favoritos) => {
                self.favoritos_ids = favoritos.iter().map(|f| f.versiculo_id).collect();
                // #148: mantém o mapa de cores em sincronia com o toggle.
                if let Some(v) = favoritos.iter().find(|f| f.versiculo_id == versiculo_id) {
                    match v.cor.as_deref().and_then(theme::cor_marcador) {
                        Some(cor) => {
                            self.cores_favoritos.insert(versiculo_id, cor);
                        }
                        None => {
                            self.cores_favoritos.remove(&versiculo_id);
                        }
                    }
                } else {
                    self.cores_favoritos.remove(&versiculo_id);
                }
            }
            Err(erro) => self.avisar_falha_dados("recarregar os favoritos", &erro),
        }
        if self.pagina == Pagina::Favoritos {
            self.recarregar_colecoes_avisando();
        }
    }

    /// Define/limpa a cor de marcador de um favorito (#58).
    pub fn definir_cor_favorito(&mut self, versiculo_id: i64, cor: Option<&str>) {
        match self.db.definir_cor_favorito(versiculo_id, cor) {
            Ok(()) => {
                self.recarregar_colecoes_avisando();
                self.set_status(match cor {
                    Some(c) => format!("Marcador definido: {c}"),
                    None => "Marcador removido".to_owned(),
                });
            }
            Err(erro) => self.avisar_falha_dados("definir a cor do favorito", &erro),
        }
    }

    /// Adiciona uma tag a um favorito (#58).
    pub fn adicionar_tag_favorito(&mut self, versiculo_id: i64, tag: &str) {
        match self.db.adicionar_tag_favorito(versiculo_id, tag) {
            Ok(()) => {
                self.recarregar_colecoes_avisando();
                self.set_status(format!("Tag “{}” adicionada", tag.trim()));
            }
            Err(erro) => self.avisar_falha_dados("adicionar a tag", &erro),
        }
    }

    /// Remove uma tag de um favorito (#58).
    pub fn remover_tag_favorito(&mut self, versiculo_id: i64, tag: &str) {
        match self.db.remover_tag_favorito(versiculo_id, tag) {
            Ok(()) => {
                self.recarregar_colecoes_avisando();
                self.set_status(format!("Tag “{}” removida", tag.trim()));
            }
            Err(erro) => self.avisar_falha_dados("remover a tag", &erro),
        }
    }

    /// Adiciona uma tag a uma anotação (#103).
    pub fn adicionar_tag_anotacao(&mut self, anotacao_id: i64, tag: &str) {
        match self.db.adicionar_tag_anotacao(anotacao_id, tag) {
            Ok(()) => {
                self.recarregar_colecoes_avisando();
                self.set_status(format!("Tag “{}” adicionada à anotação", tag.trim()));
            }
            Err(erro) => self.avisar_falha_dados("adicionar a tag da anotação", &erro),
        }
    }

    /// Remove uma tag de uma anotação (#103).
    pub fn remover_tag_anotacao(&mut self, anotacao_id: i64, tag: &str) {
        match self.db.remover_tag_anotacao(anotacao_id, tag) {
            Ok(()) => {
                self.recarregar_colecoes_avisando();
                self.set_status(format!("Tag “{}” removida da anotação", tag.trim()));
            }
            Err(erro) => self.avisar_falha_dados("remover a tag da anotação", &erro),
        }
    }

    /// Carrega a lista de planos e seleciona o primeiro se necessário (#59).
    pub fn recarregar_planos(&mut self) {
        match self.db.planos() {
            Ok(planos) => {
                self.ui.planos = planos;
                let valido = self
                    .ui
                    .plano_sel
                    .filter(|id| self.ui.planos.iter().any(|p| p.id == *id));
                self.ui.plano_sel = valido.or_else(|| self.ui.planos.first().map(|p| p.id));
                self.ui.plano_carregado = true;
                if let Some(id) = self.ui.plano_sel {
                    self.selecionar_plano(id);
                }
            }
            Err(erro) => self.avisar_falha_dados("carregar os planos de leitura", &erro),
        }
    }

    /// Seleciona um plano e abre o dia atual (#59).
    pub fn selecionar_plano(&mut self, plano_id: i64) {
        self.ui.plano_sel = Some(plano_id);
        self.ui.plano_confirmar_reinicio = false;
        self.ui.plano_confirmar_remocao = false;
        self.recarregar_itens_plano(plano_id);
        match self.db.plano_pausado(plano_id) {
            Ok(v) => self.ui.plano_pausado = v,
            Err(erro) => self.avisar_falha_dados("ler o estado do plano", &erro),
        }
        match self.db.plano_repetir(plano_id) {
            Ok(v) => self.ui.plano_repetir = v,
            Err(erro) => self.avisar_falha_dados("ler a repetição do plano", &erro),
        }
        let outros: Vec<i64> = self
            .ui
            .planos
            .iter()
            .filter(|p| p.id != plano_id)
            .map(|p| p.id)
            .collect();
        if !self
            .ui
            .plano_mesclar_origem
            .map(|id| outros.contains(&id))
            .unwrap_or(false)
        {
            self.ui.plano_mesclar_origem = outros.first().copied();
        }
        if let Some(plano) = self.ui.planos.iter().find(|p| p.id == plano_id) {
            self.ui.plano_nome_edit = plano.nome.clone();
            self.ui.plano_novo_dia = self.ui.plano_dia_visivel.max(1);
            if self.ui.plano_novo_livro.is_none() {
                self.ui.plano_novo_livro = self.livros.first().map(|l| l.id);
            }
            self.ui.plano_novo_capitulo = self.ui.plano_novo_capitulo.max(1);
        }
        match self.db.plano_hoje(plano_id) {
            Ok(Some(dia)) => {
                self.ui.plano_dia_visivel = dia.dia;
                self.ui.plano_dia = Some(dia);
            }
            Ok(None) => {
                self.ui.plano_dia_visivel = 1;
                self.recarregar_plano_dia(plano_id);
            }
            Err(erro) => self.avisar_falha_dados("carregar o dia do plano", &erro),
        }
        self.recarregar_progresso_plano(plano_id);
    }

    fn recarregar_plano_dia(&mut self, plano_id: i64) {
        let dia = self.ui.plano_dia_visivel.max(1);
        match self.db.plano_dia(plano_id, dia) {
            Ok(d) => self.ui.plano_dia = d,
            Err(erro) => self.avisar_falha_dados("carregar o dia do plano", &erro),
        }
    }

    fn recarregar_progresso_plano(&mut self, plano_id: i64) {
        match self.db.progresso(plano_id) {
            Ok(p) => self.ui.plano_progresso = Some(p),
            Err(erro) => self.avisar_falha_dados("calcular o progresso do plano", &erro),
        }
    }

    fn recarregar_itens_plano(&mut self, plano_id: i64) {
        match self.db.plano_itens(plano_id, None) {
            Ok(itens) => self.ui.plano_itens = itens,
            Err(erro) => self.avisar_falha_dados("carregar os itens do plano", &erro),
        }
    }

    /// Cria um plano custom vazio e o seleciona (#94).
    pub fn plano_criar_custom(&mut self) {
        let n = self.ui.planos.iter().filter(|p| !p.embutido).count() + 1;
        let nome = format!("Meu plano {n}");
        match self.db.criar_plano(&nome, None) {
            Ok(id) => {
                self.recarregar_planos();
                self.selecionar_plano(id);
                self.set_status("Plano criado. Adicione capítulos ao lado.");
            }
            Err(erro) => self.avisar_falha_dados("criar o plano", &erro),
        }
    }

    /// Renomeia o plano custom selecionado (#94).
    pub fn plano_renomear(&mut self) {
        let Some(id) = self.ui.plano_sel else {
            return;
        };
        match self.db.renomear_plano(id, &self.ui.plano_nome_edit) {
            Ok(()) => {
                self.set_status("Plano renomeado");
                self.recarregar_planos();
                self.selecionar_plano(id);
            }
            Err(erro) => self.avisar_falha_dados("renomear o plano", &erro),
        }
    }

    /// Adiciona um capítulo ao plano custom selecionado (#94).
    pub fn plano_adicionar_item(&mut self) {
        let Some(id) = self.ui.plano_sel else {
            return;
        };
        let Some(livro_id) = self.ui.plano_novo_livro else {
            self.set_status("Escolha um livro para adicionar.");
            return;
        };
        match self.db.adicionar_plano_item(
            id,
            self.ui.plano_novo_dia.max(1),
            livro_id,
            self.ui.plano_novo_capitulo.max(1),
        ) {
            Ok(()) => {
                self.set_status("Capítulo adicionado ao plano");
                self.recarregar_planos();
            }
            Err(erro) => self.avisar_falha_dados("adicionar o capítulo ao plano", &erro),
        }
    }

    /// Remove um capítulo do plano custom selecionado (#94).
    pub fn plano_remover_item(&mut self, dia: i32, livro_id: i64, capitulo: i32) {
        let Some(id) = self.ui.plano_sel else {
            return;
        };
        match self.db.remover_plano_item(id, dia, livro_id, capitulo) {
            Ok(()) => {
                self.set_status("Capítulo removido do plano");
                self.recarregar_planos();
            }
            Err(erro) => self.avisar_falha_dados("remover o capítulo do plano", &erro),
        }
    }

    /// Remove o plano custom selecionado (#94).
    pub fn plano_remover_custom(&mut self) {
        let Some(id) = self.ui.plano_sel else {
            return;
        };
        match self.db.remover_plano(id) {
            Ok(()) => {
                self.ui.plano_sel = None;
                self.ui.plano_confirmar_remocao = false;
                self.recarregar_planos();
                self.set_status("Plano removido");
            }
            Err(erro) => self.avisar_falha_dados("remover o plano", &erro),
        }
    }

    /// Remapeia e persiste as teclas de navegação entre capítulos (#97).
    pub fn set_atalhos_leitura(&mut self, proximo: &str, anterior: &str) -> Result<(), String> {
        let prox = egui::Key::from_name(proximo.trim())
            .ok_or_else(|| format!("tecla desconhecida: “{proximo}”"))?;
        let ant = egui::Key::from_name(anterior.trim())
            .ok_or_else(|| format!("tecla desconhecida: “{anterior}”"))?;
        if prox == ant {
            return Err("as duas teclas precisam ser diferentes".into());
        }
        self.atalho_proximo_capitulo = prox;
        self.atalho_capitulo_anterior = ant;
        self.salvar_configuracao(
            crate::data::models::chaves_config::ATALHO_PROXIMO_CAPITULO,
            prox.name(),
        );
        self.salvar_configuracao(
            crate::data::models::chaves_config::ATALHO_CAPITULO_ANTERIOR,
            ant.name(),
        );
        self.set_status("Atalhos de leitura atualizados");
        Ok(())
    }

    /// Pausa/retoma o plano selecionado (#105).
    pub fn plano_alternar_pausa(&mut self) {
        let Some(id) = self.ui.plano_sel else {
            return;
        };
        let pausado = self.ui.plano_pausado;
        let resultado = if pausado {
            self.db.retomar_plano(id)
        } else {
            self.db.pausar_plano(id)
        };
        match resultado {
            Ok(()) => {
                self.set_status(if pausado {
                    "Plano retomado"
                } else {
                    "Plano pausado"
                });
                self.recarregar_planos();
            }
            Err(erro) => self.avisar_falha_dados("alterar a pausa do plano", &erro),
        }
    }

    /// Liga/desliga o reinício ao concluir (#105).
    pub fn plano_alternar_repetir(&mut self) {
        let Some(id) = self.ui.plano_sel else {
            return;
        };
        let novo = !self.ui.plano_repetir;
        match self.db.set_plano_repetir(id, novo) {
            Ok(()) => {
                self.ui.plano_repetir = novo;
                self.set_status(if novo {
                    "Plano vai repetir ao concluir"
                } else {
                    "Repetição do plano desligada"
                });
            }
            Err(erro) => self.avisar_falha_dados("alterar a repetição do plano", &erro),
        }
    }

    /// Mescla o plano escolhido no plano custom selecionado (#105).
    pub fn plano_mesclar(&mut self) {
        let Some(destino) = self.ui.plano_sel else {
            return;
        };
        let Some(origem) = self.ui.plano_mesclar_origem else {
            self.set_status("Escolha um plano para mesclar.");
            return;
        };
        match self.db.mesclar_planos(destino, origem) {
            Ok(n) => {
                self.set_status(format!("{n} capítulo(s) mesclado(s) no plano"));
                self.recarregar_planos();
            }
            Err(erro) => self.avisar_falha_dados("mesclar os planos", &erro),
        }
    }

    /// Navega para o dia anterior do plano (#59).
    pub fn plano_dia_anterior(&mut self) {
        if self.ui.plano_dia_visivel > 1 {
            self.ui.plano_dia_visivel -= 1;
            if let Some(id) = self.ui.plano_sel {
                self.recarregar_plano_dia(id);
            }
        }
    }

    /// Navega para o próximo dia do plano (#59).
    pub fn plano_proximo_dia(&mut self) {
        let total = self
            .ui
            .planos
            .iter()
            .find(|p| Some(p.id) == self.ui.plano_sel)
            .map(|p| p.total_dias)
            .unwrap_or(0);
        if self.ui.plano_dia_visivel < total {
            self.ui.plano_dia_visivel += 1;
            if let Some(id) = self.ui.plano_sel {
                self.recarregar_plano_dia(id);
            }
        }
    }

    /// Salta a visualização para um dia específico do plano (#179).
    ///
    /// Só muda o dia visível: não altera progresso, streak nem conclusão.
    pub fn ir_para_dia_plano(&mut self, dia: i32) {
        let Some(plano_id) = self.ui.plano_sel else {
            return;
        };
        let total = self
            .ui
            .planos
            .iter()
            .find(|p| p.id == plano_id)
            .map(|p| p.total_dias)
            .unwrap_or(1)
            .max(1);
        self.ui.plano_dia_visivel = dia.clamp(1, total);
        self.recarregar_plano_dia(plano_id);
    }

    /// Volta a visualização do plano ao dia atual de calendário (#179).
    pub fn voltar_dia_atual_plano(&mut self) {
        let Some(plano_id) = self.ui.plano_sel else {
            return;
        };
        match self.db.plano_hoje(plano_id) {
            Ok(Some(dia)) => self.ui.plano_dia_visivel = dia.dia,
            Ok(None) => self.ui.plano_dia_visivel = 1,
            Err(erro) => {
                self.avisar_falha_dados("voltar ao dia atual do plano", &erro);
                return;
            }
        }
        self.recarregar_plano_dia(plano_id);
    }

    /// Marca/desmarca um capítulo do plano (#59).
    pub fn marcar_item_plano(&mut self, dia: i32, livro_id: i64, capitulo: i32, concluido: bool) {
        let Some(plano_id) = self.ui.plano_sel else {
            return;
        };
        match self
            .db
            .marcar_concluido(plano_id, dia, livro_id, capitulo, concluido)
        {
            Ok(()) => {
                self.recarregar_plano_dia(plano_id);
                self.recarregar_progresso_plano(plano_id);
                // #90: se o capítulo aberto é este, reflete o estado do banco.
                if self.livro_atual().map(|l| l.id) == Some(livro_id) && self.capitulo == capitulo {
                    match self.db.capitulo_lido(livro_id, capitulo) {
                        Ok(lido) => self.capitulo_lido = lido,
                        Err(erro) => self.avisar_falha_dados("ler o estado do capítulo", &erro),
                    }
                }
            }
            Err(erro) => self.avisar_falha_dados("marcar o capítulo do plano", &erro),
        }
    }

    /// Inicia o plano selecionado hoje (#59).
    pub fn iniciar_plano_selecionado(&mut self) {
        let Some(plano_id) = self.ui.plano_sel else {
            return;
        };
        match self.db.iniciar_plano(plano_id) {
            Ok(()) => {
                self.set_status("Plano iniciado hoje");
                self.selecionar_plano(plano_id);
                self.recarregar_planos();
            }
            Err(erro) => self.avisar_falha_dados("iniciar o plano", &erro),
        }
    }

    /// Reinicia (zera progresso) o plano selecionado (#59).
    pub fn reiniciar_plano_selecionado(&mut self) {
        let Some(plano_id) = self.ui.plano_sel else {
            return;
        };
        match self.db.reiniciar_plano(plano_id) {
            Ok(()) => {
                self.ui.plano_confirmar_reinicio = false;
                self.set_status("Plano reiniciado");
                self.ui.plano_dia_visivel = 1;
                self.selecionar_plano(plano_id);
                self.recarregar_planos();
            }
            Err(erro) => self.avisar_falha_dados("reiniciar o plano", &erro),
        }
    }

    /// Marca/desmarca o capítulo aberto como lido e sincroniza os planos (#90).
    pub fn definir_capitulo_lido(&mut self, lido: bool) {
        let Some(livro) = self.livro_atual().cloned() else {
            return;
        };
        match self.db.marcar_capitulo_lido(livro.id, self.capitulo, lido) {
            Ok(sincronizados) => {
                self.invalidar_cache_dados();
                self.capitulo_lido = lido;
                let referencia = format!("{} {}", livro.nome, self.capitulo);
                if sincronizados > 0 {
                    self.set_status(format!(
                        "{referencia}: {sincronizados} item(ns) do plano sincronizado(s)"
                    ));
                } else if lido {
                    self.set_status(format!("{referencia}: capítulo marcado como lido"));
                } else {
                    self.set_status(format!("{referencia}: capítulo desmarcado"));
                }
                if self.pagina == Pagina::Planos {
                    if let Some(plano_id) = self.ui.plano_sel {
                        self.recarregar_plano_dia(plano_id);
                        self.recarregar_progresso_plano(plano_id);
                    }
                }
            }
            Err(erro) => self.avisar_falha_dados("marcar o capítulo como lido", &erro),
        }
    }

    pub fn copiar(&mut self, versiculo_id: i64) {
        let texto = match self.db.versiculo(versiculo_id) {
            Ok(Some((v, nome))) => {
                let referencia = util::referencia(&nome, v.capitulo, v.numero);
                format!("{}\n\n{}", v.texto, referencia)
            }
            _ => {
                self.set_status("Não foi possível copiar este versículo.");
                return;
            }
        };
        match arboard::Clipboard::new().and_then(|mut c| c.set_text(texto)) {
            Ok(()) => self.set_status("Versículo copiado"),
            Err(_) => self.set_status("Não foi possível acessar a área de transferência."),
        }
    }

    /// Notifica no início os capítulos pendentes do plano do dia (#95).
    ///
    /// Só considera planos já iniciados (`inicio`) e agrupa tudo numa única
    /// notificação. Best-effort: falha nativa vai para stderr, sem mascarar.
    pub fn notificar_plano_do_dia(&mut self) {
        let planos = match self.db.planos() {
            Ok(v) => v,
            Err(erro) => {
                self.avisar_falha_dados("ler os planos de leitura", &erro);
                return;
            }
        };
        let mut avisos: Vec<String> = Vec::new();
        for plano in planos.iter().filter(|p| p.inicio.is_some()) {
            match self.db.plano_hoje(plano.id) {
                Ok(Some(dia)) => {
                    let pendentes = dia.itens.iter().filter(|i| !i.concluido).count();
                    if pendentes > 0 {
                        avisos.push(format!("{}: {pendentes} capítulo(s) hoje", plano.nome));
                    }
                }
                Ok(None) => {}
                Err(erro) => self.avisar_falha_dados("ler o dia do plano", &erro),
            }
        }
        if avisos.is_empty() {
            return;
        }
        // #153: no máximo um aviso de plano por data.
        let hoje = chrono::Local::now().format("%Y-%m-%d").to_string();
        if self.notificado_plano_dia.as_deref() == Some(hoje.as_str()) {
            return;
        }
        self.notificado_plano_dia = Some(hoje);
        let texto = avisos.join("\n");
        self.set_status(format!("Plano de leitura: {}", avisos.join(" · ")));
        if let Err(erro) = notificar_sistema("Plano de leitura", &texto) {
            eprintln!("Bíblia Sagrada: notificação de plano falhou: {erro}");
        }
    }

    /// Gera o card PNG do versículo do dia e devolve o caminho, sem abrir (#106).
    pub fn gerar_card_versiculo_dia(&mut self) -> Option<std::path::PathBuf> {
        let (versiculo, nome) = match self.db.versiculo_dia() {
            Ok(Some(v)) => v,
            Ok(None) => {
                self.set_status("Não há versículo do dia disponível.");
                return None;
            }
            Err(erro) => {
                self.avisar_falha_dados("obter o versículo do dia", &erro);
                return None;
            }
        };
        let referencia = util::referencia(&nome, versiculo.capitulo, versiculo.numero);
        // #145/#156: pasta persistente do usuário (Imagens), nunca temp_dir.
        let pasta = dirs::picture_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("biblia-sagrada-cards");
        if let Err(erro) = std::fs::create_dir_all(&pasta) {
            self.set_status(format!("Não foi possível criar a pasta do card: {erro}"));
            return None;
        }
        let caminho = pasta.join("versiculo-do-dia.png");
        match crate::data::card::gerar_card(&versiculo.texto, &referencia, &caminho) {
            Ok(_) => Some(caminho),
            Err(erro) => {
                self.avisar_falha_dados("gerar o card do versículo do dia", &erro);
                None
            }
        }
    }

    /// Gera o card do versículo do dia no formato pedido (#156), sem abrir.
    pub fn gerar_card_versiculo_dia_formato(
        &mut self,
        formato: crate::data::card::FormatoCard,
    ) -> Option<PathBuf> {
        let (versiculo, nome) = match self.versiculo_do_dia() {
            Ok(Some(v)) => v,
            Ok(None) => {
                self.set_status("Não há versículo do dia disponível.");
                return None;
            }
            Err(erro) => {
                self.avisar_falha_dados("obter o versículo do dia", &erro);
                return None;
            }
        };
        let referencia = util::referencia(&nome, versiculo.capitulo, versiculo.numero);
        let pasta = dirs::picture_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("biblia-sagrada-cards");
        if let Err(erro) = std::fs::create_dir_all(&pasta) {
            self.set_status(format!("Não foi possível criar a pasta do card: {erro}"));
            return None;
        }
        let caminho = pasta.join(format!("versiculo-do-dia-{}.png", formato.slug()));
        let (largura, altura) = formato.dimensoes();
        match crate::data::card::gerar_card_tamanho(
            &versiculo.texto,
            &referencia,
            &caminho,
            largura,
            altura,
        ) {
            Ok(_) => Some(caminho),
            Err(erro) => {
                self.avisar_falha_dados("gerar o card do versículo do dia", &erro);
                None
            }
        }
    }

    /// Gera o card PNG do versículo do dia e abre no aplicativo padrão (#106).
    pub fn exportar_versiculo_dia_imagem(&mut self) {
        self.exportar_versiculo_dia_imagem_formato(crate::data::card::FormatoCard::Quadrado);
    }

    /// Como [`Self::exportar_versiculo_dia_imagem`], no formato pedido (#156).
    pub fn exportar_versiculo_dia_imagem_formato(
        &mut self,
        formato: crate::data::card::FormatoCard,
    ) {
        let Some(caminho) = self.gerar_card_versiculo_dia_formato(formato) else {
            return;
        };
        let destino = caminho.to_string_lossy().to_string();
        match Self::abrir_externo(&destino) {
            Ok(()) => self.set_status(format!("Card do versículo do dia salvo em {destino}")),
            Err(erro) => self.set_status(format!(
                "Card salvo em {destino}, mas não foi possível abri-lo: {erro}"
            )),
        }
    }

    /// Gera o `.ics` do plano selecionado e abre no aplicativo padrão (#95).
    pub fn exportar_plano_ics(&mut self) {
        let Some(plano_id) = self.ui.plano_sel else {
            self.set_status("Selecione um plano para exportar.");
            return;
        };
        let conteudo = match self.db.plano_ics(plano_id) {
            Ok(c) => c,
            Err(erro) => {
                self.avisar_falha_dados("gerar o .ics do plano", &erro);
                return;
            }
        };
        let pasta = std::env::temp_dir().join("biblia-sagrada-planos");
        if let Err(erro) = std::fs::create_dir_all(&pasta) {
            self.set_status(format!("Não foi possível criar a pasta do .ics: {erro}"));
            return;
        }
        let caminho = pasta.join(format!("plano-{plano_id}.ics"));
        if let Err(erro) = std::fs::write(&caminho, conteudo) {
            self.set_status(format!("Não foi possível salvar o .ics: {erro}"));
            return;
        }
        let destino = caminho.to_string_lossy().to_string();
        match Self::abrir_externo(&destino) {
            Ok(()) => self.set_status(format!("Plano exportado para {destino}")),
            Err(erro) => self.set_status(format!(
                "Plano salvo em {destino}, mas não foi possível abri-lo: {erro}"
            )),
        }
    }

    /// Abre arquivo ou URL com o aplicativo padrão do sistema (#42).
    fn abrir_externo(destino: &str) -> std::io::Result<()> {
        #[cfg(target_os = "windows")]
        {
            // O título vazio é necessário para que `start` trate caminhos com
            // espaços como destino em vez de como título da janela.
            std::process::Command::new("cmd")
                .args(["/c", "start", "", destino])
                .spawn()?;
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open").arg(destino).spawn()?;
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(destino)
                .spawn()?;
        }
        Ok(())
    }

    /// Codificação mínima de percentuais para o corpo de um `mailto:` (#42).
    fn escapar_url(texto: &str) -> String {
        let mut resultado = String::with_capacity(texto.len());
        for byte in texto.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    resultado.push(byte as char)
                }
                b' ' => resultado.push_str("%20"),
                b'\n' => resultado.push_str("%0A"),
                b'\r' => resultado.push_str("%0D"),
                _ => resultado.push_str(&format!("%{byte:02X}")),
            }
        }
        resultado
    }

    /// Gera o PDF A4 do capítulo atual e o abre no leitor/impressor do SO (#42).
    pub fn imprimir_capitulo(&mut self) {
        let Some(livro) = self.livro_atual().cloned() else {
            self.set_status("Abra um capítulo antes de imprimir.");
            return;
        };
        let capitulo = self.capitulo.max(1);

        // #62: pasta dedicada + nome único + best-effort cleanup + sem remover
        // antes do visualizador terminar + erro ao abrir mantém o arquivo.
        let pasta = std::env::temp_dir().join("biblia-sagrada-print");
        let _ = std::fs::create_dir_all(&pasta);
        Self::limpar_pdfs_impressao(&pasta);

        let caminho = pasta.join(format!(
            "biblia-sagrada-{}-{}-{}-{}.pdf",
            livro.id,
            capitulo,
            chrono::Local::now().format("%Y%m%d-%H%M%S%.3f"),
            std::process::id()
        ));

        match self.db.exportar_capitulo_pdf(livro.id, capitulo, &caminho) {
            Ok(()) => {
                // #63: registra para limpeza no shutdown; #62: best-effort + erro ao abrir mantém arquivo.
                self.temp_pdfs.push(caminho.clone());
                match Self::abrir_externo(&caminho.to_string_lossy()) {
                    Ok(()) => self.set_status(format!(
                        "Capítulo enviado para impressão: {}",
                        caminho.display()
                    )),
                    Err(erro) => self.set_status(format!(
                        "PDF do capítulo em {} — abra manualmente. ({erro})",
                        caminho.display()
                    )),
                }
            }
            Err(erro) => {
                // #53: não mascarar; remove PDF parcial (#62); nada foi aberto.
                if let Err(limpeza) = std::fs::remove_file(&caminho) {
                    eprintln!("remove PDF parcial falhou: {limpeza}");
                }
                self.set_status(format!(
                    "Não foi possível gerar o PDF do capítulo. ({erro})"
                ));
            }
        }
    }

    /// best-effort cleanup de `biblia-sagrada-*.pdf` antigos na pasta dedicada
    /// de impressão (#62). A remoção acontece só na próxima chamada; nunca remove
    /// o arquivo atual; erros ignorados (ex.: visualizador com arquivo aberto).
    fn limpar_pdfs_impressao(pasta: &std::path::Path) {
        let Ok(rd) = std::fs::read_dir(pasta) else {
            return;
        };
        for entrada in rd.filter_map(std::result::Result::ok) {
            let nome = entrada.file_name().to_string_lossy().into_owned();
            if nome.starts_with("biblia-sagrada-") && nome.ends_with(".pdf") {
                let _ = std::fs::remove_file(entrada.path());
            }
        }
    }

    /// Copia texto + referência e abre as opções de compartilhamento (#42).
    pub fn compartilhar_versiculo(&mut self, versiculo_id: i64) {
        let corpo = match self.db.versiculo(versiculo_id) {
            Ok(Some((v, nome))) => {
                let referencia = util::referencia(&nome, v.capitulo, v.numero);
                format!("{}\n\n{}", v.texto, referencia)
            }
            _ => {
                self.set_status("Não foi possível compartilhar este versículo.");
                return;
            }
        };
        match arboard::Clipboard::new().and_then(|mut c| c.set_text(corpo.clone())) {
            Ok(()) => self.set_status("Versículo copiado para compartilhar"),
            Err(_) => self.set_status("Não foi possível copiar o versículo."),
        }
        // Abrir o cliente de e-mail é uma ação externa best-effort; o texto já
        // está na área de transferência. Mas `abrir_externo` devolve
        // `io::Result`: não usamos `let _ = Result` (#53) — sinalizamos a falha
        // sem apagar o status de "copiado".
        let url = format!("mailto:?body={}", Self::escapar_url(&corpo));
        if let Err(erro) = Self::abrir_externo(&url) {
            eprintln!("Bíblia Sagrada: não foi possível abrir cliente de e-mail: {erro}");
            self.set_status(
                "Versículo copiado para compartilhar; não foi possível abrir o cliente de e-mail.",
            );
        }
    }

    pub fn editar_anotacao(&mut self, versiculo_id: i64, id: Option<i64>) {
        // #53: `anotacoes` não é `.ok()` mascarado. Se a leitura falha, NÃO
        // abrimos o editor vazio (o que sobrescreveria a anotação ao salvar);
        // avisamos e abortamos. `anotacoes` propaga erro.
        let existente = if let Some(id) = id {
            match self.db.anotacoes() {
                Ok(lista) => lista.into_iter().find(|a| a.id == id),
                Err(erro) => {
                    self.avisar_falha_dados("ler a anotação", &erro);
                    return;
                }
            }
        } else {
            None
        };
        self.editor = Some(EditorAnotacao {
            versiculo_id,
            id,
            // Sem `unwrap_or_default()` silencioso (#53); ausência vira "".
            titulo: existente
                .as_ref()
                .map(|a| a.titulo.clone())
                .unwrap_or_else(String::new),
            conteudo: existente
                .as_ref()
                .map(|a| a.conteudo.clone())
                .unwrap_or_else(String::new),
        });
    }

    pub fn salvar_anotacao(&mut self) {
        let Some(editor) = self.editor.take() else {
            return;
        };
        let titulo = editor.titulo.trim().to_owned();
        let conteudo = editor.conteudo.trim().to_owned();
        if titulo.is_empty() || conteudo.is_empty() {
            self.set_status("Preencha o título e o conteúdo da anotação.");
            self.editor = Some(editor);
            return;
        }
        let resultado = match editor.id {
            Some(id) => self.db.atualizar_anotacao(id, &titulo, &conteudo),
            None => self
                .db
                .salvar_anotacao(editor.versiculo_id, &titulo, &conteudo),
        };
        match resultado {
            Ok(()) => self.set_status("Anotação salva"),
            Err(erro) => self.set_status(format!("Não foi possível salvar a anotação. ({erro})")),
        }
        self.recarregar_colecoes_avisando();
    }

    pub fn executar_busca(&mut self) {
        let termo = self.busca_termo.trim().to_owned();
        self.busca_pendente = None;
        if termo.chars().count() < 3 {
            self.busca_resultados.clear();
            self.busca_total = 0;
            self.busca_total_paginas = 1;
            self.busca_executada = false;
            return;
        }
        // Uma referência como "Gênesis 5,2" tem prioridade sobre a busca por texto.
        // #53: erro ao consultar referência não é engolido silenciosamente.
        match self.db.buscar_por_referencia(&termo) {
            Ok(referencias) if !referencias.is_empty() => {
                self.busca_resultados = referencias;
                self.busca_executada = true;
                self.set_status("Referência encontrada");
                return;
            }
            Ok(_) => {}
            Err(erro) => {
                self.avisar_falha_dados("consultar referência", &erro);
                // Cai para a busca por texto; não mascara como "nada encontrado".
            }
        }
        match self.db.buscar_paginado_modo(
            &termo,
            self.busca_livro,
            self.busca_testamento,
            self.busca_modo,
            self.busca_distancia,
            self.busca_escopo,
            Paginacao::nova(self.busca_pagina, self.busca_limite),
        ) {
            Ok(pagina) => {
                self.busca_resultados = pagina.itens;
                self.busca_total = pagina.total;
                self.busca_total_paginas = pagina.total_paginas;
                self.busca_executada = true;
            }
            Err(erro) => {
                self.set_status(format!(
                    "Não foi possível buscar. Verifique o termo e tente novamente. ({erro})"
                ));
                self.busca_resultados.clear();
                self.busca_total = 0;
                self.busca_total_paginas = 1;
                self.busca_executada = true;
            }
        }
    }

    fn reapply_theme(&self) {
        self.aplicar_tema();
        self.ctx.request_repaint();
    }

    /// Aplica paleta + `reduce_motion` (#61).
    fn aplicar_tema(&self) {
        theme::apply(
            &self.ctx,
            self.tema_efetivo(),
            self.tamanho_fonte,
            self.familia_fonte,
            self.reduce_motion,
        );
    }

    /// Escala global (zoom egui) persistida; suporta ≥200% (#61).
    fn aplicar_escala(&self) {
        self.ctx.set_zoom_factor(self.escala_global.clamp(0.5, 3.0));
    }

    /// `prefers-reduced-motion` (#61).
    pub fn set_reduce_motion(&mut self, ativo: bool) {
        self.reduce_motion = ativo;
        let _ = self.db.set_configuracao(
            crate::data::models::chaves_config::REDUCE_MOTION,
            &ativo.to_string(),
        );
        self.reapply_theme();
    }

    /// Ajusta escala global (zoom); truncado a [0.5, 3.0]; persistido.
    pub fn set_escala_global(&mut self, fator: f32) {
        self.escala_global = fator.clamp(0.5, 3.0);
        let _ = self.db.set_configuracao(
            crate::data::models::chaves_config::ESCALA_GLOBAL,
            &format!("{}", self.escala_global),
        );
        self.aplicar_escala();
        self.reapply_theme();
    }

    /// Aumenta a escala global; ≥200% suportado.
    pub fn aumentar_escala_global(&mut self) {
        self.set_escala_global(self.escala_global + 0.1);
    }

    /// Diminui a escala global.
    pub fn diminuir_escala_global(&mut self) {
        self.set_escala_global(self.escala_global - 0.1);
    }

    /// Redefine escala global para 100%.
    pub fn resetar_escala_global(&mut self) {
        self.set_escala_global(1.0);
    }

    pub fn set_tema(&mut self, tema: Tema) {
        self.tema = tema;
        if tema == Tema::Sistema {
            self.tema_sistema_efetivo = detectar_tema_sistema();
            self.ultima_verificacao_tema = Some(Instant::now());
        }
        let valor = match tema {
            Tema::Claro => "claro",
            Tema::Escuro => "escuro",
            Tema::Sistema => "sistema",
            Tema::AltoContraste => "alto_contraste",
            Tema::Vidro => "vidro",
        };
        self.salvar_configuracao(crate::data::models::chaves_config::TEMA, valor); // `set_configuracao` tratado (#53)
        self.reapply_theme();
    }

    pub fn set_tamanho(&mut self, tamanho: TamanhoFonte) {
        self.tamanho_fonte = tamanho;
        let valor = match tamanho {
            TamanhoFonte::Pequena => "pequena",
            TamanhoFonte::Media => "media",
            TamanhoFonte::Grande => "grande",
            TamanhoFonte::ExtraGrande => "extra_grande",
        };
        self.salvar_configuracao(crate::data::models::chaves_config::TAMANHO_FONTE, valor); // `set_configuracao` tratado (#53)
        self.reapply_theme();
    }

    fn aumentar_fonte(&mut self) {
        let proximo = match self.tamanho_fonte {
            TamanhoFonte::Pequena => TamanhoFonte::Media,
            TamanhoFonte::Media => TamanhoFonte::Grande,
            TamanhoFonte::Grande => TamanhoFonte::ExtraGrande,
            TamanhoFonte::ExtraGrande => TamanhoFonte::ExtraGrande,
        };
        if proximo != self.tamanho_fonte {
            self.set_tamanho(proximo);
        }
    }

    fn diminuir_fonte(&mut self) {
        let anterior = match self.tamanho_fonte {
            TamanhoFonte::Pequena => TamanhoFonte::Pequena,
            TamanhoFonte::Media => TamanhoFonte::Pequena,
            TamanhoFonte::Grande => TamanhoFonte::Media,
            TamanhoFonte::ExtraGrande => TamanhoFonte::Grande,
        };
        if anterior != self.tamanho_fonte {
            self.set_tamanho(anterior);
        }
    }

    pub fn set_familia(&mut self, familia: FamiliaFonte) {
        self.familia_fonte = familia;
        let valor = match familia {
            FamiliaFonte::Serif => "serif",
            FamiliaFonte::Sans => "sans",
            FamiliaFonte::Mono => "mono",
        };
        self.salvar_configuracao(crate::data::models::chaves_config::FAMILIA_FONTE, valor); // `set_configuracao` tratado (#53)
        self.reapply_theme();
    }

    pub fn set_numeros(&mut self, mostrar: bool) {
        self.mostrar_numeros = mostrar;
        // `set_configuracao` não é `let _ = Result` (#53): falha é exibida.
        self.salvar_configuracao(
            crate::data::models::chaves_config::MOSTRAR_NUMEROS,
            if mostrar { "true" } else { "false" },
        );
    }

    /// Polling de ~2 s do tema do SO, somente quando `Sistema` está selecionado.
    fn atualizar_tema_sistema(&mut self) {
        if self.tema != Tema::Sistema {
            return;
        }
        let agora = Instant::now();
        if self
            .ultima_verificacao_tema
            .is_some_and(|ultima| agora.duration_since(ultima) < Duration::from_secs(2))
        {
            return;
        }
        self.ultima_verificacao_tema = Some(agora);
        let detectado = detectar_tema_sistema();
        if detectado != self.tema_sistema_efetivo {
            self.tema_sistema_efetivo = detectado;
            self.reapply_theme();
        }
    }

    /// Tentativa de recuperação do banco a partir do overlay de erro (#19).
    fn tentar_reabrir_banco(&mut self) {
        match SqliteBibliaService::abrir_com_progresso() {
            Ok((db, estado)) => {
                // #53: `configuracoes`/`livros` não são mascarados com
                // `unwrap_or_default()`. Em falha, preservamos o estado atual
                // da app, avisamos e não aplicamos defaults silenciosos.
                let cfg = match db.configuracoes() {
                    Ok(cfg) => cfg,
                    Err(erro) => {
                        self.set_status(format!(
                            "Banco reaberto, mas falha ao ler configurações: {erro}. Mantendo as atuais."
                        ));
                        // Não aplicar `Configuracoes::default()` por cima do usuário.
                        self.db = db;
                        return;
                    }
                };
                let livros = match db.livros() {
                    Ok(livros) => livros,
                    Err(erro) => {
                        self.set_status(format!(
                            "Banco reaberto, mas falha ao ler livros: {erro}. Mantendo os atuais."
                        ));
                        // Não zerar `self.livros` como se não houvesse dados.
                        self.livros.clone()
                    }
                };
                self.db = db;
                self.tema = cfg.tema;
                self.tamanho_fonte = cfg.tamanho_fonte;
                self.familia_fonte = cfg.familia_fonte;
                self.mostrar_numeros = cfg.mostrar_numeros;
                self.livros = livros;
                if self.livro_idx >= self.livros.len() {
                    self.livro_idx = 0;
                }
                if self.tema == Tema::Sistema {
                    self.tema_sistema_efetivo = detectar_tema_sistema();
                    self.ultima_verificacao_tema = Some(Instant::now());
                }
                self.erro_inicial = None;
                self.progresso_importacao = progresso_de(&estado);
                let pendente = self.progresso_importacao.is_some();
                self.pos_importacao_backup = pendente && cfg.backup_automatico;
                self.pos_importacao_notificar = pendente && cfg.notificacao_versiculo_dia;
                self.carregar_capitulo_avisando();
                self.recarregar_colecoes_avisando();
                self.reapply_theme();
                if !pendente {
                    self.set_status("Banco pronto");
                    if cfg.backup_automatico {
                        self.fazer_backup();
                    }
                    if cfg.notificacao_versiculo_dia {
                        self.notificar_versiculo_dia();
                    }
                }
            }
            Err(erro) => {
                self.erro_inicial = Some(mensagem_erro_banco(&erro));
                self.set_status("Ainda não foi possível abrir o banco.");
            }
        }
    }

    /// Overlay de falha de abertura do banco, com ações reais (#19).
    fn overlay_erro(&mut self, ctx: &egui::Context, erro: &str) {
        let mut tentar = false;
        let mut sair = false;
        egui::containers::Modal::new(egui::Id::unique("erro-inicial")).show(ctx, |ui| {
            ui.set_min_width(480.0);
            ui.set_max_width(560.0);
            ui.label(
                egui::RichText::new(pt::NAO_FOI_POSSIVEL_ABRIR_O_BANCO_DE_DADOS)
                    .size(19.0)
                    .strong(),
            );
            ui.add_space(12.0);
            ui.label(erro);
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if ui.button(pt::TENTAR_NOVAMENTE).clicked() {
                    tentar = true;
                }
                if ui.button(pt::SAIR).clicked() {
                    sair = true;
                }
            });
        });
        if tentar {
            self.tentar_reabrir_banco();
        }
        if sair {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Barra de menus egui equivalente à nativa do legado (#38).
    ///
    /// Limitação #38 (menu **nativo**): no eframe 0.31 o handle bruto da janela
    /// em `CreationContext` é `pub(crate)`. `eframe::Frame` implementa
    /// `HasWindowHandle`, mas anexar um menu `muda` exige chamadas `unsafe`
    /// específicas por plataforma — proibidas aqui por `unsafe_code = "forbid"` —
    /// e efetivamente substituiria o event loop do eframe, fora do escopo.
    /// Mantemos, portanto, a barra `egui::menu::bar` com handlers reais e os
    /// aceleradores de plataforma já implementados em `atalhos()`: Ctrl+N,
    /// Ctrl+F, Ctrl+Shift+A, Ctrl+Shift+T, F11 e Ctrl+Q.
    fn tratar_menu_nativo(&mut self, ctx: &egui::Context, evento: muda::MenuEvent) {
        match evento.id.as_ref() {
            "nova_anotacao" | "nav_anotacao" => {
                if let Some(id) = self.versiculo_atual_id() {
                    self.editar_anotacao(id, None);
                } else {
                    self.set_status("Abra um versículo antes de criar uma anotação.");
                }
            }
            "imprimir" => self.imprimir_capitulo(),
            "compartilhar" => {
                if let Some(id) = self.versiculo_atual_id() {
                    self.compartilhar_versiculo(id);
                } else {
                    self.set_status("Selecione um versículo para compartilhar.");
                }
            }
            // #147: destino escolhido no diálogo nativo (nada sobrescrito às cegas).
            "exportar" => match dialogo_salvar_exportacao("json", "JSON") {
                Some(caminho) => match self.db.exportar(&caminho) {
                    Ok(()) => self.set_status(format!("Exportado para {}", caminho.display())),
                    Err(erro) => self.set_status(format!(
                        "Não foi possível exportar para {}. ({erro})",
                        caminho.display()
                    )),
                },
                None => self.set_status("Exportação cancelada."),
            },
            // #121/#147: escolher o arquivo e confirmar (backup prévio antes).
            "importar" => match dialogo_abrir_importacao() {
                Some(caminho) => {
                    self.importacao_pendente = Some(caminho);
                }
                None => self.set_status("Importação cancelada."),
            },
            "sair" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            "copiar" => {
                if let Some(id) = self.versiculo_atual_id() {
                    self.copiar(id);
                } else {
                    self.set_status("Selecione um versículo para copiar.");
                }
            }
            "tema" => self.alternar_tema(),
            "fonte_mais" => self.aumentar_fonte(),
            "fonte_menos" => self.diminuir_fonte(),
            "fonte_padrao" => self.set_tamanho(TamanhoFonte::Media),
            "tela_cheia" => self.toggle_fullscreen(ctx),
            "modo_foco" => self.toggle_foco(),
            "sidebar" => self.toggle_sidebar(),
            "inicio" => self.navegar(Pagina::Inicio),
            "biblia" => self.navegar(Pagina::Biblia),
            "busca" | "nav_busca" => self.abrir_busca(),
            "favoritos" => self.navegar(Pagina::Favoritos),
            "anotacoes" => self.navegar(Pagina::Anotacoes),
            "historico" => self.navegar(Pagina::Historico),
            "configuracoes" => self.navegar(Pagina::Configuracoes),
            "referencia" => self.dialogo_referencia = true,
            "versiculo_dia" => match self.db.versiculo_dia() {
                Ok(Some((versiculo, _))) => self.abrir_versiculo(versiculo.id),
                Ok(None) => self.set_status("Não há versículos disponíveis."),
                Err(_) => self.set_status("Não foi possível consultar o versículo do dia."),
            },
            "atalhos" => self.atalhos = true,
            "sobre" => self.sobre = true,
            _ => {}
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Panel::top("barra-menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Arquivo", |ui| {
                    if ui.button(pt::NOVA_ANOTACAO).clicked() {
                        if let Some(id) = self.versiculo_atual_id() {
                            self.editar_anotacao(id, None);
                        } else {
                            self.set_status("Abra um versículo antes de criar uma anotação.");
                        }
                        ui.close();
                    }
                    if ui.button(pt::EXPORTAR_RETICENCIAS).clicked() {
                        match dialogo_salvar_exportacao("json", "JSON") {
                            Some(caminho) => match self.db.exportar(&caminho) {
                                Ok(()) => {
                                    self.set_status(format!("Exportado para {}", caminho.display()))
                                }
                                Err(erro) => self.set_status(format!(
                                    "Não foi possível exportar para {}. ({erro})",
                                    caminho.display()
                                )),
                            },
                            None => self.set_status("Exportação cancelada."),
                        }
                        ui.close();
                    }
                    if ui.button(pt::IMPORTAR_RETICENCIAS).clicked() {
                        // #121/#147: escolher o arquivo e confirmar (backup prévio).
                        match dialogo_abrir_importacao() {
                            Some(caminho) => {
                                self.importacao_pendente = Some(caminho);
                            }
                            None => self.set_status("Importação cancelada."),
                        }
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(pt::IMPRIMIR_CAPITULO).clicked() {
                        self.imprimir_capitulo();
                        ui.close();
                    }
                    if ui.button(pt::COMPARTILHAR_VERSICULO).clicked() {
                        if let Some(id) = self.versiculo_atual_id() {
                            self.compartilhar_versiculo(id);
                        } else {
                            self.set_status("Selecione um versículo para compartilhar.");
                        }
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(pt::SAIR).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        ui.close();
                    }
                });

                ui.menu_button("Editar", |ui| {
                    if ui.button(pt::COPIAR_VERSICULO).clicked() {
                        if let Some(id) = self.versiculo_atual_id() {
                            self.copiar(id);
                        } else {
                            self.set_status("Selecione um versículo para copiar.");
                        }
                        ui.close();
                    }
                });

                ui.menu_button("Visualizar", |ui| {
                    if ui.button(pt::ALTERNAR_TEMA).clicked() {
                        self.alternar_tema();
                        ui.close();
                    }
                    if ui.button(pt::AUMENTAR_FONTE).clicked() {
                        self.aumentar_fonte();
                        ui.close();
                    }
                    if ui.button(pt::DIMINUIR_FONTE).clicked() {
                        self.diminuir_fonte();
                        ui.close();
                    }
                    if ui.button(pt::FONTE_PADRAO).clicked() {
                        self.set_tamanho(TamanhoFonte::Media);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(pt::TELA_CHEIA).clicked() {
                        self.toggle_fullscreen(ctx);
                        ui.close();
                    }
                    if ui.button(pt::MODO_FOCO).clicked() {
                        self.toggle_foco();
                        ui.close();
                    }
                    ui.separator();
                    // #61 escala global ≥200% + reduce_motion
                    if ui.button(pt::AUMENTAR_ESCALA_GLOBAL).clicked() {
                        self.aumentar_escala_global();
                        ui.close();
                    }
                    if ui.button(pt::DIMINUIR_ESCALA_GLOBAL).clicked() {
                        self.diminuir_escala_global();
                        ui.close();
                    }
                    if ui.button(pt::ESCALA_100).clicked() {
                        self.resetar_escala_global();
                        ui.close();
                    }
                    if ui.button(pt::ESCALA_200).clicked() {
                        self.set_escala_global(2.0);
                        ui.close();
                    }
                    let rotulo_motion = if self.reduce_motion {
                        "Animações: desligadas"
                    } else {
                        "Animações: ligadas"
                    };
                    if ui.button(rotulo_motion).clicked() {
                        self.set_reduce_motion(!self.reduce_motion);
                        ui.close();
                    }
                    if ui.button(pt::ALTO_CONTRASTE).clicked() {
                        let novo = if self.tema_efetivo() == Tema::AltoContraste {
                            Tema::Claro
                        } else {
                            Tema::AltoContraste
                        };
                        self.set_tema(novo);
                        ui.close();
                    }
                    let rotulo = if self.sidebar_recolhida {
                        "Mostrar barra lateral"
                    } else {
                        "Recolher barra lateral"
                    };
                    if ui.button(rotulo).clicked() {
                        self.toggle_sidebar();
                        ui.close();
                    }
                });

                ui.menu_button("Navegação", |ui| {
                    for pagina in [
                        Pagina::Inicio,
                        Pagina::Biblia,
                        Pagina::Busca,
                        Pagina::Favoritos,
                        Pagina::Anotacoes,
                        Pagina::Configuracoes,
                        Pagina::Historico,
                    ] {
                        let rotulo = crate::i18n::nome_pagina(pagina);
                        if ui.button(rotulo).clicked() {
                            self.navegar(pagina);
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button(pt::IR_PARA_REFERENCIA_RETICENCIAS).clicked() {
                        self.dialogo_referencia = true;
                        ui.close();
                    }
                    if ui.button(pt::PAGINA_VERSICULO_DIA).clicked() {
                        match self.db.versiculo_dia() {
                            Ok(Some((versiculo, _))) => self.abrir_versiculo(versiculo.id),
                            Ok(None) => self.set_status("Não há versículos disponíveis."),
                            Err(_) => {
                                self.set_status("Não foi possível consultar o versículo do dia.")
                            }
                        }
                        ui.close();
                    }
                });

                ui.menu_button("Ajuda", |ui| {
                    if ui.button(pt::ATALHOS).clicked() {
                        self.atalhos = true;
                        ui.close();
                    }
                    if ui.button(pt::SOBRE).clicked() {
                        self.sobre = true;
                        ui.close();
                    }
                });
            });
        });
    }

    /// Id do `ScrollArea`: estável por página e por capítulo (#18).
    fn id_scroll(&self) -> String {
        match self.pagina {
            Pagina::Inicio => "tela-inicio".to_owned(),
            Pagina::Biblia => format!(
                "tela-biblia-{}-{}",
                self.livro_atual().map(|l| l.id).unwrap_or(0),
                self.capitulo
            ),
            Pagina::Busca => "tela-busca".to_owned(),
            Pagina::Favoritos => "tela-favoritos".to_owned(),
            Pagina::Anotacoes => "tela-anotacoes".to_owned(),
            Pagina::Configuracoes => "tela-configuracoes".to_owned(),
            Pagina::Historico => "tela-historico".to_owned(),
            Pagina::VersiculoDia => "tela-versiculo-do-dia".to_owned(),
            Pagina::Planos => "tela-planos".to_owned(),
        }
    }

    fn atalhos(&mut self, ctx: &egui::Context) {
        // O overlay de erro do banco captura a interação.
        if self.erro_inicial.is_some() {
            return;
        }

        let ctrl = egui::Modifiers::CTRL;
        let ctrl_shift = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;

        // Ordem importa: `consume_key` ignora SHIFT extra na correspondência
        // lógica, então Ctrl+Shift+T deve ser verificado antes de qualquer Ctrl+T.
        if ctx.input_mut(|i| i.consume_key(ctrl_shift, egui::Key::T)) {
            self.alternar_tema();
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::Equals)) {
            self.aumentar_fonte();
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::Minus)) {
            self.diminuir_fonte();
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::Num0)) {
            self.set_tamanho(TamanhoFonte::Media);
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::K)) {
            self.abrir_busca();
        }
        // Aceleradores do menu legado (#38).
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::F)) {
            self.navegar(Pagina::Busca);
        }
        if ctx.input_mut(|i| i.consume_key(ctrl_shift, egui::Key::A)) {
            self.navegar(Pagina::Anotacoes);
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::N))
            && !self.sobre
            && !self.atalhos
            && !self.dialogo_referencia
            && self.editor.is_none()
        {
            if let Some(id) = self.versiculo_atual_id() {
                self.editar_anotacao(id, None);
            }
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::Q)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::G)) {
            self.dialogo_referencia = true;
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::B)) {
            self.navegar(Pagina::Biblia);
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::D)) {
            self.navegar(Pagina::Favoritos);
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::Home)) {
            self.navegar(Pagina::Inicio);
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::Comma)) {
            self.navegar(Pagina::Configuracoes);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11)) {
            self.toggle_fullscreen(ctx);
        }

        // #21/#39: Esc fecha somente o overlay do topo da pilha.
        // Com o editor aberto, o evento é deixado para `ui::overlays::ui`,
        // que sabe confirmar alterações não salvas antes de descartar.
        if self.editor.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if self.seletor_livros {
                self.seletor_livros = false;
            } else if self.dialogo_referencia {
                self.dialogo_referencia = false;
            } else if self.sobre {
                self.sobre = false;
            } else if self.atalhos {
                self.atalhos = false;
            } else if self.modo_foco {
                self.toggle_foco();
            }
        }

        // Atalhos de leitura só quando nenhum campo/modal está aberto (#21).
        let sem_modais = !self.sobre
            && !self.atalhos
            && !self.dialogo_referencia
            && self.editor.is_none()
            && !self.seletor_livros;
        let sem_foco = ctx.memory(|m| m.focused().is_none());
        if sem_foco && sem_modais && self.pagina == Pagina::Biblia {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, self.atalho_proximo_capitulo))
            {
                self.proximo_capitulo();
            }
            if ctx
                .input_mut(|i| i.consume_key(egui::Modifiers::NONE, self.atalho_capitulo_anterior))
            {
                self.capitulo_anterior();
            }
            // #182: ↑/↓ movem a seleção (↓ sem seleção → primeiro;
            // ↑ sem seleção → último) e rolam até ela (discreto, uma vez).
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
                let numeros: Vec<i32> = self.versiculos.iter().map(|v| v.numero).collect();
                if let Some(n) = proximo_versiculo_selecionado(self.versiculo_sel, &numeros, true) {
                    self.versiculo_sel = Some(n);
                    self.scroll_pendente = true;
                    self.destaque_versiculo = None;
                    self.ui.biblia_janela_ancora = None;
                }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
                let numeros: Vec<i32> = self.versiculos.iter().map(|v| v.numero).collect();
                if let Some(n) = proximo_versiculo_selecionado(self.versiculo_sel, &numeros, false)
                {
                    self.versiculo_sel = Some(n);
                    self.scroll_pendente = true;
                    self.destaque_versiculo = None;
                    self.ui.biblia_janela_ancora = None;
                }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F)) {
                if let Some(id) = self.versiculo_id_selecionado() {
                    self.toggle_favorito(id);
                }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::N)) {
                if let Some(id) = self.versiculo_id_selecionado() {
                    self.editar_anotacao(id, None);
                }
            }
        }
    }

    /// App determinístico para o harness de UI (#28): banco em memória, tema
    /// claro, página Início e nenhuma variável de ambiente de demonstração.
    #[cfg(test)]
    pub fn novo_para_teste(ctx: &egui::Context) -> Self {
        // #129: template semeado uma vez; não reimporta a Bíblia por teste.
        let db = SqliteBibliaService::open_in_memory_from_template()
            .expect("o banco em memória deve estar disponível nos testes");
        let cfg = Configuracoes::default();
        theme::install_fonts(ctx);
        theme::apply(
            ctx,
            Tema::Claro,
            cfg.tamanho_fonte,
            cfg.familia_fonte,
            false,
        );

        let mut app = Self {
            db,
            pagina: Pagina::Inicio,
            tema: Tema::Claro,
            tamanho_fonte: cfg.tamanho_fonte,
            familia_fonte: cfg.familia_fonte,
            mostrar_numeros: cfg.mostrar_numeros,
            livros: Vec::new(),
            livro_idx: 0,
            capitulo: 1,
            versiculo_sel: None,
            versiculos: Vec::new(),
            capitulo_lido: false,
            favoritos_ids: std::collections::HashSet::new(),
            marcadores_trecho: Vec::new(),
            busca_termo: String::new(),
            busca_resultados: Vec::new(),
            busca_livro: None,
            busca_testamento: None,
            busca_modo: crate::data::models::ModoBusca::default(),
            busca_distancia: 5,
            atalho_proximo_capitulo: egui::Key::ArrowRight,
            atalho_capitulo_anterior: egui::Key::ArrowLeft,
            busca_executada: false,
            busca_pendente: None,
            busca_pagina: 1,
            busca_limite: crate::data::models::LIMITE_BUSCA_PADRAO,
            busca_total: 0,
            busca_total_paginas: 1,
            busca_escopo: EscopoBusca::Versiculos,
            favoritos: Vec::new(),
            favoritos_termo: String::new(),
            anotacoes: Vec::new(),
            anotacoes_termo: String::new(),
            editor: None,
            seletor_livros: false,
            status: None,
            sobre: false,
            atalhos: false,
            erro_inicial: None,
            native_menu: crate::native_menu::NativeMenu::new(),
            native_menu_iniciado: false,
            reduce_motion: false,
            escala_global: 1.0,
            scroll_pendente: false,
            destaque_versiculo: None,
            ultimo_anuncio_pagina: None,
            ultimo_anuncio_capitulo: None,
            foco_busca: false,
            // #55: lido no startup; o valor salvo é restaurado logo após
            // `carregar_capitulo()` na sessão persistida.
            sidebar_recolhida: false,
            dialogo_referencia: false,
            referencia_termo: String::new(),
            referencias_cruzadas: Vec::new(),
            referencias_cruzadas_versiculo: None,
            modo_foco: false,
            ui: crate::ui::EstadoUi::default(),
            rolagem: egui::Vec2::ZERO,
            rolagem_pendente: None,
            progresso_importacao: None,
            pos_importacao_backup: false,
            pos_importacao_notificar: false,
            tema_sistema_efetivo: Tema::Claro,
            ultima_verificacao_tema: None,
            temp_pdfs: Vec::new(),
            ultimo_id_scroll: None,
            cache_versao: 0,
            cache_telas: std::collections::HashMap::new(),
            cache_versiculo_dia: None,
            importacao_pendente: None,
            confirmar_fecho: false,
            fecho_confirmado: false,
            cores_favoritos: std::collections::HashMap::new(),
            titulo_janela: String::new(),
            ultima_checagem_notificacoes: Instant::now(),
            notificado_versiculo_dia: None,
            notificado_plano_dia: None,
            tempo_leitura_pendente: 0,
            ultimo_tick_leitura: Instant::now(),
            fala_processo: None,
            ctx: ctx.clone(),
        };
        app.livros = app
            .db
            .livros()
            .expect("livros no banco em memória devem estar disponíveis");
        app.carregar_capitulo_avisando();
        app.recarregar_colecoes_avisando();
        app
    }
}

impl BibliaApp {
    /// Estado de sessão atual a persistir (#55).
    pub fn sessao_salva(&self) -> SessaoSalva {
        SessaoSalva {
            pagina: self.pagina,
            versiculo_sel: self.versiculo_sel,
            rolagem: [self.rolagem.x, self.rolagem.y],
            sidebar_recolhida: self.sidebar_recolhida,
        }
    }

    /// Restaura sessão persistida no startup (#55).
    pub fn aplicar_sessao(&mut self, sessao: SessaoSalva) {
        self.pagina = sessao.pagina;
        // `sidebar_recolhida` lido no startup (#42/#55).
        self.sidebar_recolhida = sessao.sidebar_recolhida;
        // Versículo persistido; valida contra o capítulo já carregado.
        self.versiculo_sel = sessao
            .versiculo_sel
            .filter(|n| *n >= 1 && (*n as usize) <= self.versiculos.len());
        self.rolagem = egui::vec2(sessao.rolagem[0], sessao.rolagem[1]);
        // Reaplica a rolagem no primeiro frame depois da restauração.
        self.rolagem_pendente = Some(self.rolagem);
    }
}

impl eframe::App for BibliaApp {
    /// Persiste sessão (#55): página, versículo, rolagem, barra lateral.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let sessao = self.sessao_salva();
        if let Ok(json) = serde_json::to_string(&sessao) {
            storage.set_string(SESSAO_KEY, json);
        }
        storage.flush();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // #141: fechar a janela com rascunho não salvo pede confirmação de
        // descarte em vez de perder o texto digitado.
        if !self.fecho_confirmado
            && self.rascunho_editor_sujo()
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirmar_fecho = true;
        }
        // Rodada 2 (#151/#152/#153/#154/#155): título dinâmico, arquivos
        // soltos, tempo de leitura + notificações agendadas, fim do TTS.
        self.atualizar_titulo_janela(&ctx);
        self.atualizar_fala();
        self.ticar_leitura_e_notificacoes();
        let soltos: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !soltos.is_empty() {
            self.receber_arquivos_soltos(&soltos);
        }
        self.atualizar_tema_sistema();
        // #41: um passo por frame; os atalhos ficam suspensos durante a
        // importação para que nenhuma ação do usuário interrompa o processo.
        if self.progresso_importacao.is_some() {
            self.avancar_importacao(&ctx);
        } else {
            self.atalhos(&ctx);
        }

        if self
            .status
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(3))
        {
            self.status = None;
        }
        if self
            .busca_pendente
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(500))
        {
            self.executar_busca();
        }

        // Menu nativo (#38): inicializa uma vez; no Linux mantém fallback egui.
        // #53/#63: `init_for_frame` devolve `Result<(), String>`; não usamos
        // `let _ = Result`. Falha vira aviso não-bloqueante; `active` segue
        // `false` no Linux (fallback egui) sem derrubar a UI.
        if !self.native_menu_iniciado {
            match self.native_menu.init_for_frame(frame) {
                Ok(()) => {}
                Err(erro) => {
                    self.set_status(format!(
                        "Menu nativo indisponível ({erro}); usando o menu da aplicação."
                    ));
                }
            }
            self.native_menu_iniciado = true;
        }
        for evento in crate::native_menu::drain_events() {
            self.tratar_menu_nativo(&ctx, evento);
        }

        if !self.modo_foco {
            if !self.native_menu.active {
                self.menu(ui, &ctx);
            }

            if !self.sidebar_recolhida {
                egui::Panel::left("navegacao")
                    .resizable(false)
                    .exact_size(220.0)
                    .show(ui, |ui| {
                        ui::sidebar::ui(ui, self);
                    });
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            if self.modo_foco {
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 150.0).max(0.0));
                    if ui.button(pt::SAIR_DO_MODO_FOCO).clicked() {
                        self.toggle_foco();
                    }
                });
            }
            // #18: id por página, com sufixo do capítulo na Bíblia: a rolagem
            // sobrevive a trocas de tema e reinicia ao trocar de capítulo.
            // #63: ids por capítulo (`tela-biblia-{livro}-{cap}`) NÃO podem
            // acumular para sempre em `egui::Memory`; guardamos o id usado e
            // removemos seu `scroll_area::State` quando a rolagem troca.
            // #63: ids por capítulo NÃO acumulam em `egui::Memory`.
            // #55: rolagem rastreada/persistida; `rolagem_pendente` reaplicada 1x.
            let id_scroll = self.id_scroll();
            let mut area = egui::ScrollArea::vertical().id_salt(id_scroll);
            if let Some(offset) = self.rolagem_pendente.take() {
                area = area.scroll_offset(offset);
            }
            let output = area.show(ui, |ui| match self.pagina {
                Pagina::Inicio => ui::inicio::ui(ui, self),
                Pagina::Biblia => ui::biblia::ui(ui, self),
                Pagina::Busca => ui::busca::ui(ui, self),
                Pagina::Favoritos => ui::favoritos::ui(ui, self),
                Pagina::Anotacoes => ui::anotacoes::ui(ui, self),
                Pagina::Configuracoes => ui::configuracoes::ui(ui, self),
                Pagina::Historico => ui::historico::ui(ui, self),
                Pagina::VersiculoDia => ui::versiculo_dia::ui(ui, self),
                Pagina::Planos => ui::planos::ui(ui, self),
            });
            self.rolagem = output.state.unclamped_offset();
            self.registrar_id_scroll(&ctx, output.id);
        });

        if self.progresso_importacao.is_some() {
            self.overlay_importacao(&ctx);
        } else {
            ui::overlays::ui(&ctx, self);
        }
        if let Some(erro) = self.erro_inicial.clone() {
            self.overlay_erro(&ctx, &erro);
        }
    }

    /// Shutdown (#55/#63): grava a sessão, desfaz registros globais, drena a
    /// fila `muda`, limpa `ScrollArea`s e remove PDFs temporários.
    fn on_exit(&mut self) {
        // #154/#155: encerra a fala e grava o tempo de leitura pendente.
        self.parar_fala();
        self.despejar_tempo_leitura();
        // #123: com a feature `persistence` o eframe também chama `save` no
        // RON de `persistence_path`; aqui mantemos o JSON próprio da sessão.
        let mut storage = ArquivoStorage::carregar(caminho_sessao());
        self.save(&mut storage);
        self.limpar_memoria_egui(&self.ctx.clone());
        // #63 (native_menu.rs não pode ser editado por este agente, mas a
        // chamada pública `muda::MenuEvent::set_event_handler` é de app.rs):
        // desliga o handler global e drena eventos pendentes.
        drop(muda::MenuEvent::set_event_handler(None));
        drop(crate::native_menu::drain_events());
        self.limpar_temp_pdfs();
    }
}

impl BibliaApp {
    /// #63: remove o `scroll_area::State` do id anterior quando a rolagem troca,
    /// evitando crescimento indefinido de `egui::Memory`.
    pub(crate) fn registrar_id_scroll(&mut self, ctx: &egui::Context, id: egui::Id) {
        if self.ultimo_id_scroll == Some(id) {
            return;
        }
        if let Some(anterior) = self.ultimo_id_scroll.take() {
            remover_estado_scroll(ctx, anterior);
        }
        self.ultimo_id_scroll = Some(id);
    }

    /// #63: na saída, remove estado de rolagem e drena o que restou.
    fn limpar_memoria_egui(&mut self, ctx: &egui::Context) {
        if let Some(anterior) = self.ultimo_id_scroll.take() {
            remover_estado_scroll(ctx, anterior);
        }
    }

    /// #63: best-effort cleanup de PDFs temporários (não mascara: registra).
    fn limpar_temp_pdfs(&mut self) {
        for caminho in self.temp_pdfs.drain(..) {
            if let Err(erro) = std::fs::remove_file(&caminho) {
                // Já removido pelo leitor/usuário ou aberto: não é fatal, mas
                // não silenciamos. Nunca `let _ = Result` (#53).
                if erro.kind() != std::io::ErrorKind::NotFound {
                    eprintln!(
                        "Bíblia Sagrada: não foi possível remover PDF temporário {}: {erro}",
                        caminho.display()
                    );
                }
            }
        }
    }
}

/// #63: `egui::containers::scroll_area::State` persistido sob `id`.
pub(crate) fn remover_estado_scroll(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.remove::<egui::containers::scroll_area::State>(id));
}

/// Envia uma notificação nativa (#109): `notify-rust` primeiro; no Linux, se
/// o D-Bus falhar, tenta `notify-send`. Best-effort: `Err` só quando nenhum
/// backend respondeu — quem chama registra, nunca trava o app.
fn notificar_sistema(titulo: &str, corpo: &str) -> std::result::Result<(), String> {
    if notify_rust::Notification::new()
        .summary(titulo)
        .body(corpo)
        .show()
        .is_ok()
    {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    if notify_send_fallback(titulo, corpo) {
        return Ok(());
    }
    Err("nenhum backend de notificação do sistema respondeu".to_string())
}

/// Fallback Linux via `notify-send` (#109); `false` se o binário não existe
/// ou sai com erro.
#[cfg(target_os = "linux")]
fn notify_send_fallback(titulo: &str, corpo: &str) -> bool {
    std::process::Command::new("notify-send")
        .arg(titulo)
        .arg(corpo)
        .status()
        .map(|st| st.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod sessao_tests {
    use super::*;

    #[test]
    fn sessao_serializa_e_restaura() {
        let sessao = SessaoSalva {
            pagina: Pagina::Biblia,
            versiculo_sel: Some(3),
            rolagem: [0.0, 123.5],
            sidebar_recolhida: true,
        };
        let json = serde_json::to_string(&sessao).expect("serializa");
        let back: SessaoSalva = serde_json::from_str(&json).expect("desserializa");
        assert_eq!(back.pagina, Pagina::Biblia);
        assert_eq!(back.versiculo_sel, Some(3));
        assert_eq!(back.rolagem, [0.0, 123.5]);
        assert!(back.sidebar_recolhida);
    }

    #[test]
    fn sessao_padrao_tolera_campos_ausentes() {
        let back: SessaoSalva = serde_json::from_str("{}").expect("defaults");
        assert_eq!(back.pagina, Pagina::Inicio);
        assert_eq!(back.versiculo_sel, None);
        assert_eq!(back.rolagem, [0.0, 0.0]);
        assert!(!back.sidebar_recolhida);
    }

    #[test]
    fn aplicar_sessao_restaura_e_valida() {
        let ctx = egui::Context::default();
        let mut app = BibliaApp::novo_para_teste(&ctx);
        app.aplicar_sessao(SessaoSalva {
            pagina: Pagina::Anotacoes,
            versiculo_sel: Some(99999), // fora do capítulo -> None
            rolagem: [1.0, 77.0],
            sidebar_recolhida: true,
        });
        assert_eq!(app.pagina, Pagina::Anotacoes);
        assert!(app.sidebar_recolhida);
        assert_eq!(app.versiculo_sel, None);
        assert_eq!(app.rolagem, egui::vec2(1.0, 77.0));
        assert_eq!(app.rolagem_pendente, Some(egui::vec2(1.0, 77.0)));
        // sessao_salva reflete o estado atual
        let s = app.sessao_salva();
        assert_eq!(s.pagina, Pagina::Anotacoes);
        assert!(s.sidebar_recolhida);
    }
}
