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
    let _ = ctx.end_pass();
}

fn desenhar_overlays(ctx: &egui::Context, app: &mut BibliaApp) {
    ctx.begin_pass(Default::default());
    egui::CentralPanel::default().show(ctx, |_| {});
    crate::ui::overlays::ui(ctx, app);
    let _ = ctx.end_pass();
}

#[test]
fn paginas_desenham_sem_panico() {
    let (ctx, mut app) = app_de_teste();

    let paginas: [(Pagina, Desenho); 5] = [
        (Pagina::Inicio, crate::ui::inicio::ui),
        (Pagina::Biblia, crate::ui::biblia::ui),
        (Pagina::Busca, crate::ui::busca::ui),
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
    app.limpar_historico();

    let id = app
        .db
        .versiculos(1, 1)
        .ok()
        .and_then(|v| v.first().map(|versiculo| versiculo.id));
    if let Some(id) = id {
        app.db
            .registrar_versiculo(id)
            .expect("registrar versículo no banco em memória");
        assert!(app.db.historico().unwrap().is_empty());
        assert_eq!(app.db.historico_versiculos().unwrap().len(), 1);
        // #56: revalida o cache do app após mutação direta no banco.
        app.recarregar_historico();
    }

    app.pagina = Pagina::Historico;
    desenhar(&ctx, &mut app, crate::ui::historico::ui);

    // Limpeza também precisa desenhar sem panico e não mexer nos favoritos.
    app.limpar_historico();
    desenhar(&ctx, &mut app, crate::ui::historico::ui);
}

/// Fluxos básicos (#28): navegação, busca, favoritar e editor de anotação,
/// além dos overlays/modal, todos com o mesmo frame real do egui.
#[test]
fn fluxos_e_modais_desenham_sem_panico() {
    let (ctx, mut app) = app_de_teste();
    let id = app
        .db
        .versiculos(1, 1)
        .ok()
        .and_then(|v| v.first().map(|versiculo| versiculo.id));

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

// --- #56: caches por frame invalidados em mutação -------------------------

/// `versiculo_dia`: no máximo uma consulta por dia; cache por referência.
#[test]
fn versiculo_dia_cache() {
    let (_ctx, mut app) = app_de_teste();
    app.atualizar_versiculo_dia();
    let primeiro = app.versiculo_dia().map(|(v, _)| v.id);
    // Segunda chamada no mesmo dia não recalcula (mesma referência cacheada).
    app.atualizar_versiculo_dia();
    let segundo = app.versiculo_dia().map(|(v, _)| v.id);
    assert_eq!(primeiro, segundo);
}

/// histórico cacheado e invalidado após mutação.
#[test]
fn historico_cache_invalidado_em_mutacao() {
    let (_ctx, mut app) = app_de_teste();
    app.recarregar_historico();
    let antes = app.historico.len();
    app.limpar_historico();
    assert!(
        app.historico.is_empty(),
        "limpar revalida o cache (antes={antes})"
    );
}

/// favoritos + estatísticas cacheados e invalidados em mutação.
#[test]
fn favoritos_e_estatisticas_cache_invalidado() {
    let (_ctx, mut app) = app_de_teste();
    let id = app
        .db
        .versiculos(1, 1)
        .ok()
        .and_then(|v| v.first().map(|v| v.id))
        .expect("versículo inicial");
    assert_eq!(app.estatisticas().total_favoritos, 0);
    app.toggle_favorito(id);
    assert_eq!(app.favoritos.len(), 1);
    assert_eq!(app.favoritos_ids, vec![id]);
    assert_eq!(
        app.estatisticas().total_favoritos,
        1,
        "COUNT(*) recomputado após mutação"
    );
    app.toggle_favorito(id);
    assert_eq!(app.estatisticas().total_favoritos, 0);
}

/// anotações cacheadas e invalidadas em mutação.
#[test]
fn anotacoes_cache_invalidado() {
    let (_ctx, mut app) = app_de_teste();
    let id = app
        .db
        .versiculos(1, 1)
        .ok()
        .and_then(|v| v.first().map(|v| v.id))
        .expect("versículo inicial");
    app.db.salvar_anotacao(id, "T", "C").unwrap();
    app.recarregar_colecoes();
    assert_eq!(app.anotacoes.len(), 1);
    app.remover_anotacao(app.anotacoes[0].id);
    assert!(app.anotacoes.is_empty());
}

/// configurações cacheadas e invalidadas em mutação.
#[test]
fn configuracoes_cache_invalidado() {
    let (_ctx, mut app) = app_de_teste();
    assert_eq!(app.configuracoes.formato_exportacao, "json");
    app.set_configuracao("formato_exportacao", "txt");
    assert_eq!(app.configuracoes.formato_exportacao, "txt");
}
