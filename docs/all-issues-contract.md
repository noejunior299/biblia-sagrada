# Contrato de integração — issues #18–#44

Branch: `rust/all-issues`. Cada agent é dono exclusivo dos arquivos listados; NÃO toque nos dos outros. O coordenador integra, compila, testa, commita, abre PR, mergeia e publica a release 1.3.0.

## Donos

| Agent | Arquivos |
|---|---|
| Dados | `src/data/models.rs`, `src/data/service.rs`, `src/data/seed.rs`, `src/util.rs` |
| UI | `src/theme.rs`, `src/ui/*.rs` |
| App | `src/app.rs`, `src/main.rs` |
| Build | `Cargo.toml`, `Cargo.lock`, `Dockerfile`, `.dockerignore`, `.github/**`, `assets/biblia-sagrada.desktop`, `CHANGELOG.md`, `docs/**`, `scripts/**`, `.rpm/**` |

## API que o agent de App disponibiliza (campos/métodos públicos)

Em `src/app.rs`:

```rust
pub struct BibliaApp {
    // existentes + novos
    pub erro_inicial: Option<String>,
    pub foco_busca: bool,
    pub sidebar_recolhida: bool,
    pub dialogo_referencia: bool,
    pub referencia_termo: String,
    pub modo_foco: bool,
}
impl BibliaApp {
    pub fn versiculo_atual_id(&self) -> Option<i64>;          // versículo selecionado ou primeiro do capítulo
    pub fn abrir_busca(&mut self);                            // navega e pede foco no campo
    pub fn abrir_referencia(&mut self, termo: &str) -> bool;   // usa db.buscar_por_referencia; abre e registra
    pub fn toggle_sidebar(&mut self);                         // persiste config "sidebar_recolhida"
    pub fn toggle_foco(&mut self);                            // modo leitura sem sidebar/ações
    pub fn toggle_fullscreen(&self, ctx: &egui::Context);     // ViewportCommand::Fullscreen
    pub fn alternar_tema(&mut self);                          // Ctrl+Shift+T
}
```

`BibliaApp::update` envolve cada página em `egui::ScrollArea::vertical().id_source("tela-<nome>")`, mostra um `egui::menu::bar` com Arquivo/Editar/Visualizar/Navegação/Ajuda (itens com handlers reais), aplica `if let Some(erro) = &self.erro_inicial` um overlay de erro, e trata os atalhos `Ctrl+=/-/0`, `Ctrl+Shift+T`, `Ctrl+K` (foco), `Ctrl+G` (referência), `F11`, `Esc` (topo da pilha de overlays).

## API que o agent de Dados disponibiliza

Em `src/data/service.rs` (mantém todas as assinaturas atuais):

```rust
pub fn importar(&self, caminho: &std::path::Path) -> Result<()>; // valida schema/versão; substitui dados do usuário com segurança
pub fn exportar(&self, caminho: &std::path::Path) -> Result<()>; // existente, agora com campos extras se necessário
```

Mudanças:
- `buscar_por_referencia` aceita também **capítulo sem versículo** (`Gn 1`) e devolve todos os versículos do capítulo (limite 10).
- `versiculo_dia()` passa a cobrir todos os livros (mapping determinístico por data).
- Importação KJA em lote (uma transação, FTS rebuilt uma vez, `wal_checkpoint(TRUNCATE)` no fim).
- `registrar_versiculo` continua dedupando; o agent de App remove a chamada duplicada.

## O que o agent de UI implementa

- `src/ui/busca.rs`: usa `app.foco_busca` para `request_focus()` no campo e resetar o flag.
- `src/ui/overlays.rs`: modal “Ir para referência” quando `app.dialogo_referencia`, chamando `app.abrir_referencia(&app.referencia_termo.clone())`; editor de anotação com foco no título e confirmação antes de descartar; `Esc` deve fechar só o overlay do topo.
- `src/ui/inicio.rs`: “Nova anotação” chama `app.editar_anotacao(app.versiculo_atual_id()...)`; saudação com `chrono::Local::now().hour()`; histórico fallback; estatísticas e versão no Sobre/Configurações.
- `src/ui/biblia.rs`: botões com foco visível (não `frame(false)` sem stroke), fonte ≥12 px.
- `src/ui/favoritos.rs`, `src/ui/anotacoes.rs`: filtros/ordenação sem clonagem desnecessária (quando possível).
- `src/ui/sidebar.rs`: botão para recolher chamando `app.toggle_sidebar()`.
- `src/theme.rs`: foco visível em todo widget; cores coerentes; suporte a tema do sistema é resolvido no App (paleta já existe).

## Versionamento

O agent de Build bumpa `Cargo.toml` para **1.3.0**, atualiza `Cargo.lock`, `.desktop Version=1.3.0`, `CHANGELOG.md`, `docs/release.md`, Docker com cache de dependências e `.github/workflows/ci.yml` (fmt/clippy/test/deb/rpm).

## Validação final (coordenador)

`cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo build --release`, capturas, `cargo deb`, `cargo rpm build`, PR, merge, tag `1.3.0`, release com pacotes, fechamento das issues.
