# parity-map — паритет с C# AI Studio (единственная правда)

Формат C.6 мастер-промта: `| # | Пункт | Источник C# | Статус | Тест | Заметка |`.
Статус ∈ {ported, partial, changed}; у каждого пункта обязателен тест и заметка.
«changed» — только с записью в `docs/decisions.md`. Наполняется в фазе 1
(реверс-инжиниринг); якоря C# сверены с диском 05.12.2026 (скилл `parity-map`).

| # | Пункт | Источник C# | Статус | Тест | Заметка |
|---|-------|-------------|--------|------|---------|
| 1 | Рецепты: photo/video/voice/3d/lesson; переписчик (refine); урок с extraFile | recipes.json, app/prompts | ожидает (фаза 1) | — | контракт промптов: голые имена, резолв в app\prompts |
| 2 | Очередь: постановка/старт/пауза/отмена/группы; ▶ владелец; перечитывание при ▶; атомарный queue.json + .bak | Program.cs:378; Queue.cs:115–138; SelfTest.cs:497 | ожидает | — | НЕ снапшотить входные файлы |
| 3 | Песочница: promptFile/textFile/extraFile; symlink/junction; три дословных сообщения | Program.cs:244/252/268 | ожидает | — | тест на каждое поле |
| 4 | Лицензии: LicenseOk allowlist; Commercial — производное | Recipes.cs:254–261; Recipes.cs:300 | ожидает | — | реализация шире Apache/MIT — не сужать |
| 5 | Галерея и «Сравнить»: карточки вкуса + taste-profile.json | app/reviews, Reviews.cs | ожидает | — | вкус решает человек в приложении |
| 6 | Dashboard «Что работает»: health движков | Dashboard.cs | ожидает | — | + опц. Free Model Radar (фаза 11) |
| 7 | MCP: tool generate + песочница на уровне MCP | Mcp.cs | ожидает | — | e2e через файловый редирект |
| 8 | selftest: все проверки C# SelfTest.cs | SelfTest.cs (55 КБ) | ожидает | — | декомпозировать на studio-core/media/cli |
| 9 | CLI: make/ps/selftest/mcp/ui; «QUEUED id», «ERROR …» | Program.cs | ожидает | — | код возврата — паритет |
| 10 | --no-window демон | Dashboard.cs:624; Mcp.cs:325 | ожидает | — | known-bugs Р23: CLI → живой daemon |