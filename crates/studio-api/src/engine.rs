//! Реальный движок воркера (`EngineSink` на адаптерах studio-media):
//! диспетч по `recipe.engine` + VRAM-последовательность (`plan::vram_actions`).
//!
//! Соответствие C# `RunItem`+`GenerateCore` (Program.cs:376–804): стадии
//! переписчика 1–2 (`rewrite_stages`: clean → бриф → промпт, vary) выше
//! диспетча по движку — промпт берётся из ответа переписчика, не из идеи:
//! - comfy: патч воркфлоу (промпт = идея задачи, seed на вариант, аспект,
//!   `recipe.set`, вхідная картинка, `filename_prefix`), прогоны по одному на
//!   вариант, частичный успех при сбое поздних вариантов, копирование в output;
//! - tts: строки из идеи (`SplitLines`), запуск скрипта командой media,
//!   сбор `.wav` из stdout, ноль файлов — провал (`zero_wav`);
//! - mesh/film: домены ещё не портированы — честный отказ текстом (не тихая
//!   «успешная» задача): вернётся карточкой ошибки в очередь;
//! - none: пустой результат (переписчик-стадии — срез `RunItem` wire-up).
//!
//! Генерация идёт только через этот sink под VRAM-шлюзом воркера; напрямую
//! движки здесь не стартуют (`EnsureStarted` — волна `studio-proc`, как в media).

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;
use studio_core::{BuiltJob, Engine, Settings};
use studio_media::MediaConfig;
use tokio_util::sync::CancellationToken;

use crate::worker::EngineSink;

/// Синк движков на studio-media: настройки — источник URL/путей, cfg — таймауты.
pub struct MediaEngineSink {
    settings: Settings,
    cfg: MediaConfig,
}

