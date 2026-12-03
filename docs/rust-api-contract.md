# Contrato de código — migração Rust

Todos os módulos usam `eframe::egui` (reexportado como `eframe::egui`). Convenções:

- Módulos de dados: `crate::data::{models, service, seed}`; `crate::data::models::*`.
- Nomes em pt-BR nos modelos, nomes de funções em snake_case.
- Nenhuma action morta: todo botão chama um método real do app.
- Textos de interface em pt-BR, sentença case, sem ALL-CAPS decorativo.
- Cores e fontes vêm de `crate::theme::palette()` e `crate::theme::font_id(...)`.

## Modelos (`src/data/models.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Testamento { Antigo, Novo }
impl Testamento { pub fn as_str(&self) -> &'static str; }

#[derive(Debug, Clone)] pub struct Livro {
    pub id: i64, pub nome: String, pub abreviacao: String,
    pub testamento: Testamento, pub ordem: i32, pub capitulos_total: i32,
}
#[derive(Debug, Clone)] pub struct Versiculo {
    pub id: i64, pub livro_id: i64, pub capitulo: i32, pub numero: i32, pub texto: String,
}
#[derive(Debug, Clone)] pub struct ReferenciaCruzada {
    pub id: i64, pub versiculo_id: i64, pub referencia_versiculo_id: i64, pub votos: i32,
    pub livro_id: i64, pub livro_nome: String, pub abreviacao: String, pub capitulo: i32,
    pub versiculo_numero: i32, pub texto: String, pub testamento: Testamento,
}
#[derive(Debug, Clone)] pub struct Favorito {
    pub id: i64, pub versiculo_id: i64, pub criado_em: String,
    pub livro_nome: String, pub abreviacao: String, pub capitulo: i32,
    pub versiculo_numero: i32, pub texto: String, pub testamento: Testamento,
}
#[derive(Debug, Clone)] pub struct Anotacao {
    pub id: i64, pub versiculo_id: i64, pub titulo: String, pub conteudo: String,
    pub criado_em: String, pub atualizado_em: String,
    pub livro_nome: String, pub abreviacao: String, pub capitulo: i32,
    pub versiculo_numero: i32, pub texto: String,
}
#[derive(Debug, Clone)] pub struct Historico {
    pub id: i64, pub livro_id: i64, pub capitulo: i32, pub acessado_em: String,
    pub livro_nome: String, pub abreviacao: String,
}
#[derive(Debug, Clone)] pub struct ResultadoBusca {
    pub versiculo_id: i64, pub livro_nome: String, pub abreviacao: String,
    pub capitulo: i32, pub versiculo_numero: i32, pub texto: String,
    pub testamento: Testamento,
}
#[derive(Debug, Clone, Default)] pub struct Estatisticas {
    pub total_versiculos: i64, pub total_livros: i64, pub total_favoritos: i64,
    pub total_anotacoes: i64, pub capitulos_visitados: i64, pub ultimo_acesso: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Tema { Claro, Escuro, Sistema }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum TamanhoFonte { Pequena, Media, Grande, ExtraGrande }
