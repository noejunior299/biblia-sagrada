//! Strings visíveis da interface (#184).
//!
//! Fundação de i18n: todas as strings de tela passam por este módulo,
//! com `pt-BR` como idioma atual (sem tradução nova nesta rodada).
//! Os formatos com `{}` são estáveis para tradução futura — nunca mude a
//! ordem dos placeholders sem mudar todos os chamadores.
//!
//! Nomes próprios bíblicos (livros, `KJA`) ficam fora daqui de propósito.

use crate::app::Pagina;

/// Nome de página exibido na barra lateral e anunciado na navegação (#190).
pub fn nome_pagina(pagina: Pagina) -> &'static str {
    match pagina {
        Pagina::Inicio => pt::PAGINA_INICIO,
        Pagina::Biblia => pt::PAGINA_BIBLIA,
        Pagina::Busca => pt::PAGINA_BUSCA,
        Pagina::Favoritos => pt::PAGINA_FAVORITOS,
        Pagina::Anotacoes => pt::PAGINA_ANOTACOES,
        Pagina::Configuracoes => pt::PAGINA_CONFIGURACOES,
        Pagina::Historico => pt::PAGINA_HISTORICO,
        Pagina::VersiculoDia => pt::PAGINA_VERSICULO_DIA,
        Pagina::Planos => pt::PAGINA_PLANOS,
    }
}

/// Anúncio (leitor de tela) ao carregar um capítulo (#190):
/// `"Gênesis 1, 31 versículos"`.
pub fn anuncio_capitulo(livro_nome: &str, capitulo: i32, total_versiculos: usize) -> String {
    format!(
        "{} {}, {} {}",
        livro_nome,
        capitulo,
        total_versiculos,
        pt::VERSICULOS
    )
}

/// Título da janela para a página atual (#151), via i18n (#184).
pub fn titulo_janela(pagina: Pagina, livro_nome: Option<&str>, capitulo: i32) -> String {
    match pagina {
        Pagina::Inicio => pt::TITULO_INICIO.to_string(),
        Pagina::Biblia => match livro_nome {
            Some(nome) => format!("{} {} — Bíblia Sagrada", nome, capitulo),
            None => pt::TITULO_BIBLIA.to_string(),
        },
        Pagina::Busca => pt::TITULO_BUSCA.to_string(),
        Pagina::Favoritos => pt::TITULO_FAVORITOS.to_string(),
        Pagina::Anotacoes => pt::TITULO_ANOTACOES.to_string(),
        Pagina::Configuracoes => pt::TITULO_CONFIGURACOES.to_string(),
        Pagina::Historico => pt::TITULO_HISTORICO.to_string(),
        Pagina::VersiculoDia => pt::TITULO_VERSICULO_DIA.to_string(),
        Pagina::Planos => pt::TITULO_PLANOS.to_string(),
    }
}

/// Strings em português (idioma atual; placeholders estáveis).
pub mod pt {
    // Páginas / títulos
    pub const PAGINA_INICIO: &str = "Início";
    pub const PAGINA_BIBLIA: &str = "Bíblia";
    pub const PAGINA_BUSCA: &str = "Buscar";
    pub const PAGINA_FAVORITOS: &str = "Favoritos";
    pub const PAGINA_ANOTACOES: &str = "Anotações";
    pub const PAGINA_CONFIGURACOES: &str = "Configurações";
    pub const PAGINA_HISTORICO: &str = "Histórico";
    pub const PAGINA_VERSICULO_DIA: &str = "Versículo do dia";
    pub const PAGINA_PLANOS: &str = "Planos";

    pub const TITULO_INICIO: &str = "Bíblia Sagrada — Início";
    pub const TITULO_BIBLIA: &str = "Bíblia Sagrada";
    pub const TITULO_BUSCA: &str = "Buscar — Bíblia Sagrada";
    pub const TITULO_FAVORITOS: &str = "Favoritos — Bíblia Sagrada";
    pub const TITULO_ANOTACOES: &str = "Anotações — Bíblia Sagrada";
    pub const TITULO_CONFIGURACOES: &str = "Configurações — Bíblia Sagrada";
    pub const TITULO_HISTORICO: &str = "Histórico — Bíblia Sagrada";
    pub const TITULO_VERSICULO_DIA: &str = "Versículo do dia — Bíblia Sagrada";
    pub const TITULO_PLANOS: &str = "Planos de leitura — Bíblia Sagrada";

    pub const VERSICULOS: &str = "versículos";

    // Leitor (Bíblia)
    pub const ANTERIOR: &str = "Anterior";
    pub const PROXIMO: &str = "Próximo";
    pub const ESCOLHER_LIVRO: &str = "Escolher livro";
    pub const OUVIR_CAPITULO: &str = "Ouvir capítulo";
    pub const PARAR_DE_OUVIR: &str = "Parar de ouvir";
    pub const SALVAR_CAPITULO_PDF: &str = "Salvar capítulo (PDF)";
    pub const COPIAR_CAPITULO: &str = "Copiar capítulo";
    pub const CENTRALIZAR_VERSICULO: &str = "Centralizar no versículo";
    pub const CAPITULO_LIDO: &str = "Capítulo lido";
    pub const MOSTRAR_ANTERIORES: &str = "Mostrar versículos anteriores";
    pub const MOSTRAR_POSTERIORES: &str = "Mostrar mais versículos";
    pub const FAVORITAR: &str = "Favoritar";
    pub const REMOVER_FAVORITO: &str = "Remover favorito";
    pub const COPIAR: &str = "Copiar";
    pub const ANOTAR: &str = "Anotar";
    pub const REFERENCIAS: &str = "Referências";

    // Planos
    pub const DIA_ANTERIOR: &str = "Dia anterior";
    pub const PROXIMO_DIA: &str = "Próximo dia";
    pub const IR_PARA_DIA: &str = "Dia";
    pub const VOLTAR_DIA_ATUAL: &str = "Voltar ao dia atual";

    // Configurações / dados
    pub const ZERAR_TEMPO_LEITURA: &str = "Zerar tempo de leitura";
    pub const CONFIRMAR_ZERAR_TEMPO: &str = "Confirmar zerar tempo";
    pub const IMPORTAR_PACOTE_TRADUCAO: &str = "Importar pacote de tradução";
    pub const TRADUCAO_EMBUTIDA: &str = "King James em Português (embutida)";
    pub const FECHAR: &str = "Fechar";
    pub const CANCELAR: &str = "Cancelar";
    pub const IMPORTAR: &str = "Importar";
    pub const IMPORTAR_E_SUBSTITUIR: &str = "Importar e substituir";

    // Atalhos
    pub const ATALHOS_TITULO: &str = "Atalhos de teclado";
    pub const ATALHO_SETAS_VERSICULO: &str =
        "Versículo anterior ou seguinte (sem seleção: primeiro/último)";
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_e_anuncio_usam_pt_br_estavel() {
        assert_eq!(nome_pagina(Pagina::Biblia), "Bíblia");
        assert_eq!(nome_pagina(Pagina::Planos), "Planos");
        assert_eq!(
            anuncio_capitulo("Gênesis", 1, 31),
            "Gênesis 1, 31 versículos"
        );
        assert!(titulo_janela(Pagina::Inicio, None, 1).contains("Início"));
    }
}