impl MediaEngineSink {
    /// Синк с `MediaConfig` из настроек: таймауты — дефолты крейта media,
    /// бэкенд/база переписчика — из `Settings` ([`MediaConfig::from_settings`]).
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        let cfg = MediaConfig::from_settings(&settings);
        Self { settings, cfg }
    }

    /// Синк с явной конфигурацией адаптеров.
    #[must_use]
    pub const fn with_config(settings: Settings, cfg: MediaConfig) -> Self {
        Self { settings, cfg }
    }

    async fn apply_vram_actions(&self, job: &BuiltJob) {
        // Последовательность выгрузки — план media (Program.cs:741/744 дословно).
        for action in studio_media::plan::vram_actions(job.recipe.engine) {
            match action {
                studio_media::VramAction::UnloadLlm => {
                    if let Ok(llm) = studio_media::LlmClient::new(&self.settings, self.cfg.clone())
                    {
                        llm.unload().await;
                    }
                }
                studio_media::VramAction::FreeComfy => {
                    if let Ok(comfy) =
                        studio_media::ComfyClient::new(&self.settings, self.cfg.clone())
                    {
                        comfy.free().await;
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_lines)] // Варианты + UI-граф холста по C# Generate/RunComfyOnce (Program.cs:770-977).
    async fn run_comfy(
        &self,
        job: &BuiltJob,
        rewritten: &Rewritten,
        progress: &(dyn Fn(i64, &str, f64) + Sync),
    ) -> Result<Vec<PathBuf>, String> {
        let recipe = &job.recipe;
        let wf_rel = if job.image.is_some() && recipe.workflow_with_image.is_some() {
            recipe.workflow_with_image.as_deref()
        } else {
            recipe.workflow.as_deref()
        }
        .ok_or_else(|| format!("у рецепта «{}» нет графа — задача не выполнима", recipe.key))?;
        let base = match &recipe.plugin_dir {
            Some(dir) => PathBuf::from(dir),
            None => self.settings.data_dir(),
        };
        let wf_path = studio_core::recipe::resolve_recipe_path(wf_rel, &base);
        let wf_text = if crate::custom_photo::managed(recipe) {
            crate::custom_photo::verified_graph(&self.settings, &recipe.key)
                .map_err(|e| e.to_string())?
        } else {
            std::fs::read_to_string(&wf_path)
                .map_err(|e| format!("граф не читается {}: {e}", wf_path.display()))?
        };
        let comfy = studio_media::ComfyClient::new(&self.settings, self.cfg.clone())
            .map_err(|e| e.to_string())?;
        let input_name = match &job.image {
            Some(image) => Some(
                comfy
                    .put_input(Path::new(image))
                    .map_err(|e| e.to_string())?,
            ),
            None => None,
        };
        let seed0 = job.seed.unwrap_or_else(|| {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            i64::try_from(nanos % 999_999_999 + 1).unwrap_or(1)
        });
        // Снимок object_info для UI-графа (GraphUi.Build; C# ObjectInfoAsync на каждый прогон).
        let object_info = {
            let cancel = CancellationToken::new();
            comfy
                .object_info(&cancel)
                .await
                .map_err(|e| e.to_string())?
        };
        let stamp: String = crate::read::now_iso()
            .chars()
            .filter(|c| *c == 'T' || c.is_ascii_digit())
            .collect();
        let job_name = format!(
            "{}_{}_{}",
            recipe.short,
            studio_core::telemetry::slug(&job.topic),
            stamp.replace('T', "-")
        );
        let count = job.count.max(1);
        let mut files: Vec<PathBuf> = Vec::new();
        for k in 0..count {
            let prompt = rewritten
                .prompts
                .get(usize::try_from(k).unwrap_or(0))
                .map_or(rewritten.prompt.as_str(), String::as_str);
            let wf = patch_variant(
                &wf_text,
                job,
                prompt,
                seed0 + i64::from(k),
                input_name.as_deref(),
                &job_name,
            )?;
            // Граф для холста (GraphUi, Program.cs:970-977): перенумеровать API-граф,
            // собрать UI-граф с заметкой задачи, записать _последний.json (+ keepAs).
            let api_map = studio_core::graph::renumber(&wf);
            let api_value = Value::Object(api_map.clone());
            let note = format!(
                "## {}\n**Тема:** {}  ·  **вариант** {}/{}  ·  **seed** {}\n\n### Бриф\n{}\n\n### Промпт\n{}",
                recipe.title,
                job.topic,
                k + 1,
                count,
                seed0 + i64::from(k),
                rewritten.brief,
                prompt
            );
            let ui_graph =
                studio_core::graph::build(&api_map, &object_info, "Задача от ais", &note);
            let workflows_dir = self.settings.comfy_workflows_dir();
            std::fs::create_dir_all(&workflows_dir)
                .map_err(|e| format!("каталог графов {}: {e}", workflows_dir.display()))?;
            let ui_text = ui_graph.to_string();
            std::fs::write(workflows_dir.join("_последний.json"), &ui_text)
                .map_err(|e| format!("граф для холста не записан: {e}"))?;
            let keep_as = format!("{}_{}", studio_core::telemetry::slug(&job.name), k + 1);
            std::fs::write(workflows_dir.join(format!("{keep_as}.json")), &ui_text)
                .map_err(|e| format!("граф для холста не записан: {e}"))?;
            let cancel = CancellationToken::new();
            let outcome = comfy
                .run(
                    &api_value,
                    &ui_graph,
                    |p| {
                        let step_suffix = if p.steps > 0 {
                            format!(" — шаг {}/{}", p.step, p.steps)
                        } else {
                            String::new()
                        };
                        let label_prefix = if count > 1 {
                            format!("вариант {}/{} · ", k + 1, count)
                        } else {
                            String::new()
                        };
                        let overall = (f64::from(k) * 100.0 + p.percent) / f64::from(count);
                        progress(
                            3,
                            &format!(
                                "{label_prefix}{}{step_suffix}  [нода {}/{}]",
                                p.stage, p.nodes_done, p.nodes_total
                            ),
                            overall,
                        );
                    },
                    &cancel,
                )
                .await;
            match outcome {
                Ok(got) => {
                    for source in got {
                        files.push(self.copy_to_output(&source, job)?);
                    }
                }
                Err(err) => {
                    if k > 0 && !files.is_empty() {
                        // C# Program.cs:790–796: готовые варианты не отбрасываем.
                        break;
                    }
                    return Err(err.to_string());
                }
            }
        }
        Ok(files)
    }

    fn run_tts(
        &self,
        job: &BuiltJob,
        rewritten: &Rewritten,
        progress: &(dyn Fn(i64, &str, f64) + Sync),
    ) -> Result<Vec<PathBuf>, String> {
        let lines = if rewritten.voice_lines.is_empty() {
            split_lines(&job.idea)
        } else {
            rewritten.voice_lines.clone()
        };
        let instruct = rewritten
            .instruct
            .clone()
            .or_else(|| job.voice_instruct.clone());
        if lines.is_empty() {
            return Err("Пустой текст озвучки — нечего произносить.".to_owned());
        }
        let runs_dir = self.settings.runs_dir();
        std::fs::create_dir_all(&runs_dir).map_err(|e| e.to_string())?;
        let stamp: String = crate::read::now_iso()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        let name = studio_core::telemetry::slug(&job.topic);
        let txt_path = studio_media::tts::voice_txt_path(&runs_dir, &stamp, &name);
        std::fs::write(&txt_path, lines.join("\n")).map_err(|e| e.to_string())?;
        let ai_root = Path::new(&self.settings.ai_root);
        let python = studio_media::tts::python_path(
            ai_root,
            &self.settings.tts_python(),
            job.recipe.tts_python.as_deref(),
        );
        let script = studio_media::tts::script_path(ai_root, job.recipe.tts_script.as_deref());
        let tts_job = studio_media::tts::TtsJob {
            topic: &job.topic,
            name: &name,
            takes: job.takes,
            voice_lines: &lines,
            voice_args: &job.voice_args,
            voice_instruct: instruct.as_deref(),
            stress: job.stress.as_deref(),
        };
        let tts_recipe = studio_media::tts::TtsRecipe {
            tts_python: job.recipe.tts_python.as_deref(),
            tts_script: job.recipe.tts_script.as_deref(),
            tts_args: &job.recipe.tts_args,
            tts_stress: job.recipe.tts_stress.as_deref(),
        };
        let args = studio_media::tts::build_command(
            &python,
            &script,
            &txt_path,
            &tts_job,
            &tts_recipe,
            &self.settings.ai_root,
            self.settings.tts_prep,
        );
        let (files, stderr_tail) =
            run_and_collect_wav(&args, self.cfg.tts_prep_timeout_s.max(600), progress)?;
        let txt_len = lines
            .iter()
            .map(|l| u64::try_from(l.len()).unwrap_or(u64::MAX))
            .sum::<u64>();
        if studio_media::tts::zero_wav(files.len(), lines.len(), txt_len) {
            return Err(format!(
                "{}{}",
                studio_media::tts::zero_wav_error(),
                if stderr_tail.is_empty() {
                    String::new()
                } else {
                    format!(" ({stderr_tail})")
                }
            ));
        }
        if job.output_root.is_some() {
            let mut copied = Vec::with_capacity(files.len());
            for source in &files {
                copied.push(self.copy_to_output(source, job)?);
            }
            return Ok(copied);
        }
        Ok(files)
    }

    /// Копирование результата в корень результата (C# `CopyToOutput`, Program.cs:1072+):
    /// уже внутри корня — как есть; иначе `<root>/<Kind>/<topic>` с дедупом `_2…`.
    fn copy_to_output(&self, src: &Path, job: &BuiltJob) -> Result<PathBuf, String> {
        let root = match &job.output_root {
            Some(project_root) => PathBuf::from(project_root),
            None => self.settings.output_root(),
        };
        let root_str = root.to_string_lossy().into_owned();
        if studio_core::sandbox::under(&root_str, src) {
            return Ok(src.to_path_buf());
        }
        let dir = root.join(kind_folder(job.recipe.kind)).join(&job.topic);
        if std::fs::create_dir_all(&dir).is_err() {
            return Ok(src.to_path_buf());
        }
        let stem_raw = src
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let stem = variant_stem(&stem_raw, job.count);
        let ext = src
            .extension()
            .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
        let mut dst = dir.join(format!("{stem}{ext}"));
        let mut i = 2u32;
        while dst.exists() {
            dst = dir.join(format!("{stem}_{i}{ext}"));
            i += 1;
        }
        // У проекта свой корень и файл из общего output — переезд (C# File.Move там).
        let default_root = self.settings.output_root();
        let default_root_str = default_root.to_string_lossy().into_owned();
        let moved = job.output_root.is_some()
            && studio_core::sandbox::under(&default_root_str, src)
            && std::fs::rename(src, &dst).is_ok();
        if !moved {
            // Ошибка копирования обязана всплыть: раньше `let _ =` глотал её,
            // и карточка обещала файл, которого нет (аудит 13.12.2026).
            std::fs::copy(src, &dst).map_err(|err| {
                format!(
                    "не удалось скопировать результат {} → {}: {err}",
                    src.display(),
                    dst.display()
                )
            })?;
        }
        Ok(dst)
    }
}

impl EngineSink for MediaEngineSink {
    fn run<'a>(
        &'a self,
        job: &'a BuiltJob,
        mode: &'a str,
        progress: &'a (dyn Fn(i64, &str, f64) + Sync),
    ) -> impl std::future::Future<Output = Result<crate::worker::SinkOutput, String>> + 'a {
        let sink = Self {
            settings: self.settings.clone(),
            cfg: self.cfg.clone(),
        };
        let job = job.clone();
        let mode = mode.to_owned();
        async move {
            if job.recipe.engine == Engine::Film && job.recipe.key == "ad" {
                let root = job
                    .output_root
                    .as_ref()
                    .map_or_else(|| sink.settings.output_root(), PathBuf::from);
                let file =
                    studio_media::film::render(&sink.settings, &root, &job, progress).await?;
                return Ok(crate::worker::SinkOutput {
                    files: vec![file],
                    rewriter: "remotion".to_owned(),
                    ..Default::default()
                });
            }
            // Стадии `RunItem` 1–2 (чистка → бриф → промпт) — до выгрузки VRAM:
            // переписчик Ollama держит модель `keep_alive=2m` (C# Rewrite unload=false на стадии 1).
            let rewritten = sink.rewrite_stages(&job, &mode, progress).await?;
            sink.apply_vram_actions(&job).await;
            // Live.Stage(3, «генерация») на входе GenerateCore (Program.cs:733).
            progress(3, "генерация", 0.0);
            let files = match job.recipe.engine {
                Engine::Comfy => sink.run_comfy(&job, &rewritten, progress).await?,
                Engine::Tts => sink.run_tts(&job, &rewritten, progress)?,
                Engine::None => {
                    // C# none: после брифа выгружает LLM (Program.cs:431).
                    if let Ok(llm) = studio_media::LlmClient::new(&sink.settings, sink.cfg.clone())
                    {
                        llm.unload().await;
                    }
                    Vec::new()
                }
                Engine::Mesh | Engine::Film => {
                    return Err(format!(
                        "движок {} ещё не подключён в воркере (домен — следующий срез)",
                        match job.recipe.engine {
                            Engine::Mesh => "mesh",
                            _ => "film",
                        }
                    ));
                }
            };
            Ok(crate::worker::SinkOutput {
                files,
                brief: rewritten.brief,
                prompt: rewritten.prompt,
                rewriter: rewritten.rewriter,
                prompts: rewritten.prompts,
                voice_lines: rewritten.voice_lines,
                instruct: rewritten.instruct,
                tokens_in: rewritten.tokens_in,
                tokens_out: rewritten.tokens_out,
            })
        }
    }
}

