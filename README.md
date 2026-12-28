# AIS · Первый ролик

После скачивания распакуйте проект и откройте [examples/motion-ru/start.html](examples/motion-ru/start.html) в браузере. Нажмите «Смотреть». Под плеером есть запрос для ИИ, который поможет создать свой черновик.

[Форк, задачи, метрики и отправка изменений](docs/CONTRIBUTING-AIS.md) · [GitHub Issues](https://github.com/DotNotFact/ais/issues)

# studio-rs — AI Studio на Rust + GPUI

Портативный exe-оркестратор локальной генерации (текст → фото / видео / голос / 3D / урок) —
порт C#-приложения `D:/AI/app` на Rust + GPUI + gpui-kit. Движки (ComfyUI, TTS, Blender,
Ollama) не переписываются и не трогаются: новое приложение — оркестратор над теми же
HTTP/API-движками. Пиксельный дизайн по брифу «Котик», шрифт Fira Code, светлая и тёмная
палитры.

**Статус: фаза 0 — харнес** (DoD C.7 мастер-промта `docs/prompts/RUST-STUDIO-ПРОМПТ.md`).
Читать первым: `AGENTS.md`. Индекс знаний: `docs/README.md`. План: `IMPLEMENTATION_PLAN.md`.

## Команды

```
cargo build --release                      # сборка
cargo fmt / cargo clippy --all-targets -- -D warnings / cargo test --workspace
pwsh harness\verify.ps1                    # приёмный гейт (exit 0 = зелёный; SKIP ≠ PASS)
pwsh harness\hydrate.ps1                   # repo_snapshot.md — в промт каждой итерации
START.bat / STOP.bat                       # демон на 127.0.0.1:8191 (до cutover)
```

## Портативность

- Один самодостаточный файл `aistudio-rs.exe`, без установки рантайма; Windows 10 1803+
  (UCRT встроен); целевой таргет `x86_64-pc-windows-msvc`.
- Портативный режим: маркер `portable.txt` рядом с exe (или флаг CLI) — тогда `data\`
  создаётся рядом с exe; иначе — `%APPDATA%\ai-studio-rs\`.
- **exe без подписи**: Windows SmartScreen покажет предупреждение при первом запуске —
  это ожидаемо (так же у StreamTube). Цифровая подпись — вне скоупа порта.

## Лицензии

- Код проекта: MIT OR Apache-2.0 (рабочая гипотеза до решения владельца — записи в
  `docs/decisions.md` нет; уточнить у владельца на фазе 10).
- Fira Code: OFL-1.1 (asset, вшивается в exe; LICENSE прикладывается).
- gpui-kit: код Apache-2.0, проза доков CC BY 4.0 (атрибуция при копировании текстов).