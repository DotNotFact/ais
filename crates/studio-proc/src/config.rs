//! Конфиг studio-proc: ВСЕ числа (порты, таймауты, пороги лимитов Job Object,
//! таймауты watchdog) — только из `settings.json` (AGENTS.md:30; parity-map:155).
//!
//! Образец — [`studio_core::Settings`]: тот же файл `settings.json`, тот же формат
//! (json5: комментарии + trailing commas), дефолты в коде, переопределение ключами.
//! Базовые числа студии (`AiRoot`, `ComfyUrl`, `OllamaUrl`, `DaemonPort`) берутся из
//! [`studio_core::Settings`] — единый источник, без дублирования. Proc-специфичные
//! ключи (`StudioPort`, `Watchdog*`, `Job*Limit*`, `*TimeoutSec`, `*Exe`) — здесь,
//! `PascalCase`, как в реальном `settings.json`.
//!
//! [`ProcConfig::load`] не падает (паритет C# и образца 3.4): нет файла → дефолты;
//! битый Proc*-раздел → дефолты + [`ProcConfig::load_warning`].

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::job::JobLimits;

/// Proc*-ключи `settings.json` (`PascalCase`; отсутствующие → дефолты ниже).
///
/// Дефолты: числа, зафиксированные в C#-эталоне или в скилле `windows-proc`
/// (источники — в комментариях к полям); все переопределяются конфигом.
/// Публичны: фаза 7 (демон/cli) может собрать конфиг из [`studio_core::Settings`]
/// + этих ключей без чтения файла ([`ProcConfig::from_settings`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ProcKeys {
    /// Порт «Диспетчера задач» C# — `http://localhost:8190/` (Dashboard.cs:66; в C# НЕ в
    /// Settings, parity-map:155). Детект порта 8190 — parity-map:143.
    pub studio_port: u16,
    /// Лимит памяти процесса в Job Object, МБ (0 — без лимита). Лимиты ресурсов —
    /// из конфига (задача studio-proc); дефолт — без лимита, чтобы не резать движки.
    pub job_process_memory_limit_mb: u64,
    /// Лимит памяти всего Job Object, МБ (0 — без лимита).
    pub job_memory_limit_mb: u64,
    /// Лимит числа процессов в Job Object (0 — без лимита).
    pub job_active_process_limit: u32,
    /// Прогресс молчит дольше (с) — watchdog останавливает процесс + отчёт.
    /// Дефолт 120 — parity-map:145 (Health.cs:119: «Прогресс bad при тишине >120 с»).
    pub watchdog_stall_sec: u64,
    /// Максимальное время жизни процесса (с), 0 — выключено; защита от «зацикливания»
    /// (сценарий PLAN: «зацикливание → останов + отчёт»).
    pub watchdog_max_runtime_sec: u64,
    /// Ждать выхода процесса после kill до (с) — windows-proc SKILL: «ждать выхода до 3 с,
    /// потом ретраи проверки сирот/порта».
    pub watchdog_kill_wait_sec: u64,
    /// Гранулярность ожидания выхода (мс) — опрос `GetExitCodeProcess`.
    pub watchdog_poll_ms: u64,
    /// Файл отчёта watchdog (JSON Lines); пусто — отчёты только возвращаются из `poll`.
    pub watchdog_report_file: String,
    /// Таймаут внешних вызовы PowerShell (`Get-CimInstance`/`Get-NetTCPConnection`), с
    /// (windows-proc SKILL: «таймауты на все внешние вызовы»).
    pub ps_timeout_sec: u64,
    /// Исполняемый файл PowerShell (windows-proc SKILL: `Get-CimInstance`/`Get-NetTCPConnection`;
    /// `wmic` удалён из Win11 — KB5067470, не использовать).
    pub powershell_exe: String,
    /// Исполняемый файл `nvidia-smi` (видеопамять — вызов внешнего инструмента,
    /// Procs.cs:79; НЕ запуск движка).
    pub nvidia_smi_exe: String,
    /// Таймаут вызова `nvidia-smi`, с (Procs.cs:87: `WaitForExit(3000)`).
    pub nvidia_timeout_sec: u64,
    /// Ждать завершения дерева после `taskkill /F /T`, с (Procs.cs:108: `WaitForExit(5000)`;
    /// `taskkill` асинхронный — windows-proc SKILL).
    pub kill_tree_wait_sec: u64,
    /// Таймаут самого вызова `taskkill.exe`, с — внутренний backstop запуска kill
    /// (был хардкод 30 с в `sys::kill_tree`; TODO 132 — числа только из конфига).
    pub kill_tree_run_timeout_sec: u64,
    /// Ждать выхода процесса при останове по PID-файлу до (с), потом ретрай проверки
    /// (windows-proc SKILL: «ждать выхода до 3 с»).
    pub pid_verify_wait_sec: u64,
}