/// Результат стадий переписчика `RunItem` 1–2 (brief/prompt до движка).
#[derive(Debug, Default)]
struct Rewritten {
    brief: String,
    prompt: String,
    voice_lines: Vec<String>,
    prompts: Vec<String>,
    rewriter: String,
    instruct: Option<String>,
    /// Токены провайдера на бриф и промпт (0 - Claude CLI или фейк).
    tokens_in: u64,
    tokens_out: u64,
}

/// Кандидат промпта для `clean.md` (аналог `Lab.IsCandidateOf`, Program.cs:428):
/// имя файла вида `clean.v<N>.md`.
fn is_clean_candidate(path: &Path) -> bool {
    let ext_ok = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md"));
    let name_ok = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name.to_lowercase().starts_with("clean.v"));
    ext_ok && name_ok
}

/// Дополнения задания переписчику (`Extras`, Program.cs:640–648).
fn extras(job: &BuiltJob) -> String {
    use std::fmt::Write as _;
    let mut text = String::new();
    if job.recipe.options.iter().any(|o| o == "aspect") {
        let _ = write!(text, "\n\nФормат кадра: {}.", job.aspect);
    }
    if job.recipe.options.iter().any(|o| o == "duration") {
        let _ = write!(text, "\nДлительность клипа: {} с.", job.duration);
    }
    if let Some(style) = &job.style {
        if !style.is_empty() {
            let _ = write!(text, "\nСтиль проекта: {style}.");
        }
    }
    if job.image.is_some() {
        text.push_str("\nСтартовый кадр приложен: опиши именно его и движение от него, ничего на нём не меняя.");
    }
    text
}

