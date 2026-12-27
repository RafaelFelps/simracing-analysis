//! Componentes da rust-ui (https://rust-ui.com, licença MIT em `LICENSE`).
//!
//! `button`, `card`, `badge`, `table` e `separator` vêm do repositório deles com ajustes
//! pequenos. `select`, `switch`, `tabs`, `slider` e `dialog` mantêm o visual, mas o estado
//! fica no Rust: os originais dependem de JavaScript embutido e guardam o valor sozinhos.

#![allow(dead_code)]

pub mod badge;
pub mod button;
pub mod card;
pub mod controls;
pub mod dialog;
pub mod select;
pub mod separator;
pub mod table;

pub use badge::*;
pub use button::*;
pub use card::*;
pub use controls::*;
pub use dialog::*;
pub use select::*;
pub use separator::*;
pub use table::*;
