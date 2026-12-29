# studio-proc — правила крейта (scoped, hb п.11)

- Процессы только через Job Objects: `KILL_ON_JOB_CLOSE` — shutdown добивает дерево,
  0 сирот гарантированно; закрытие окна ≠ shutdown.
- Инвентаризация: `Get-CimInstance Win32_Process` (wmic удалён из Win11, KB5067470);
  порты — `Get-NetTCPConnection`; запуск — `Start-Process -PassThru`; kill —
  `TASKKILL /F /T /PID`.
- Свой запуск — только через PID-файл (`harness\service.pid`) и дерево; чужие процессы
  (IDE/система/движки владельца) не трогать.
- Защита от протухшего PID-файла: убивать только если PID → имя процесса совпадает
  с ожидаемым; taskkill асинхронный — ждать выхода (до 3 с) и ретраить проверку.
- Watchdog: зависший движок — таймаут + эскалация (убить дерево или отчёт владельцу),
  не бесконечное ожидание.
- «0 сирот» — только про процессы, запущенные самим приложением; внешний движок
  (run_nvidia_gpu.bat) — health-проверка + решение владельца.

## Реализация (фаза 6, задача studio-proc)

Модули: `job` (Job Object + лимиты) · `manager` (spawn `CREATE_SUSPENDED` → привязка →
`ResumeThread`, `kill_all`) · `pidfile` (сверка имени образа, останов) · `watchdog`
(зависание/зацикливание → останов + отчёт JSON Lines) · `ports` (детект 8188/11434/8190
через `Get-NetTCPConnection`) · `inventory` (`Win32_Process` + RAM + VRAM — паритет
Procs.cs) · `classify` (11 ролей, parity-map:143) · `nvidia` (`nvidia-smi`) · `tools`
(внешние вызовы с таймаутом, CSV) · `sys` (Win32-хелперы) · `config` · `error`.

- Числа — только из `settings.json` (`ProcConfig`): ключи `StudioPort`, `Watchdog*`,
  `Job*Limit*`, `PsTimeoutSec`, `*TimeoutSec`, `*Exe` (PascalCase, дефолты в коде —
  образец studio-core 3.4). Порты 8188/11434 — из `ComfyUrl`/`OllamaUrl` настроек.
- Тесты — реальные дети (cmd/PowerShell Start-Sleep + .bat с внуком), temp-каталоги, моков нет;
  0 сирот подтверждён через `OpenProcess`/`GetExitCodeProcess` и `Get-Process`/
  `Get-CimInstance` (до/после). Движки не запускаются.
- Health/VRAM-мониторинг (parity-map:103/:145) — вне крейта (решение тимлида);
  точки интеграции: `nvidia::gpu_summary`, `ports::detect_ports`.
- НАХОДКА (нужно решение studio-core/тимлида): `Settings::load` дописывает
  `settings.json`, отбрасывая неизвестные ключи — Proc*-ключи владельца стираются
  с диска при первом load (в памяти конфиг верный: ключи читаются до перезаписи;
  тест `finding_settings_rewrite_drops_proc_keys_from_disk` пинит поведение).
- Подключение к cli/демону — фаза 7; крейт — библиотека.