impl TamanhoFonte { pub fn px(&self) -> f32; } // 14,16,18,20
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum FamiliaFonte { Serif, Sans, Mono }
#[derive(Debug, Clone)] pub struct Configuracoes {
    pub tema: Tema, pub tamanho_fonte: TamanhoFonte, pub familia_fonte: FamiliaFonte,
    pub mostrar_numeros: bool, pub versao_biblia: String,
}
pub type Result<T> = std::result::Result<T, BibliaError>;
#[derive(Debug, thiserror::Error)] pub enum BibliaError { /* Sql(#[from] rusqlite::Error), Json(#[from] serde_json::Error), Io(#[from] std::io::Error), Outro(String) */ }
```

## Serviço (`src/data/service.rs`)

```rust
pub struct SqliteBibliaService { /* Connection */ }
impl SqliteBibliaService {
    pub fn open() -> crate::data::models::Result<Self>; // cria dir, schema, importa KJA se vazio
    pub fn livros(&self) -> Result<Vec<Livro>>;
    pub fn versiculos(&self, livro_id: i64, capitulo: i32) -> Result<Vec<Versiculo>>;
    pub fn versiculo(&self, id: i64) -> Result<Option<(Versiculo, String)>>; // + nome do livro
    pub fn buscar(&self, termo: &str, livro_id: Option<i64>, testamento: Option<Testamento>, exata: bool) -> Result<Vec<ResultadoBusca>>;
    pub fn referencias_cruzadas(&self, versiculo_id: i64) -> Result<Vec<ReferenciaCruzada>>; // #57, ordena votos DESC + canônica
    pub fn favoritos(&self) -> Result<Vec<Favorito>>;
    pub fn is_favorito(&self, versiculo_id: i64) -> Result<bool>;
    pub fn toggle_favorito(&self, versiculo_id: i64) -> Result<bool>; // true = agora é favorito
    pub fn anotacoes(&self) -> Result<Vec<Anotacao>>;
    pub fn anotacoes_versiculo(&self, versiculo_id: i64) -> Result<Vec<Anotacao>>;
    pub fn salvar_anotacao(&self, versiculo_id: i64, titulo: &str, conteudo: &str) -> Result<()>;
    pub fn atualizar_anotacao(&self, id: i64, titulo: &str, conteudo: &str) -> Result<()>;
    pub fn remover_anotacao(&self, id: i64) -> Result<()>;
    pub fn registrar_historico(&self, livro_id: i64, capitulo: i32) -> Result<()>;
    pub fn historico(&self) -> Result<Vec<Historico>>; // 20 mais recentes, dedupe
    pub fn versiculo_dia(&self) -> Result<Option<(Versiculo, String)>>;
    pub fn estatisticas(&self) -> Result<Estatisticas>;
    pub fn configuracoes(&self) -> Result<Configuracoes>;
    pub fn set_configuracao(&self, chave: &str, valor: &str) -> Result<()>;
    pub fn exportar(&self, caminho: &std::path::Path) -> Result<()>; // JSON com favoritos/anotacoes/config
}
```

Chaves de configuração: `tema` (`claro|escuro|sistema`), `tamanho_fonte` (`pequena|media|grande|extra_grande`), `familia_fonte` (`serif|sans|mono`), `mostrar_numeros` (`true|false`), `versao_biblia`.

## Estado da aplicação (`src/app.rs`)

```rust
pub enum Pagina { Inicio, Biblia, Busca, Favoritos, Anotacoes, Configuracoes }
pub struct EditorAnotacao { pub versiculo_id: i64, pub id: Option<i64>, pub titulo: String, pub conteudo: String }