impl Default for ProcKeys {
    fn default() -> Self {
        Self {
            studio_port: 8190,
            job_process_memory_limit_mb: 0,
            job_memory_limit_mb: 0,
            job_active_process_limit: 0,
            watchdog_stall_sec: 120,
            watchdog_max_runtime_sec: 0,
            watchdog_kill_wait_sec: 3,
            watchdog_poll_ms: 100,
            watchdog_report_file: String::new(),
            ps_timeout_sec: 30,
            powershell_exe: "powershell.exe".to_string(),
            nvidia_smi_exe: "nvidia-smi".to_string(),
            nvidia_timeout_sec: 3,
            kill_tree_wait_sec: 5,
            kill_tree_run_timeout_sec: 30,
            pid_verify_wait_sec: 3,
        }
    }
}

/// Числа и пути studio-proc: базовые — из [`studio_core::Settings`], Proc*-ключи —
/// из того же `settings.json` (единый источник чисел, AGENTS.md:30).
#[derive(Debug, Clone)]
pub struct ProcConfig {
    /// Корень студии (`AiRoot`, Settings.cs:9) — для классификации роли «Python»
    /// (Procs.cs:60: `exe.StartsWith(s.AiRoot)`).
    pub ai_root: String,
    /// Порт `ComfyUI` из `ComfyUrl` (Settings.cs:10; дефолт-URL содержит :8188).
    /// `None` — URL без порта: детект этого порта пропускается (без угадывания чисел).
    pub comfy_port: Option<u16>,
    /// Порт Ollama из `OllamaUrl` (Settings.cs:11; дефолт-URL содержит :11434).
    pub ollama_port: Option<u16>,
    /// Порт «Диспетчера задач» C# (ключ `StudioPort`, дефолт 8190 — Dashboard.cs:66).
    pub studio_port: u16,
    /// Порт демона (`DaemonPort`, Settings.cs-расширение 3.4; дефолт 8191). Нужен фазе 7
    /// (START.bat поллит `Get-NetTCPConnection` порта до готовности); здесь — для полноты.
    pub daemon_port: u16,
    /// Лимиты Job Object (MB; 0 — без лимита) — из конфига.
    pub job_limits: JobLimits,
    /// Тишина прогресса, с — порог остановки watchdog (parity-map:145).
    pub watchdog_stall_sec: u64,
    /// Максимальное время жизни, с (0 — выключено) — порог «зацикливания».
    pub watchdog_max_runtime_sec: u64,
    /// Ждать выхода после kill, с (windows-proc: «до 3 с»).
    pub watchdog_kill_wait_sec: u64,
    /// Гранулярность ожидания выхода, мс.
    pub watchdog_poll_ms: u64,
    /// Файл отчёта watchdog (JSON Lines); пусто — только возврат из `poll`.
    pub watchdog_report_file: String,
    /// Таймаут вызовов PowerShell, с.
    pub ps_timeout_sec: u64,
    /// Исполняемый файл PowerShell.
    pub powershell_exe: String,
    /// Исполняемый файл `nvidia-smi`.
    pub nvidia_smi_exe: String,
    /// Таймаут `nvidia-smi`, с (Procs.cs:87).
    pub nvidia_timeout_sec: u64,
    /// Ждать завершения дерева после `taskkill`, с (Procs.cs:108).
    pub kill_tree_wait_sec: u64,
    /// Таймаут самого вызова `taskkill.exe`, с (backstop; ключ `KillTreeRunTimeoutSec`)..
    pub kill_tree_run_timeout_sec: u64,
    /// Ждать выхода при останове по PID-файлу, с (windows-proc).
    pub pid_verify_wait_sec: u64,
    /// Почему Proc*-значения взяты по умолчанию, а не с диска (битый раздел).
    load_warning: Option<String>,
}

impl ProcConfig {
    /// Загрузить числа из `settings.json` (тот же файл, что и [`studio_core::Settings`]).
    ///
    /// Не падает (образец 3.4): нет файла → дефолты [`studio_core::Settings`];
    /// Proc*-раздел не разбирается → Proc*-дефолты + [`ProcConfig::load_warning`].
    ///
    /// Порядок чтения важен: Proc*-ключи снимаются с диска ДО [`studio_core::Settings::load`]
    /// — тот дописывает файл на диск, отбрасывая неизвестные ему ключи (studio-core 3.4:
    /// «дописывание новых полей»). НАХОДКА для тимлида: из-за этого перезаписи Proc*-ключи
    /// ВСЕЖДАЮТСЯ с диска при первом же load — нужно решение studio-core (сохранять
    /// неизвестные поля при дописывании); в памяти конфиг при этом всегда верный.
    #[must_use]
    pub fn load(path: &Path) -> ProcConfig {
        let (keys, warning) = load_proc_keys(path);
        let settings = studio_core::Settings::load(path);
        let mut cfg = ProcConfig::from_settings(&settings, &keys);
        cfg.load_warning = warning;
        cfg
    }

