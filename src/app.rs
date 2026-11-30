//! Estado global e comportamentos do aplicativo.

use crate::data::models::{
    BibliaError, Configuracoes, FamiliaFonte, ResultadoBusca, TamanhoFonte, Tema,
};
use crate::data::service::SqliteBibliaService;
use crate::{theme, ui, util};
use eframe::egui;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pagina {
    Inicio,
    Biblia,
    Busca,
    Favoritos,
    Anotacoes,
    Configuracoes,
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
    ctx: egui::Context,
}

impl BibliaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Result<Self, BibliaError> {
        theme::install_fonts(&cc.egui_ctx);

        let db = SqliteBibliaService::open()?;
        let cfg: Configuracoes = db.configuracoes()?;
        let livros = db.livros()?;
        let historico = db.historico().unwrap_or_default();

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
            status: None,
            sobre: false,
            atalhos: false,
            erro_inicial: None,
            ctx: cc.egui_ctx.clone(),
        };

        if let Some(ultimo) = historico.first() {
            if let Some(idx) = app.livros.iter().position(|l| l.id == ultimo.livro_id) {
                app.livro_idx = idx;
                app.capitulo = ultimo.capitulo.max(1);
            }
        }

        app.carregar_capitulo();
        app.recarregar_colecoes();
        theme::apply(&app.ctx, app.tema, app.tamanho_fonte, app.familia_fonte);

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
    }

    pub fn navegar(&mut self, pagina: Pagina) {
        self.pagina = pagina;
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
        let Some(livro) = self.livro_atual().cloned() else {
            self.versiculos.clear();
            return;
        };
        if self.capitulo < 1 {
            self.capitulo = 1;
        }
        if self.capitulo > livro.capitulos_total {
            self.capitulo = livro.capitulos_total;
        }
        self.versiculos = self
            .db
            .versiculos(livro.id, self.capitulo)
            .unwrap_or_default();
        if let Some(n) = self.versiculo_sel {
            if n as usize > self.versiculos.len() {
                self.versiculo_sel = None;
            }
        }
        self.favoritos_ids = self.favoritos.iter().map(|f| f.versiculo_id).collect();
        let _ = self.db.registrar_historico(livro.id, self.capitulo);
    }

    pub fn ir_para(&mut self, livro_id: i64, capitulo: i32, versiculo: Option<i32>) {
        if let Some(idx) = self.livros.iter().position(|l| l.id == livro_id) {
            self.livro_idx = idx;
        }
        self.capitulo = capitulo.max(1);
        self.versiculo_sel = versiculo;
        self.seletor_livros = false;
        self.carregar_capitulo();
        if let Some(numero) = versiculo {
            if let Some(v) = self.versiculos.iter().find(|v| v.numero == numero) {
                let _ = self.db.registrar_versiculo(v.id);
            }
        }
        self.navegar(Pagina::Biblia);
    }

    pub fn abrir_versiculo(&mut self, versiculo_id: i64) {
        match self.db.versiculo(versiculo_id) {
            Ok(Some((v, _livro_nome))) => {
                let cap = v.capitulo;
                let num = v.numero;
                let _ = self.db.registrar_versiculo(versiculo_id);
                self.ir_para(v.livro_id, cap, Some(num));
                let abreviacao = self
                    .livros
                    .get(self.livro_idx)
                    .map(|l| l.abreviacao.clone())
                    .unwrap_or_default();
                let referencia = util::referencia(&abreviacao, cap, num);
                self.set_status(format!("Versículo {} aberto", referencia));
            }
            _ => self.set_status("Não foi possível abrir este versículo."),
        }
    }

    pub fn proximo_capitulo(&mut self) {
        let Some(livro) = self.livro_atual().cloned() else {
            return;
        };
        if self.capitulo < livro.capitulos_total {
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

    pub fn recarregar_colecoes(&mut self) {
        self.favoritos = self.db.favoritos().unwrap_or_default();
        self.anotacoes = self.db.anotacoes().unwrap_or_default();
        self.favoritos_ids = self.favoritos.iter().map(|f| f.versiculo_id).collect();
    }

    pub fn toggle_favorito(&mut self, versiculo_id: i64) {
        match self.db.toggle_favorito(versiculo_id) {
            Ok(true) => self.set_status("Salvo entre seus favoritos"),
            Ok(false) => self.set_status("Removido dos favoritos"),
            Err(_) => self.set_status("Não foi possível alterar os favoritos. Tente novamente."),
        }
        self.favoritos_ids = self
            .db
            .favoritos()
            .map(|v| v.iter().map(|f| f.versiculo_id).collect())
            .unwrap_or_default();
        if self.pagina == Pagina::Favoritos {
            self.recarregar_colecoes();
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

    pub fn editar_anotacao(&mut self, versiculo_id: i64, id: Option<i64>) {
        let existente = if let Some(id) = id {
            self.db
                .anotacoes()
                .ok()
                .and_then(|v| v.into_iter().find(|a| a.id == id))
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
        theme::apply(&self.ctx, self.tema, self.tamanho_fonte, self.familia_fonte);
        self.ctx.request_repaint();
    }

    pub fn set_tema(&mut self, tema: Tema) {
        self.tema = tema;
        let valor = match tema {
            Tema::Claro => "claro",
            Tema::Escuro => "escuro",
            Tema::Sistema => "sistema",
        };
        let _ = self.db.set_configuracao("tema", valor);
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
        let _ = self.db.set_configuracao("tamanho_fonte", valor);
        self.reapply_theme();
    }

    pub fn set_familia(&mut self, familia: FamiliaFonte) {
        self.familia_fonte = familia;
        let valor = match familia {
            FamiliaFonte::Serif => "serif",
            FamiliaFonte::Sans => "sans",
            FamiliaFonte::Mono => "mono",
        };
        let _ = self.db.set_configuracao("familia_fonte", valor);
        self.reapply_theme();
    }

    pub fn set_numeros(&mut self, mostrar: bool) {
        self.mostrar_numeros = mostrar;
        let _ = self
            .db
            .set_configuracao("mostrar_numeros", if mostrar { "true" } else { "false" });
    }

    fn atalhos(&mut self, ctx: &egui::Context) {
        let ctrl = egui::Modifiers::CTRL;
        if ctx.input_mut(|i| i.consume_key(ctrl, egui::Key::K)) {
            self.navegar(Pagina::Busca);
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
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.seletor_livros = false;
            self.sobre = false;
            self.atalhos = false;
        }

        // Atalhos de leitura só quando nenhum campo de texto está em foco.
        let sem_foco = ctx.memory(|m| m.focused().is_none());
        if sem_foco
            && self.pagina == Pagina::Biblia
            && self.editor.is_none()
            && !self.seletor_livros
        {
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
}

impl eframe::App for BibliaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.atalhos(ctx);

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

        egui::SidePanel::left("navegacao")
            .resizable(false)
            .exact_width(220.0)
            .show(ctx, |ui| {
                ui::sidebar::ui(ui, self);
            });

        egui::CentralPanel::default().show(ctx, |ui| match self.pagina {
            Pagina::Inicio => ui::inicio::ui(ui, self),
            Pagina::Biblia => ui::biblia::ui(ui, self),
            Pagina::Busca => ui::busca::ui(ui, self),
            Pagina::Favoritos => ui::favoritos::ui(ui, self),
            Pagina::Anotacoes => ui::anotacoes::ui(ui, self),
            Pagina::Configuracoes => ui::configuracoes::ui(ui, self),
        });

        ui::overlays::ui(ctx, self);
    }
}
