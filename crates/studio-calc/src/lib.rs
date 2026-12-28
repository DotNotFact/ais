//! studio-calc — калькулятор железа AIS 2.0.
//!
//! Скелет: тикет 0.8 плана AIS 2.0 (`docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`).
//! Реализация — тикеты 4.1–4.4 (инвентарь GPU/RAM/диск, VRAM-модель спроса, рекомендации,
//! интеграция с `studio-media::vram` — VRAM-мьютекс), 4.8 (calc-test-gate).
//!
//! Границы: зависит от `studio-core` и `studio-media::vram` (когда появится первая
//! зависимость); не зависит от `studio-ui`/`studio-api`. Правила крейта — `AGENTS.md` рядом.
