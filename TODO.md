# TODO — studio-rs (закрытое — исход сюда, не удалять молча)

## Ближайшие шаги (итерация 0 → фаза 1)
- [ ] 0.14 Официальный скилл gpui-kit: `npx skills add longbridge/gpui-kit` (локально,
      `DISABLE_TELEMETRY=1`); при отсутствии сети — UNKNOWN в REPORT.md + свой минимум.
- [ ] 0.15 Независимое ревью фазы 0 (code-reviewer + rust-reviewer, свежий контекст).
- [ ] Установить C++ workload VS (link.exe + Windows SDK) — блокирует `cargo build`;
      статус установки — в REPORT.md (итерация 0, 2026-12-05).
- [ ] Фаза 1: аудит 27 C#-файлов + index.html + recipes/workflows → parity-map (скелет готов).

## Известные долги (не забыть)
- [ ] Полный selftest: порт SelfTest.cs 55 КБ (parity 8) — сейчас заглушка фазы 0.
- [ ] START.bat: демон `--no-window` (фаза 2) — сейчас ожидание порта 8191 завершится ошибкой.
- [ ] Nursery-линты clippy: отдельная lint-задача (инж. стандарт 4).
- [ ] Пиксельные headless-диффы gpui-kit: проверить растеризацию; иначе требование снято.
- [ ] License проекта (MIT OR Apache-2.0 — гипотеза): решение владельца на фазе 10.
- [ ] `docs/deferred.md` — создать при первой эскалации красных прогонов (review_loops п.8).
- [ ] Порт 8190 → 8191 cutover (после заморозки C#-приложения).