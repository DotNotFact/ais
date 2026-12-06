# studio-cli — правила крейта (scoped, hb п.11)

- Бинарь `aistudio-rs`: `make | ps | selftest | mcp | ui` — паритет UX сообщений с C#
  («QUEUED id», «ERROR …»); код возврата — паритет.
- `make`/`ps` ходят в живой daemon через `127.0.0.1:<порт>` или поднимают его
  (урок C# known-bugs Р23); один инстанс: порт + PID-лок.
  interim 3.7 (фаза 2): `make` пишет queue.json напрямую (BuildJob + JobQueue::add) —
  daemon фазы 2 без API очереди, HTTP api/run (путь C#, Program.cs:1414) невозможен до
  studio-api; возврат к правилу выше — фаза 7 (правило — целевая архитектура, НЕ
  переписывать); гонка Load+Add + degraded — known-bugs [Open], решение — decisions.md.
- Ошибки: `anyhow` (бинарь); сообщения для человека: «что случилось + что сделать».
- Тесты песочницы обязаны падать в BuildJob до `JobQueue.Add` — очередь владельца
  не засоряется реальными задачами.
- E2E CLI: запуск через `Start-Process -Wait -PassThru -NoNewWindow
  -RedirectStandardOutput` (прямой запуск в pwsh даёт дублированный вывод WinExe);
  MCP e2e — через файловый редирект.
- selftest (фаза 8): все проверки C# SelfTest.cs; 55-КБ монолит декомпозировать на
  модули studio-core / studio-media / studio-cli. Сейчас (фаза 0) — честная заглушка,
  помеченная в REPORT.md.