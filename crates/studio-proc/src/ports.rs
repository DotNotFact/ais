//! Детект портов студии (8188/11434/8190 — parity-map:143) через
//! `Get-NetTCPConnection` (windows-proc SKILL: НЕ парсинг `netstat`; `wmic` удалён —
//! KB5067470).
//!
//! Порты — из конфига: ComfyUI/Ollama берутся из `ComfyUrl`/`OllamaUrl`
//! ([`studio_core::Settings`]), порт студии — из ключа `StudioPort`
//! ([`crate::config::ProcConfig::ports_to_detect`]). Чисел в коде нет (AGENTS.md:30).
//!
//! Результат — только LISTENING-порты из запрошенных; отсутствующий порт в списке
//! отсутствует (не «пустая запись»).

use std::time::Duration;

use crate::config::ProcConfig;
use crate::error::ProcError;
use crate::tools::{self, parse_csv, run_tool};

/// Слушающий порт: номер + PID-владельцы (LISTENING-соединения).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListeningPort {
    /// Порт (1..=65535).
    pub port: u16,
    /// PID-владельцы LISTENING-соединений этого порта (0 — системный слушатель,
    /// например HTTP.sys; список пуст — порт не слушается).
    pub pids: Vec<u32>,
}

/// Проверить, слушаются ли порты студии (`Get-NetTCPConnection -State Listen`).
///
/// # Errors
///
/// [`ProcError::ToolStart`] / [`ProcError::ToolTimeout`] / [`ProcError::ToolFailed`] —
/// PowerShell не отдал данные; [`ProcError::Parse`] — вывод не разбирается.
pub fn detect_ports(cfg: &ProcConfig) -> Result<Vec<ListeningPort>, ProcError> {
    let ports = cfg.ports_to_detect();
    if ports.is_empty() {
        return Ok(Vec::new());
    }
    let script = build_script(&ports);
    let args = tools::ps_args(&script);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = run_tool(
        &cfg.powershell_exe,
        &arg_refs,
        Duration::from_secs(cfg.ps_timeout_sec),
    )?;
    if out.code != 0 {
        return Err(ProcError::ToolFailed {
            exe: cfg.powershell_exe.clone(),
            code: out.code,
            stderr: out.stderr.trim().to_string(),
        });
    }
    parse_listening(&out.stdout, &ports)
}

/// Слушается ли конкретный порт (тонкая проверка для вызывающих сторон).
///
/// # Errors
///
/// См. [`detect_ports`].
pub fn is_port_listening(cfg: &ProcConfig, port: u16) -> Result<bool, ProcError> {
    Ok(detect_ports(cfg)?.into_iter().any(|lp| lp.port == port))
}

/// Скрипт `Get-NetTCPConnection`: LISTENING-соединения на интересующих портах → CSV.
fn build_script(ports: &[u16]) -> String {
    let list = ports
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "$ErrorActionPreference='Stop';$ports=@({list});\
         Get-NetTCPConnection -State Listen | Where-Object {{ $ports -contains [int]$_.LocalPort }} | \
         Select-Object LocalPort,OwningProcess | ConvertTo-Csv -NoTypeInformation"
    )
}

/// Разбор CSV-вывода: заголовок `LocalPort,OwningProcess` → порты в порядке конфига.
fn parse_listening(text: &str, wanted: &[u16]) -> Result<Vec<ListeningPort>, ProcError> {
    let rows = parse_csv(text).map_err(|e| ProcError::Parse {
        tool: "Get-NetTCPConnection".to_string(),
        reason: e,
    })?;
    let mut result: Vec<ListeningPort> = Vec::new();
    // PowerShell печатает заголовок, если есть хотя бы одна строка; без строк — пусто.
    let Some(first) = rows.first() else {
        return Ok(result);
    };
    let header = first;
    let port_col = tools::column_index(header, "LocalPort");
    let pid_col = tools::column_index(header, "OwningProcess");
    let (Some(port_col), Some(pid_col)) = (port_col, pid_col) else {
        return Err(ProcError::Parse {
            tool: "Get-NetTCPConnection".to_string(),
            reason: format!("в заголовке нет LocalPort/OwningProcess: {header:?}"),
        });
    };
    for row in rows.iter().skip(1) {
        let (Some(port_s), Some(pid_s)) = (row.get(port_col), row.get(pid_col)) else {
            continue;
        };
        let Ok(port) = port_s.parse::<u16>() else {
            continue;
        };
        let Ok(pid) = pid_s.parse::<u32>() else {
            continue;
        };
        if let Some(entry) = result.iter_mut().find(|lp| lp.port == port) {
            if !entry.pids.contains(&pid) {
                entry.pids.push(pid);
            }
        } else {
            result.push(ListeningPort {
                port,
                pids: vec![pid],
            });
        }
    }
    // Порядок — как в конфиге (детерминированный вывод для «Диспетчера задач»);
    // чужие порты (не из конфига) отбрасываются — конфиг есть источник списка.
    result.retain(|lp| wanted.contains(&lp.port));
    result.sort_by_key(|lp| wanted.iter().position(|p| *p == lp.port));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_mentions_get_net_tcp_connection_not_netstat() {
        // Контракт windows-proc: детект — Get-NetTCPConnection, НЕ парсинг netstat.
        let script = build_script(&[8188, 11434, 8190]);
        assert!(script.contains("Get-NetTCPConnection"), "скрипт: {script}");
        assert!(script.contains("-State Listen"), "скрипт: {script}");
        assert!(
            script.contains("8188,11434,8190"),
            "порты из конфига: {script}"
        );
        assert!(!script.contains("netstat"), "netstat запрещён контрактом");
    }

    #[test]
    fn parse_listening_maps_ports_and_pids() {
        // CSV-вывод PowerShell → ListeningPort (порядок — как в конфиге).
        let text = "\"LocalPort\",\"OwningProcess\"\n\"8190\",\"1234\"\n\"8190\",\"0\"\n\"8188\",\"5678\"\n";
        let wanted = vec![8188u16, 8190];
        let result = parse_listening(text, &wanted).expect("валидный CSV");
        assert_eq!(
            result,
            vec![
                ListeningPort {
                    port: 8188,
                    pids: vec![5678]
                },
                ListeningPort {
                    port: 8190,
                    pids: vec![1234, 0]
                },
            ]
        );
    }

    #[test]
    fn parse_listening_empty_when_nothing_listens() {
        // Нет совпадений → PowerShell печатает пусто → пустой список.
        let result = parse_listening("", &[8188]).expect("пустой вывод");
        assert!(result.is_empty(), "нет совпадений: список пуст");
    }

    #[test]
    fn parse_listening_skips_unknown_ports() {
        // В выводе порт, которого не просили (гонка конфига) — не попадает в результат.
        let text = "\"LocalPort\",\"OwningProcess\"\n\"9999\",\"1\"\n";
        let result = parse_listening(text, &[8188]).expect("валидный CSV");
        assert!(result.is_empty(), "чужой порт отфильтрован: {result:?}");
    }
}
