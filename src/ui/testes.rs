//! Harness de UI (#28), sem dependência externa.
//!
//! Um `egui::Context` + `BibliaApp::novo_para_teste` (banco em memória) bastam
//! para abrir e fechar frames reais: cada página é desenhada em um
//! `CentralPanel` e o frame é terminado com `end_frame`. Se algum widget
//! tentar acessar um recurso ausente ou violar uma asserção do egui, o teste
//! falha. Interação por ponteiro/teclado (cliques reais) exigiria
//! `egui_kittest`; isso depende de dev-dependency, que não é deste módulo.

use eframe::egui;

use crate::app::{BibliaApp, Pagina};

/// Todas as páginas têm a mesma assinatura, o que permite um harness único.
type Desenho = fn(&mut egui::Ui, &mut BibliaApp);

fn app_de_teste() -> (egui::Context, BibliaApp) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let app = BibliaApp::novo_para_teste(&ctx);
    (ctx, app)
}

/// Um frame completo: início, desenho no CentralPanel e fim sem panics.
fn desenhar(ctx: &egui::Context, app: &mut BibliaApp, desenho: Desenho) {
    ctx.begin_pass(Default::default());
    egui::CentralPanel::default().show(ctx, |ui| desenho(ui, app));
    drop(ctx.end_pass()); // não `let _ = ...`; FullOutput não é Result
}

fn desenhar_overlays(ctx: &egui::Context, app: &mut BibliaApp) {
    ctx.begin_pass(Default::default());
    egui::CentralPanel::default().show(ctx, |_| {});
    crate::ui::overlays::ui(ctx, app);
    drop(ctx.end_pass()); // não `let _ = ...`; FullOutput não é Result
}

#[test]
fn paginas_desenham_sem_panico() {
    let (ctx, mut app) = app_de_teste();

    let paginas: [(Pagina, Desenho); 9] = [
        (Pagina::Inicio, crate::ui::inicio::ui),
        (Pagina::Biblia, crate::ui::biblia::ui),
        (Pagina::Busca, crate::ui::busca::ui),
        (Pagina::Favoritos, crate::ui::favoritos::ui),
        (Pagina::Planos, crate::ui::planos::ui),
        (Pagina::Anotacoes, crate::ui::anotacoes::ui),
        (Pagina::VersiculoDia, crate::ui::versiculo_dia::ui),
        (Pagina::Configuracoes, crate::ui::configuracoes::ui),
        (Pagina::Historico, crate::ui::historico::ui),
    ];
    for (pagina, desenho) in paginas {
        app.pagina = pagina;
        desenhar(&ctx, &mut app, desenho);
    }
}

/// #30: o estado em que só `historico_versiculos` tem dados é o que motivou
/// a issue. A página precisa desenhar sem panico e mostrar o versículo.
#[test]
fn historico_com_apenas_versiculos_visitados() {
    let (ctx, mut app) = app_de_teste();
    app.db
        .limpar_historico()
        .expect("limpar histórico no banco em memória");

    let id = app
        .db
        .versiculos(1, 1)
        .expect("versículos no banco em memória")
        .first()
        .map(|versiculo| versiculo.id);
    if let Some(id) = id {
        app.db
            .registrar_versiculo(id)
            .expect("registrar versículo no banco em memória");
        assert!(app.db.historico().unwrap().is_empty());
        assert_eq!(app.db.historico_versiculos().unwrap().len(), 1);
    }

    app.pagina = Pagina::Historico;
    desenhar(&ctx, &mut app, crate::ui::historico::ui);

    // Limpeza também precisa desenhar sem panico e não mexer nos favoritos.
    app.db
        .limpar_historico()
        .expect("limpar histórico no banco em memória");
    desenhar(&ctx, &mut app, crate::ui::historico::ui);
}

