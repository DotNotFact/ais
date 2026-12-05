# ARCHITECTURE.md — архитектура studio-rs (каркас фазы 0)

Полная спецификация — мастер-промт `<architecture>`; здесь — зафиксированный каркас,
от которого отталкиваются фазы 2+.

## Расположение
Отдельный workspace `D:\AI\studio-rs\` (корень `D:\AI` смешивает движки ~145 ГБ, исходники,
доки и вывод — `<folder_audit>`). Движки остаются на месте и не трогаются (правило 2).

## Граф крейтов (ацикличен; rust-reviewer сверяет `cargo tree`)
```
studio-core   — домен: recipes, settings, projects, песочница, лицензии (корень, без соседей)
studio-proc   → core   — процессы, Job Objects, 0 сирот
studio-queue  → core   — очередь, queue.json-совместимость, атомарная запись
studio-media  → core+proc — адаптеры движков, VRAM-мутекс
studio-api    → core+queue+media — HTTP 127.0.0.1, MCP, ACP
studio-theme  — только gpui: токены, палитры, примитивы (без бизнес-логики)
studio-ui     → core+theme+api — GPUI-воркспейсы (модели чтения)
studio-cli    → все — бинарь aistudio-rs (make|ps|selftest|mcp|ui)
```

## Daemon-модель (один exe)
- Очередь, движки и Job Object живут в daemon-процессе (`--no-window`); закрытие окна ≠
  shutdown (опционально трей); `KILL_ON_JOB_CLOSE` добивает дерево — 0 сирот.
- CLI `make`/`ps` ходит в живой daemon через `127.0.0.1:<порт>` или поднимает его (Р23).
- Один инстанс: порт + PID-лок. Порт до cutover — 8191.

## Данные и портативность
- Настройки/очередь/логи: `%APPDATA%\ai-studio-rs\` по умолчанию; портативный режим —
  маркер `portable.txt` рядом с exe (или флаг CLI), тогда `data\` рядом с exe.
- recipes/workflows/prompts: сначала читаются из `D:\AI\app\` (совместимость); миграция —
  `tools/migrate_recipes.ps1` + запись в decisions.md.
- Вывод — только `D:\AI\output\<Kind>\<тема>\`; путь из настроек.
- Fira Code вшивается как asset; лицензия OFL-1.1 прикладывается.

## Слои (по порядку работы, order_of_work)
харнес → реверс-инжиниринг (parity-map) → каркас + вертикальный срез → core+queue+CLI →
studio-theme + showcase (ДО UI) → media+proc+daemon → UI-воркспейсы → api → тесты
непрерывно → циклы улучшения → упаковка/cutover.