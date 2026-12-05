# CHANGELOG — studio-rs

Все значимые изменения проекта. Формат: [Unreleased] для текущей работы; закрытое —
в секции версии. Правило 9 `D:\AI\CLAUDE.md`: доки меняются вместе с кодом, в том же коммите.

## [Unreleased]

### Добавлено
- Фаза 0 (харнес): репозиторий `studio-rs` — git init, `.gitignore`, scoped-правила по
  8 крейтам; `AGENTS.md` (≤80 строк) + `CLAUDE.md` (@AGENTS.md + маршрутизация);
  6 скиллов `.agents/skills` (pixel-style, pixel-motion + references, rust-testing,
  windows-proc, engine-adapters, parity-map); 10 агентов `.claude/agents` (team-lead,
  integrator, code-reviewer, rust-reviewer, bug-hunter, ui-qa, test-writer, docs-keeper,
  perf-auditor, quality-critic); хуки: pre-commit (fmt+clippy+build, `.githooks`) и
  Stop-хук (`.claude/hooks/build-check.ps1` → verify.ps1).
- Харнес-скрипты: `harness/verify.ps1` (гейты + hex-gate + size-gate + счётчик красных
  прогонов), `harness/hydrate.ps1` (детерминированный repo_snapshot), `harness/pre-commit.ps1`;
  `START.bat` / `STOP.bat` (Win11-контракт, демон 127.0.0.1:8191, PID-файл, 0 сирот).
- Скелет cargo workspace: 8 крейтов (studio-core/queue/media/proc/api/theme/ui/cli),
  бинарь `aistudio-rs` (команды make/ps/mcp/ui — заготовки фаз 2–8; selftest — честная
  заглушка фазы 0, печатает ВСЁ OK и два выполненных факта), clippy pedantic через
  workspace lints, profile.release под размер портативного exe.
- Доки: `docs/` (README-индекс, decisions, known-bugs, parity-map-скелет, STYLE,
  ARCHITECTURE), `README.md`, `CHANGELOG.md`, `TODO.md`, `IMPLEMENTATION_PLAN.md`,
  `WORKLOG.md`, `PROMPTS.md`, `ralph_history.txt`, `REPORT.md`.

### Изменено
- —