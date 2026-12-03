//! Interface do aplicativo.
//!
//! Cada página recebe o `Ui` do `CentralPanel`; os overlays recebem o `Context`.
//! Cores e fontes vêm sempre de `crate::theme`.

pub mod anotacoes;
pub mod biblia;
pub mod busca;
pub mod configuracoes;
pub mod favoritos;
pub mod historico;
pub mod inicio;
pub mod overlays;
pub mod referencias;
pub mod sidebar;

#[cfg(test)]
mod testes;
