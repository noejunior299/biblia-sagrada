# Contrato — issues #28, #29, #30, #32, #38, #41, #42

Branch `rust/final-seven`. Donos exclusivos:

| Agent | Arquivos |
|---|---|
| Dados | `src/data/**`, `src/util.rs` |
| UI | `src/ui/**`, `src/theme.rs` |
| App | `src/app.rs`, `src/main.rs`, `Cargo.toml`, `Cargo.lock` |
| Build | `.github/**`, `scripts/**`, `docs/**`, `.rpm/**`, `assets/biblia-sagrada.desktop`, `CHANGELOG.md`, `Dockerfile` |

## API de Dados (agente de Dados)

```rust
pub enum EstadoImportacao {
    Concluido,
    EmAndamento { atual: usize, total: usize },
}

impl SqliteBibliaService {
    // Abre/cria o esquema SEM importar; se já houver versículos, Concluido.
    pub fn abrir_com_progresso() -> Result<(Self, EstadoImportacao)>;
    // Importa o próximo livro (66 passos); chamado a cada frame pelo App.
    pub fn passo_importacao(&mut self) -> Result<EstadoImportacao>;
    pub fn remover_historico(&self, id: i64) -> Result<()>;
    pub fn remover_historico_versiculo(&self, id: i64) -> Result<()>;
    pub fn limpar_historico(&self) -> Result<()>;
    pub fn exportar_capitulo_pdf(&self, livro_id: i64, capitulo: i32, caminho: &Path) -> Result<()>;
}
```

## API de App (agente de App)

```rust
pub enum Pagina { /* existentes */, Historico }

impl BibliaApp {
    #[cfg(test)] pub fn novo_para_teste(ctx: &egui::Context) -> Self;
    pub fn imprimir_capitulo(&mut self);
    pub fn compartilhar_versiculo(&mut self, versiculo_id: i64);
    pub progresso_importacao: Option<(usize, usize)>; // campo público
}
```

`BibliaApp::new` usa `abrir_com_progresso()`; em `update`, enquanto houver importação pendente, chama `passo_importacao()` uma vez por frame e desenha um overlay com "Preparando a Bíblia… N/66". Não bloquear a janela.

## UI

- `src/ui/historico.rs` com `pub fn ui(ui, app)` usando `db.historico()` e `db.historico_versiculos()`, busca local, ordenação, remover item e "Limpar histórico" com confirmação (#30).
- `src/ui/testes.rs` (ou módulo `#[cfg(test)]` equivalente) com harness de UI: cria `egui::Context`, `BibliaApp::novo_para_teste`, roda pelo menos Início, Bíblia, Busca, Configurações e Histórico via `CentralPanel::show` (#28). Sem dependência externa obrigatória; se `egui_kittest` for viável, pode adicionar como dev-dependency — mas Cargo.toml é do agente de App, então peça a ele.

## Build

- AppImage local/CI, jobs Windows e macOS no GitHub Actions, documentação atualizada (#29). Sem tocar em `Cargo.toml`.

## Limitação conhecida

#38 (menu **nativo**): `eframe::CreationContext` expõe apenas `pub(crate) raw_window_handle`, sem handle para `muda`. Reescrever o event loop é fora do escopo. Manter a barra egui existente, adicionar aceleradores de plataforma e registrar a limitação no comentário da issue.