pub struct BibliaApp {
    pub db: crate::data::service::SqliteBibliaService,
    pub pagina: Pagina,
    pub tema: Tema,
    pub tamanho_fonte: TamanhoFonte,
    pub familia_fonte: FamiliaFonte,
    pub mostrar_numeros: bool,
    pub livros: Vec<Livro>,
    pub livro_idx: usize,
    pub capitulo: i32,
    pub versiculo_sel: Option<i32>,
    pub versiculos: Vec<Versiculo>,
    pub favoritos_ids: Vec<i64>,
    pub busca_termo: String,
    pub busca_resultados: Vec<ResultadoBusca>,
    pub busca_livro: Option<i64>,
    pub busca_testamento: Option<Testamento>,
    pub busca_exata: bool,
    pub busca_executada: bool,
    pub busca_pendente: Option<std::time::Instant>,
    pub favoritos: Vec<Favorito>,
    pub favoritos_termo: String,
    pub anotacoes: Vec<Anotacao>,
    pub anotacoes_termo: String,
    pub editor: Option<EditorAnotacao>,
    pub seletor_livros: bool,
    pub status: Option<(String, std::time::Instant)>,
    pub sobre: bool,
    pub atalhos: bool,
    pub erro_inicial: Option<String>,
}
impl BibliaApp {
    pub fn navegar(&mut self, p: Pagina);
    pub fn abrir_versiculo(&mut self, versiculo_id: i64); // acha livro/capítulo e navega
    pub fn ir_para(&mut self, livro_id: i64, capitulo: i32, versiculo: Option<i32>);
    pub fn carregar_capitulo(&mut self);
    pub fn proximo_capitulo(&mut self);
    pub fn capitulo_anterior(&mut self);
    pub fn set_status(&mut self, msg: impl Into<String>);
    pub fn recarregar_colecoes(&mut self);
    pub fn toggle_favorito(&mut self, versiculo_id: i64);
    pub fn copiar(&mut self, versiculo_id: i64);
    pub fn editar_anotacao(&mut self, versiculo_id: i64, id: Option<i64>);
    pub fn salvar_anotacao(&mut self);
    pub fn executar_busca(&mut self);
    pub fn set_tema(&mut self, t: Tema);
    pub fn set_tamanho(&mut self, t: TamanhoFonte);
    pub fn set_familia(&mut self, f: FamiliaFonte);
    pub fn set_numeros(&mut self, mostrar: bool);
}
```

## Módulos de UI (`src/ui/*.rs`)

Cada página expõe `pub fn ui(ui: &mut egui::Ui, app: &mut crate::app::BibliaApp)` e recebe apenas o `Ui` do `CentralPanel` (já com `ScrollArea` se necessário). Módulos:

- `sidebar::ui(ui, app)` — `SidePanel` é criado pelo chamador; a função desenha o conteúdo.
- `inicio::ui`, `biblia::ui`, `busca::ui`, `favoritos::ui`, `anotacoes::ui`, `configuracoes::ui`.
- `overlays::ui(ctx, app)` — modal do seletor de livros, editor de anotação, Sobre, Atalhos, status transitório.
- `mod.rs` declara os módulos e reexporta as funções (o `app.rs` chama `crate::ui::sidebar::ui` etc.).

## Helpers (`src/util.rs`)

```rust
pub fn referencia(abreviacao: &str, capitulo: i32, versiculo: i32) -> String; // "Mt 15,3"
pub fn data_relativa(iso: &str) -> String; // "agora mesmo", "há 5 min", "dd/MM/aaaa"
pub fn truncar(s: &str, max: usize) -> String;
pub fn destacar(ui: &mut egui::Ui, texto: &str, termo: &str, corpo: egui::TextStyle, cor: egui::Color32);
```

## Tema (`src/theme.rs` — implementado pelo coordenador)

```rust
pub struct Palette { pub paper: Color32, pub surface: Color32, pub ink: Color32, pub ink_soft: Color32,
    pub rule: Color32, pub gold: Color32, pub gold_wash: Color32, pub wine: Color32, pub moss: Color32 }
pub fn palette(tema: Tema) -> Palette;
pub fn apply(ctx: &egui::Context, tema: Tema, tamanho: TamanhoFonte, familia: FamiliaFonte);
pub fn font_id(familia: FamiliaFonte, size: f32) -> egui::FontId;
pub const ESCRITURA: &str = "escritura";
pub const UI_FONTE: &str = "ui";
```

Fontes embutidas: `assets/fonts/Literata-Variable.ttf` e `assets/fonts/SourceSans3-Variable.ttf` (OFL).
Paleta clara: paper `#F5F2EA`, surface `#FBF9F4`, ink `#1C1917`, ink-soft `#6B6256`, rule `#D9D1C3`, gold `#8A6A2F`, gold-wash `#EFE7D5`, wine `#8A3535`, moss `#3F6B4A`.
Paleta escura: paper `#191310`, surface `#241C18`, ink `#F1EADF`, ink-soft `#B3A697`, rule `#382C25`, gold `#D4AF6A`, gold-wash `#3A2F21`, wine `#C96C6C`, moss `#7FAE8A`.
