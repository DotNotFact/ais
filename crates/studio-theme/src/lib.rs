//! studio-theme — СТИЛЕВОЙ ФАЙЛ studio-rs: токены из `theme/pixel.json`
//! (единственный источник правды), палитры light/dark, 17 шаблонов блоков,
//! пиксель-примитивы. Фаза 5 (ДО любого UI; C.7 `DoD` — `RUST-STUDIO-ПРОМПТ.md:610`).
//!
//! Правило владельца (`RUST-STUDIO-ПРОМПТ.md:36`, `:169–170`): «сначала
//! настроили стилевой файл — потом использовали из него шаблоны»; ни одной
//! строки UI-кода, пока не готовы токены и showcase всех 17 шаблонов.
//!
//! Реализация — чистый Rust без зависимостей: gpui/gpui-kit не подключены
//! на уровне workspace (корневой `Cargo.toml` без `[workspace.dependencies]`;
//! правило фазы 5 — не добавлять самому, решение — в отчёте). Примитивы —
//! токены и математика; пиксель-правила «Котика» (nearest sampling, 1-px
//! обводка, свет сверху/тень снизу, дизер 4×4 Bayer) зеркалятся точно,
//! пружинная физика и дизер-волна — язык движения phase 6 (`pixel-motion`).
//!
//! Правила крейта — `AGENTS.md` рядом. HEX разрешён только в этом крейте
//! (`theme/pixel.json` + зеркало токенов); в `crates/studio-ui` запрещён.

pub mod color;
pub mod contrast;
pub mod dither;
pub mod pixel;
pub mod templates;
pub mod tokens;

#[cfg(test)]
mod minijson;

pub use color::Color;
pub use templates::{ReadoutKind, ResolvedBlock, Template, TemplateKey};
pub use tokens::{Accent, ContrastPair, Cursor, DecorAccents, DitherUse, Palette, Status, Theme};
