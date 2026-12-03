//! Estado global e comportamentos do aplicativo.

use crate::data::models::{
    BibliaError, Configuracoes, EstadoImportacao, Estatisticas, FamiliaFonte, Historico,
    HistoricoVersiculo, ResultadoBusca, TamanhoFonte, Tema, Versiculo,
};
use crate::data::service::SqliteBibliaService;
use crate::{theme, ui, util};
use eframe::egui;
use std::collections::HashMap;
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

/// Arquivo padrão de exportação/importação (sem diálogo nativo novo).
fn caminho_exportacao() -> PathBuf {
    let base = dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default();
    base.join("biblia-sagrada-export.json")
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pagina {
    Inicio,
    Biblia,
    Busca,
    Favoritos,
    Anotacoes,
    Configuracoes,
    /// Histórico de capítulos e versículos visitados (#30).
    Historico,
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
            _ => None,
        }
    }

    pub fn titulo(&self) -> &'static str {
        match self {
            Self::Inicio => "Início",
            Self::Biblia => "Bíblia",
            Self::Busca => "Buscar",
            Self::Favoritos => "Favoritos",
            Self::Anotacoes => "Anotações",
            Self::Configuracoes => "Configurações",
            Self::Historico => "Histórico",
        }
    }
}

#[derive(Debug, Clone)]
pub struct EditorAnotacao {
    pub versiculo_id: i64,
    pub id: Option<i64>,
    pub titulo: String,
    pub conteudo: String,
}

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
    pub favoritos_ids: Vec<i64>,
    pub busca_termo: String,
    pub busca_resultados: Vec<ResultadoBusca>,
    pub busca_livro: Option<i64>,
    pub busca_testamento: Option<crate::data::models::Testamento>,
    pub busca_exata: bool,
    pub busca_executada: bool,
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
    /// `Ctrl+K` pede ao campo de busca que assuma o foco (#21).
    pub foco_busca: bool,
    /// Barra lateral recolhida pelo usuário (#42).
    pub sidebar_recolhida: bool,
    /// Modal "Ir para referência" (#44).
    pub dialogo_referencia: bool,
    pub referencia_termo: String,
    /// Leitura sem barra lateral nem ações (#42).
    pub modo_foco: bool,
    /// `(livros importados, total de livros)` enquanto a primeira importação
    /// do KJA acontece em segundo plano (#41). `None` = banco pronto.
    pub progresso_importacao: Option<(usize, usize)>,
    /// Ações que dependem de versículos e só rodam depois da importação (#41).
    pos_importacao_backup: bool,
    pos_importacao_notificar: bool,
    /// Resultado efetivo da detecção do tema do SO quando `tema == Sistema`.
    tema_sistema_efetivo: Tema,
    ultima_verificacao_tema: Option<Instant>,
    ctx: egui::Context,
    // --- Caches por frame (#56) -------------------------------------------
    //
    // Antes, cada página reconsultava o SQLite (e clonava o resultado) a cada
    // repaint. Agora os dados são lidos uma vez e revalidados só em mutação;
    // a UI lê por referência, sem `.clone()` por frame.
    /// Últimos 20 capítulos (`historico()`), invalidado em mutação.
    pub historico: Vec<Historico>,
    /// Últimos 20 versículos visitados (`historico_versiculos()`).
    pub historico_versiculos: Vec<HistoricoVersiculo>,
    /// Trecho (1ª linha truncada) do primeiro versículo de cada capítulo em
    /// `historico`, para a página Histórico sem `versiculos(...)` por frame.
    historico_trechos: HashMap<(i64, i32), String>,
    /// Snapshot das configurações (`configuracoes()`), invalidado em mutação.
    pub configuracoes: Configuracoes,
    /// `versiculo_dia`, recalculado no máximo uma vez por dia por sessão.
    versiculo_dia_cache: Option<(Versiculo, String)>,
    /// Dia (`Local::today`) do cálculo em `versiculo_dia_cache`.
    versiculo_dia_dia: Option<chrono::NaiveDate>,
    /// `estatisticas()`, invalidado em mutação; `COUNT(*)` não roda por frame.
    estatisticas_cache: Option<Estatisticas>,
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

        let cfg: Configuracoes = db.configuracoes().unwrap_or_default();
        let progresso_importacao = progresso_de(&estado_importacao);
        let importacao_pendente = progresso_importacao.is_some();
        let livros = db.livros().unwrap_or_default();
        let historico = db.historico().unwrap_or_default();
        let tema_sistema_efetivo = detectar_tema_sistema();
        let status = if erro_inicial.is_none() && !importacao_pendente {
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
            favoritos_ids: Vec::new(),
            busca_termo: String::new(),
            busca_resultados: Vec::new(),
            busca_livro: None,
            busca_testamento: None,
            busca_exata: false,
            busca_executada: false,
            busca_pendente: None,
            favoritos: Vec::new(),
            favoritos_termo: String::new(),
            anotacoes: Vec::new(),
            anotacoes_termo: String::new(),
            editor: None,
            seletor_livros: false,
            status,
            sobre: false,
            atalhos: false,
            erro_inicial,
            native_menu: crate::native_menu::NativeMenu::new(),
            native_menu_iniciado: false,
            foco_busca: false,
            sidebar_recolhida: false,
            dialogo_referencia: false,
            referencia_termo: String::new(),
            modo_foco: false,
            progresso_importacao,
            pos_importacao_backup: importacao_pendente && cfg.backup_automatico,
            pos_importacao_notificar: importacao_pendente && cfg.notificacao_versiculo_dia,
            tema_sistema_efetivo,
            ultima_verificacao_tema: Some(Instant::now()),
            ctx: cc.egui_ctx.clone(),
            historico: Vec::new(),
            historico_versiculos: Vec::new(),
            historico_trechos: HashMap::new(),
            configuracoes: cfg.clone(),
            versiculo_dia_cache: None,
            versiculo_dia_dia: None,
            estatisticas_cache: None,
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

        app.carregar_capitulo();
        app.recarregar_colecoes();
        theme::apply(
            &app.ctx,
            app.tema_efetivo(),
            app.tamanho_fonte,
            app.familia_fonte,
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
        }

        // Modo de demonstração para capturas de tela: dados de exemplo e tela inicial escolhida.
        if std::env::var_os("BIBLIA_DEMO").is_some() {
            if let Ok(tema) = std::env::var("BIBLIA_DEMO_TEMA") {
                match tema.trim().to_ascii_lowercase().as_str() {
                    "claro" | "light" => app.set_tema(Tema::Claro),
                    "escuro" | "dark" => app.set_tema(Tema::Escuro),
                    _ => {}
                }
            }
            app.semear_demo();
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
            Err(_) => self.set_status("Não foi possível criar o backup automático."),
        }
    }

    /// Aviso in-app + notificação nativa do versículo do dia (#32).
    ///
    /// A notificação é best-effort: em ambiente headless ou sem permissão o
    /// erro é silenciado e o status in-app continua disponível.
    fn notificar_versiculo_dia(&mut self) {
        // #56: usa o `versiculo_dia` cacheado (no máximo uma consulta/dia).
        // Extrai strings próprias antes de mutar `self`.
        self.atualizar_versiculo_dia();
        let dados = self.versiculo_dia().map(|(versiculo, nome)| {
            (
                util::referencia(nome, versiculo.capitulo, versiculo.numero),
                util::truncar(&versiculo.texto, 90),
            )
        });
        if let Some((referencia, trecho)) = dados {
            self.set_status(format!("Versículo do dia: {} — {}", referencia, trecho));
            let texto = format!("{referencia} — {trecho}");
            let _ = notify_rust::Notification::new()
                .summary("Versículo do dia")
                .body(&texto)
                .show();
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
                self.set_status("Não foi possível concluir a importação da Bíblia.");
            }
        }
        // A janela permanece responsiva enquanto os lotes são importados.
        ctx.request_repaint();
    }

    /// Carrega livros/capítulo e dispara as ações pendentes ao terminar (#41).
    fn finalizar_importacao(&mut self) {
        // #56: dados base mudaram; invalida `versiculo_dia`/`estatisticas`.
        self.invalidar_caches_dados();
        self.livros = self.db.livros().unwrap_or_default();
        if let Some(ultimo) = self.db.historico().unwrap_or_default().first() {
            if let Some(idx) = self.livros.iter().position(|l| l.id == ultimo.livro_id) {
                self.livro_idx = idx;
                self.capitulo = ultimo.capitulo.max(1);
            }
        }
        self.carregar_capitulo();
        self.recarregar_colecoes();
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
        egui::containers::Modal::new(egui::Id::new("importacao-biblia")).show(ctx, |ui| {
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
        if self.db.favoritos().map(|v| v.len()).unwrap_or(0) == 0 {
            if let Ok(resultados) = self.db.buscar("Deus", None, None, false) {
                for r in resultados.iter().take(3) {
                    let _ = self.db.toggle_favorito(r.versiculo_id);
                }
                if let Some(r) = resultados.first() {
                    let _ = self.db.salvar_anotacao(
                        r.versiculo_id,
                        "Reflexão",
                        "A palavra de Deus é lâmpada para os meus pés e luz para o meu caminho.",
                    );
                }
            }
        }
        // Deixe o histórico de versículos visível nas capturas de tela.
        if self.db.historico_versiculos().map(|v| v.len()).unwrap_or(0) == 0 {
            if let Ok(resultados) = self.db.buscar("Deus", None, None, false) {
                for r in resultados.iter().take(3) {
                    let _ = self.db.registrar_versiculo(r.versiculo_id);
                }
            }
        }
        self.recarregar_colecoes();
        self.recarregar_historico();
        self.invalidar_caches_dados();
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
                self.set_status("Não foi possível consultar referências. Tente novamente.");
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
        if self
            .db
            .set_configuracao("sidebar_recolhida", valor)
            .is_err()
        {
            self.set_status("Não foi possível salvar a preferência da barra lateral.");
        }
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
            Tema::Escuro | Tema::Sistema => Tema::Claro,
        };
        self.set_tema(proximo);
    }

    pub fn navegar(&mut self, pagina: Pagina) {
        self.pagina = pagina;
        if pagina != Pagina::Busca {
            self.foco_busca = false;
        }
        match pagina {
            Pagina::Biblia => {
                if self.versiculos.is_empty() {
                    self.carregar_capitulo();
                }
            }
            Pagina::Favoritos | Pagina::Anotacoes => self.recarregar_colecoes(),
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

    pub fn carregar_capitulo(&mut self) {
        // Sem `.cloned()` por frame: lê só os campos necessários por valor (#56).
        let Some((livro_id, capitulos_total)) =
            self.livro_atual().map(|l| (l.id, l.capitulos_total))
        else {
            self.versiculos.clear();
            return;
        };
        if self.capitulo < 1 {
            self.capitulo = 1;
        }
        if self.capitulo > capitulos_total {
            self.capitulo = capitulos_total;
        }
        self.versiculos = self
            .db
            .versiculos(livro_id, self.capitulo)
            .unwrap_or_default();
        if let Some(n) = self.versiculo_sel {
            if n as usize > self.versiculos.len() {
                self.versiculo_sel = None;
            }
        }
        self.favoritos_ids = self.favoritos.iter().map(|f| f.versiculo_id).collect();
        let _ = self.db.registrar_historico(livro_id, self.capitulo);
        // #56: histórico cacheado é revalidado após a mutação.
        self.recarregar_historico();
    }

    pub fn ir_para(&mut self, livro_id: i64, capitulo: i32, versiculo: Option<i32>) {
        if let Some(idx) = self.livros.iter().position(|l| l.id == livro_id) {
            self.livro_idx = idx;
        }
        self.capitulo = capitulo.max(1);
        self.versiculo_sel = versiculo;
        self.seletor_livros = false;
        self.carregar_capitulo();
        // #34: o registro do versículo acontece apenas em `abrir_versiculo`.
        self.navegar(Pagina::Biblia);
    }

    pub fn abrir_versiculo(&mut self, versiculo_id: i64) {
        match self.db.versiculo(versiculo_id) {
            Ok(Some((v, _livro_nome))) => {
                let cap = v.capitulo;
                let num = v.numero;
                let _ = self.db.registrar_versiculo(versiculo_id);
                self.ir_para(v.livro_id, cap, Some(num));
                let referencia = {
                    let abreviacao = self
                        .livros
                        .get(self.livro_idx)
                        .map(|l| l.abreviacao.as_str())
                        .unwrap_or_default();
                    util::referencia(abreviacao, cap, num)
                };
                // #56: `historico_versiculos` cacheado revalidado após a mutação.
                self.recarregar_historico();
                self.set_status(format!("Versículo {referencia} aberto"));
            }
            _ => self.set_status("Não foi possível abrir este versículo."),
        }
    }

    pub fn proximo_capitulo(&mut self) {
        // Sem `.cloned()` por frame: lê só `capitulos_total` por valor (#56).
        let Some(capitulos_total) = self.livro_atual().map(|l| l.capitulos_total) else {
            return;
        };
        if self.capitulo < capitulos_total {
            self.capitulo += 1;
            self.versiculo_sel = None;
            self.carregar_capitulo();
        }
    }

    pub fn capitulo_anterior(&mut self) {
        if self.capitulo > 1 {
            self.capitulo -= 1;
            self.versiculo_sel = None;
            self.carregar_capitulo();
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    /// Revalida os caches por frame (#56): favoritos + anotações + estatísticas.
    pub fn recarregar_colecoes(&mut self) {
        self.favoritos = self.db.favoritos().unwrap_or_default();
        self.anotacoes = self.db.anotacoes().unwrap_or_default();
        self.favoritos_ids = self.favoritos.iter().map(|f| f.versiculo_id).collect();
        self.estatisticas_cache = None;
    }

    /// Revalida os caches de histórico por frame (#56), inclusive os trechos.
    pub fn recarregar_historico(&mut self) {
        self.historico = self.db.historico().unwrap_or_default();
        self.historico_versiculos = self.db.historico_versiculos().unwrap_or_default();
        self.historico_trechos.clear();
        for h in &self.historico {
            let trecho = self
                .db
                .versiculos(h.livro_id, h.capitulo)
                .ok()
                .and_then(|v| v.first().map(|x| util::truncar(&x.texto, 110)))
                .unwrap_or_else(|| "Abra o capítulo para ler o texto.".to_owned());
            self.historico_trechos
                .insert((h.livro_id, h.capitulo), trecho);
        }
        self.estatisticas_cache = None;
    }

    /// Trecho cacheado do primeiro versículo de um capítulo no histórico (#56).
    pub fn historico_trecho(&self, livro_id: i64, capitulo: i32) -> &str {
        self.historico_trechos
            .get(&(livro_id, capitulo))
            .map(String::as_str)
            .unwrap_or("Abra o capítulo para ler o texto.")
    }

    /// Remove um capítulo do histórico e revalida o cache (#30/#56).
    pub fn remover_historico(&mut self, id: i64) {
        match self.db.remover_historico(id) {
            Ok(()) => self.set_status("Capítulo removido do histórico."),
            Err(e) => self.set_status(format!("Não foi possível remover o capítulo: {e}")),
        }
        self.recarregar_historico();
    }

    /// Remove um versículo visitado e revalida o cache (#30/#56).
    pub fn remover_historico_versiculo(&mut self, id: i64) {
        match self.db.remover_historico_versiculo(id) {
            Ok(()) => self.set_status("Versículo removido do histórico."),
            Err(e) => self.set_status(format!("Não foi possível remover o versículo: {e}")),
        }
        self.recarregar_historico();
    }

    /// Limpa o histórico e revalida o cache (#30/#56).
    pub fn limpar_historico(&mut self) {
        match self.db.limpar_historico() {
            Ok(()) => self.set_status("Histórico limpo."),
            Err(e) => self.set_status(format!("Não foi possível limpar o histórico: {e}")),
        }
        self.recarregar_historico();
    }

    /// Remove uma anotação e revalida o cache (#56).
    pub fn remover_anotacao(&mut self, id: i64) {
        match self.db.remover_anotacao(id) {
            Ok(()) => {
                self.set_status("Anotação removida.");
                self.recarregar_colecoes();
            }
            Err(e) => self.set_status(format!("Não foi possível remover a anotação: {}", e)),
        }
    }

    /// `set_configuracao` no banco + revalida o cache de configurações (#56).
    pub fn set_configuracao(&mut self, chave: &str, valor: &str) {
        if self.db.set_configuracao(chave, valor).is_ok() {
            self.configuracoes = self.db.configuracoes().unwrap_or_default();
        }
    }

    /// `estatisticas()` cacheadas; `COUNT(*)` não roda por frame (#56).
    pub fn estatisticas(&mut self) -> &Estatisticas {
        if self.estatisticas_cache.is_none() {
            self.estatisticas_cache = Some(self.db.estatisticas().unwrap_or_default());
        }
        self.estatisticas_cache
            .get_or_insert_with(Estatisticas::default)
    }

    /// Garante que `versiculo_dia` esteja cacheado (no máximo uma consulta por
    /// dia por sessão; recalcula ao virar o dia e após troca de dados) (#56).
    pub fn atualizar_versiculo_dia(&mut self) {
        let hoje = chrono::Local::now().date_naive();
        if self.versiculo_dia_dia != Some(hoje) {
            self.versiculo_dia_cache = self.db.versiculo_dia().ok().flatten();
            self.versiculo_dia_dia = Some(hoje);
        }
    }

    /// `versiculo_dia` cacheado por referência; chame `atualizar_versiculo_dia`
    /// antes (ou use `app.versiculo_dia()` onde houver `&mut self`) (#56).
    pub fn versiculo_dia(&self) -> Option<&(Versiculo, String)> {
        self.versiculo_dia_cache.as_ref()
    }

    /// id do `versiculo_dia` cacheado para os menus (#56).
    fn versiculo_dia_menu(&mut self) -> Option<i64> {
        self.atualizar_versiculo_dia();
        self.versiculo_dia().map(|(v, _)| v.id)
    }

    /// Invalida `versiculo_dia`/`estatisticas` (dados base mudaram) (#56).
    fn invalidar_caches_dados(&mut self) {
        self.versiculo_dia_dia = None;
        self.versiculo_dia_cache = None;
        self.estatisticas_cache = None;
    }

    pub fn toggle_favorito(&mut self, versiculo_id: i64) {
        match self.db.toggle_favorito(versiculo_id) {
            Ok(true) => self.set_status("Salvo entre seus favoritos"),
            Ok(false) => self.set_status("Removido dos favoritos"),
            Err(_) => self.set_status("Não foi possível alterar os favoritos. Tente novamente."),
        }
        // Revalida favoritos + estatísticas a partir do banco (#56).
        self.recarregar_colecoes();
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
        // Sem `.cloned()` por frame: lê só `id` por valor (#56).
        let Some(livro_id) = self.livro_atual().map(|l| l.id) else {
            self.set_status("Abra um capítulo antes de imprimir.");
            return;
        };
        let capitulo = self.capitulo.max(1);
        let caminho =
            std::env::temp_dir().join(format!("biblia-sagrada-{livro_id}-{capitulo}.pdf"));
        match self.db.exportar_capitulo_pdf(livro_id, capitulo, &caminho) {
            Ok(()) => match Self::abrir_externo(&caminho.to_string_lossy()) {
                Ok(()) => self.set_status(format!(
                    "Capítulo enviado para impressão: {}",
                    caminho.display()
                )),
                Err(_) => self.set_status(format!(
                    "PDF do capítulo em {} — abra manualmente.",
                    caminho.display()
                )),
            },
            Err(_) => self.set_status("Não foi possível gerar o PDF do capítulo."),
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
        // Melhor esforço: se não houver cliente de e-mail, o texto já está
        // na área de transferência e o status acima permanece válido.
        let url = format!("mailto:?body={}", Self::escapar_url(&corpo));
        let _ = Self::abrir_externo(&url);
    }

    pub fn editar_anotacao(&mut self, versiculo_id: i64, id: Option<i64>) {
        let existente = if let Some(id) = id {
            // #56: anotações cacheadas no app; sem reconsulta.
            self.anotacoes.iter().find(|a| a.id == id)
        } else {
            None
        };
        self.editor = Some(EditorAnotacao {
            versiculo_id,
            id,
            titulo: existente
                .as_ref()
                .map(|a| a.titulo.clone())
                .unwrap_or_default(),
            conteudo: existente
                .as_ref()
                .map(|a| a.conteudo.clone())
                .unwrap_or_default(),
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
            Err(_) => self.set_status("Não foi possível salvar a anotação."),
        }
        self.recarregar_colecoes();
    }

    pub fn executar_busca(&mut self) {
        let termo = self.busca_termo.trim().to_owned();
        self.busca_pendente = None;
        if termo.chars().count() < 3 {
            self.busca_resultados.clear();
            self.busca_executada = false;
            return;
        }
        // Uma referência como "Gênesis 5,2" tem prioridade sobre a busca por texto.
        if let Ok(referencias) = self.db.buscar_por_referencia(&termo) {
            if !referencias.is_empty() {
                self.busca_resultados = referencias;
                self.busca_executada = true;
                self.set_status("Referência encontrada");
                return;
            }
        }
        match self.db.buscar(
            &termo,
            self.busca_livro,
            self.busca_testamento,
            self.busca_exata,
        ) {
            Ok(r) => {
                self.busca_resultados = r;
                self.busca_executada = true;
            }
            Err(_) => {
                self.set_status("Não foi possível buscar. Verifique o termo e tente novamente.");
                self.busca_resultados.clear();
                self.busca_executada = true;
            }
        }
    }

    fn reapply_theme(&self) {
        theme::apply(
            &self.ctx,
            self.tema_efetivo(),
            self.tamanho_fonte,
            self.familia_fonte,
        );
        self.ctx.request_repaint();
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
        };
        self.set_configuracao("tema", valor);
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
        self.set_configuracao("tamanho_fonte", valor);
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
        self.set_configuracao("familia_fonte", valor);
        self.reapply_theme();
    }

    pub fn set_numeros(&mut self, mostrar: bool) {
        self.mostrar_numeros = mostrar;
        self.set_configuracao("mostrar_numeros", if mostrar { "true" } else { "false" });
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
                let cfg = db.configuracoes().unwrap_or_default();
                let livros = db.livros().unwrap_or_default();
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
                self.invalidar_caches_dados();
                self.progresso_importacao = progresso_de(&estado);
                let pendente = self.progresso_importacao.is_some();
                self.pos_importacao_backup = pendente && cfg.backup_automatico;
                self.pos_importacao_notificar = pendente && cfg.notificacao_versiculo_dia;
                self.carregar_capitulo();
                self.recarregar_colecoes();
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
        egui::containers::Modal::new(egui::Id::new("erro-inicial")).show(ctx, |ui| {
            ui.set_min_width(480.0);
            ui.set_max_width(560.0);
            ui.label(
                egui::RichText::new("Não foi possível abrir o banco de dados")
                    .size(19.0)
                    .strong(),
            );
            ui.add_space(12.0);
            ui.label(erro);
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if ui.button("Tentar novamente").clicked() {
                    tentar = true;
                }
                if ui.button("Sair").clicked() {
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
            "exportar" => {
                let caminho = caminho_exportacao();
                match self.db.exportar(&caminho) {
                    Ok(()) => self.set_status(format!("Exportado para {}", caminho.display())),
                    Err(_) => self
                        .set_status("Não foi possível exportar. Verifique a pasta de documentos."),
                }
            }
            "importar" => {
                let caminho = caminho_exportacao();
                match self.db.importar(&caminho) {
                    Ok(()) => {
                        // #56: `importar` troca dados base; revalida todos os caches.
                        self.invalidar_caches_dados();
                        self.recarregar_colecoes();
                        self.recarregar_historico();
                        self.set_status(format!("Importado de {}", caminho.display()));
                    }
                    Err(_) => self.set_status(format!(
                        "Não foi possível importar {}. Verifique se o arquivo existe e é válido.",
                        caminho.display()
                    )),
                }
            }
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
            "versiculo_dia" => match self.versiculo_dia_menu() {
                Some(id) => self.abrir_versiculo(id),
                None => self.set_status("Não há versículos disponíveis."),
            },
            "atalhos" => self.atalhos = true,
            "sobre" => self.sobre = true,
            _ => {}
        }
    }

    fn menu(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("barra-menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("Arquivo", |ui| {
                    if ui.button("Nova anotação").clicked() {
                        if let Some(id) = self.versiculo_atual_id() {
                            self.editar_anotacao(id, None);
                        } else {
                            self.set_status("Abra um versículo antes de criar uma anotação.");
                        }
                        ui.close_menu();
                    }
                    if ui.button("Exportar…").clicked() {
                        let caminho = caminho_exportacao();
                        match self.db.exportar(&caminho) {
                            Ok(()) => self
                                .set_status(format!("Exportado para {}", caminho.display())),
                            Err(_) => self.set_status(
                                "Não foi possível exportar. Verifique a pasta de documentos.",
                            ),
                        }
                        ui.close_menu();
                    }
                    if ui.button("Importar…").clicked() {
                        let caminho = caminho_exportacao();
                        match self.db.importar(&caminho) {
                            Ok(()) => {
                                // #56: `importar` troca dados base; revalida todos os caches.
                                self.invalidar_caches_dados();
                                self.recarregar_colecoes();
                                self.recarregar_historico();
                                self.set_status(format!("Importado de {}", caminho.display()));
                            }
                            Err(_) => self.set_status(format!(
                                "Não foi possível importar {}. Verifique se o arquivo existe e é válido.",
                                caminho.display()
                            )),
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Imprimir capítulo").clicked() {
                        self.imprimir_capitulo();
                        ui.close_menu();
                    }
                    if ui.button("Compartilhar versículo").clicked() {
                        if let Some(id) = self.versiculo_atual_id() {
                            self.compartilhar_versiculo(id);
                        } else {
                            self.set_status("Selecione um versículo para compartilhar.");
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Sair").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        ui.close_menu();
                    }
                });

                ui.menu_button("Editar", |ui| {
                    if ui.button("Copiar versículo").clicked() {
                        if let Some(id) = self.versiculo_atual_id() {
                            self.copiar(id);
                        } else {
                            self.set_status("Selecione um versículo para copiar.");
                        }
                        ui.close_menu();
                    }
                });

                ui.menu_button("Visualizar", |ui| {
                    if ui.button("Alternar tema").clicked() {
                        self.alternar_tema();
                        ui.close_menu();
                    }
                    if ui.button("Aumentar fonte").clicked() {
                        self.aumentar_fonte();
                        ui.close_menu();
                    }
                    if ui.button("Diminuir fonte").clicked() {
                        self.diminuir_fonte();
                        ui.close_menu();
                    }
                    if ui.button("Fonte padrão").clicked() {
                        self.set_tamanho(TamanhoFonte::Media);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Tela cheia").clicked() {
                        self.toggle_fullscreen(ctx);
                        ui.close_menu();
                    }
                    if ui.button("Modo foco").clicked() {
                        self.toggle_foco();
                        ui.close_menu();
                    }
                    let rotulo = if self.sidebar_recolhida {
                        "Mostrar barra lateral"
                    } else {
                        "Recolher barra lateral"
                    };
                    if ui.button(rotulo).clicked() {
                        self.toggle_sidebar();
                        ui.close_menu();
                    }
                });

                ui.menu_button("Navegação", |ui| {
                    for (rotulo, pagina) in [
                        ("Início", Pagina::Inicio),
                        ("Bíblia", Pagina::Biblia),
                        ("Buscar", Pagina::Busca),
                        ("Favoritos", Pagina::Favoritos),
                        ("Anotações", Pagina::Anotacoes),
                        ("Configurações", Pagina::Configuracoes),
                        ("Histórico", Pagina::Historico),
                    ] {
                        if ui.button(rotulo).clicked() {
                            self.navegar(pagina);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button("Ir para referência…").clicked() {
                        self.dialogo_referencia = true;
                        ui.close_menu();
                    }
                    if ui.button("Versículo do dia").clicked() {
                        match self.versiculo_dia_menu() {
                            Some(id) => self.abrir_versiculo(id),
                            None => self.set_status("Não há versículos disponíveis."),
                        }
                        ui.close_menu();
                    }
                });

                ui.menu_button("Ajuda", |ui| {
                    if ui.button("Atalhos").clicked() {
                        self.atalhos = true;
                        ui.close_menu();
                    }
                    if ui.button("Sobre").clicked() {
                        self.sobre = true;
                        ui.close_menu();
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
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)) {
                self.proximo_capitulo();
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
                self.capitulo_anterior();
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
                let atual = self.versiculo_sel.unwrap_or(0);
                if (atual as usize) < self.versiculos.len() {
                    self.versiculo_sel = Some(atual + 1);
                }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
                if let Some(atual) = self.versiculo_sel {
                    self.versiculo_sel = Some(atual.saturating_sub(1).max(1));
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
        let db = SqliteBibliaService::open_in_memory()
            .expect("o banco em memória deve estar disponível nos testes");
        let cfg = Configuracoes::default();
        theme::install_fonts(ctx);
        theme::apply(ctx, Tema::Claro, cfg.tamanho_fonte, cfg.familia_fonte);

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
            favoritos_ids: Vec::new(),
            busca_termo: String::new(),
            busca_resultados: Vec::new(),
            busca_livro: None,
            busca_testamento: None,
            busca_exata: false,
            busca_executada: false,
            busca_pendente: None,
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
            foco_busca: false,
            sidebar_recolhida: false,
            dialogo_referencia: false,
            referencia_termo: String::new(),
            modo_foco: false,
            progresso_importacao: None,
            pos_importacao_backup: false,
            pos_importacao_notificar: false,
            tema_sistema_efetivo: Tema::Claro,
            ultima_verificacao_tema: None,
            ctx: ctx.clone(),
            historico: Vec::new(),
            historico_versiculos: Vec::new(),
            historico_trechos: HashMap::new(),
            configuracoes: cfg,
            versiculo_dia_cache: None,
            versiculo_dia_dia: None,
            estatisticas_cache: None,
        };
        app.livros = app.db.livros().unwrap_or_default();
        app.carregar_capitulo();
        app.recarregar_colecoes();
        app
    }
}

impl eframe::App for BibliaApp {
    /// Encerramento: `PRAGMA wal_checkpoint(TRUNCATE)` best-effort (#65/#43).
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.db.checkpoint_wal();
    }

    /// `save` é chamado antes de persistir/encerrar: trunca o `-wal` (#65).
    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        let _ = self.db.checkpoint_wal();
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.atualizar_tema_sistema();
        // #41: um passo por frame; os atalhos ficam suspensos durante a
        // importação para que nenhuma ação do usuário interrompa o processo.
        if self.progresso_importacao.is_some() {
            self.avancar_importacao(ctx);
        } else {
            self.atalhos(ctx);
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
        if !self.native_menu_iniciado {
            let _ = self.native_menu.init_for_frame(frame);
            self.native_menu_iniciado = true;
        }
        for evento in crate::native_menu::drain_events() {
            self.tratar_menu_nativo(ctx, evento);
        }

        if !self.modo_foco {
            if !self.native_menu.active {
                self.menu(ctx);
            }

            if !self.sidebar_recolhida {
                egui::SidePanel::left("navegacao")
                    .resizable(false)
                    .exact_width(220.0)
                    .show(ctx, |ui| {
                        ui::sidebar::ui(ui, self);
                    });
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.modo_foco {
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 150.0).max(0.0));
                    if ui.button("Sair do modo foco").clicked() {
                        self.toggle_foco();
                    }
                });
            }
            // #18: id por página, com sufixo do capítulo na Bíblia: a rolagem
            // sobrevive a trocas de tema e reinicia ao trocar de capítulo.
            let id_scroll = self.id_scroll();
            egui::ScrollArea::vertical()
                .id_salt(id_scroll)
                .show(ui, |ui| match self.pagina {
                    Pagina::Inicio => ui::inicio::ui(ui, self),
                    Pagina::Biblia => ui::biblia::ui(ui, self),
                    Pagina::Busca => ui::busca::ui(ui, self),
                    Pagina::Favoritos => ui::favoritos::ui(ui, self),
                    Pagina::Anotacoes => ui::anotacoes::ui(ui, self),
                    Pagina::Configuracoes => ui::configuracoes::ui(ui, self),
                    Pagina::Historico => ui::historico::ui(ui, self),
                });
        });

        if self.progresso_importacao.is_some() {
            self.overlay_importacao(ctx);
        } else {
            ui::overlays::ui(ctx, self);
        }
        // #56: sem `.clone()` por frame; `mem::take` + restauração condicional.
        if let Some(erro) = self.erro_inicial.take() {
            self.overlay_erro(ctx, &erro);
            if self.erro_inicial.is_none() {
                self.erro_inicial = Some(erro);
            }
        }
    }
}
