//! studio-brief — переписчик промптов AIS 2.0.
//!
//! Скелет: тикет 0.7 плана AIS 2.0 (`docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`).
//! Реализация — тикеты 6.4–6.5 (вынос из `studio-api/src/engine.rs::rewrite_stages`,
//! `RewriteProfile`, провайдеры, serde-схема брифа, гейт лени, UI-диф), 6.7 (taste-profile).
//!
//! Границы: зависит от `studio-core` (позже — `studio-crypto`); не зависит от `studio-ui`.
//! Правила крейта — `AGENTS.md` рядом.
