//! Interface do aplicativo.
//!
//! Cada página recebe o `Ui` do `CentralPanel`; os overlays recebem o `Context`.
//! Cores e fontes vêm sempre de `crate::theme`.

use std::path::PathBuf;

use crate::data::models::{PlanoDia, PlanoItem, PlanoLeitura, Progresso};

/// Estado de UI que antes vivia em `thread_local!` (#55).
///
/// Toda a mutação acontece no `BibliaApp`, que é o único estado global da app:
/// nada de células `Cell`/`RefCell` escondidas por thread. Isso torna o estado
/// testável, determinístico e persistível.
#[derive(Debug, Clone)]
pub struct EstadoUi {
    // ---- Histórico (#30) ----
    /// Busca local, compartilhada pelas duas seções do histórico.
    pub historico_termo: String,
    /// 0 = mais recentes, 1 = mais antigos.
    pub historico_ordem: u8,
    /// Confirmação de "Limpar histórico" exibida só após o clique no botão.
    pub historico_confirmar_limpeza: bool,
    // ---- Anotações ----
    /// 0 = mais recentes, 1 = referência.
    pub anotacoes_ordem: u8,
    /// Anotação com o campo de nova tag aberto (#103).
    pub anotacao_tag_edicao: Option<i64>,
    pub anotacao_tag_nova: String,
    // ---- Favoritos ----
    /// 0 = mais recentes, 1 = referência.
    pub favoritos_ordem: u8,
    // ---- Favoritos: marcadores e tags (#58) ----
    /// Filtro de cor: `None` = todas, `Some("sem-cor")` = sem marcador.
    pub favoritos_cor: Option<String>,
    /// Filtro de tag (case-insensitive); `None` = todas.
    pub favoritos_tag: Option<String>,
    /// Catálogo de tags conhecidas, recarregado com as coleções.
    pub tags_disponiveis: Vec<String>,
    /// `versiculo_id` com o campo de nova tag aberto.
    pub favorito_tag_edicao: Option<i64>,
    /// Texto do campo de nova tag.
    pub favorito_tag_nova: String,
    // ---- Planos de leitura (#59) ----
    pub planos: Vec<PlanoLeitura>,
    pub plano_sel: Option<i64>,
    /// Dia visível no detalhe do plano.
    pub plano_dia: Option<PlanoDia>,
    pub plano_progresso: Option<Progresso>,
    /// Dia navegado (1-based); não é necessariamente o “hoje”.
    pub plano_dia_visivel: i32,
    /// Lista carregada ao menos uma vez.
    pub plano_carregado: bool,
    /// Confirmação em dois cliques do reinício.
    pub plano_confirmar_reinicio: bool,
    // ---- Planos: editor custom (#94) ----
    /// Todos os itens do plano selecionado.
    pub plano_itens: Vec<PlanoItem>,
    /// Nome em edição no formulário de renomear.
    pub plano_nome_edit: String,
    pub plano_novo_livro: Option<i64>,
    pub plano_novo_capitulo: i32,
    pub plano_novo_dia: i32,
    pub plano_confirmar_remocao: bool,
    /// Plano selecionado está pausado (#105).
    pub plano_pausado: bool,
    /// Plano selecionado repete ao concluir (#105).
    pub plano_repetir: bool,
    /// Plano escolhido para mesclar no selecionado (#105).
    pub plano_mesclar_origem: Option<i64>,
    /// Início do trecho sendo marcado (#108).
    pub trecho_inicio: i32,
    /// Fim do trecho sendo marcado (#108).
    pub trecho_fim: i32,
    /// Cor escolhida para o trecho (#108); `None` = sem cor.
    pub trecho_cor: Option<String>,
    /// Nota do trecho sendo marcado (#108).
    pub trecho_nota: String,
    // ---- Atalhos de leitura (#97) ----
    pub atalho_proximo_texto: String,
    pub atalho_anterior_texto: String,
    // ---- Seletor de livros ----
    pub seletor_termo: String,
    pub seletor_livro: Option<i64>,
    /// O campo do seletor assume o foco ao abrir.
    pub seletor_foco: bool,
    // ---- Editor de anotação (#39) ----
    pub erro_editor: String,
    /// Identidade da sessão do editor `(versiculo_id, id_anotacao)`.
    pub editor_sessao: Option<(i64, Option<i64>)>,
    /// Linha de base das alterações `(titulo, conteudo)`.
    pub editor_original: (String, String),
    /// Rascunho preservado ao fechar o editor: `(versiculo, anotação, título, conteúdo)`.
    pub editor_rascunho: Option<(i64, Option<i64>, String, String)>,
    /// Confirmação de descarte de alterações não salvas.
    pub editor_confirma: bool,
    // ---- Backup: restauração (#146) e formato do card (#156) ----
    /// Backup aguardando confirmação de restauração em Configurações.
    pub confirmar_restauracao: Option<PathBuf>,
    /// Formato escolhido para o card do versículo do dia.
    pub formato_card: crate::data::card::FormatoCard,

