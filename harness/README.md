# harness/ — приёмочные гейты AIS

Единый локальный гейт — `harness/verify.ps1` (PowerShell 7+).
`SKIP ≠ PASS`: любой пропущенный гейт делает итоговый код ненулевым.

## Запуск

```powershell
# полный прогон (живой корень данных — D:\AI, если код лежит отдельно)
pwsh -NoProfile -File harness\verify.ps1 -AiRoot D:\AI

# частичный прогон (имена — из $knownGates в verify.ps1)
pwsh -NoProfile -File harness\verify.ps1 -Only fmt,clippy,test,kb-gate -AiRoot D:\AI

# ре-гидратация снимка (repo_snapshot.md) перед чтением фактов о репозитории
pwsh -NoProfile -File harness\hydrate.ps1
```

Коды выхода:
- `0` — GREEN (все выбранные гейты PASS);
- `1` — RED (есть FAIL) или INCOMPLETE (есть SKIP/пропущенные проверки);
- `2` — RED-BLOCK (3 красных прогона подряд — эскалация: смена подхода или `docs/deferred.md`);
- `3` — verify уже идёт (занят `logs/verify.lock`).

`-Only <имена>` отключает остальные гейты (помечает `EXCLUDED`), не считая их пропуском.
`-AiRoot <каталог>` задаёт корень данных AIS для `hygiene-gate`, `paths-gate`, `kb-gate`
(после инициализации есть `data/queue/queue.json`, прежний профиль определяется по `AGENTS.md` и `data`).

## Гейты (20)

Список имён — `$knownGates` в `harness/verify.ps1`; он синхронизирован с
`crates/studio-api/src/mcp.rs` (`VERIFY_GATES`) и проверяется `kb-gate` + тестом
`verify_gates_match_verify_ps1_known_gates`.

| # | Гейт | Что проверяет |
|---|---|---|
| 1 | `fmt` | `cargo fmt --check` |
| 2 | `clippy` | `cargo clippy --all-targets -- -D warnings` |
| 3 | `build` | `cargo build --release` |
| 4 | `test` | `cargo test --workspace` |
| 5 | `selftest` | `target\release\ais.exe selftest` |
| 6 | `orphans` | нет процессов `ais.exe` кроме PID из `harness/service.pid` |
| 7 | `hex-gate` | в `crates/studio-ui` нет hex-литералов (`"#[0-9a-fA-F]{3,8}`) — цвета только из `studio-theme` |
| 8 | `size-gate` | `docs\prompts\RUST-STUDIO-ПРОМПТ.md` ≤ 900 строк, `RUST-STUDIO-BOOTSTRAP.md` ≤ 160 |
| 9 | `skills-gate` | канон `.agents/skills` виден через junction'ы `.claude/skills` (цели совпадают: `harness/skill-target.ps1`) |
| 10 | `hygiene-gate` | в новом хранилище ноль корневых Markdown. В прежнем профиле только канонические `*.md` (README, РУКОВОДСТВО, AGENTS, CLAUDE, CHANGELOG, TODO, ИНВЕНТАРЬ), без дублей по SHA-256 |
| 11 | `paths-gate` | в активных инструкциях нет устаревших путей `D:\AI\RUST-STUDIO-*`, `D:\AI\Дословно.txt` |
| 12 | `status-gate` | незакоммиченный код + добавленные `- [x]` в `IMPLEMENTATION_PLAN.md`/`CHANGELOG.md`/`TODO.md` → FAIL |
| 13 | `kb-gate` | индекс `docs\README.md` у `<AiRoot>` не ссылается на несуществующее; eval-наборы `docs\skill-evals\<skill>.json` для каждого скилла; `harness\repo_snapshot.md` свежее 14 дней; `$knownGates` == `VERIFY_GATES` |
| 14 | `deny-gate` | `cargo deny check` по `deny.toml` (лицензии/advisories/bans/sources) |
| 15 | `routes-gate` | маршруты `crates\studio-api\src\endpoints.rs` == список в маркерах `routes-gate:begin/end` `IMPLEMENTATION_PLAN.md`; FORBID-маршруты не зарегистрированы |
| 16 | `e2e-phase7` | `harness\e2e-phase7.ps1`: HTTP + MCP + ACP на живом демоне со своим temp-AiRoot и портом |
| 17 | `manifest-gate` | **AIS 2.0, тикет 0.10**: каждый `plugins\**\manifest.json` — JSON-объект с `manifest_version` числом 2, непустыми `id`, `version`, `provides` (объект), а `provides.capabilities` — непустой массив; неизвестные поля в корне допустимы (forward-compat); каталога `plugins\` нет → PASS «каталог plugins/ ещё не создан»; каталог есть, манифестов 0 → PASS «0 манифестов»; строка `"manifest_version": "2"`, ключи не в нижнем регистре, `provides` не объект, `capabilities` не массив/пуст — FAIL. Полная JSON Schema — тикет 2.7 |
| 18 | `vendor-gate` | **AIS 2.0, тикет 0.11**: число строк с `D:\` или `C:\` (без учёта регистра, вне `target/`) в `crates\**\*.rs` ≤ baseline 280 (замер 2026-12-25: 280 без учёта регистра, 274 регистрозависимо `rg`); рост = FAIL; цель фазы 3 (тикет 3.5) — 0. Хардкод-порты и имена владельца — полный гейт 3.5 |
| 19 | `crypto-gate` | **AIS 2.0, тикет 0.12**: `crates\studio-crypto\data\integrity.json` — `{"files":[{"path":"data/...","sha256":"<64 hex>"}]}`, `path` относительно `crates\studio-crypto` и только внутри `data/`, без сегмента `..`; каждый файл каталога `data/` (кроме `integrity.json`) обязан быть в списке (сравнение путей без учёта регистра — Windows); нет манифеста и нет файлов → PASS «0 встроенных правил»; файлы без манифеста, пустой/null/не-объектный манифест, пустой `files`, битый JSON, неверный sha, лишний/недостающий файл, путь вне `data/` — FAIL. Рабочая проверка — тикет 8.9 |
| 20 | `calc-test-gate` | **AIS 2.0, тикет 0.13**: `cargo test -p studio-calc`; рабочий гейт — тикет 4.8 |

## Новые гейты AIS 2.0 (0.10–0.13): почему так

- Гейты зарегистрированы в `$knownGates` (`harness/verify.ps1`) **и** в `VERIFY_GATES`
  (`crates/studio-api/src/mcp.rs`), иначе `kb-gate` и MCP-мост `verify` разойдутся.
- Никаких «SKELETON-PASS с TODO»: каждый гейт — настоящая проверка, которая PASS-ит
  только на пустом множестве целей (0 манифестов / 0 правил / baseline 280 / 0 тестов)
  и падает на плохом входе.
- Каждый гейт проверяется диверсией (временный плохой вход → FAIL, затем удаление).
- Необработанное исключение внутри гейтов теперь даёт `FAIL verify (необработанное
  исключение: …)` и код 1 (общий `catch` перед `finally`), а не молчаливый зелёный итог.
- Политика гейтов в генерируемых харнес-манифестах (`crates/studio-api/src/read.rs`,
  `harness_gates_policy_md`) перечисляет те же 20 имён.

## Регрессии первого запуска

Команда python -B tools/test_storage_gate.py проверяет выбор явного и родительского корня, отказ для постороннего каталога data, отсутствие документов в новом хранилище и совместимость со старым профилем. Каждый тест запускает копию verify.ps1 во временном каталоге со своим журналом.
