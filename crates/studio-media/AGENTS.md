# studio-media — правила крейта (scoped, hb п.11)

- VRAM-мутекс: перед запуском ComfyUI/TTS/Blender — выгрузить или дауншифтить
  Ollama-модели (`keep_alive=0` / `ollama stop`).
- Замер VRAM перед каждым запуском:
  `nvidia-smi --query-gpu=memory.used,memory.total --format=csv,noheader,nounits`
  (без wmic) либо NVML; «полезные 14.4 ГБ» = total минус зарезервировано.
- Порог 14.4 ГБ — из конфига; две генерации в VRAM разом запрещены (OOM — боль владельца).
- Движки не переписываются и не трогаются: только HTTP/API-оркестрация
  (ComfyUI `/prompt`, TTS-воркеры, Blender, Ollama); напрямую не запускать — только
  через очередь (единственное исключение C#: `tools/run_workflow.py` для 3D, см. parity-map).
- Генерационная матрица: N независимых JSON-объектов (уникальные эпоха/средство/
  заголовок/камера/палитра), уникальный seed на элемент, N отдельных POST /prompt —
  никогда Empty Latent-батчем; валидация скриптом до постановки в очередь.
- Параметры адаптеров: z-image — steps 8 / cfg 1.7 (текст 1–4 слова); flux2 — ≤ 4
  референсов; видео — `durationInFrames = ceil(ms/1000 × fps)`; TTS — сплит по эмоциям
  (calm / whisper / intense).
- Все вызовы через tokio; таймауты на всё; отмена обязательна.