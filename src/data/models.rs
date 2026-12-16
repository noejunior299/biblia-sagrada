//! Modelos de dados do contrato (docs/rust-api-contract.md).
//!
//! Nomes em pt-BR, campos e derives conforme o contrato. Datas são TEXT ISO
//! (`CURRENT_TIMESTAMP` do SQLite, isto é, `YYYY-MM-DD HH:MM:SS`).

use std::fmt;

/// Versão do formato JSON usado por `exportar()`/`importar()`.
///
/// Exports antigos não traziam chave de versão e são lidos como versão 1.
/// Versão 3 (#173): inclui `tempo_leitura` (dia → segundos).
pub const VERSAO_EXPORTACAO: u32 = 3;

/// Versão atual do schema SQLite (`PRAGMA user_version`).
///
/// Versão 1: schema original. Versão 2 (issues #58/#59): `favoritos.cor`,
/// `tags`, `favorito_tags`, `planos_leitura`, `plano_itens`, `plano_progresso`.
/// Versão 6 (#155): `tempo_leitura_dia` (minutos de leitura por dia).
/// Versão 7 (#191): `traducoes` + `versiculos_traducao` (pacotes opcionais).
pub const VERSAO_SCHEMA: i32 = 7;

/// Nome da tradução embutida (padrão; #191).
pub const VERSAO_BIBLIA_PADRAO: &str = "King James em Português";

/// Nomes das chaves da tabela `configuracoes` (#150: fonte única — nada de
/// literais soltos nos pontos de leitura/escrita).
pub mod chaves_config {
    pub const TEMA: &str = "tema";
    pub const TAMANHO_FONTE: &str = "tamanho_fonte";
    pub const FAMILIA_FONTE: &str = "familia_fonte";
    pub const MOSTRAR_NUMEROS: &str = "mostrar_numeros";
    pub const VERSAO_BIBLIA: &str = "versao_biblia";
    pub const BACKUP_AUTOMATICO: &str = "backup_automatico";
    pub const NOTIFICACAO_VERSICULO_DIA: &str = "notificacao_versiculo_dia";
    pub const NOTIFICACAO_PLANO: &str = "notificacao_plano";
    pub const FORMATO_EXPORTACAO: &str = "formato_exportacao";
    pub const REDUCE_MOTION: &str = "reduce_motion";
    pub const ESCALA_GLOBAL: &str = "escala_global";
    pub const BUSCA_LIMITE: &str = "busca_limite";
    pub const BUSCA_ESCOPO: &str = "busca_escopo";
    pub const ATALHO_PROXIMO_CAPITULO: &str = "atalho_proximo_capitulo";
    pub const ATALHO_CAPITULO_ANTERIOR: &str = "atalho_capitulo_anterior";
    pub const SIDEBAR_RECOLHIDA: &str = "sidebar_recolhida";
    /// Aliases legados aceitos na leitura (bancos antigos).
    pub const LEGADO_FAMILIA: &str = "familia";
    pub const LEGADO_MOSTRAR_NUMEROS: &str = "mostrar_numeros_versiculos";

    /// Allowlist fechada para o import de configurações (#174): só estas
    /// chaves (incl. os aliases legados de leitura) podem vir de um arquivo
    /// importado; qualquer outra é ignorada com registro, nunca gravada.
    pub const TODAS: &[&str] = &[
        TEMA,
        TAMANHO_FONTE,
        FAMILIA_FONTE,
        MOSTRAR_NUMEROS,
        VERSAO_BIBLIA,
        BACKUP_AUTOMATICO,
        NOTIFICACAO_VERSICULO_DIA,
        NOTIFICACAO_PLANO,
        FORMATO_EXPORTACAO,
        REDUCE_MOTION,
        ESCALA_GLOBAL,
        BUSCA_LIMITE,
        BUSCA_ESCOPO,
        ATALHO_PROXIMO_CAPITULO,
        ATALHO_CAPITULO_ANTERIOR,
        SIDEBAR_RECOLHIDA,
        LEGADO_FAMILIA,
        LEGADO_MOSTRAR_NUMEROS,
    ];

    /// `true` se `chave` está na allowlist de importação (#174).
    pub fn permitida(chave: &str) -> bool {
        TODAS.contains(&chave)
    }
}