/// Ответ стадии 2 в задачу (`ApplyAnswer`, Program.cs:650–660).
fn apply_answer(job: &BuiltJob, answer: &str) -> (String, Vec<String>, Option<String>) {
    if job.recipe.engine != Engine::Tts {
        return (answer.to_owned(), Vec::new(), None);
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(answer) {
        if let Some(lines) = value.get("lines").and_then(serde_json::Value::as_array) {
            let voice_lines: Vec<String> = lines
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(|line| line.trim().to_owned())
                .filter(|line| !line.is_empty())
                .collect();
            let instruct = if job.voice_name.is_none() {
                value
                    .get("voice")
                    .and_then(serde_json::Value::as_str)
                    .map(ToOwned::to_owned)
            } else {
                None
            };
            return (String::new(), voice_lines, instruct);
        }
    }
    (String::new(), split_lines(answer), None)
}

impl MediaEngineSink {
    /// Стадии `RunItem` 1–2 (Program.cs:398–444): raw — как есть; иначе
    /// Claude (если готов и режим auto/claude) или Ollama, стадия 1 чистит
    /// до брифа, стадия 2 пишет промпт под модель (+ варианты при vary>1).
    /// `EnsureLlm` из C# (подъём Ollama процессом) не портирован — нет
    /// переписчика → отказ с причиной C# дословно.
    #[allow(clippy::too_many_lines)]
    async fn rewrite_stages(
        &self,
        job: &BuiltJob,
        mode: &str,
        progress: &(dyn Fn(i64, &str, f64) + Sync),
    ) -> Result<Rewritten, String> {
        let recipe = &job.recipe;
        let raw = mode == "raw" || (recipe.engine == Engine::Mesh && job.image.is_some());
        if raw {
            let (prompt, voice_lines) = if recipe.engine == Engine::Tts {
                (String::new(), split_lines(&job.idea))
            } else {
                (job.idea.clone(), Vec::new())
            };
            return Ok(Rewritten {
                brief: job.idea.clone(),
                prompt,
                voice_lines,
                rewriter: "raw".to_owned(),
                ..Rewritten::default()
            });
        }
        let cancel = CancellationToken::new();
        let claude = studio_media::ClaudeCli::new(self.settings.clone());
        let (use_claude, claude_why) = if mode == "auto" || mode == "claude" {
            claude.ready().await
        } else {
            (false, "выбран локальный переписчик".to_owned())
        };
        let llm = studio_media::LlmClient::new(&self.settings, self.cfg.clone())
            .map_err(|e| e.to_string())?;
        let llm_ready = llm.alive(&cancel).await && llm.has_model(&cancel).await;
        if !use_claude && !llm_ready {
            return Err(format!(
                "Нет переписчика: Claude — {claude_why}; Ollama/{} не отвечает. Выбери «как есть».",
                self.settings.llm_model
            ));
        }
        let clean_name = match &job.prompt_override {
            Some(candidate) if is_clean_candidate(candidate) => {
                candidate.to_string_lossy().into_owned()
            }
            _ => "clean.md".to_owned(),
        };
        let system1 = self.prompt_file_text(
            &clean_name,
            job.brand,
            job.project_id.as_deref(),
            &job.topic,
            true,
        )?;
        // Live.Stage(1, …) перед чисткой (Program.cs:427/572).
        progress(
            1,
            if use_claude {
                "Claude чистит текст до брифа"
            } else {
                "чищу текст до брифа"
            },
            0.0,
        );
        let (brief, brief_in, brief_out) = self
            .rewrite_call(
                use_claude, &claude, &llm, &system1, &job.idea, false, false, None, None, &cancel,
            )
            .await?;
        let rewriter = if use_claude { "claude" } else { "ollama" }.to_owned();
        if recipe.engine == Engine::None {
            return Ok(Rewritten {
                brief,
                rewriter,
                tokens_in: brief_in,
                tokens_out: brief_out,
                ..Rewritten::default()
            });
        }
        let pf_raw = if job.image.is_some() && recipe.prompt_with_image.is_some() {
            recipe.prompt_with_image.clone().unwrap_or_default()
        } else {
            recipe
                .prompt
                .clone()
                .unwrap_or_else(|| "image.md".to_owned())
        };
        let pf = match &recipe.plugin_dir {
            Some(dir) => studio_core::recipe::resolve_recipe_path(&pf_raw, Path::new(dir))
                .to_string_lossy()
                .into_owned(),
            None => pf_raw,
        };
        let prompt_sys = match &job.prompt_override {
            Some(candidate) if is_clean_candidate(candidate) => pf.clone(),
            Some(candidate) => candidate.to_string_lossy().into_owned(),
            None => pf.clone(),
        };
        let system2 = self.prompt_file_text(
            &prompt_sys,
            job.brand,
            job.project_id.as_deref(),
            &job.topic,
            false,
        )?;
        // Live.Stage(2, «пишу промпт под модель») (Program.cs:432/576).
        progress(2, "пишу промпт под модель", 0.0);
        let (answer, answer_in, answer_out) = self
            .rewrite_call(
                use_claude,
                &claude,
                &llm,
                &system2,
                &format!("{brief}{}", extras(job)),
                recipe.engine == Engine::Tts,
                true,
                job.image.as_deref().map(Path::new),
                None,
                &cancel,
            )
            .await?;
        let (prompt, voice_lines, instruct) = apply_answer(job, &answer);
        let mut prompts = if job.vary > 1 {
            self.make_variants(job, &brief, &prompt, use_claude, &claude, &llm, &cancel)
                .await
        } else {
            Vec::new()
        };
        if prompts.is_empty() && !prompt.is_empty() {
            prompts = vec![prompt.clone()];
        }
        Ok(Rewritten {
            brief,
            prompt,
            voice_lines,
            prompts,
            rewriter,
            instruct,
            tokens_in: brief_in + answer_in,
            tokens_out: brief_out + answer_out,
        })
    }

    /// Один вызов переписчика (Program.cs:413–423 `Rewrite`): Claude без
    /// картинки, иначе Ollama (картинку Claude CLI не видит — описывает локальная).
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_lines)]
    async fn rewrite_call(
        &self,
        use_claude: bool,
        claude: &studio_media::ClaudeCli,
        llm: &studio_media::LlmClient,
        system: &str,
        user: &str,
        json: bool,
        unload: bool,
        image: Option<&Path>,
        schema: Option<&Value>,
        cancel: &CancellationToken,
    ) -> Result<(String, u64, u64), String> {
        if use_claude && image.is_none() {
            // Claude CLI usage не отдаёт - честные нули.
            return claude
                .chat(system, user, json, cancel)
                .await
                .map(|t| (t, 0, 0));
        }
        let mut opts = studio_media::ChatOptions::new(&self.cfg);
        opts.json = json;
        opts.unload = unload;
        opts.image_path = image;
        opts.schema = schema;
        llm.chat_with_usage(system, user, &opts, |_| {}, cancel)
            .await
            .map(|r| (r.text, r.tokens_in, r.tokens_out))
            .map_err(|e| e.to_string())
    }

    /// Разные промпты на варианты (`MakeVariants`, Program.cs:352–374):
    /// сбой — пустой список (задача идёт с одним промптом, как раньше).
    #[allow(clippy::too_many_arguments)]
    async fn make_variants(
        &self,
        job: &BuiltJob,
        brief: &str,
        main_prompt: &str,
        use_claude: bool,
        claude: &studio_media::ClaudeCli,
        llm: &studio_media::LlmClient,
        cancel: &CancellationToken,
    ) -> Vec<String> {
        let recipe = &job.recipe;
        let base_raw = recipe
            .prompt
            .clone()
            .unwrap_or_else(|| "image.md".to_owned());
        let base = match &recipe.plugin_dir {
            Some(dir) => studio_core::recipe::resolve_recipe_path(&base_raw, Path::new(dir))
                .to_string_lossy()
                .into_owned(),
            None => base_raw,
        };
        let prompt_sys = match &job.prompt_override {
            Some(candidate) if !is_clean_candidate(candidate) => {
                candidate.to_string_lossy().into_owned()
            }
            _ => base,
        };
        let Ok(system_file) = self.prompt_file_text(
            &prompt_sys,
            job.brand,
            job.project_id.as_deref(),
            &job.topic,
            false,
        ) else {
            return Vec::new();
        };
        let system = format!(
            "{system_file}\n\nVARIATIONS. The first prompt for this brief is already written:\n{main_prompt}\nWrite {} more prompts for the same brief under the same rules. They must differ from each other and from the first one in composition, camera angle, time of day, setting and mood, while the subject, its colours, any text and every fact of the brief stay the same. Answer with a JSON array of strings, each one a complete prompt, no numbering, no explanations.",
            job.vary - 1
        );
        let schema = serde_json::json!({
            "type": "array",
            "items": { "type": "string" },
            "minItems": job.vary - 1,
            "maxItems": job.vary - 1,
        });
        let Ok((raw, _, _)) = self
            .rewrite_call(
                use_claude,
                claude,
                llm,
                &system,
                &format!("{brief}{}", extras(job)),
                true,
                true,
                job.image.as_deref().map(Path::new),
                Some(&schema),
                cancel,
            )
            .await
        else {
            return Vec::new();
        };
        let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
            return Vec::new();
        };
        let arr = match &parsed {
            Value::Array(_) => Some(parsed.clone()),
            Value::Object(map) => map.values().find(|value| value.is_array()).cloned(),
            _ => None,
        };
        let alts: Vec<String> =
            arr.as_ref()
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |items| {
                    items
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(|text| text.trim().to_owned())
                        .filter(|text| !text.is_empty())
                        .collect()
                });
        if alts.is_empty() {
            return Vec::new();
        }
        let mut prompts = vec![main_prompt.to_owned()];
        prompts.extend(alts);
        prompts
    }

    /// Системный промпт с правилами бренда (`PromptFile`, Program.cs:1264–1271):
    /// проект резолвится по теме, `{{BRAND}}` заменяется правилами или заглушкой C#.
    fn prompt_file_text(
        &self,
        name: &str,
        brand: bool,
        project_id: Option<&str>,
        topic: &str,
        clean: bool,
    ) -> Result<String, String> {
        let seed = studio_core::projects::seed(&self.settings);
        let registry = match std::fs::read_to_string(self.settings.data_dir().join("projects.json"))
        {
            Ok(text) => match studio_core::projects::load_registry(Some(&text), &seed) {
                studio_core::projects::RegistryLoad::FromFile(reg)
                | studio_core::projects::RegistryLoad::Seed(reg) => reg,
            },
            Err(_) => seed,
        };
        let proj = studio_core::projects::resolve(&registry, project_id, topic);
        let proj_ref = proj.as_ref();
        let path = studio_core::projects::prompt_path(
            &crate::read::DiskFacts,
            &self.settings,
            Some(proj_ref),
            name,
        );
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let brand_text = if brand {
            studio_core::projects::brand_file(&crate::read::DiskFacts, Some(proj_ref), clean)
                .map_or_else(
                    || "No brand rules for this task.".to_owned(),
                    |brand_path| {
                        std::fs::read_to_string(brand_path)
                            .unwrap_or_else(|_| "No brand rules for this task.".to_owned())
                    },
                )
        } else {
            "No brand rules for this task.".to_owned()
        };
        Ok(text.replace("{{BRAND}}", &brand_text))
    }
}