/// #57: painel por versículo de referências cruzadas desenha sem panico e
/// navega para o versículo alvo.
#[test]
fn referencias_cruzadas_painel_e_navegacao_sem_panico() {
    let (ctx, mut app) = app_de_teste();
    app.navegar(Pagina::Biblia);
    app.carregar_capitulo_avisando();

    let id = app.versiculos.first().map(|v| v.id).expect("versículo");
    // Abre o painel por versículo.
    app.toggle_referencias_cruzadas(id);
    assert_eq!(app.referencias_cruzadas_versiculo, Some(id));
    desenhar(&ctx, &mut app, crate::ui::biblia::ui);

    // Navegar para o primeiro alvo fecha o painel e muda de versículo.
    if let Some(alvo) = app.referencias_cruzadas.first().cloned() {
        app.abrir_versiculo(alvo.referencia_versiculo_id);
        assert!(app.referencias_cruzadas_versiculo.is_none());
        assert!(app.referencias_cruzadas.is_empty());
        desenhar(&ctx, &mut app, crate::ui::biblia::ui);
        // A navegação realmente moveu o cursor de leitura.
        assert!(
            app.versiculo_sel.is_some(),
            "navegação não selecionou versículo"
        );
    } else {
        // Sem referências, o painel ainda desenha sem panico.
        assert!(app.referencias_cruzadas.is_empty());
    }

    // Fechar explicitamente.
    app.toggle_referencias_cruzadas(id);
    app.toggle_referencias_cruzadas(id);
    assert!(app.referencias_cruzadas_versiculo.is_none());
}

/// Fluxos básicos (#28): navegação, busca, favoritar e editor de anotação,
/// além dos overlays/modal, todos com o mesmo frame real do egui.
#[test]
fn fluxos_e_modais_desenham_sem_panico() {
    let (ctx, mut app) = app_de_teste();
    let id = app
        .db
        .versiculos(1, 1)
        .expect("versículos no banco em memória")
        .first()
        .map(|versiculo| versiculo.id);

    app.navegar(Pagina::Busca);
    app.busca_termo = "Deus".to_owned();
    app.executar_busca();
    desenhar(&ctx, &mut app, crate::ui::busca::ui);

    if let Some(id) = id {
        app.toggle_favorito(id);
        app.navegar(Pagina::Favoritos);
        desenhar(&ctx, &mut app, crate::ui::favoritos::ui);

        app.editar_anotacao(id, None);
        desenhar_overlays(&ctx, &mut app);
        app.editor = None;
    }

    app.sobre = true;
    desenhar_overlays(&ctx, &mut app);
    app.sobre = false;

    app.atalhos = true;
    desenhar_overlays(&ctx, &mut app);
    app.atalhos = false;

    app.dialogo_referencia = true;
    desenhar_overlays(&ctx, &mut app);
    app.dialogo_referencia = false;

    app.seletor_livros = true;
    desenhar_overlays(&ctx, &mut app);
    app.seletor_livros = false;
}

// ----------------------------------------------------------------------------
// Issue #53 — caminho de erro: falhas de dados NUNCA são engolidas.
// ----------------------------------------------------------------------------

/// `BibliaError` propagado vira aviso não-bloqueante; nada é silenciado.
#[test]
fn erro_de_dados_nao_e_engolido_aviso_nao_bloqueante() {
    let (ctx, mut app) = app_de_teste();
    drop(ctx); // contexto não é necessário para este caminho

    // Antes: nenhum aviso.
    assert!(app.status.is_none());

    app.avisar_falha_dados(
        "carregar o capítulo",
        &crate::data::models::BibliaError::Outro("falha simulada de SQLite".to_owned()),
    );

    let (mensagem, _instante) = app
        .status
        .clone()
        .expect("falha de dados deve produzir aviso, não silêncio");
    // Não mascara: a causa aparece; a ação é sugerida; dados são preservados.
    assert!(mensagem.contains("Não foi possível carregar o capítulo"));
    assert!(mensagem.contains("falha simulada de SQLite"));
    assert!(mensagem.contains("mantidos"));
    assert!(mensagem.contains("tente novamente"));
}