/// Seções substituíveis na importação seletiva (#188).
///
/// `importar()` usa `tudo()` (comportamento histórico); a confirmação de
/// importação permite desmarcar seções — as não marcadas ficam intactas.
/// `anotacoes` inclui os marcadores por trecho; `historico` inclui o
/// histórico de capítulos e de versículos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportacaoOpcoes {
    pub favoritos: bool,
    pub anotacoes: bool,
    pub planos: bool,
    pub tempo_leitura: bool,
    pub configuracoes: bool,
    pub historico: bool,
    pub capitulos_lidos: bool,
}

impl ImportacaoOpcoes {
    /// Tudo marcado: equivale ao `importar()` completo (#188).
    pub fn tudo() -> Self {
        Self {
            favoritos: true,
            anotacoes: true,
            planos: true,
            tempo_leitura: true,
            configuracoes: true,
            historico: true,
            capitulos_lidos: true,
        }
    }
}

impl Default for ImportacaoOpcoes {
    fn default() -> Self {
        Self::tudo()
    }
}

/// Tradução opcional importada como pacote local (#191).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraducaoImportada {
    pub id: i64,
    pub nome: String,
    pub criado_em: String,
}

/// Testamento bíblico. `as_str` usa exatamente os valores do `CHECK` do schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Testamento {
    Antigo,
    Novo,
}

impl Testamento {
    pub fn as_str(&self) -> &'static str {
        match self {
            Testamento::Antigo => "Antigo",
            Testamento::Novo => "Novo",
        }
    }
}

impl fmt::Display for Testamento {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct Livro {
    pub id: i64,
    pub nome: String,
    pub abreviacao: String,
    pub testamento: Testamento,
    pub ordem: i32,
    pub capitulos_total: i32,
}

#[derive(Debug, Clone)]
pub struct Versiculo {
    pub id: i64,
    pub livro_id: i64,
    pub capitulo: i32,
    pub numero: i32,
    pub texto: String,
}

#[derive(Debug, Clone)]
pub struct Favorito {
    pub id: i64,
    pub versiculo_id: i64,
    pub criado_em: String,
    pub livro_nome: String,
    pub abreviacao: String,
    pub capitulo: i32,
    pub versiculo_numero: i32,
    pub texto: String,
    pub testamento: Testamento,
    /// Cor do marcador (issue #58). `None` = favorito binário sem cor.
    pub cor: Option<String>,
    /// Etiquetas/tags associadas ao favorito (ordem alfabética).
    pub tags: Vec<String>,
}

/// Marcador por trecho (#108): destaque de um intervalo de versículos de um
/// capítulo, com cor opcional da paleta e nota livre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarcadorTrecho {
    pub id: i64,
    pub livro_id: i64,
    pub livro_nome: String,
    pub abreviacao: String,
    pub capitulo: i32,
    pub versiculo_inicio: i32,
    pub versiculo_fim: i32,
    /// Slug da cor do marcador (`theme::CORES_MARCADOR`); `None` = sem cor.
    pub cor: Option<String>,
    pub nota: String,
    pub criado_em: String,
}

/// Filtro por cor de favorito (issue #58).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CorFiltro {
    /// Não filtra por cor.
    #[default]
    Qualquer,
    /// Só favoritos binários, sem cor.
    SemCor,
    /// Só favoritos com esta cor exata.
    Cor(String),
}

/// Ordenação de favoritos (issue #58: ordenar por cor/tag).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OrdenarFavoritos {
    /// Mais recentes primeiro (comportamento atual).
    #[default]
    Recente,
    /// Mais antigos primeiro.
    Antigo,
    /// Por cor (sem cor por último), depois referência.
    Cor,
    /// Por primeira tag (sem tag por último), depois referência.
    Tag,
    /// Ordem canônica da Bíblia (livro, capítulo, versículo).
    Referencia,
}

/// Plano de leitura (issue #59).
#[derive(Debug, Clone)]
pub struct PlanoLeitura {
    pub id: i64,
    /// Identificador estável para planos embutidos (`biblia-1-ano`, ...).
    pub slug: Option<String>,
    pub nome: String,
    pub descricao: Option<String>,
    /// `true` para planos embutidos offline; `false` para planos customizados.
    pub embutido: bool,
    /// Total de dias do plano (maior `dia` em `plano_itens`).
    pub total_dias: i32,
    /// Data de início `YYYY-MM-DD`; `None` = ainda não iniciado (dia 1 hoje).
    pub inicio: Option<String>,
    pub criado_em: String,
}

