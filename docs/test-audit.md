# Аудит существующих тестов AIS (тикет 1.8)

Дата: 2026-12-25. Репозиторий: `D:\projects\GitHub\ais`, ветка `master`, HEAD `fcf5ed1`
(плюс скелеты фазы 0.7–0.8).

## Команды и результаты

```
cargo test --workspace -- --list   → exit 0; всего 893 теста в 14 крейтах
cargo test --workspace             → exit 0 (46.2 s); все бинарники ok
```

## Покрытие по крейтам

| Крейт | Тестов | Из них интеграционных | Есть тесты |
|---|---|---|---|
| `studio-api` | 224 | — (все unit в `src/lib.rs`) | да (220 passed + 4 ignored) |
| `studio-cli` | 34 | — (unit в `src/main.rs`) | да |
| `studio-core` | 229 | 16 (`filelock.rs` 5, `public_api.rs` 6, `sandbox_buildjob.rs` 5) | да |
| `studio-media` | 59 | 50 (`comfy_client.rs` 16, `llm.rs` 15, `smoke.rs` 2, `tts.rs` 12, `vram.rs` 5) | да |
| `studio-proc` | 68 | 24 (`inventory_test.rs` 4, `job_tree_orphans.rs` 7, `pidfile_test.rs` 6, `ports_test.rs` 3, `watchdog_test.rs` 4) | да |
| `studio-queue` | 53 | 2 (`filelock.rs`) | да |
| `studio-theme` | 71 | 20 (`showcase.rs`) | да |
| `studio-ui` | 155 | 91 (`ui.rs`, headless gpui-kit: ввод → state → focus → layout → AccessKit) | да |
| `studio-store` | 0 | — | нет (скелет 0.7, реализация 2.6) |
| `studio-market` | 0 | — | нет (скелет 0.7, реализация 7.1–7.3) |
| `studio-brief` | 0 | — | нет (скелет 0.7, реализация 6.4–6.7) |
| `studio-calc` | 0 | — | нет (скелет 0.8, реализация 4.1–4.4) |
| `studio-installer` | 0 | — | нет (скелет 0.8, реализация 4.5–4.6) |
| `studio-crypto` | 0 | — | нет (скелет 0.8, реализация 8.1–8.2) |
| **Итого** | **893** | **203** | 8 из 14 крейтов |

`studio-ui/src/bin/ais-ui.rs` — тонкая точка входа (`main` вызывает `studio_ui::run()`), тестов 0.

## Игнорируемые тесты (4, все в `crates/studio-api/src/worker.rs`)

| Тест | Причина `#[ignore]` |
|---|---|
| `isolated_remotion_queue` (`worker.rs:739`) | Local CPU render fixture. Requires Node, Chromium and FFmpeg. |
| `isolated_ais_promo_queue` (`worker.rs:745`) | Local AIS ad with Windows speech, NumPy, Chromium and FFmpeg. |
| `isolated_missing_release_fails_closed` (`worker.rs:751`) | Local AIS queue with Node, no generation |
| `isolated_ais_local_queue` (`worker.rs:789`) | Full local Qwen, ACE-Step, Remotion queue. Requires AIS_AUDIO_ROOT. |

Это тяжёлые живые фикстуры (движки/рендер) — идут вне обычного `cargo test`; в `workspace`-прогоне
они `ignored`, не `passed`.

## Headless UI-тесты (`crates/studio-ui/tests/ui.rs`, 91 тест)

Покрывают (по именам тестов): старт окна, 9 вкладок `Tab::ALL`, Tab-порядок, AccessKit-роли
(тема — switch, строки очереди — option в listbox, активный раздел — aria-selected,
«Изменить» — aria-expanded, кнопка инспектора — aria-pressed), 375/768/1280-брейкпоинты,
тему dark/light, форму «Создать», очередь, результаты, сравнение, хочу, health, расходы,
настройки (только `default_count` и `rewrite_mode` через фасад), интервью, переписчик,
очередь-конвейер, `ad_screen_uses_real_queue_and_waits_for_owner` (375/768/1280).

**Чего нет в headless-тестах** (зафиксированные пробелы, приоритизированы):
1. `studio-store/market/brief/calc/installer/crypto` — тестов нет (скелеты; писать по мере
   реализации, начиная с 2.1/2.2 — обязательна сильная доля негативных тестов).
2. Визуальная приёмка (скриншоты 375/768/1280 × dark/light) — вне `cargo test`, проверяется
   `motion-craft-lite`/UIX-2.0 вручную.
3. Редьюс-моушен: unit-тесты `loader.rs` есть; сквозной проверки «reduced-motion off →
   ни одна анимация не играет» нет (появится в 9.4).
4. Масштаб UI 100/125/150% — тестов нет (появится в 9.3).
5. E2E HTTP+MCP+ACP — не в `cargo test`, а в `harness/e2e-phase7.ps1` (18 проверок, PASS).
6. `selftest` — отдельный бинарь (`ais.exe selftest`), в `cargo test` не входит; на этой машине
   FAIL из-за отсутствующего `D:\AI\tts-venv` (окружение).

## Приоритизированный список пробелов

| Приоритет | Пробел | Когда закрывать |
|---|---|---|
| blocker | нет тестов на manifest v2, Capability, PluginRegistry | 2.1–2.3 |
| blocker | нет тестов на studio-calc (VRAM-модель) | 4.2–4.4 |
| should | нет тестов на studio-store (стерилизатор/round-trip bundle) | 2.6 |
| should | нет тестов на studio-market (проверки/конфликты) | 7.2 |
| should | нет тестов на studio-brief (схема брифа, гейт лени, fallback) | 6.4 |
| should | нет тестов на studio-crypto (tampered → ошибка) | 8.1 |
| should | нет сквозного reduced-motion и масштаба UI | 9.3–9.4 |
| nice | визуальные эталоны (рендер-скриншоты) | 10.3 |

## Примечание о базовой линии

На baseline (до правок этой сессии) `cargo test --workspace` был **красным**:
`ad_screen_uses_real_queue_and_waits_for_owner` (`crates/studio-ui/tests/ui.rs`) падал
из-за попадания клика `create-submit` в нижнюю навигацию на ширине 375. Тест исправлен
(прокрутка `work` перед кликом, проверки не ослаблены), `cargo test --workspace` теперь exit 0.
