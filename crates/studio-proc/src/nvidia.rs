//! Видеопамять и GPU через `nvidia-smi` (Procs.cs:74–104; parity-map:115).
//!
//! `nvidia-smi` — вызов ВНЕШНЕГО ИНСТРУМЕНТА (не запуск движка — AGENTS.md). На
//! Windows WDDM видеопамять по процессам может не отдаваться — тогда 0 (паритет
//! Procs.cs:73). `wmic` не используется (KB5067470).
//!
//! - [`vram_by_pid`] — `--query-compute-apps=pid,used_memory` (Procs.cs:79):
//!   МБ видеопамяти по PID;
//! - [`gpu_summary`] — `--query-gpu=memory.used,memory.total,utilization.gpu`
//!   (Procs.cs:93–104): сводка GPU; при любой ошибке — нули + `available=false`
//!   (паритет C# `catch { return (0,0,0) }` + честный флаг вместо молчаливых нулей);
//! - [`parse_smi_csv`] — разбор вывода (чистая функция; Procs.cs:84–85:
//!   `Split(',')`, `int.TryParse`, пропуск битых строк).

use std::time::Duration;

use crate::config::ProcConfig;
use crate::error::ProcError;
use crate::tools::run_tool;

/// Сводка GPU: занято/всего МБ + утилизация, % (Procs.cs `Gpu()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GpuSnapshot {
    /// Занято видеопамяти, МБ.
    pub used_mb: u64,
    /// Всего видеопамяти, МБ.
    pub total_mb: u64,
    /// Утилизация GPU, %.
    pub util_pct: u64,
    /// Данные получены (иначе — `nvidia-smi` нет/ошибка/таймаут; числа — нули).
    pub available: bool,
}

/// Видеопамять по PID, МБ (`--query-compute-apps=pid,used_memory`).
///
/// Пустой список — на машине без GPU-процессов (нормально). Ошибка запуска/таймаут —
/// [`ProcError`] (вызывающий может трактовать как «нет данных» — паритет Procs.cs
/// `catch { }` → пустая карта).
///
/// # Errors
///
/// [`ProcError::ToolStart`] / [`ProcError::ToolTimeout`] / [`ProcError::ToolFailed`] —
/// `nvidia-smi` не отдал данные.
pub fn vram_by_pid(cfg: &ProcConfig) -> Result<Vec<(u32, u64)>, ProcError> {
    let timeout = Duration::from_secs(cfg.nvidia_timeout_sec);
    let out = run_tool(
        &cfg.nvidia_smi_exe,
        &[
            "--query-compute-apps=pid,used_memory",
            "--format=csv,noheader,nounits",
        ],
        timeout,
    )?;
    if out.code != 0 {
        return Err(ProcError::ToolFailed {
            exe: cfg.nvidia_smi_exe.clone(),
            code: out.code,
            stderr: out.stderr.trim().to_string(),
        });
    }
    Ok(parse_smi_csv(&out.stdout))
}

/// Сводка GPU (Procs.cs:93–104): при любой ошибке — нули + `available=false`.
#[must_use]
pub fn gpu_summary(cfg: &ProcConfig) -> GpuSnapshot {
    let timeout = Duration::from_secs(cfg.nvidia_timeout_sec);
    let Ok(out) = run_tool(
        &cfg.nvidia_smi_exe,
        &[
            "--query-gpu=memory.used,memory.total,utilization.gpu",
            "--format=csv,noheader,nounits",
        ],
        timeout,
    ) else {
        return GpuSnapshot::default();
    };
    if out.code != 0 {
        return GpuSnapshot::default();
    }
    // Procs.cs:100–101: первая строка, три числа через запятую.
    let line = out.stdout.lines().next().unwrap_or_default();
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return GpuSnapshot::default();
    }
    let (Ok(used), Ok(total), Ok(util)) = (parts[0].parse(), parts[1].parse(), parts[2].parse())
    else {
        return GpuSnapshot::default();
    };
    GpuSnapshot {
        used_mb: used,
        total_mb: total,
        util_pct: util,
        available: true,
    }
}

/// Разбор вывода `--query-compute-apps=pid,used_memory --format=csv,noheader,nounits`
/// (Procs.cs:84–85: `Split(',')`, `int.TryParse`, `long.TryParse`, битые строки — пропуск).
///
/// Пример строки: `1234, 5678` (PID, МБ).
#[must_use]
pub fn parse_smi_csv(text: &str) -> Vec<(u32, u64)> {
    let mut result = Vec::new();
    for line in text.split('\n') {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split(',').map(str::trim).collect();
        if parts.len() != 2 {
            continue;
        }
        let (Ok(pid), Ok(mb)) = (parts[0].parse::<u32>(), parts[1].parse::<u64>()) else {
            continue;
        };
        result.push((pid, mb));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smi_csv_parses_compute_apps_shape() {
        // Реальный формат nvidia-smi (nounits): «PID, МБ» по строке на процесс.
        let text = "1234, 5678\n4321, 100\n";
        assert_eq!(parse_smi_csv(text), vec![(1234, 5678), (4321, 100)]);
    }

    #[test]
    fn smi_csv_skips_broken_lines_like_csharp() {
        // Procs.cs:85 — int.TryParse не прошёл → строка пропускается (без падения).
        let text = "abc, 1\n5678\n1234, 5678\n9999, не-число\n";
        assert_eq!(parse_smi_csv(text), vec![(1234, 5678)]);
    }

    #[test]
    fn smi_csv_empty_when_no_gpu_processes() {
        // Нет GPU-процессов → nvidia-smi печатает пустоту → пустой список (не ошибка).
        assert_eq!(parse_smi_csv(""), Vec::<(u32, u64)>::new());
        assert_eq!(parse_smi_csv("\n\n"), Vec::<(u32, u64)>::new());
    }

    #[test]
    fn gpu_snapshot_is_honest_without_nvidia() {
        // На машине без nvidia-smi (или без GPU) — available=false, числа — нули.
        // Если nvidia-smi ЕСТЬ — числа правдоподобны (used ≤ total). Тест не краснеет
        // ни на том, ни на другом пути, но ЛОЖЬ «available=true при нулях» невозможен.
        // Временный каталог — конфиг не должен создаваться в CWD репозитория.
        let dir = std::env::temp_dir().join(format!("studio-proc-nvidia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("временный каталог");
        let cfg = ProcConfig::load(&dir.join("settings.json"));
        let snap = gpu_summary(&cfg);
        if snap.available {
            assert!(
                snap.used_mb <= snap.total_mb,
                "занятой больше тотала: {snap:?}"
            );
        } else {
            assert_eq!(snap, GpuSnapshot::default());
        }
    }
}