/// Патч графа одного варианта (C# `GenerateCore` loop, Program.cs:758–775):
/// промпт, `seed`/`noise_seed`, размер по аспекту, `recipe.set`, входная картинка,
/// `filename_prefix`.
fn patch_variant(
    wf_text: &str,
    job: &BuiltJob,
    prompt: &str,
    seed: i64,
    input_name: Option<&str>,
    job_name: &str,
) -> Result<studio_core::workflow_patch::Workflow, String> {
    let recipe = &job.recipe;
    let mut wf = studio_core::workflow_patch::parse_workflow(wf_text).map_err(|e| e.to_string())?;
    // SeedVR2: граф без текстовых нод — промпт не ставим (паритет C# Program.cs:777);
    // вход — видео через LoadVideo.file ниже.
    let is_seedvr2 = recipe.key == "seedvr2-upscale";
    if !is_seedvr2 {
        studio_core::workflow_patch::set_prompt(&mut wf, prompt).map_err(|e| e.to_string())?;
    }
    let seed_value = serde_json::json!(seed);
    studio_core::workflow_patch::set_everywhere(&mut wf, "noise_seed", &seed_value);
    studio_core::workflow_patch::set_everywhere(&mut wf, "seed", &seed_value);
    if recipe.options.iter().any(|o| o == "aspect") && recipe.kind == studio_core::Kind::Images {
        if let Some((_, w, h)) = studio_core::SIZES
            .iter()
            .find(|(key, _, _)| *key == job.aspect)
        {
            studio_core::workflow_patch::set_everywhere(&mut wf, "width", &serde_json::json!(w));
            studio_core::workflow_patch::set_everywhere(&mut wf, "height", &serde_json::json!(h));
            studio_core::workflow_patch::try_set_by_title(&mut wf, "Width.value", &w.to_string());
            studio_core::workflow_patch::try_set_by_title(&mut wf, "Height.value", &h.to_string());
        }
    }
    for (key, raw) in &recipe.set {
        let expanded = raw
            .replace("{aspect}", &job.aspect)
            .replace("{duration}", &job.duration.to_string());
        studio_core::workflow_patch::set_by_title(&mut wf, key, &expanded)
            .map_err(|e| e.to_string())?;
    }
    if let Some(input) = input_name {
        if is_seedvr2 {
            studio_core::workflow_patch::set_video_file(&mut wf, input)
                .map_err(|e| e.to_string())?;
        } else {
            studio_core::workflow_patch::set_image(&mut wf, input).map_err(|e| e.to_string())?;
        }
    } else if is_seedvr2 {
        return Err(
            "SeedVR2: нет входного видео (image) — задача не может выполниться".to_string(),
        );
    }
    studio_core::workflow_patch::set_everywhere(
        &mut wf,
        "filename_prefix",
        &serde_json::json!(format!("ais/{}", studio_core::telemetry::slug(job_name))),
    );
    Ok(wf)
}

