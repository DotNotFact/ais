//! Переписчик Claude через Claude Code CLI владельца (C# `Claude.cs`):
//! подписка без API-ключа, `claude -p` без инструментов, модель/усилие —
//! из settings; готовность — `auth status` (кэш 5 минут).
//!
//! Это НЕ генерация движком: CLI переписывает текст (бриф/промпт) внутри
//! шага очереди — запуск из sink воркера под VRAM-шлюзом, не напрямую.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;

use studio_core::Settings;

/// Состояние готовности Claude (Claude.cs:14): проверка раз в 5 минут.
#[derive(Debug, Clone)]
struct ReadyState {
    at: Option<Instant>,
    ok: bool,
    why: String,
}

/// Клиент Claude Code CLI (`ClaudeCli`, Claude.cs:12).
pub struct ClaudeCli {
    settings: Settings,
    state: Mutex<ReadyState>,
}

impl ClaudeCli {
    /// Клиент по настройкам студии (модель/усилие/exe — из конфига).
    #[must_use]
    pub const fn new(settings: Settings) -> Self {
        Self {
            settings,
            state: Mutex::new(ReadyState {
                at: None,
                ok: false,
                why: String::new(),
            }),
        }
    }

    /// Исполняемый файл CLI: настройка → встроенный Claude-Data (самая новая
    /// версия) → PATH (Claude.cs:16–35).
    #[must_use]
    pub fn exe(&self) -> Option<PathBuf> {
        let path_dirs: Option<Vec<PathBuf>> =
            std::env::var_os("PATH").map(|path_env| std::env::split_paths(&path_env).collect());
        pick_exe(
            &self.settings.claude_exe,
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .as_deref(),
            path_dirs.as_deref(),
        )
    }

    /// Готов ли Claude: CLI найден и вход выполнен (`auth status`, Claude.cs:39–53).
    /// Кэш 5 минут; результат — (ok, причина текстом C#).
    pub async fn ready(&self) -> (bool, String) {
        {
            let state = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(at) = state.at {
                if at.elapsed() < Duration::from_secs(300) {
                    return (state.ok, state.why.clone());
                }
            }
        }
        let result = self.ready_uncached().await;
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.at = Some(Instant::now());
        state.ok = result.0;
        state.why.clone_from(&result.1);
        result
    }

    async fn ready_uncached(&self) -> (bool, String) {
        let Some(exe) = self.exe() else {
            return (false, "Claude Code не найден".to_owned());
        };
        match run_claude(
            &exe,
            &["auth".to_owned(), "status".to_owned()],
            None,
            &CancellationToken::new(),
            Duration::from_secs(20),
        )
        .await
        {
            Ok((_, outp, _)) => {
                let logged_in = serde_json::from_str::<serde_json::Value>(outp.trim())
                    .ok()
                    .and_then(|v| v.get("loggedIn").and_then(serde_json::Value::as_bool))
                    .unwrap_or(false);
                (
                    logged_in,
                    if logged_in {
                        String::new()
                    } else {
                        "Claude Code не залогинен — один раз: claude → /login".to_owned()
                    },
                )
            }
            Err(err) => (false, format!("Claude Code не отвечает: {err}")),
        }
    }

    /// Сбросить кэш готовности (Claude.cs:55 `Forget` — после ошибки ответа).
    pub fn forget(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.at = None;
        state.ok = false;
        state.why.clear();
    }

    /// Один ответ модели (Claude.cs:58–83): system — файлом в пустой временной
    /// папке (без чужих CLAUDE.md), json — снять обёртку из трёх обратных кавычек.
    ///
    /// # Errors
    /// Тексты C#: «Claude Code не найден» / «Claude: пустой ответ …» /
    /// «Claude: {result|err}» / «Claude не ответил вовремя».
    pub async fn chat(
        &self,
        system: &str,
        user: &str,
        json: bool,
        cancel: &CancellationToken,
    ) -> Result<String, String> {
        let exe = self
            .exe()
            .ok_or_else(|| "Claude Code не найден".to_owned())?;
        let work = std::env::temp_dir().join("aistudio-claude");
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let sys_file = work.join(format!("system_{nanos:x}.md"));
        let system_text = if json {
            format!(
                "{system}\n\nОтвет — строго один JSON-документ: массив или объект, каким он задан в задании выше; без пояснений и без ```."
            )
        } else {
            system.to_owned()
        };
        let write_result = tokio::fs::write(&sys_file, system_text).await;
        if let Err(err) = write_result {
            return Err(err.to_string());
        }
        let args = build_chat_args(
            &self.settings.claude_model,
            &self.settings.claude_effort,
            &sys_file,
        );
        let result = run_claude(&exe, &args, Some(user), cancel, Duration::from_secs(900)).await;
        let _ = std::fs::remove_file(&sys_file);
        let (_, outp, err) = result?;
        match extract_result(&outp, &err, json) {
            Ok(text) => Ok(text),
            Err(message) => {
                self.forget();
                Err(message)
            }
        }
    }
}

