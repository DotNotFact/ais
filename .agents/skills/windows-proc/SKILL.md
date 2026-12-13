---
name: windows-proc
description: Процессы Windows 11 для studio-rs — Job Objects, Get-CimInstance, Get-NetTCPConnection, PID-файлы, watchdog, 0 сирот. Применяется при работе с процессами, daemon-режимом, START/STOP и watchdog. Не использовать, когда нужны адаптер движка/VRAM-очередь или контракт подключения клиента — для этого engine-adapters / studio-access.
---

# Windows proc — studio-rs

## Win11-контракт (wmic удалён, KB5067470 авг–сен 2026)
- Только: `Get-CimInstance Win32_Process`, `Get-NetTCPConnection`, `Start-Process -PassThru`,
  `TASKKILL /F /T /PID`. `wmic.exe` не использовать нигде.
- VRAM: `nvidia-smi --query-gpu=memory.used,memory.total --format=csv,noheader,nounits`
  (без wmic) либо NVML.

## Job Objects (демон-модель, один exe)
- Демон (`--no-window`) держит очередь, движки и Job Object с `KILL_ON_JOB_CLOSE`:
  явный shutdown добивает дерево процессов — 0 сирот гарантированно.
- Закрытие окна UI ≠ shutdown (опционально трей): задачи в очереди продолжают идти.
- «0 сирот» — только про процессы, запущенные самим приложением; движок, запущенный
  вне его (run_nvidia_gpu.bat), — health-проверка + решение владельца.

## PID-файл и защита от протухшего PID
- Свой запуск — только через `harness\service.pid` (PID демона) и дерево процессов.
- Перед kill: сверить, что PID всё ещё принадлежит `aistudio-rs.exe` (переиспользование
  PID — реальность Windows); `taskkill` асинхронный — ждать выхода до 3 с, потом
  ретраи проверки сирот/порта.
- Чужие процессы (IDE, система, движки владельца) не трогать никогда.

## START/STOP (корень репозитория)
- `START.bat`: неинтерактивен до запуска; проверяет rustup + target + link.exe
  (vswhere возвращает 0 даже при пустом `-find` — проверять СОДЕРЖИМОЕ вывода);
  сборка с логом в `logs\build.log`; запуск через `Start-Process -PassThru`; поллинг
  `Get-NetTCPConnection` порта до готовности; при ошибке — путь к логу и пауза.
- `STOP.bat`: убить по PID-файлу и дереву; проверить `Get-CimInstance` (сирот нет);
  проверить, что порт свободен; удалить `service.pid`; выйти с кодом 0.

## Один инстанс
- Порт + PID-лок: два демона на одном порту недопустимы; `make`/`ps` CLI ходят в живой
  демон через `127.0.0.1:<порт>` или поднимают его (урок C# known-bugs Р23).
- Порт 8191 до cutover (8190 занято живым C#-приложением; обе apps на 8190 разом
  подерутся за queue.json).

## Отладка
- Дерегистрация/рестарт после падения: состояние восстанавливается из файлов
  (queue.json + .bak, service.pid, логи `data\logs` или `%APPDATA%\ai-studio-rs\logs`).
- Таймауты на все внешние вызовы; отмена — штатная кнопка очереди.