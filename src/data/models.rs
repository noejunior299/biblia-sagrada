//! Modelos de dados do contrato (docs/rust-api-contract.md).
//!
//! Nomes em pt-BR, campos e derives conforme o contrato. Datas são TEXT ISO
//! (`CURRENT_TIMESTAMP` do SQLite, isto é, `YYYY-MM-DD HH:MM:SS`).

use std::fmt;

/// Versão do formato JSON usado por `exportar()`/`importar()`.
///
/// Exports antigos não traziam chave de versão e são lidos como versão 1.
pub const VERSAO_EXPORTACAO: u32 = 2;

/// Versão atual do schema SQLite (`PRAGMA user_version`).
///
/// Versão 1: schema original. Versão 2 (issues #58/#59): `favoritos.cor`,
/// `tags`, `favorito_tags`, `planos_leitura`, `plano_itens`, `plano_progresso`.
pub const VERSAO_SCHEMA: i32 = 2;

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
    pub formato_exportacao: String,
}

impl Default for Configuracoes {
    fn default() -> Self {
        Self {
            tema: Tema::Claro,
            tamanho_fonte: TamanhoFonte::Media,
            familia_fonte: FamiliaFonte::Serif,
            mostrar_numeros: true,
            versao_biblia: "King James em Português".to_string(),
            backup_automatico: true,
            notificacao_versiculo_dia: true,
            formato_exportacao: "json".to_string(),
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
