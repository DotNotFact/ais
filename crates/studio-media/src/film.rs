//! Remotion adapter for the ad recipe. The worker owns the lifetime of the renderer.
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use studio_proc::{ProcConfig, ProcKeys, ProcessManager, SpawnSpec};

use studio_core::BuiltJob;
use tokio::{fs, time::sleep};

fn renderer() -> Result<PathBuf, String> {
    let dir = std::env::var_os("AIS_REMOTION_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            let root = exe
                .ancestors()
                .find(|p| p.file_name().is_some_and(|n| n == "target"))?
                .parent()?;
            Some(root.join("examples/motion-ru"))
        })
        .ok_or("Укажите AIS_REMOTION_DIR для установленного движка")?;
    if !dir.is_absolute()
        || !dir.join("film.mjs").is_file()
        || !dir.join("node_modules/remotion/package.json").is_file()
    {
        return Err(
            "Не установлен Remotion. Проверьте AIS_REMOTION_DIR и npm ci в motion-ru".into(),
        );
    }
    Ok(dir)
}

async fn destination(root: &Path, topic: &str) -> Result<PathBuf, String> {
    if !root.is_absolute()
        || topic.is_empty()
        || topic.contains(':')
        || topic
            .split(['/', '\\'])
            .any(|s| s.is_empty() || s.ends_with(['.', ' ']) || s.starts_with('.'))
    {
        return Err("Недопустимый путь ролика".into());
    }
    fs::create_dir_all(root).await.map_err(|e| e.to_string())?;
    let base = fs::canonicalize(root).await.map_err(|e| e.to_string())?;
    let mut path = root.to_path_buf();
    for part in Path::new("Videos")
        .components()
        .chain(Path::new(topic).components())
    {
        let Component::Normal(name) = part else {
            return Err("Недопустимая тема".into());
        };
        path.push(name);
        if let Err(e) = fs::create_dir(&path).await {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e.to_string());
            }
        }
        let real = fs::canonicalize(&path).await.map_err(|e| e.to_string())?;
        if !real.starts_with(&base) || !real.is_dir() {
            return Err("Папка вне output".into());
        }
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    path.push(format!("film-{stamp}"));
    fs::create_dir(&path).await.map_err(|e| e.to_string())?;
    Ok(path)
}

fn final_source(brief: &str) -> Result<Option<&str>, String> {
    let text = brief.trim();
    if !text.starts_with("+final") {
        return Ok(None);
    }
    let id = text.strip_prefix("+final ").unwrap_or_default();
    if id
        .strip_prefix("film-")
        .is_some_and(|s| !s.is_empty() && s.len() <= 39 && s.bytes().all(|v| v.is_ascii_digit()))
    {
        return Ok(Some(id));
    }
    Err("Для выпуска укажите +final film-<номер проверенной пробы>".into())
}

/// Runs a local preview or promotes the reviewed master of the same topic.
/// The request is passed through a file in a new run directory, never the command line.
///
/// # Errors
/// Returns a diagnostic for invalid input, missing tools, timeout or failed verification.
pub async fn render(
    settings: &studio_core::Settings,
    root: &Path,
    job: &BuiltJob,
    progress: &(dyn Fn(i64, &str, f64) + Sync),
) -> Result<PathBuf, String> {
    if job.aspect != "16:9" || job.recipe.key != "ad" {
        return Err("Ожидается рекламный ролик 16:9".into());
    }
    let source = final_source(&job.idea)?;
    let runtime = renderer()?;
    let dir = destination(root, &job.topic).await?;
    progress(1, "Бриф и сайт", 0.);
    let request = dir.join("request.json");
    let local_audio = job.idea.trim().lines().next() == Some("+ais-local");
    let payload = serde_json::json!({
        "topic":job.topic,"brief":job.idea,"finalSource":source,
        "voice":job.extra.lines().any(|v|v=="+voice"),
        "song":job.extra.lines().any(|v|v=="+song")
    });
    fs::write(&request, payload.to_string())
        .await
        .map_err(|e| e.to_string())?;
    // Each run owns one Windows Job Object. Drop on cancellation also reaps Chromium and FFmpeg.
    let cfg = ProcConfig::from_settings(settings, &ProcKeys::default());
    let mut manager = ProcessManager::new(&cfg).map_err(|e| e.to_string())?;
    let spec = SpawnSpec::new("node.exe")
        .cwd(runtime.clone())
        .arg("film.mjs")
        .arg(dir.to_string_lossy().to_string());
    let spec = if local_audio {
        spec.arg(settings.ai_root.clone())
    } else {
        spec
    };
    let child = manager.spawn(&spec).map_err(|e| format!("Node.js: {e}"))?;
    let start = tokio::time::Instant::now();
    loop {
        if let Some(status) = child.exit_code() {
            let (output, proof) = if source.is_some() {
                ("final.mp4", "release.json")
            } else {
                ("preview.mp4", "measurements.log")
            };
            let file = dir.join(output);
            if status == 0 && file.is_file() && dir.join(proof).is_file() {
                return Ok(file);
            }
            let reason = fs::read_to_string(dir.join("error.log"))
                .await
                .unwrap_or_else(|_| format!("код {status}"));
            return Err(format!(
                "Remotion: {}",
                reason.chars().take(180).collect::<String>()
            ));
        }
        if start.elapsed() > Duration::from_secs(if local_audio { 7200 } else { 1200 }) {
            return Err("Remotion: превышено время задачи".into());
        }
        if let Ok(value) = fs::read_to_string(dir.join("progress")).await {
            if let Ok(p) = value.parse::<u8>() {
                let stage = match p {
                    4 if local_audio => "Диктор и вокал · локальная генерация",
                    0..=5 => "Разбор брифа",
                    6..=9 => "Раскадровка",
                    10..=93 => "Remotion · кадры",
                    _ => "Сведение и проверка",
                };
                let stage = if source.is_some() {
                    "Проверка допуска к выпуску"
                } else {
                    stage
                };
                progress(if p < 10 { 2 } else { 3 }, stage, f64::from(p.min(100)));
            }
        }
        sleep(Duration::from_millis(350)).await;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn release_accepts_only_one_local_preview_id() {
        assert_eq!(super::final_source("+final film-123"), Ok(Some("film-123")));
        assert_eq!(super::final_source("+ais"), Ok(None));
        for bad in [
            "+final",
            "+final film-../x",
            "+final film-1\n+ais",
            "+final film-",
        ] {
            assert!(super::final_source(bad).is_err());
        }
    }
    #[tokio::test]
    async fn refuses_external_topic() {
        let path = std::env::temp_dir();
        for bad in ["../bad", "a/../b", "C:\\temp", "a/.. ", ".hidden"] {
            assert!(super::destination(&path, bad).await.is_err());
        }
    }
}
