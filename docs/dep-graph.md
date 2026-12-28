# Граф зависимостей крейтов AIS (тикет 1.6)

Дата: 2026-12-25. Репозиторий: `D:\projects\GitHub\ais`, ветка `master`, HEAD `fcf5ed1`
(плюс скелеты фазы 0.7–0.8).

## Команды и результаты

```
cargo check --workspace        → exit 0
cargo tree --workspace --depth 1 → exit 0, 14 workspace-крейтов
```

Проверка циклов и границ — скрипт по `crates/*/Cargo.toml`:
`crates: 14`, `cycles: []`, `violations: []` (exit 0).

## Внутренние рёбра (из `[dependencies]` Cargo.toml)

| Крейт | Внутренние зависимости |
|---|---|
| `studio-core` | — (корень) |
| `studio-proc` | `studio-core` |
| `studio-queue` | `studio-core` |
| `studio-media` | `studio-core`, `studio-proc` |
| `studio-api` | `studio-core`, `studio-queue`, `studio-media` |
| `studio-theme` | — (только внешний `gpui-kit`) |
| `studio-ui` | `studio-core`, `studio-theme`, `studio-api`, `studio-installer` (PHOTO.2: UI-поток установки фото — additive, см. «Аномалии») |
| `studio-cli` | `studio-core`, `studio-queue`, `studio-media`, `studio-proc`, `studio-api`, `studio-theme`, `studio-ui` |
| `studio-store` | — (скелет 0.7; по плану — `core` в 2.6) |
| `studio-market` | `studio-core` (PACK.1: каталог комплектов; внешние serde/serde_json/thiserror/regex — уже в lock workspace) |
| `studio-brief` | — (скелет 0.7; по плану — `core` + `crypto` в 6.4/8.1) |
| `studio-calc` | — (скелет 0.8; по плану — `core` + `media::vram` в 4.1–4.4) |
| `studio-installer` | `studio-core` (PHOTO.1: разрешение зависимостей фото — Kind; `license_ok` для точки вставки 7.2; каталог — ДАННЫЕ проекцией `plan`, НЕ зависимость от studio-market) |
| `studio-crypto` | — (скелет 0.8; по плану — `core` в 8.1–8.2) |

## Границы (AGENTS.md и план AIS 2.0) — все выполнены

| Крейт | Разрешено | Факт |
|---|---|---|
| `studio-proc` | `core` | ✓ |
| `studio-queue` | `core` | ✓ |
| `studio-media` | `core`, `proc` | ✓ |
| `studio-api` | `core`, `queue`, `media` | ✓ |
| `studio-theme` | только `gpui`/`gpui-kit` (внешне) | ✓ (внутренних нет, внешних сейчас тоже нет — zero-deps) |
| `studio-ui` | `core`, `theme`, `api`, `installer` (PHOTO.2, additive — см. «Аномалии») | ✓ |
| `studio-cli` | все | ✓ |
| `studio-store` | `core` (позже) | ✓ (пока без зависимостей) |
| `studio-market` | `core`, `installer` (позже) | ✓ |
| `studio-brief` | `core`, `crypto` (позже) | ✓ |
| `studio-calc` | `core`, `media` (позже) | ✓ |
| `studio-installer` | `core` (позже) | ✓ |
| `studio-crypto` | `core` (позже) | ✓ |

Запрещённые зависимости для 6 новых крейтов: `studio-ui`, `studio-api`, `studio-cli` — нарушений нет.

## Аномалии

- Циклов нет.
- PHOTO.2 (27.12.2026): ребро `studio-ui → studio-installer` — additive по
  решению conductora'а (хук `on_chunk` в `fetch_to_partial` принят «именно под
  UI-прогресс» — боевой код передаёт хук из UI; поле `InstallRequest::on_chunk`).
  Цикла нет: `ui → installer → core`. Каталог установщик читается как ДАННЫЕ
  через фасад (`ReadFacade::catalog_json`, `<AiRoot>\data\catalog.json` —
  прецедент `docs_list`); ребро `api → installer` НЕ добавлено (фасад возвращает
  сырой JSON, проекцию `CatalogData` строит UI).
- Единственный «длинный» путь — `studio-cli → studio-ui → studio-api → studio-media →
  studio-proc → studio-core`, соответствует границам (cli → все).
- `studio-theme` — zero-deps: без внутренних и без внешних зависимостей (цвет/токены
  только; `gpui-kit` подключён в `studio-ui`, версия `=0.11.0` закреплена в workspace).
- 6 крейтов AIS 2.0 пока не имеют зависимостей и тестов — это ожидаемые скелеты фазы 0
  (0.7–0.8).

## Внешние зависимости по крейтам (из Cargo.toml)

| Крейт | Внешние зависимости |
|---|---|
| `studio-core` | `json5`, `regex`, `serde`, `serde_json`, `indexmap`, `sha2`, `thiserror` |
| `studio-queue` | `serde`, `serde_json`, `thiserror` |
| `studio-proc` | `thiserror`, `serde`, `serde_json`, `json5`, `windows-sys` |
| `studio-media` | `thiserror`, `serde_json`, `tokio`, `tokio-util` (+ внутренние) |
| `studio-api` | `serde`, `serde_json`, `thiserror`, `tokio`, `tokio-util`, `windows-sys` (+ внутренние) |
| `studio-theme` | — (zero-deps) |
| `studio-ui` | `gpui-kit =0.11.0` (workspace), `thiserror`, `serde_json` (+ внутренние) |
| `studio-cli` | `anyhow`, `serde_json`, `tokio`, `tokio-util`, `windows-sys` (+ внутренние) |
| `studio-installer` | `sha2` (0.10), `serde` (derive), `serde_json`, `thiserror` (2) — все уже в lock workspace (PHOTO.1) |
| `studio-market` | `serde`, `serde_json`, `thiserror`, `regex` (PACK.1 — уже в lock workspace) |
| AIS 2.0 скелеты (`store`, `brief`, `calc`, `crypto`) | — |