/// Um item (capítulo) de um dia de um plano de leitura.
#[derive(Debug, Clone)]
pub struct PlanoItem {
    pub plano_id: i64,
    /// Dia do plano, 1-based.
    pub dia: i32,
    pub livro_id: i64,
    pub capitulo: i32,
    pub livro_nome: String,
    pub abreviacao: String,
    /// `true` quando há registro em `plano_progresso`.
    pub concluido: bool,
}

/// Leitura de um dia do plano (`plano_hoje`).
#[derive(Debug, Clone)]
pub struct PlanoDia {
    pub plano_id: i64,
    /// Dia atual, 1-based (calendário desde `inicio`, limitado a `total_dias`).
    pub dia: i32,
    pub total_dias: i32,
    pub itens: Vec<PlanoItem>,
}

/// Progresso de um plano de leitura (issue #59).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progresso {
    pub plano_id: i64,
    pub dia_atual: i32,
    pub total_dias: i32,
    /// Total de itens (capítulos) no plano.
    pub total_itens: i64,
    /// Itens com registro de conclusão.
    pub itens_concluidos: i64,
    /// Itens restantes (`total_itens - itens_concluidos`).
    pub restante: i64,
    /// Percentual de conclusão `0.0..=100.0`.
    pub percentual: f64,
    /// Dias cujos itens estão todos concluídos.
    pub dias_concluidos: i64,
    /// Sequência de dias consecutivos (calendário) com conclusões,
    /// terminando hoje ou ontem.
    pub streak: i64,
}

#[derive(Debug, Clone)]
pub struct Anotacao {
    pub id: i64,
    pub versiculo_id: i64,
    pub titulo: String,
    pub conteudo: String,
    pub criado_em: String,
    pub atualizado_em: String,
    pub livro_nome: String,
    pub abreviacao: String,
    pub capitulo: i32,
    pub versiculo_numero: i32,
    pub texto: String,
    /// Tags da anotação (ordem alfabética, issue #103).
    pub tags: Vec<String>,
}

/// Referência cruzada (#57): liga um versículo de origem a um versículo alvo
/// relacionado. O alvo já vem resolvido (livro, referência e texto) para
/// exibição e navegação direta (`SqliteBibliaService::versiculo` com
/// `referencia_versiculo_id`; na UI, `BibliaApp::abrir_versiculo`).
#[derive(Debug, Clone)]
pub struct ReferenciaCruzada {
    pub id: i64,
    pub versiculo_id: i64,
    pub referencia_versiculo_id: i64,
    /// Votos da comunidade (ordem de relevância; dataset offline).
    pub votos: i32,
    pub livro_id: i64,
    pub livro_nome: String,
    pub abreviacao: String,
    pub capitulo: i32,
    pub versiculo_numero: i32,
    pub texto: String,
    pub testamento: Testamento,
}

#[derive(Debug, Clone)]
pub struct Historico {
    pub id: i64,
    pub livro_id: i64,
    pub capitulo: i32,
    pub acessado_em: String,
    pub livro_nome: String,
    pub abreviacao: String,
}

/// Um versículo específico acessado diretamente (busca por referência).
#[derive(Debug, Clone)]
pub struct HistoricoVersiculo {
    pub id: i64,
    pub versiculo_id: i64,
    pub acessado_em: String,
    pub livro_nome: String,
    pub abreviacao: String,
    pub capitulo: i32,
    pub numero: i32,
    pub texto: String,
}

#[derive(Debug, Clone)]
pub struct ResultadoBusca {
    pub versiculo_id: i64,
    pub livro_nome: String,
    pub abreviacao: String,
    pub capitulo: i32,
    pub versiculo_numero: i32,
    pub texto: String,
    pub testamento: Testamento,
}

