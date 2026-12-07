# Известные риски и баги studio-rs (docs/known-bugs.md)

Формат: [Open]/[Closed] описание | где | обход | статус. Закрытое — зачёркивание + исход
в `TODO.md`. Находки без файл:строка или воспроизведения не фиксируются.

- [Open] `cargo build` без C++ workload VS падает «linker link.exe not found» | тулчейн
  машины владельца (VS 18 Enterprise без компонента C++) | установка
  `Microsoft.VisualStudio.Workload.VCTools` (итерация 0, см. decisions.md) | статус — REPORT.md
- [Open] START.bat до фазы 2: демон `--no-window` не реализован — ожидание порта 8191
  завершится ошибкой «daemon not up» | START.bat шаг 4 | ожидаемо для фазы 0; демон — фаза 2 |
- [Open] selftest — заглушка фазы 0 (печатает ВСЁ OK без реальных проверок) |
  `crates/studio-cli/src/main.rs` | полный порт SelfTest.cs 55 КБ — фаза 8 (parity 8) |
- [Open] Наследие C#: R30 — image-канал вне песочницы намеренно | `D:\AI\app\src` |
  не «чинить» молча; при порте — задокументировать поведение, не улучшать | parity-map
- [Open] `python` в PATH — заглушка WindowsApps (урок C#-сессии) | любые скрипты |
  использовать полный путь к python | skills/rust-testing
- [Open] pipe в sandbox-окружении может давать EPERM (не баг приложения) | MCP e2e |
  файловый редирект `cmd /c "exe < in.json > out.txt"` | skills/rust-testing
- [Open] queue id (studio-queue): cross-restart коллизия не гарантирована — 32-битное пространство (8 hex), персистентного счётчика между перезапусками нет; первый id каждого запуска детерминированно выводится из nanos | `crates/studio-queue/src/queue.rs` new_id() |
  вероятность мала (очередь локальная, владелец один); intra-process — atomic-счётчик, 0 дублей до 65K; C# Guid[..8] — то же 32-битное пространство (паритет) | ревью a19aff13 раунд 2 NIT-6; decisions.md 06.12
- [Open] queue пути: `to_string_lossy` для .bak/.tmp — не-UTF8 пути портятся | `crates/studio-queue/src/queue.rs` |
  краевой случай: пути app-управляемые (D:\AI), не пользовательский ввод | ревью a19aff13 раунд 1 MINOR-13
- [Open] projects delete (studio-core): `retain` удаляет ВСЕ записи с данным id; C# Projects.cs:190 `arr.Remove(p)` — первую | `crates/studio-core/src/projects.rs` delete() |
  достижимо только руками при дублях id (add их не допускает) — патология; направление fail-safe | ревью 904dc190 NIT
- [Open] CLI make пишет queue.json напрямую до фазы 7: Load+Add перезаписывает файл
  владельца без мьютекса (гонка с окном-владельцем, класс Р23) + degraded-восстановление
  (projects=[]/object_info=None → plugin-элементы могут стать error-карточками) +
  сосуществование с C#-окном до cutover | `crates/studio-cli/src/make.rs` (BuildJob+
  JobQueue::add; обход C# POST api/run невозможен до studio-api) | interim до фазы 7
  (make → 127.0.0.1:8191 api/run); решение — decisions.md 06.12 | ревью 98abe27c MAJOR-1
- [Open] studio-media прогресс: чужой prompt_id-кадр → лишний callback прогресса (C# Comfy.cs:273
  пропускает Report через continue; Rust пробрасывает кадр в callback) | `crates/studio-media/src/comfy.rs:803–810` |
  принято: очередь локальная, владелец один — влияние = шум прогресса, не данных; решение — decisions.md 08.12 |
  ревью 0b9328e1 MINOR-1
- [Open] studio-media executing node=null: Rust завершает без промежуточного репорта ≤99%, C# даёт один
  через Report() (Comfy.cs:282+295) — принятое отклонение от C# | `crates/studio-media/src/comfy.rs:686–690/753–755`
  (машина прогресса) | ложного прогресса нет; решение — decisions.md 08.12 | ревью 0b9328e1 MINOR-2
- [Open] харнесс WS цикличность: тест-сервер считает Sec-WebSocket-Accept той же публичной функцией,
  что и клиент под тестом (tests/common/mod.rs:217 и src/ws.rs:126–133) — интеграционные WS-тесты не
  могут поймать сломанный accept-key/SHA-1; единственный щит — юнит-RFC-векторы
  (sha1_rfc3174_vectors, ws_accept_matches_rfc6455_example — поймали опечатку h2 0x98BA_CDFE против
  0x98BADCFE) | `crates/studio-media/tests/common/mod.rs` | независимая реализация accept в харнессе —
  будущее; при ревью крейтов с WS учитывать | REPORT §19 (автор 2e1f5747, 06.12)
- [Open] Settings::load (studio-core) перезаписывает settings.json, отбрасывая неизвестные ключи
  → Proc*-ключи владельца (WatchdogStallSec и т.п.) стираются с диска при первом load; в памяти
  конфиг верен (ProcConfig читает ключи до перезаписи) | `crates/studio-core/src/settings.rs`
  load/save (стертие неизвестных = паритет C#: System.Text.Json не сохраняет неизвестные члены) |
  Rust-поведение = точный паритет C#, не регресс; фикс (core сохраняет неизвестные поля) =
  осознанное расхождение — follow-up (decisions 08.12); proc-коммит не блокирует |
  находка автора 0d589c13 + подтверждение ревьюера aa56607d