/// `carregar_capitulo` devolve `Result` (não `()` mascarado). No caminho
/// feliz em memória retorna `Ok(())`; a assinatura prova que `Err` propaga.
#[test]
fn carregar_capitulo_retorna_result_e_nao_mascara() {
    let (_ctx, mut app) = app_de_teste();
    app.pagina = Pagina::Biblia;
    // Caminho feliz não é "empty como se não houvesse dados".
    app.carregar_capitulo()
        .expect("carregar capítulo no banco em memória");
    assert!(!app.versiculos.is_empty() || app.livros.is_empty());
}

/// `recarregar_colecoes` devolve `Result` (#53); em memória, `Ok`.
#[test]
fn recarregar_colecoes_retorna_result_e_nao_mascara() {
    let (_ctx, mut app) = app_de_teste();
    app.recarregar_colecoes()
        .expect("recarregar coleções no banco em memória");
}

// ----------------------------------------------------------------------------
// Issue #63 — memória: ids de ScrollArea por capítulo não crescem sem limite.
// ----------------------------------------------------------------------------

#[test]
fn scroll_area_memoria_nao_cresce_indefinidamente() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = app_de_teste().1;

    // Estado de rolagem por capítulo; 1.189 capítulos + páginas.
    let base = ctx.data(|d| d.len());
    for cap in 1..=1189_i32 {
        let id = egui::Id::new(format!("tela-biblia-1-{cap}"));
        // Simula rolagem persistida sob esse id (como `ScrollArea` faz).
        ctx.data_mut(|d| d.insert_persisted(id, egui::containers::scroll_area::State::default()));
        // Nossa limpeza ao trocar de rolagem (#63).
        app.registrar_id_scroll(&ctx, id);
    }

    // Sem limpeza haveria ~1189 estados acumulados; com `registrar_id_scroll`
    // removendo o anterior, resta no máximo o id atual.
    let depois = ctx.data(|d| d.len());
    assert!(
        depois <= base + 1,
        "egui::Memory cresceu sem limite: base={base} depois={depois}"
    );
}

/// #80: favorito com marcador e tag, filtros ativos, desenha sem pânico.
#[test]
fn favoritos_com_marcadores_e_filtros_desenham() {
    let (ctx, mut app) = app_de_teste();
    let id = app
        .db
        .versiculos(1, 1)
        .expect("versículos no banco em memória")
        .first()
        .map(|v| v.id)
        .expect("primeiro versículo");
    app.db.toggle_favorito(id).expect("favoritar");
    app.db
        .definir_cor_favorito(id, Some("ouro"))
        .expect("definir cor");
    app.db
        .adicionar_tag_favorito(id, "promessa")
        .expect("adicionar tag");
    app.recarregar_colecoes().expect("recarregar coleções");
    app.ui.favoritos_cor = Some("ouro".to_owned());
    app.ui.favoritos_tag = Some("promessa".to_owned());
    desenhar(&ctx, &mut app, crate::ui::favoritos::ui);
}

/// #81: o leitor desenha com favorito colorido (fundo suave).
#[test]
fn biblia_com_favorito_colorido_desenha() {
    let (ctx, mut app) = app_de_teste();
    let id = app
        .db
        .versiculos(1, 1)
        .expect("versículos no banco em memória")
        .first()
        .map(|v| v.id)
        .expect("primeiro versículo");
    app.db.toggle_favorito(id).expect("favoritar");
    app.db
        .definir_cor_favorito(id, Some("vinho"))
        .expect("definir cor");
    app.recarregar_colecoes().expect("recarregar coleções");
    desenhar(&ctx, &mut app, crate::ui::biblia::ui);
}

/// #82: plano embutido, iniciar, concluir item, navegar dias e desenhar.
#[test]
fn planos_progresso_e_checklist() {
    let (ctx, mut app) = app_de_teste();
    app.recarregar_planos();
    assert!(!app.ui.planos.is_empty(), "planos embutidos disponíveis");
    assert!(app.ui.plano_sel.is_some(), "primeiro plano selecionado");
    app.iniciar_plano_selecionado();
    let dia = app.ui.plano_dia.clone().expect("dia do plano carregado");
    let item = dia.itens.first().expect("item no dia 1").clone();
    app.marcar_item_plano(item.dia, item.livro_id, item.capitulo, true);
    let progresso = app.ui.plano_progresso.clone().expect("progresso");
    assert!(progresso.itens_concluidos >= 1);
    app.plano_proximo_dia();
    app.plano_dia_anterior();
    desenhar(&ctx, &mut app, crate::ui::planos::ui);
}