#[derive(Debug, Clone, Default)]
pub struct Estatisticas {
    pub total_versiculos: i64,
    pub total_livros: i64,
    pub total_favoritos: i64,
    pub total_anotacoes: i64,
    pub capitulos_visitados: i64,
    pub ultimo_acesso: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tema {
    Claro,
    Escuro,
    Sistema,
    /// Alto contraste (WCAG 1.4.6 / 1.4.11): texto e bordas com contraste
    /// elevado para baixa visão. Persistido como `alto_contraste`.
    AltoContraste,
    /// Vidro líquido (#113): superfícies translúcidas sobre base profunda.
    /// Persistido como `vidro`.
    Vidro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TamanhoFonte {
    Pequena,
    Media,
    Grande,
    ExtraGrande,
}

impl TamanhoFonte {
    pub fn px(&self) -> f32 {
        match self {
            TamanhoFonte::Pequena => 14.0,
            TamanhoFonte::Media => 16.0,
            TamanhoFonte::Grande => 18.0,
            TamanhoFonte::ExtraGrande => 20.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FamiliaFonte {
    Serif,
    Sans,
    Mono,
}

#[derive(Debug, Clone)]
pub struct Configuracoes {
    pub tema: Tema,
    pub tamanho_fonte: TamanhoFonte,
    pub familia_fonte: FamiliaFonte,
    pub mostrar_numeros: bool,
    pub versao_biblia: String,
    pub backup_automatico: bool,
    pub notificacao_versiculo_dia: bool,
    /// Avisar no início quando houver capítulos pendentes no plano do dia (#95).
    pub notificacao_plano: bool,
    pub formato_exportacao: String,
    /// `prefers-reduced-motion` (WCAG 2.3.3 / 2.2.2): desliga animações.
    pub reduce_motion: bool,
    /// Escala global da interface (zoom do egui); ≥200% suportado.
    pub escala_global: f32,
    /// Itens por página da busca (#96).
    pub busca_limite: u32,
    /// Escopo persistido da busca (#96): `versiculos`/`favoritos`/`anotacoes`/`todos`.
    pub busca_escopo: String,
    /// Tecla do próximo capítulo (#97), no formato de `egui::Key::from_name`.
    pub atalho_proximo_capitulo: String,
    /// Tecla do capítulo anterior (#97).
    pub atalho_capitulo_anterior: String,
}

impl Default for Configuracoes {
    fn default() -> Self {
        Self {
            tema: Tema::Claro,
            tamanho_fonte: TamanhoFonte::Media,
            familia_fonte: FamiliaFonte::Serif,
            mostrar_numeros: true,
            versao_biblia: VERSAO_BIBLIA_PADRAO.to_string(),
            backup_automatico: true,
            notificacao_versiculo_dia: true,
            notificacao_plano: true,
            formato_exportacao: "json".to_string(),
            reduce_motion: false,
            escala_global: 1.0,
            busca_limite: 50,
            busca_escopo: "versiculos".to_string(),
            atalho_proximo_capitulo: "Right".to_string(),
            atalho_capitulo_anterior: "Left".to_string(),
        }
    }
}

/// Estado da importação inicial do KJA (issues #41/#28).
///
/// `EmAndamento { atual, total }` conta os livros já importados (0..=66); o
/// App chama `SqliteBibliaService::passo_importacao()` uma vez por frame até
/// receber `Concluido`, sem bloquear a janela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoImportacao {
    Concluido,
    EmAndamento { atual: usize, total: usize },
}

pub type Result<T> = std::result::Result<T, BibliaError>;

#[derive(Debug, thiserror::Error)]
pub enum BibliaError {
    #[error("erro no banco de dados: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("erro ao processar JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("erro de entrada/saída: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Outro(String),
}

// ---------------------------------------------------------------------------
// Busca paginada (#60): pagina/limite/offset + total + relevância (bm25).

/// Limite padrão de itens por página quando não especificado (#60).
///
/// Substitui o antigo `LIMIT 100` silencioso; o total real é devolvido em
/// [`ResultadoPagina::total`] e o limite é configurável (nunca trunca calado).
pub const LIMITE_BUSCA_PADRAO: u32 = 50;

/// Limite máximo de itens por página (proteção; #60). `limite` é truncado a
/// este valor. `limite == 0` significa “sem limite” (todos os resultados).
pub const LIMITE_BUSCA_MAXIMO: u32 = 500;

/// Escopo opcional da busca (#60): inclui `anotacoes`/`favoritos`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EscopoBusca {
    /// Busca apenas no texto dos versículos (padrão).
    #[default]
    Versiculos,
    /// Restringe a versículos marcados como favoritos.
    Favoritos,
    /// Restringe a versículos que têm anotação. Para casar no **conteúdo**
    /// da anotação (normalizado), use `SqliteBibliaService::buscar_anotacoes`.
    Anotacoes,
    /// Inclui versículos favoritos **ou** anotados.
    Todos,
}

impl EscopoBusca {
    /// Valor persistido em `configuracoes`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Versiculos => "versiculos",
            Self::Favoritos => "favoritos",
            Self::Anotacoes => "anotacoes",
            Self::Todos => "todos",
        }
    }

    /// Lê o valor persistido; desconhecido cai no padrão.
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "favoritos" => Self::Favoritos,
            "anotacoes" | "anotações" => Self::Anotacoes,
            "todos" | "tudo" => Self::Todos,
            _ => Self::Versiculos,
        }
    }
}