    /// Собрать конфиг из [`studio_core::Settings`] + Proc*-ключей (тестируемая сборка:
    /// числа — только отсюда, не из литералов в коде вызывающей стороны).
    #[must_use]
    pub fn from_settings(settings: &studio_core::Settings, keys: &ProcKeys) -> ProcConfig {
        ProcConfig {
            ai_root: settings.ai_root.clone(),
            comfy_port: url_port(&settings.comfy_url),
            ollama_port: url_port(&settings.ollama_url),
            studio_port: keys.studio_port,
            daemon_port: settings.daemon_port,
            job_limits: JobLimits {
                process_memory_limit_mb: keys.job_process_memory_limit_mb,
                job_memory_limit_mb: keys.job_memory_limit_mb,
                active_process_limit: keys.job_active_process_limit,
            },
            watchdog_stall_sec: keys.watchdog_stall_sec,
            watchdog_max_runtime_sec: keys.watchdog_max_runtime_sec,
            watchdog_kill_wait_sec: keys.watchdog_kill_wait_sec,
            watchdog_poll_ms: keys.watchdog_poll_ms,
            watchdog_report_file: keys.watchdog_report_file.clone(),
            ps_timeout_sec: keys.ps_timeout_sec,
            powershell_exe: keys.powershell_exe.clone(),
            nvidia_smi_exe: keys.nvidia_smi_exe.clone(),
            nvidia_timeout_sec: keys.nvidia_timeout_sec,
            kill_tree_wait_sec: keys.kill_tree_wait_sec,
            kill_tree_run_timeout_sec: keys.kill_tree_run_timeout_sec,
            pid_verify_wait_sec: keys.pid_verify_wait_sec,
            load_warning: None,
        }
    }

    /// Порты для детекта через `Get-NetTCPConnection` (parity-map:143: 8188/11434/8190):
    /// `ComfyUI` + Ollama — из URL настроек, порт студии — из ключа `StudioPort`.
    /// Дубликаты отбрасываются; `None`-порты (URL без порта) пропускаются.
    #[must_use]
    pub fn ports_to_detect(&self) -> Vec<u16> {
        let mut ports: Vec<u16> = Vec::with_capacity(3);
        for p in [self.comfy_port, self.ollama_port, Some(self.studio_port)]
            .into_iter()
            .flatten()
        {
            if !ports.contains(&p) {
                ports.push(p);
            }
        }
        ports
    }

    /// Интервал ожидания выхода процессов (`GetExitCodeProcess`-поллинг).
    #[must_use]
    pub fn poll_interval(&self) -> Duration {
        Duration::from_millis(self.watchdog_poll_ms.max(10))
    }

    /// Конфиг с заданным файлом отчёта watchdog (пустая строка — отчёты только
    /// возвращаются из `poll`). Поля рантайма (предупреждение загрузки) остаются
    /// приватными — изменение конфига только через эти методы.
    #[must_use]
    pub fn with_watchdog_report_file(mut self, path: impl Into<String>) -> Self {
        self.watchdog_report_file = path.into();
        self
    }

    /// Почему Proc*-значения взяты по умолчанию (битый раздел `settings.json`).
    #[must_use]
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }
}

/// Proc*-ключи из файла; битый/недоступный раздел → дефолты (+ предупреждение),
/// отсутствующий файл → дефолты без предупреждения.
fn load_proc_keys(path: &Path) -> (ProcKeys, Option<String>) {
    // Settings::load уже обработал битый файл (отложил + пересоздал дефолтами);
    // здесь — свой проход за Proc*-ключами того же файла (читать ДО Settings::load:
    // см. [`ProcConfig::load`]).
    let Ok(bytes) = std::fs::read(path) else {
        return (ProcKeys::default(), None);
    };
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if let Some(rest) = text.strip_prefix('\u{FEFF}') {
        text = rest.to_string();
    }
    match json5::from_str::<ProcKeys>(&text) {
        Ok(keys) => (keys, None),
        Err(e) => (
            ProcKeys::default(),
            Some(format!(
                "Proc*-ключи settings.json не разобраны ({e}) — значения по умолчанию"
            )),
        ),
    }
}