/// Папка `output\<Kind>` по рецепту (C# Kind — строка папки; 3d — строчными).
const fn kind_folder(kind: studio_core::Kind) -> &'static str {
    match kind {
        studio_core::Kind::Images => "Images",
        studio_core::Kind::Videos => "Videos",
        studio_core::Kind::Audio => "Audio",
        studio_core::Kind::ThreeD => "3d",
        studio_core::Kind::Text => "Text",
    }
}

/// Имя файла результата: хвост `ComfyUI` `_00001_` → `_v1` при count>1,
/// иначе убирается (Program.cs `CopyToOutput` regex `_(\\d{5})_?$`).
fn variant_stem(stem_raw: &str, count: i32) -> String {
    let trimmed = stem_raw.strip_suffix('_').unwrap_or(stem_raw);
    let Some(pos) = trimmed.rfind('_') else {
        return stem_raw.to_owned();
    };
    let digits = &trimmed[pos + 1..];
    if digits.len() == 5 && digits.chars().all(|c| c.is_ascii_digit()) {
        if count > 1 {
            let num: i32 = digits.parse().unwrap_or(0);
            format!("{}_v{num}", &trimmed[..pos])
        } else {
            trimmed[..pos].to_owned()
        }
    } else {
        stem_raw.to_owned()
    }
}

