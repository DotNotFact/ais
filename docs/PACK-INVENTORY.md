# Инвентаризация PACK.1 — хранилище, доказательства, статусы связок

Дата: 26.12.2026. Раунд PACK.1 (H-план, строка PACK). Формат каталога —
`docs/catalog-format.md`; решение — `docs/decisions.md` (запись PACK.1);
данные-кандидаты — `crates/studio-market/data/catalog.json`.

Обновление 31.12.2026. Снимок ниже описывает исходную инвентаризацию. Для `ais.photo.flux2-klein` в AIS #26 закреплены версии, размеры и SHA-256 четырёх файлов по метаданным издателей. Текущий офлайн-план и оставшиеся условия приёмки описаны в [KIT-PLAN.md](KIT-PLAN.md).

## Метод и границы

- Инвентаризация `D:\AI` — **только чтение имён верхнего уровня** (каталоги/файлы,
  26.12.2026). Содержимое весов НЕ читалось, в хранилище ничего не писалось.
- Тема MIGRATE (Markdown-файлы в корне живого хранилища — см. список ниже) НЕ
  решалась: отдельная строка H-плана. Здесь — только факт наличия имён.
- Кандидаты каталога — только из доказательств репозитория: `recipes.json`
  (тестовые данные рецептов), мастер-промт `docs/prompts/RUST-STUDIO-ПРОМПТ.md`:26,
  `docs/deferred.md`, `examples/motion-ru/`, `crates/studio-core/src/settings.rs`.
  Числа (размеры, хеши) не выдуманы: где не доказаны — `unknown`.

## Верхний слой `D:\AI` (имена, 26.12.2026)

Каталоги: `.claude`, `.git`, `.github`, `audits`, `Blender52`, `ComfyUI`,
`ComfyUI-Drama3`, `data`, `docs`, `output` (атрибут read-only), `scratch`,
`studio-rs` (ссылка), `tools`.

Файлы: `.gitignore`, `.mcp.json`, `AGENTS.md`, `AIS CLI.lnk`, `CHANGELOG.md`,
`CLAUDE.md`, `LICENSE`, `README.md`, `TODO.md`, `ИНВЕНТАРЬ.md`, `РУКОВОДСТВО.md`.

Наблюдения (факт, без действий):

- `tts-venv`, `tts-qwen3ru`, `tts-chatterbox` в верхнем слое НЕТ. Для `tts-venv`
  это подтверждено эскалацией `docs/deferred.md`:6–32 (Test-Path False 26.12.2026;
  красный selftest-гейт — среда владельца, не код). Мастер-промт:26 упоминает
  `tts-venv`/`tts-qwen3ru` как движки TTS — на диске ныне отсутствуют.
- `ComfyUI` и `Blender52` присутствуют (соответствие мастер-промту:26).
- `Ollama` — системная программа, в списке `D:\AI` не отображается; актуальное
  состояние демона UNKNOWN (selftest пропускает проверки без запущенного
  демона — `crates/studio-cli/src/selftest.rs`:8).
- Markdown в корне (`ИНВЕНТАРЬ.md`, `РУКОВОДСТВО.md`, `TODO.md` и др.) — факт
  наличия; MIGRATE-тема не решается здесь.

## Кандидаты каталога: доказательства и статусы

