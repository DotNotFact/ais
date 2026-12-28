@AGENTS.md

# Маршрутизация инструментов (дальше — только маршрутизация)

- Факты о репозитории → `harness/repo_snapshot.md` (после `pwsh harness/hydrate.ps1`).
- Скиллы AIS (`.agents/skills`, 27) → `docs/README.md`, раздел «Связанные артефакты харнеса».
- Задача и бюджет → `IMPLEMENTATION_PLAN.md`, факт-часы → `WORKLOG.md`.
- История итераций → `ralph_history.txt`; дословные запросы → `PROMPTS.md`.
- Стиль и токены → скилл `pixel-style`; схема токенов — `crates/studio-theme/theme/pixel.json` (фаза 5).
- Анимация и звук → скилл `pixel-motion` (references/: slop-checklist, critic-verdict, sound-sync).
- Тесты → скилл `rust-testing` (headless UI-подход gpui-kit, мутации, E2E-редирект).
- Процессы Windows → скилл `windows-proc` (Job Objects, Get-CimInstance, 0 сирот).
- Адаптеры движков → скилл `engine-adapters` (ComfyUI /prompt, VRAM-мутекс, матрица).
- Паритет с C# → скилл `parity-map`; таблица — `docs/parity-map.md`.
- Роли → `.claude/agents/`: код — code-reviewer, rust — rust-reviewer, баги — bug-hunter,
  UI — ui-qa, тесты — test-writer, слив worktree — integrator, вкус — quality-critic,
  координация и бюджет — team-lead, доки — docs-keeper, скорость — perf-auditor.
- Решение владельца → `docs/decisions.md` (сначала Grep); риск → `docs/known-bugs.md`.
- Мастер-промт (справочник, читать по разделам): `docs/prompts/RUST-STUDIO-ПРОМПТ.md`.