/// #86: o modal Sobre desenha o avatar embutido e os links sem pânico.
#[test]
fn sobre_com_avatar_e_links_desenha() {
    let (ctx, mut app) = app_de_teste();
    app.sobre = true;
    desenhar_overlays(&ctx, &mut app);
}

/// #90: marcar/desmarcar o capítulo aberto sincroniza o banco e desenha.
#[test]
fn biblia_marca_capitulo_lido() {
    let (ctx, mut app) = app_de_teste();
    let livro_id = app.livros[app.livro_idx].id;
    app.carregar_capitulo().expect("carregar capítulo");
    assert!(!app.capitulo_lido);
    app.definir_capitulo_lido(true);
    assert!(app.capitulo_lido);
    assert!(app
        .db
        .capitulo_lido(livro_id, app.capitulo)
        .expect("estado no banco"));
    desenhar(&ctx, &mut app, crate::ui::biblia::ui);
    app.definir_capitulo_lido(false);
    assert!(!app.capitulo_lido);
}

/// #152: soltar arquivo `.json` na janela vira importação pendente (nunca
/// importa direto); outro tipo só avisa.
#[test]
fn arquivos_soltos_viram_importacao_pendente() {
    let (_ctx, mut app) = app_de_teste();
    app.receber_arquivos_soltos(&[std::path::PathBuf::from("/tmp/notas.txt")]);
    assert!(app.importacao_pendente.is_none());
    app.receber_arquivos_soltos(&[
        std::path::PathBuf::from("/tmp/notas.txt"),
        std::path::PathBuf::from("/tmp/export.JSON"),
    ]);
    assert_eq!(
        app.importacao_pendente.as_deref(),
        Some(std::path::Path::new("/tmp/export.JSON"))
    );
}

/// #151/#154: título dinâmico por página/capítulo e texto falado do capítulo.
#[test]
fn titulo_e_texto_de_leitura() {
    let (_ctx, mut app) = app_de_teste();
    app.pagina = Pagina::Inicio;
    assert_eq!(app.titulo_janela_atual(), "Bíblia Sagrada — Início");
    app.pagina = Pagina::Biblia;
    app.carregar_capitulo().expect("carregar capítulo");
    let nome = app.livros[app.livro_idx].nome.clone();
    assert_eq!(
        app.titulo_janela_atual(),
        format!("{nome} {} — Bíblia Sagrada", app.capitulo)
    );

    let versiculos = vec![
        crate::data::models::Versiculo {
            id: 1,
            livro_id: 1,
            capitulo: 117,
            numero: 1,
            texto: "Louvai ao Senhor".to_string(),
        },
        crate::data::models::Versiculo {
            id: 2,
            livro_id: 1,
            capitulo: 117,
            numero: 2,
            texto: "todas as nações".to_string(),
        },
    ];
    let texto = crate::app::texto_para_leitura("Salmos", 117, &versiculos);
    assert_eq!(
        texto,
        "Salmos, capítulo 117. Versículo 1: Louvai ao Senhor. Versículo 2: todas as nações. "
    );
}

/// #97: teste de interação real com `egui_kittest` (AccessKit):
/// clicar no item "Planos" da sidebar navega para a página.
#[test]
fn kittest_sidebar_navega_para_planos() {
    use egui_kittest::kittest::Queryable;
    let mut harness = egui_kittest::Harness::builder()
        .build_eframe(|cc| BibliaApp::novo_para_teste(&cc.egui_ctx));
    harness.get_by_label("Planos").click();
    harness.run();
    assert_eq!(harness.state().pagina, Pagina::Planos);
}