| Комплект | Функция | Статус | Источник-доказательство | Примечания |
|---|---|---|---|---|
| `ais.photo.flux2-klein` | Images | verified-before | `crates/studio-core/tests/data/recipes.json`:4–23; `docs/prompts/RUST-STUDIO-ПРОМПТ.md`:26 | ComfyUI присутствует в инвентаризации; размеры/хеши не доказаны — `unknown` |
| `ais.photo.z-image-turbo` | Images | verified-before | `recipes.json`:24–42 | альтернатива фото (тот же энкодер Qwen3 4B); для подбора PACK.2 |
| `ais.video.ltx25` | Videos | verified-before | `recipes.json`:66–88; мастер-промт:26 | В задаче-контексте LTX-2.5 был сгруппирован с 3D, но в репозитории функция — `Videos` (`kind: "Videos"`, recipes.json:73): каталог следует доказательству репозитория. Лицензия LTX-2 Community (бесплатно до $10 млн выручки) |
| `ais.threed.pixal3d` | 3d | verified-before | `recipes.json`:89–121; мастер-промт:26 (Blender 5.2, `Blender52\`) | Blender52 присутствует; DINOv3 — лицензионное исключение владельца 02.11.2026 (recipes.json:116) |
| `ais.voice.qwen3-tts` | Audio | **absent-now** | `recipes.json`:122–139; `docs/deferred.md`:6–32; `examples/motion-ru/audio-production/README.md`:27 | `tts-venv` отсутствует на диске (selftest-FAIL зафиксирован, deferred.md); URL Qwen3-TTS задокументирован (README.md:27) |
| `ais.voice.chatterbox` | Audio | **absent-now** | `recipes.json`:140–161; `docs/deferred.md`:6–32 | `tts-chatterbox` в верхнем слое нет (инвентаризация 26.12.2026); URL не задокументирован — `unknown` |
| `ais.audio.ace-step` | Audio (музыка) | verified-before | `examples/motion-ru/audio-production/README.md`:23,28; `fetch_weights.py`:1 | Пример music прогнан ранее (измеренный BPM в README); присутствие чекпоинта на диске НЕ доказано (инвентаризация — только верхний слой; чекпоинт лежал бы глубже). Лицензия Apache-2.0 по карточке HF (README.md:23); URL задокументирован (README.md:28) |
| `ais.text.llm-ollama` | Text | verified-before | `crates/studio-core/src/settings.rs`:527 (дефолт `llm_model` = `gemma4:12b`); `recipes.json`:231; мастер-промт:26 | Лицензия движка Ollama в docs репозитория НЕ доказана — `unknown` (гейт LicenseOk 7.2 проверит при установке); состояние демона UNKNOWN |

Связки вне каталога (зафиксированы как наблюдения): `Qwen3 ru-stress` (`tts-qwen3ru`,
мастер-промт:26) — отсутствует в верхнем слое; `voice-compare`/`voice-lab`
(recipes.json:162–200) — сравнение движков и лаборатория голоса, не комплекты
установки: в каталог PACK.1 не включены.

## Пробелы данных (честно)

- Размеры (`size_bytes`) и хеши (`sha256`) — не доказаны НИГДЕ в docs/истории:
  везде `unknown`. Источник фактических размеров — при инсталляции (4.5–4.6:
  проверка SHA-256 + размера) или курирование 7.x.
- Источники (URL): задокументированы только Qwen3-TTS и ACE-Step
  (`examples/motion-ru/audio-production/README.md`:27–28). Для faster-whisper и
  Chatterbox в `recipes.json` есть имена HF-кэш-каталогов
  (`models--Systran--faster-whisper-large-v3`, `models--ResembleAI--chatterbox`) —
  имена репозиториев восстановимы из convention имён, но URL в docs нет:
  в каталоге `unknown`, куратору 7.x на подтверждение. Для ComfyUI/Blender/Ollama/
  весов FLUX/Z-Image/LTX/Pixal3D URL в docs репозитория не зафиксированы — `unknown`.
- VRAM/RAM/диск: значения VRAM — из колонок `vram` рецептов (дословно, «≈8 ГБ» → 8;
  «<1 ГБ» — не число → `unknown` + описание в `gpu_min`). RAM и место на диске в
  docs не замерены — везде `unknown` (реальные замеры — мастер-промт:72, фаза 4:
  «реальные VRAM-замеры» — открыта).

## Открыто для PACK.2 (следующий раунд)

1. Подбор совместимых альтернатив и причины отказа (слабый GPU → отказ по
   `vram_gb`/`gpu_min`; CPU-only; неизвестное железо → conservative-ветка).
2. Пять тестовых сценариев: слабый GPU, CPU, неизвестное железо, офлайн,
   нехватка места. Схема это допускает: поля GPU/VRAM/RAM/место/ОС обязательны
   у каждого компонента (`docs/catalog-format.md` §3).
3. Агрегация требований комплекта (VRAM по очереди — VRAM-мьютекс; сумма места
   на диске) — подбор, не загрузчик.
4. Курирование: подтверждение URL-источников и лицензий `unknown` (Ollama,
   faster-whisper, Chatterbox), фактические размеры/хеши при доступе к весам.