/// Строки озвучки из текста (C# `SplitLines`, Program.cs:1295).
#[must_use]
pub fn split_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// Запуск команды TTS с чтением stdout построчно и дедлайном:
/// возвращает (пути .wav из строк, хвост stderr). Kill по дедлайну — как C#
/// `ct.Register(Kill)` без токена отмены в этом срезе (дедлайн конфига).
fn run_and_collect_wav(
    args: &[std::ffi::OsString],
    timeout_s: u64,
    progress: &(dyn Fn(i64, &str, f64) + Sync),
) -> Result<(Vec<PathBuf>, String), String> {
    let mut command = Command::new(&args[0]);
    command
        .args(&args[1..])
        .env("PYTHONIOENCODING", "utf-8")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|e| format!("скрипт озвучки не запустился: {e}"))?;
    let stdout = child.stdout.take().expect("stdout захвачен");
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            match line {
                Ok(text) => {
                    if tx.send(text).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(timeout_s.max(1));
    let mut files = Vec::new();
    // C# Tts.cs:67: onProgress("загрузка модели голоса", 0) перед чтением stdout.
    progress(3, "загрузка модели голоса", 0.0);
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                // Все три строки контракта (Tts.cs:71–75), независимо: Wav — в результат,
                // PROGRESS/PREP — в progress-вызывающего (раньше молча глотались).
                match studio_media::tts::parse_line(&line) {
                    Some(studio_media::tts::TtsLine::Wav(path)) => files.push(path),
                    Some(studio_media::tts::TtsLine::Progress { done, total }) => {
                        let (msg, pct) = studio_media::tts::progress_report(done, total);
                        progress(3, &msg, pct);
                    }
                    Some(studio_media::tts::TtsLine::Prep(path)) => {
                        // C# ShowPrep (Tts.cs:96–107): prep.json читается; разобрался —
                        // onProgress("текст готов, загрузка модели голоса", 0), битый —
                        // молча дальше, озвучка идёт. Live.Prompt-карточки здесь нет:
                        // только факт разбора в прогресс, тексты карточки не теряем молча —
                        // они в самом prep.json, путь которого дал скрипт.
                        if let Ok(text) = std::fs::read_to_string(&path) {
                            if studio_media::tts::parse_prep_json(&text).is_some() {
                                let (msg, pct) = studio_media::tts::prep_done_report();
                                progress(3, &msg, pct);
                            }
                        }
                    }
                    None => {}
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if std::time::Instant::now() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return Err(format!(
                        "озвучка не уложилась в {timeout_s} с — скрипт остановлен"
                    ));
                }
                if matches!(child.try_wait(), Ok(Some(_))) {
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let _ = reader.join();
    let stderr_tail: String = String::from_utf8_lossy(&output.stderr)
        .lines()
        .last()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect();
    // Код выхода TTS-скрипта обязателен: ненулевой = падение скрипта, даже
    // если часть .wav строк уже пришла (аудит 13.12.2026: частичная озвучка
    // при падении считалась успехом).
    if !output.status.success() {
        return Err(if stderr_tail.is_empty() {
            format!("скрипт озвучки завершился с ошибкой: {}", output.status)
        } else {
            format!(
                "скрипт озвучки завершился с ошибкой: {} ({stderr_tail})",
                output.status
            )
        });
    }
    Ok((files, stderr_tail))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_job(engine: Engine) -> BuiltJob {
        BuiltJob {
            recipe: studio_core::Recipe {
                engine,
                workflow: Some("workflows/wf.json".to_owned()),
                ..studio_core::Recipe::default()
            },
            topic: "тест".to_owned(),
            aspect: "16:9".to_owned(),
            count: 1,
            duration: 5,
            takes: 1,
            detail: String::new(),
            size_cm: 0.0,
            raw_mesh: None,
            refine: false,
            brand: false,
            idea: "котик в тумане".to_owned(),
            image: None,
            seed: Some(42),
            voice_instruct: None,
            voice_args: Vec::new(),
            voice_name: None,
            stress: None,
            project_id: None,
            style: None,
            output_root: None,
            prompt_override: None,
            vary: 1,
            name: "gen".to_owned(),
            extra: String::new(),
            project: None,
            min_scenes: 0,
            max_scenes: 0,
        }
    }

    fn sink_on_dead_comfy() -> (MediaEngineSink, std::path::PathBuf) {
        // Уникальный каталог на вызов: параллельные тесты зовут хелпер одновременно,
        // общий по PID путь сносился соседним remove_dir_all (флейк verify 12.12).
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("studio-api-engine-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data").join("workflows")).expect("каталоги");
        std::fs::write(
            dir.join("data").join("workflows").join("wf.json"),
            r#"{"1":{"class_type":"CLIPTextEncode","inputs":{"prompt":"x"}}}"#,
        )
        .expect("граф");
        let ai_root = dir.to_string_lossy().replace('\\', "/");
        std::fs::write(
            dir.join("settings.json"),
            format!(
                "{{ \"AiRoot\": \"{ai_root}\", \"ComfyUrl\": \"http://127.0.0.1:9\", \"OllamaUrl\": \"http://127.0.0.1:9\" }}"
            ),
        )
        .expect("settings.json");
        let settings = Settings::load(&dir.join("settings.json"));
        let cfg = MediaConfig {
            comfy_retry_delay_ms: 0,
            ..MediaConfig::default()
        };
        (MediaEngineSink::with_config(settings, cfg), dir)
    }

    #[tokio::test]
    async fn sink_none_engine_returns_empty() {
        let (sink, _dir) = sink_on_dead_comfy();
        let out = sink
            .run(&test_job(Engine::None), "raw", &|_, _, _| {})
            .await
            .expect("none — пусто");
        assert!(out.files.is_empty(), "Engine::None: файлов нет");
    }

    #[tokio::test]
    async fn sink_mesh_refuses_honestly() {
        let (sink, _dir) = sink_on_dead_comfy();
        let err = sink
            .run(&test_job(Engine::Mesh), "raw", &|_, _, _| {})
            .await
            .expect_err("mesh не подключён");
        assert!(err.contains("не подключён"), "{err}");
    }

    #[tokio::test]
    async fn sink_comfy_unreachable_is_error_not_panic() {
        let (sink, _dir) = sink_on_dead_comfy();
        let err = sink
            .run(&test_job(Engine::Comfy), "raw", &|_, _, _| {})
            .await
            .expect_err("недостижимый ComfyUI — ошибка операции, не паника");
        assert!(!err.is_empty(), "текст ошибки не пуст");
    }

    #[test]
    fn split_lines_trims_and_drops_empty() {
        assert_eq!(
            split_lines("  раз\n\nдва \n   \nтри"),
            vec!["раз".to_owned(), "два".to_owned(), "три".to_owned()]
        );
        assert!(
            split_lines("   \n\n").is_empty(),
            "одни пробелы: список пуст"
        );
    }

    #[test]
    fn variant_stem_comfy_suffix() {
        assert_eq!(variant_stem("кот_00001_", 1), "кот");
        assert_eq!(variant_stem("кот_00007_", 3), "кот_v7");
        assert_eq!(variant_stem("кот_00001", 2), "кот_v1");
        assert_eq!(variant_stem("обычное_имя", 2), "обычное_имя");
        assert_eq!(variant_stem("кот_123", 2), "кот_123");
    }

    #[test]
    fn kind_folders() {
        assert_eq!(kind_folder(studio_core::Kind::ThreeD), "3d");
        assert_eq!(kind_folder(studio_core::Kind::Images), "Images");
    }
}