/// Порт из URL (`http://127.0.0.1:8188` → 8188). Без порта/схемы — `None`
/// (числа не угадываем; детект этого порта пропускается).
#[must_use]
pub(crate) fn url_port(url: &str) -> Option<u16> {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host_port = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    // IPv6-литерал («[::1]:8188») — берём последнюю «:» вне скобок.
    let port_part = if host_port.starts_with('[') {
        host_port.rsplit_once("]:").map(|(_, port)| port)
    } else {
        host_port.rsplit_once(':').map(|(_, port)| port)
    }?;
    if port_part.is_empty() || !port_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    port_part.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn dir(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("studio-proc-config-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("временный каталог создаётся");
        d
    }

    #[test]
    fn url_port_parses_settings_urls() {
        // Дефолты Settings.cs:10–11 — дословно эти URL.
        assert_eq!(url_port("http://127.0.0.1:8188"), Some(8188));
        assert_eq!(url_port("http://127.0.0.1:11434"), Some(11434));
        assert_eq!(url_port("http://localhost:8190/"), Some(8190));
        assert_eq!(url_port("https://host:9000/path?q=1"), Some(9000));
        assert_eq!(url_port("http://[::1]:8188"), Some(8188));
        // Без порта — None (детект пропускается, числа не угадываем).
        assert_eq!(url_port("http://localhost"), None);
        assert_eq!(url_port(""), None);
        assert_eq!(url_port("не-url"), None);
        assert_eq!(url_port("http://host:abc"), None);
    }

    #[test]
    fn defaults_without_file() {
        let d = dir("defaults");
        let cfg = ProcConfig::load(&d.join("settings.json"));
        // Базовые — из studio_core::Settings (дефолты C# Settings.cs):
        assert_eq!(cfg.ai_root, r"D:\AI");
        assert_eq!(cfg.comfy_port, Some(8188), "из ComfyUrl по умолчанию");
        assert_eq!(cfg.ollama_port, Some(11434), "из OllamaUrl по умолчанию");
        // Proc*-дефолты (источники — в ProcKeys):
        assert_eq!(cfg.studio_port, 8190, "Dashboard.cs:66");
        assert_eq!(cfg.daemon_port, 8191);
        assert_eq!(cfg.watchdog_stall_sec, 120, "parity-map:145");
        assert_eq!(cfg.watchdog_max_runtime_sec, 0);
        assert_eq!(cfg.watchdog_kill_wait_sec, 3, "windows-proc SKILL");
        assert_eq!(cfg.ps_timeout_sec, 30);
        assert_eq!(cfg.powershell_exe, "powershell.exe");
        assert_eq!(cfg.nvidia_smi_exe, "nvidia-smi");
        assert_eq!(cfg.nvidia_timeout_sec, 3, "Procs.cs:87");
        assert_eq!(cfg.kill_tree_wait_sec, 5, "Procs.cs:108");
        assert_eq!(
            cfg.kill_tree_run_timeout_sec, 30,
            "backstop taskkill (бывший хардкод)"
        );
        assert_eq!(cfg.pid_verify_wait_sec, 3);
        assert!(cfg.load_warning().is_none());
        // Порты детекта: 8188/11434/8190 (parity-map:143) — из конфига, не из кода.
        assert_eq!(cfg.ports_to_detect(), vec![8188, 11434, 8190]);
    }

    #[test]
    fn numbers_come_from_config_file() {
        // AGENTS.md:30 — числа только из конфига: каждое Proc*-значение перекрыто ключом.
        let d = dir("from-config");
        let file = d.join("settings.json");
        std::fs::write(
            &file,
            r#"{
                // Proc*-ключи переопределяют дефолты (json5 — комментарии можно):
                "StudioPort": 9999,
                "WatchdogStallSec": 7,
                "WatchdogMaxRuntimeSec": 3600,
                "WatchdogKillWaitSec": 9,
                "PsTimeoutSec": 11,
                "NvidiaTimeoutSec": 2,
                "KillTreeWaitSec": 4,
                "KillTreeRunTimeoutSec": 44,
                "PidVerifyWaitSec": 6,
                "JobProcessMemoryLimitMb": 2048,
                "JobMemoryLimitMb": 4096,
                "JobActiveProcessLimit": 8,
                "PowershellExe": "pwsh.exe",
                "NvidiaSmiExe": "C:\\tools\\nvidia-smi.exe",
                "WatchdogReportFile": "logs\\watchdog.jsonl"
            }"#,
        )
        .expect("запись конфига");
        let cfg = ProcConfig::load(&file);
        assert_eq!(cfg.studio_port, 9999);
        assert_eq!(
            cfg.watchdog_stall_sec, 7,
            "прочитано из конфига, не дефолт 120"
        );
        assert_eq!(cfg.watchdog_max_runtime_sec, 3600);
        assert_eq!(cfg.watchdog_kill_wait_sec, 9);
        assert_eq!(cfg.ps_timeout_sec, 11);
        assert_eq!(cfg.nvidia_timeout_sec, 2);
        assert_eq!(cfg.kill_tree_wait_sec, 4);
        assert_eq!(
            cfg.kill_tree_run_timeout_sec, 44,
            "прочитано из конфига, не дефолт 30"
        );
        assert_eq!(cfg.pid_verify_wait_sec, 6);
        assert_eq!(cfg.job_limits.process_memory_limit_mb, 2048);
        assert_eq!(cfg.job_limits.job_memory_limit_mb, 4096);
        assert_eq!(cfg.job_limits.active_process_limit, 8);
        assert_eq!(cfg.powershell_exe, "pwsh.exe");
        assert_eq!(cfg.nvidia_smi_exe, r"C:\tools\nvidia-smi.exe");
        assert_eq!(cfg.watchdog_report_file, r"logs\watchdog.jsonl");
        assert!(cfg.load_warning().is_none());
    }

    #[test]
    fn ai_root_and_urls_follow_settings() {
        // AiRoot/URL — из studio_core::Settings: студию перенесли, классификация и
        // детект портов следуют за конфигом.
        let d = dir("custom-root");
        let file = d.join("settings.json");
        std::fs::write(
            &file,
            r#"{"AiRoot": "E:\\Studio", "ComfyUrl": "http://192.168.1.50:7777", "OllamaUrl": "http://ollama.local"}"#,
        )
        .expect("запись конфига");
        let cfg = ProcConfig::load(&file);
        assert_eq!(cfg.ai_root, r"E:\Studio");
        assert_eq!(cfg.comfy_port, Some(7777));
        assert_eq!(cfg.ollama_port, None, "URL без порта — детект пропускается");
        assert_eq!(cfg.ports_to_detect(), vec![7777, 8190]);
    }

    #[test]
    fn duplicate_ports_deduped() {
        // ComfyUrl == OllamaUrl == StudioPort → один порт в списке детекта.
        // (Сборка через файл: у studio_core::Settings есть приватные рантайм-поля —
        // конструировать его извне крейта нельзя, и не нужно: путь конфига — реальный.)
        let d = dir("dedup");
        let file = d.join("settings.json");
        std::fs::write(
            &file,
            r#"{"ComfyUrl": "http://127.0.0.1:8188", "OllamaUrl": "http://127.0.0.1:8188", "StudioPort": 8188}"#,
        )
        .expect("запись конфига");
        let cfg = ProcConfig::load(&file);
        assert_eq!(cfg.ports_to_detect(), vec![8188]);
    }

    #[test]
    fn finding_settings_rewrite_drops_proc_keys_from_disk() {
        // НАХОДКА для тимлида (cross-crate, нужно решение studio-core):
        // `Settings::load` дописывает settings.json на диск, отбрасывая неизвестные
        // ему ключи (studio-core 3.4: «дописывание новых полей»). Proc*-ключи владельца
        // ВСЕЖДАЮТСЯ с диска при первом load. В памяти конфиг верный (ключи снимаются
        // с диска ДО перезаписи — см. [`ProcConfig::load`]); но после первого запуска
        // файл теряет Proc*-секцию — владелец должен вернуть ключи либо studio-core
        // должен сохранять неизвестные поля при дописывании. Тест пинит ТЕКУЩЕЕ
        // поведение: когда studio-core починят — тест покраснеет, и пин уберут.
        let d = dir("rewrite-drops-proc");
        let file = d.join("settings.json");
        std::fs::write(&file, r#"{"WatchdogStallSec": 42, "StudioPort": 7777}"#)
            .expect("запись конфига");
        let cfg = ProcConfig::load(&file);
        // В памяти — значения владельца (прочитаны ДО перезаписи):
        assert_eq!(cfg.watchdog_stall_sec, 42);
        assert_eq!(cfg.studio_port, 7777);
        // На диске — Proc*-ключей больше нет (перезапись studio-core):
        let on_disk = std::fs::read_to_string(&file).expect("чтение файла");
        assert!(
            !on_disk.contains("WatchdogStallSec") && !on_disk.contains("StudioPort"),
            " Proc*-ключи выжили на диске — поведение изменилось, обнови тест/отчёт: {on_disk}"
        );
    }
}