/// Подбор исполняемого файла CLI (Claude.cs:16–35) — чистая часть от env.
///
/// Порядок: настройка (если существует) → самая новая в `Claude-Data\claude_*\claude-code\**\claude.exe`
/// → PATH (`claude.exe`, затем `claude.cmd`).
#[must_use]
pub fn pick_exe(
    settings_exe: &str,
    local_app_data: Option<&Path>,
    path_dirs: Option<&[PathBuf]>,
) -> Option<PathBuf> {
    if !settings_exe.trim().is_empty() {
        let candidate = PathBuf::from(settings_exe);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    if let Some(local) = local_app_data {
        let data = local.join("Claude-Data");
        if data.is_dir() {
            let mut found: Vec<PathBuf> = Vec::new();
            if let Ok(versions) = std::fs::read_dir(&data) {
                for version in versions.flatten() {
                    // claude_* — папки версий; вложенность claude-code\...\claude.exe.
                    collect_exe(&version.path(), &mut found);
                }
            }
            found.sort_by_key(|p| {
                std::fs::metadata(p)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
            });
            if let Some(newest) = found.into_iter().next_back() {
                return Some(newest);
            }
        }
    }
    if let Some(dirs) = path_dirs {
        for dir in dirs {
            for name in ["claude.exe", "claude.cmd"] {
                let candidate = dir.join(name);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn collect_exe(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("claude.exe"))
        {
            out.push(path);
        } else if path.is_dir() {
            collect_exe(&path, out);
        }
    }
}

/// Аргументы `claude -p` (Claude.cs:68–70) — дословно, вход — stdin.
#[must_use]
pub fn build_chat_args(model: &str, effort: &str, system_file: &Path) -> Vec<String> {
    vec![
        "-p".to_owned(),
        "--model".to_owned(),
        model.to_owned(),
        "--effort".to_owned(),
        effort.to_owned(),
        "--tools".to_owned(),
        String::new(),
        "--system-prompt-file".to_owned(),
        system_file.to_string_lossy().into_owned(),
        "--output-format".to_owned(),
        "json".to_owned(),
        "--no-session-persistence".to_owned(),
    ]
}

/// Разбор ответа `claude -p --output-format json` (Claude.cs:71–80):
/// `is_error` или пустой текст — ошибка; json — снять обёртку из трёх кавычек.
///
/// # Errors
/// «Claude: пустой ответ …» при не-JSON `stdout`; «Claude: …» при `is_error`/пустоте.
pub fn extract_result(stdout: &str, stderr: &str, json: bool) -> Result<String, String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(stdout.trim()) else {
        return Err(format!("Claude: пустой ответ {}", stderr.trim()));
    };
    let text = value
        .get("result")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let is_error = value.get("is_error").and_then(serde_json::Value::as_bool) == Some(true);
    if is_error || text.is_empty() {
        return Err(format!(
            "Claude: {}",
            if text.is_empty() {
                stderr.trim().to_owned()
            } else {
                text
            }
        ));
    }
    let mut text = text.trim().to_owned();
    if json && text.starts_with("```") {
        text = text.trim_matches('`').trim().to_owned();
        if let Some(rest) = text.strip_prefix("json") {
            text = rest.trim().to_owned();
        }
        text = text.trim().to_owned();
    }
    Ok(text)
}

/// Запуск CLI с таймаутом и отменой (Claude.cs:85–107): kill дерева при
/// отмене/таймауте — через `kill_on_drop` tokio-процесса и явный kill.
async fn run_claude(
    exe: &Path,
    args: &[String],
    stdin_text: Option<&str>,
    cancel: &CancellationToken,
    timeout: Duration,
) -> Result<(i32, String, String), String> {
    use tokio::io::AsyncWriteExt as _;
    let work = std::env::temp_dir().join("aistudio-claude");
    let _ = std::fs::create_dir_all(&work);
    let mut command = tokio::process::Command::new(exe);
    command
        .args(args)
        .current_dir(&work)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    if let Some(text) = stdin_text {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes()).await;
        }
    }
    // Читатели — отдельными задачами (иначе большой вывод заблокирует пайп).
    let mut stdout_handle = child.stdout.take().expect("stdout захвачен");
    let mut stderr_handle = child.stderr.take().expect("stderr захвачен");
    let out_task = tokio::spawn(async move {
        use tokio::io::AsyncReadExt as _;
        let mut buf = Vec::new();
        let _ = stdout_handle.read_to_end(&mut buf).await;
        buf
    });
    let err_task = tokio::spawn(async move {
        use tokio::io::AsyncReadExt as _;
        let mut buf = Vec::new();
        let _ = stderr_handle.read_to_end(&mut buf).await;
        buf
    });
    let waited = tokio::select! {
        status = child.wait() => status.map_err(|e| e.to_string()),
        () = tokio::time::sleep(timeout) => {
            let _ = child.kill().await;
            return Err("Claude не ответил вовремя".to_owned());
        }
        () = cancel.cancelled() => {
            let _ = child.kill().await;
            return Err("Claude не ответил вовремя".to_owned());
        }
    };
    let status = waited?;
    let out_buf = out_task.await.unwrap_or_default();
    let err_buf = err_task.await.unwrap_or_default();
    Ok((
        status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out_buf).into_owned(),
        String::from_utf8_lossy(&err_buf).into_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_args_match_csharp() {
        let args = build_chat_args("claude-fable-5", "max", Path::new("C:\\tmp\\system.md"));
        assert_eq!(
            args,
            vec![
                "-p",
                "--model",
                "claude-fable-5",
                "--effort",
                "max",
                "--tools",
                "",
                "--system-prompt-file",
                "C:\\tmp\\system.md",
                "--output-format",
                "json",
                "--no-session-persistence"
            ]
        );
    }

    #[test]
    fn extract_result_variants() {
        let ok =
            extract_result(r#"{"result":" привет ","is_error":false}"#, "", false).expect("текст");
        assert_eq!(ok, "привет");
        let fenced = extract_result(r#"{"result":"```json\n[1,2]\n```"}"#, "", true).expect("json");
        assert_eq!(fenced, "[1,2]");
        let err = extract_result(
            r#"{"result":"сбой модели","is_error":true}"#,
            "stderr",
            false,
        )
        .expect_err("is_error — ошибка");
        assert_eq!(err, "Claude: сбой модели");
        let empty = extract_result(r#"{"result":""}"#, "boom", false).expect_err("пусто");
        assert_eq!(empty, "Claude: boom");
        let broken = extract_result("не json", "oh", false).expect_err("битый stdout");
        assert!(broken.contains("пустой ответ"), "{broken}");
    }

    #[test]
    fn pick_exe_order_settings_then_path() {
        let dir = std::env::temp_dir().join(format!("studio-media-claude-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).expect("каталог");
        let settings_exe = dir.join("mine").join("claude.exe");
        std::fs::create_dir_all(settings_exe.parent().expect("родитель")).expect("каталог");
        std::fs::write(&settings_exe, b"x").expect("exe");
        std::fs::write(dir.join("bin").join("claude.exe"), b"x").expect("exe в path");
        assert_eq!(
            pick_exe(
                &settings_exe.to_string_lossy(),
                None,
                Some(&[dir.join("bin")])
            ),
            Some(settings_exe.clone())
        );
        assert_eq!(
            pick_exe("нет-такого.exe", None, Some(&[dir.join("bin")])),
            Some(dir.join("bin").join("claude.exe"))
        );
        assert_eq!(pick_exe("", None, None), None);
    }
}
