# Решения studio-rs (docs/decisions.md)

Формат: дата | решение | кто | основание. Отменённое зачёркивается `~~текст~~`, НЕ удаляется.
Сначала Grep — не дублируй существующее решение; вопрос владельцу — только про вкус.

- 2026-12-05 | Портативный режим активируется маркером `portable.txt` рядом с exe либо
  флагом CLI; из существования `data\` режим НЕ выводить | мастер-промт `<architecture>`
  (решение владельца, зафиксированное в промте) | hb/architecture
- 2026-12-05 | Порт HTTP по умолчанию до cutover — 8191 (8190 занято живым C#-приложением;
  обе apps на 8190 разом подерутся за queue.json) | мастер-промт `<architecture>` | owner
- 2026-12-05 | Тема по умолчанию — тёмная (dusk); светлая (morning paper) равноправна |
  правило 1 `D:/AI/docs/DESIGN.md` текущей студии | мастер-промт `<design_system>` 1
- 2026-12-05 | Главный акцент один (coral); decor-акценты (butter-yellow/teal/mint/indigo)
  — только иллюстрации | мастер-промт C.5 + `<design_system>` 1 | owner
- 2026-12-05 | hex-литералы в studio-ui запрещены (verify hex-gate); гексы только в
  `theme/pixel.json` | мастер-промт `<design_system>` 6 + hb п.7 | owner
- 2026-12-05 | Стилевой файл (studio-theme + showcase 17 шаблонов) — ДО любого UI-кода |
  правило владельца, дословно в `<design_system>` | owner
- 2026-12-05 | Звук — opt-in фаза 5б, по умолчанию выключен | `<design_system>` 4 | owner
- 2026-12-05 | Стеклянная капсула-ручка с рефракцией НЕ переносится (нет фрагментных
  шейдеров для UI в GPUI); её роль — bezel pill-switch + пиксельный кот-маскот |
  `<context>` (явное ограничение промта) | owner
- 2026-12-05 | Бюджет красных verify-прогонов: максимум 2 подряд на задачу, третий —
  эскалация тимлиду (смена подхода или docs/deferred.md) | `<review_loops>` п.8 (PDF схема 4) | owner
- 2026-12-05 | Approval-политика сессии Strata: ask → never (автономный режим) |
  решение владельца, уведомление сессии 2026-12-05 | owner (сессия, не репозиторий)
- 2026-12-05 | Установка C++ workload VS 18 Enterprise (link.exe + Windows SDK) выполнена
  по согласованию с владельцем (UAC подтверждён) — блокировало cargo build | итерация 0 |
  owner + агент (статус — REPORT.md)
- 2026-12-05 | VS 18: актуальный ID C++ workload основного продукта —
  `Microsoft.VisualStudio.Workload.NativeDesktop` (v18.12, «Desktop development with C++»);
  `Microsoft.VisualStudio.Workload.VCTools` в каталоге — устаревшая запись 18.9 (только
  Build Tools), `modify --add VCTools` падает «Cannot find package in product graph».
  Fact для чистых машин: ставить NativeDesktop + --includeRecommended | итерация 0, логи
  установщика (%TEMP%\dd_installer_*.log) | агент (технический факт)
- 2026-12-05 | License проекта: рабочая гипотеза MIT OR Apache-2.0; финальное решение —
  владелец на фазе 10 | агент (ASSUMPTION) | TODO.md
- 2026-12-06 | START.bat:18 (открытие браузера на :8191) — оставить как есть до нативного
  GPUI-окна, убрать/заменить в фазах 5–6; паритет C# — нативное окно (Gui()), не браузер |
  owner (сессия 2026-12-06) | наблюдение 2.3 + parity-map (C# Gui(), Dashboard.cs:624)