/// Modo de combinação dos termos da busca (#96).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ModoBusca {
    /// Todas as palavras, em qualquer ordem (padrão).
    #[default]
    TodasAsPalavras,
    /// Frase exata, na ordem digitada.
    FraseExata,
    /// Palavras próximas (janela de `busca_distancia` tokens).
    PalavrasProximas,
}

impl ModoBusca {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TodasAsPalavras => "todas",
            Self::FraseExata => "frase",
            Self::PalavrasProximas => "proximas",
        }
    }
}

/// Parâmetros de paginação (#60): `pagina`/`limite`/`offset`.
///
/// `pagina` é 1-based. `offset`, se `Some`, sobrepõe o `offset` derivado de
/// `pagina * limite`. `limite == 0` desativa a paginação (sem `LIMIT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paginacao {
    /// Página 1-based (usada quando `offset` é `None`).
    pub pagina: u32,
    /// Itens por página; `0` = sem limite; truncado a [`LIMITE_BUSCA_MAXIMO`].
    pub limite: u32,
    /// Deslocamento explícito; `None` = `(pagina.saturating_sub(1)) * limite`.
    pub offset: Option<u32>,
}

impl Default for Paginacao {
    fn default() -> Self {
        Self {
            pagina: 1,
            limite: LIMITE_BUSCA_PADRAO,
            offset: None,
        }
    }
}

impl Paginacao {
    /// Página `pagina` (1-based) com `limite` itens.
    pub fn nova(pagina: u32, limite: u32) -> Self {
        Self {
            pagina: pagina.max(1),
            limite,
            offset: None,
        }
    }

    /// Alias explícito de [`Paginacao::nova`] (nome do critério #60).
    pub fn pagina(pagina: u32, limite: u32) -> Self {
        Self::nova(pagina, limite)
    }

    /// `offset` explícito + `limite`.
    pub fn offset(limite: u32, offset: u32) -> Self {
        Self {
            pagina: 1,
            limite,
            offset: Some(offset),
        }
    }

    /// Sem limite: devolve todos os resultados (nenhum truncamento).
    pub fn sem_limite() -> Self {
        Self {
            pagina: 1,
            limite: 0,
            offset: None,
        }
    }

    /// `limite` efetivo após clamp; `None` = sem limite (`limite == 0`).
    pub fn limite_efetivo(&self) -> Option<u32> {
        if self.limite == 0 {
            None
        } else {
            Some(self.limite.min(LIMITE_BUSCA_MAXIMO))
        }
    }

    /// `offset` efetivo (explícito ou derivado de `pagina`).
    pub fn offset_efetivo(&self) -> u32 {
        if let Some(o) = self.offset {
            return o;
        }
        let pagina = self.pagina.max(1);
        match self.limite_efetivo() {
            Some(l) => pagina.saturating_sub(1).saturating_mul(l),
            None => 0,
        }
    }
}

/// Página de resultados (#60): itens + `total` + metadados.
#[derive(Debug, Clone, Default)]
pub struct ResultadoPagina {
    pub itens: Vec<ResultadoBusca>,
    /// Total de resultados que casam com a busca, **sem** aplicar paginação.
    pub total: i64,
    /// Página 1-based devolvida.
    pub pagina: u32,
    /// Limite efetivo aplicado (`0` = sem limite).
    pub limite: u32,
    /// `offset` efetivo aplicado.
    pub offset: u32,
    /// Total de páginas (`ceil(total/limite)`; `1` quando sem limite ou vazio).
    pub total_paginas: u32,
}