    // ---- "Ir para referência" (#44) ----
    /// O campo de referência assume o foco ao abrir.
    pub referencia_foco: bool,
    pub erro_referencia: String,
    // ---- Rodada #173–#191 ----
    /// Confirmação em dois cliques de "Zerar tempo de leitura" (#180).
    pub confirmar_zerar_tempo: bool,
    /// Seções marcadas na confirmação de importação seletiva (#188).
    pub imp_favoritos: bool,
    pub imp_anotacoes: bool,
    pub imp_planos: bool,
    pub imp_tempo: bool,
    pub imp_config: bool,
    pub imp_historico_capitulos: bool,
    /// Campo "Dia" do detalhe do plano (#179).
    pub plano_dia_alvo: i32,
    /// Janela de versículos renderizados (#176): índice do primeiro visível.
    pub biblia_janela_inicio: usize,
    /// Chave `(livro_id, capítulo)` da janela atual; trocar zera o início.
    pub biblia_janela_chave: (i64, i32),
    /// Âncora manual da janela (#176) após "mostrar mais"; `None` = segue a seleção.
    pub biblia_janela_ancora: Option<usize>,
    /// Capítulos lidos do livro aberto no seletor (#178), cache por livro.
    pub seletor_lidos: std::collections::HashSet<i32>,
    pub seletor_lidos_livro: Option<i64>,
}

impl EstadoUi {
    /// Opções da importação seletiva a partir dos checkboxes (#188).
    pub fn opcoes_importacao(&self) -> crate::data::models::ImportacaoOpcoes {
        crate::data::models::ImportacaoOpcoes {
            favoritos: self.imp_favoritos,
            anotacoes: self.imp_anotacoes,
            planos: self.imp_planos,
            tempo_leitura: self.imp_tempo,
            configuracoes: self.imp_config,
            historico: self.imp_historico_capitulos,
            capitulos_lidos: self.imp_historico_capitulos,
        }
    }
}

impl Default for EstadoUi {
    fn default() -> Self {
        Self {
            historico_termo: String::new(),
            historico_ordem: 0,
            historico_confirmar_limpeza: false,
            anotacoes_ordem: 0,
            anotacao_tag_edicao: None,
            anotacao_tag_nova: String::new(),
            favoritos_ordem: 0,
            favoritos_cor: None,
            favoritos_tag: None,
            tags_disponiveis: Vec::new(),
            favorito_tag_edicao: None,
            favorito_tag_nova: String::new(),
            planos: Vec::new(),
            plano_sel: None,
            plano_dia: None,
            plano_progresso: None,
            plano_dia_visivel: 1,
            plano_carregado: false,
            plano_confirmar_reinicio: false,
            plano_itens: Vec::new(),
            plano_nome_edit: String::new(),
            plano_novo_livro: None,
            plano_novo_capitulo: 1,
            plano_novo_dia: 1,
            plano_confirmar_remocao: false,
            plano_pausado: false,
            plano_repetir: false,
            plano_mesclar_origem: None,
            trecho_inicio: 1,
            trecho_fim: 1,
            trecho_cor: Some("ouro".to_string()),
            trecho_nota: String::new(),
            atalho_proximo_texto: String::new(),
            atalho_anterior_texto: String::new(),
            seletor_termo: String::new(),
            seletor_livro: None,
            seletor_foco: true,
            erro_editor: String::new(),
            editor_sessao: None,
            editor_original: (String::new(), String::new()),
            editor_rascunho: None,
            editor_confirma: false,
            confirmar_restauracao: None,
            formato_card: crate::data::card::FormatoCard::Quadrado,
            referencia_foco: true,
            erro_referencia: String::new(),
            confirmar_zerar_tempo: false,
            imp_favoritos: true,
            imp_anotacoes: true,
            imp_planos: true,
            imp_tempo: true,
            imp_config: true,
            imp_historico_capitulos: true,
            plano_dia_alvo: 1,
            biblia_janela_inicio: 0,
            biblia_janela_chave: (0, 0),
            biblia_janela_ancora: None,
            seletor_lidos: std::collections::HashSet::new(),
            seletor_lidos_livro: None,
        }
    }
}

pub mod anotacoes;
pub mod biblia;
pub mod busca;
pub mod configuracoes;
pub mod favoritos;
pub mod historico;
pub mod inicio;
pub mod overlays;
pub mod planos;
pub mod referencias;
pub mod sidebar;
pub mod versiculo_dia;

#[cfg(test)]
mod testes;
