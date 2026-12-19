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

    // ---- Telas restantes (rodada de consistência do i18n) ----
    pub const ABERTO_A_QUALQUER_DUVIDA: &str = "Aberto a qualquer dúvida.";
    pub const ABRIR: &str = "Abrir";
    pub const ABRIR_A_BIBLIA: &str = "Abrir a Bíblia";
    pub const ABRIR_REFERENCIA: &str = "Abrir referência";
    pub const ADICIONAR: &str = "Adicionar";
    pub const ALTERNAR_TEMA: &str = "Alternar tema";
    pub const ALTO_CONTRASTE: &str = "Alto contraste";
    pub const ANOTACAO: &str = "Anotação";
    pub const AS_MUDANCAS_SAO_APLICADAS_IMEDIATAMENTE: &str =
        "As mudanças são aplicadas imediatamente.";
    pub const TECLAS_PROXIMO_ANTERIOR_DEVEM_DIFERIR: &str =
        "As teclas de próximo e anterior precisam ser diferentes.";
    pub const ATALHOS: &str = "Atalhos";
    pub const ATALHOS_DE_LEITURA_CAPITULO_ANTERIOR_PROXIMO: &str =
        "Atalhos de leitura (capítulo anterior/próximo)";
    pub const ATE: &str = "até";
    pub const AUMENTAR: &str = "Aumentar";
    pub const AUMENTAR_ESCALA_GLOBAL: &str = "Aumentar escala global";
    pub const AUMENTAR_FONTE: &str = "Aumentar fonte";
    pub const A_LEITURA_ACONTECE_AQUI_MESMO_SEM_CONEXAO: &str =
        "A leitura acontece aqui, mesmo sem conexão.";
    pub const BIBLIA_KING_JAMES: &str = "Bíblia King James";
    pub const BUSCANDO_RETICENCIAS: &str = "Buscando…";
    pub const BUSCAR_NAS_ANOTACOES: &str = "Buscar nas anotações";
    pub const BUSCAR_NA_BIBLIA: &str = "Buscar na Bíblia";
    pub const BUSCAR_NOS_FAVORITOS: &str = "Buscar nos favoritos";
    pub const BUSCAR_NO_HISTORICO: &str = "Buscar no histórico";
    pub const BUSCAR_POR_VOZ: &str = "Buscar por voz";
    pub const BUSCAR_VERSICULO: &str = "Buscar versículo";
    pub const CAPITULOS_E_VERSICULOS_QUE_VOCE_VISITOU: &str =
        "Capítulos e versículos que você visitou.";
    pub const COMPARTILHAR_COMO_IMAGEM: &str = "Compartilhar como imagem";
    pub const COMPARTILHAR_VERSICULO: &str = "Compartilhar versículo";
    pub const CONTEUDO: &str = "Conteúdo";
    pub const CONTINUAR_EDITANDO: &str = "Continuar editando";
    pub const CONTINUAR_LEITURA: &str = "Continuar leitura";
    pub const COPIAR_PARA_POST: &str = "Copiar para post";
    pub const COPIAR_VERSICULO: &str = "Copiar versículo";
    pub const CRIADOR_DO_APLICATIVO: &str = "Criador do aplicativo";
    pub const CRIAR_PLANO: &str = "+ Criar plano";
    pub const DE: &str = "De";
    pub const DESCARTAR_ALTERACOES: &str = "Descartar alterações";
    pub const DESCARTAR_E_SAIR: &str = "Descartar e sair";
    pub const DIGITE_TRES_CARACTERES: &str =
        "Digite ao menos três caracteres para encontrar versículos.";
    pub const DIMINUIR: &str = "Diminuir";
    pub const DIMINUIR_ESCALA_GLOBAL: &str = "Diminuir escala global";
    pub const DIMINUIR_FONTE: &str = "Diminuir fonte";
    pub const DISTANCIA: &str = "distância";
    pub const EDITAR: &str = "Editar";
    pub const EDITAR_PLANO: &str = "Editar plano";
    pub const ENCONTRE_VERSICULOS_POR_PALAVRAS_OU_FRASES: &str =
        "Encontre versículos por palavras ou frases.";
    pub const ESCALA_100: &str = "Escala 100%";
    pub const ESCALA_200: &str = "Escala 200%";
    pub const ESCALA_GLOBAL_DA_INTERFACE: &str = "Escala global da interface";
    pub const ESCOLHA_UM_LIVRO_PARA_VER_OS_CAPITULOS: &str =
        "Escolha um livro para ver os capítulos.";
    pub const ESCREVA_SUA_REFLEXAO_SOBRE_ESTE_VERSICULO: &str =
        "Escreva sua reflexão sobre este versículo...";
    pub const ESTA_ANOTACAO_TEM_ALTERACOES_NAO_SALVAS: &str =
        "Esta anotação tem alterações não salvas.";
    pub const EXEMPLO_GN_1_MT_15_3_OU_JO_3_16: &str = "Exemplo: Gn 1, Mt 15,3 ou Jo 3:16";
    pub const EXPORTAR_ICS: &str = "Exportar .ics";
    pub const EXPORTAR_MEUS_DADOS: &str = "Exportar meus dados";
    pub const EXPORTAR_RETICENCIAS: &str = "Exportar…";
    pub const EX_LEFT_P: &str = "ex.: Left, P";
    pub const EX_RIGHT_N: &str = "ex.: Right, N";
    pub const FAMILIA_DA_FONTE: &str = "Família da fonte";
    pub const DADOS_EXPORTADOS_NO_FORMATO_ESCOLHIDO: &str =
        "Favoritos, anotações e preferências no formato escolhido.";
    pub const FAZER_BACKUP_AGORA: &str = "Fazer backup agora";
    pub const FONTE_PADRAO: &str = "Fonte padrão";
    pub const FORMATO_DA_EXPORTACAO: &str = "Formato da exportação";
    pub const FORMATO_DA_IMAGEM: &str = "Formato da imagem";
    pub const IMPORTAR_RETICENCIAS: &str = "Importar…";
    pub const IMPRIMIR_CAPITULO: &str = "Imprimir capítulo";
    pub const IR: &str = "Ir";
    pub const IR_PARA_A_BIBLIA: &str = "Ir para a Bíblia";
    pub const IR_PARA_REFERENCIA: &str = "Ir para referência";
    pub const IR_PARA_REFERENCIA_RETICENCIAS: &str = "Ir para referência…";
    pub const KING_JAMES_EM_PORTUGUES_KJA: &str = "King James em Português (KJA)";
    pub const LEITURA_E_ORACAO: &str = "Leitura e oração";
    pub const LER: &str = "Ler";
    pub const SUBTITULO_PLANOS_LEITURA: &str =
        "Leve a Bíblia inteira em etapas, um dia de cada vez.";
    pub const LIMPAR_BUSCA: &str = "Limpar busca";
    pub const LIMPAR_FILTROS: &str = "Limpar filtros";
    pub const LIMPAR_HISTORICO: &str = "Limpar histórico";
    pub const LIMPAR_TUDO: &str = "Limpar tudo";
    pub const LIVRO_CAPITULO_E_VERSICULO: &str = "Livro, capítulo e versículo";
    pub const MARCADOR: &str = "Marcador";
    pub const MARCADOR_DOIS_PONTOS: &str = "Marcador:";
    pub const MARCADOR_POR_TRECHO: &str = "Marcador por trecho";
    pub const MESCLAR: &str = "Mesclar";
    pub const MESCLAR_NO_PLANO: &str = "Mesclar no plano";
    pub const MODO_FOCO: &str = "Modo foco";
    pub const NAO_FOI_POSSIVEL_ABRIR_O_BANCO_DE_DADOS: &str =
        "Não foi possível abrir o banco de dados";
    pub const NAO_FOI_POSSIVEL_CARREGAR_ESTE_DIA: &str = "Não foi possível carregar este dia.";
    pub const NAO_HA_VERSICULO_DO_DIA_DISPONIVEL: &str = "Não há versículo do dia disponível.";
    pub const NENHUMA_ANOTACAO_CORRESPONDE_A_BUSCA: &str = "Nenhuma anotação corresponde à busca.";
    pub const NENHUMA_REFERENCIA_CRUZADA_PARA_ESTE_VERSICULO: &str =
        "Nenhuma referência cruzada para este versículo.";
    pub const NENHUM_BACKUP_AINDA: &str =
        "Nenhum backup encontrado ainda. Backups automáticos são criados na abertura do app.";
    pub const NENHUM_CAPITULO_NESTE_DIA: &str = "Nenhum capítulo neste dia.";
    pub const NENHUM_CAPITULO_REGISTRADO: &str =
        "Nenhum capítulo registrado. Abra um capítulo na Bíblia.";
    pub const NENHUM_FAVORITO_NA_BUSCA_OU_FILTROS: &str =
        "Nenhum favorito corresponde à busca ou aos filtros.";
    pub const NENHUM_ITEM_CORRESPONDE_A_BUSCA: &str = "Nenhum item corresponde à busca.";
    pub const NENHUM_PLANO_DISPONIVEL_NO_MOMENTO: &str = "Nenhum plano disponível no momento.";
    pub const NOE_JUNIOR_DOMBAXI_IDAGI: &str = "Noé Júnior Dombaxi Idagi";
    pub const NOME: &str = "Nome";
    pub const NOME_DO_LIVRO: &str = "Nome do livro";
    pub const NOTA_OPCIONAL: &str = "Nota (opcional)";
    pub const NOVA_ANOTACAO: &str = "Nova anotação";
    pub const NOVA_TAG: &str = "nova tag";
    pub const OS_VERSICULOS_QUE_VOCE_GUARDOU: &str = "Os versículos que você guardou.";
    pub const OUTRAS_TRADUCOES_NAO_INCLUIDAS: &str = "Outras traduções não incluídas";
    pub const PAGINA_ANTERIOR: &str = "Página anterior";
    pub const PALAVRAS_OU_FRASES_PARA_BUSCAR: &str = "Palavras ou frases para buscar";
    pub const PAUSADO: &str = "pausado";
    pub const PLANOS_DE_LEITURA: &str = "Planos de leitura";
    pub const POR_PAGINA: &str = "Por página";
    pub const PROXIMA_PAGINA: &str = "Próxima página";
    pub const QUE_A_PALAVRA_DE_DEUS_ILUMINE_O_SEU_DIA: &str =
        "Que a palavra de Deus ilumine o seu dia.";
    pub const RECOLHER_MENU: &str = "Recolher menu";
    pub const REFERENCIAS_CRUZADAS: &str = "Referências cruzadas";
    pub const REMOVER: &str = "Remover";
    pub const RESTAURAR_RETICENCIAS: &str = "Restaurar…";
    pub const EXPLICACAO_RESTAURAR_BACKUP: &str = "Restaurar volta favoritos, anotações, planos e configurações ao estado do backup. Um backup do estado atual é criado antes.";
    pub const SAIR: &str = "Sair";
    pub const SAIR_DO_MODO_FOCO: &str = "Sair do modo foco";
    pub const SALVAR_ANOTACAO: &str = "Salvar anotação";
    pub const SALVAR_ATALHOS: &str = "Salvar atalhos";
    pub const SALVAR_NOME: &str = "Salvar nome";
    pub const SELECIONE_UM_PLANO: &str = "Selecione um plano.";
    pub const FAVORITOS_E_ANOTACOES_LOCAIS: &str =
        "Seus favoritos e anotações ficam neste computador.";
    pub const SEU_CADERNO: &str = "Seu caderno";
    pub const SINCRONIZADO_COM_OS_PLANOS_DE_LEITURA: &str = "sincronizado com os planos de leitura";
    pub const SOBRE: &str = "Sobre";
    pub const SOBRE_ESTE_APLICATIVO: &str = "Sobre este aplicativo";
    pub const SUAS_REFLEXOES_SOBRE_A_ESCRITURA: &str = "Suas reflexões sobre a Escritura.";
    pub const TAG: &str = "Tag";
    pub const TAMANHO_DO_TEXTO: &str = "Tamanho do texto";
    pub const TELA_CHEIA: &str = "Tela cheia";
    pub const TENTAR_NOVAMENTE: &str = "Tentar novamente";
    pub const TESTAR_NOTIFICACAO: &str = "Testar notificação";
    pub const TITULO: &str = "Título";
    pub const TODOS_OS_LIVROS: &str = "Todos os livros";
    pub const TRADUCAO_ATIVA_KING_JAMES_EM_PORTUGUES_KJA: &str =
        "Tradução ativa: King James em Português (KJA)";
    pub const TRADUCAO_DA_LEITURA: &str = "Tradução da leitura";
    pub const TUDO_LOCAL_SEM_CONEXAO: &str = "Tudo fica neste computador, disponível sem conexão.";
    pub const AVISO_BACKUP_PREVIO_ANTES_DE_IMPORTAR: &str =
        "Um backup automático dos dados atuais será criado antes. Deseja continuar?";
    pub const UM_TITULO_BREVE: &str = "Um título breve";
    pub const DICA_SETAS_OU_TAB_ENTER: &str =
        "Use as setas ou Tab para navegar. Enter seleciona o livro.";
    pub const VERSAO_EM_PORTUGUES: &str = "Versão em Português";
    pub const VER_FAVORITOS: &str = "Ver favoritos";
    pub const VER_HISTORICO: &str = "Ver histórico";
    pub const VER_VERSICULO: &str = "Ver versículo";
    pub const DICA_BUSCAR_REFERENCIA: &str =
        "Você também pode buscar uma referência, como Gênesis 5,2.";
    pub const ZERAR_TODO_O_TEMPO_DE_LEITURA_REGISTRADO: &str =
        "Zerar todo o tempo de leitura registrado?";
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
