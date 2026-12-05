# TODO — studio-rs (закрытое — исход сюда, не удалять молча)

## Ближайшие шаги (итерация 0 → фаза 1)
- [x] 0.14 Официальный скилл gpui-kit: `npx skills add longbridge/gpui-kit` (локально,
      `DISABLE_TELEMETRY=1`) — выполнено 2026-12-05: `gpui-kit` + `gpui-kit-design-guides`
      в `.agents/skills/` (+ копия `.claude/skills/`), `skills-lock.json`; бан-паттерны чисто;
      SKILL.md прочитаны целиком; детали — REPORT.md §4.
- [ ] 0.15 Независимое ревью фазы 0 (code-reviewer + rust-reviewer, свежий контекст).
- [x] Установить C++ workload VS (link.exe + Windows SDK) — выполнено 2026-12-05:
      workload `NativeDesktop` (v18.12) + --includeRecommended → MSVC 14.52.37025
      (link.exe) + Win11 SDK 26100; probe build cargo exit 0; детали — REPORT.md §2.
- [ ] Фаза 1: аудит 27 C#-файлов + index.html + recipes/workflows → parity-map (скелет готов).

## Известные долги (не забыть)
- [ ] Полный selftest: порт SelfTest.cs 55 КБ (parity 8) — сейчас заглушка фазы 0.
- [x] START.bat: демон `--no-window` (фаза 2) — выполнено 2026-12-06 (задачи 2.1+2.3): демон слушает :8191; START/STOP проверены end-to-end (:8191 Listen + HTTP 200 + 0 сирот).
- [ ] Nursery-линты clippy: отдельная lint-задача (инж. стандарт 4).
- [x] Пиксельные headless-диффы gpui-kit: проверено (фаза 0, по докам скилла) — API
      растеризации/пиксель-диффов нет; headless-тесты = семантические утверждения
      (state/focus/bounds/AccessKit). Требование снято (инж. стандарт 5); запись — REPORT.md §5.
- [ ] Гейт cargo-deny в verify.ps1 (инж. стандарт 4, мастер-промт стр. 116): на фазе 0 no-op
      (внешних зависимостей ноль); включить ДО первой внешней зависимости (фаза 3+, gpui и т.п.)
      — находка rust-reviewer 0.15.
- [ ] CI с закреплённым старым тулчейном: проверить чтение Cargo.lock v4 (cargo ≤ 1.83 не
      читают v4; REPORT.md U4) — находка rust-reviewer 0.15.
- [ ] License проекта (MIT OR Apache-2.0 — гипотеза): решение владельца на фазе 10.
- [ ] `docs/deferred.md` — создать при первой эскалации красных прогонов (review_loops п.8).
- [ ] Порт 8190 → 8191 cutover (после заморозки C#-приложения).
- [ ] START.bat:18 (браузер на :8191) — убрать/заменить при появлении нативного GPUI-окна (фазы 5–6); решение владельца 2026-12-06 (docs/decisions.md).
- [ ] verify.ps1: ветка SKIP size-gate не инкрементирует счётчик пропусков — итог печатает «пропущено 0» при двух реальных SKIP (находка задачи 2.4). На exit-код не влияет, сами SKIP залогированы явно; harness «фиксирован» — не чинили, на рассмотрение владельца.
- [ ] Числовой бюджет размера exe: в RUST-STUDIO-ПРОМПТ.md числового порога нет (UNKNOWN U5, REPORT.md §10.3); зафиксировать порог числом (perf-auditor) до фазы 4+ — с GPUI размер exe резко вырастет.
