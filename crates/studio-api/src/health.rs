//! Живой health ПК и движков (паритет C# `Health.cs`): типы снимка и чистые
//! индикаторы по порогам из `Settings` (`health_*`).
//!
//! Граница (decisions 08.12): api НЕ зовёт studio-proc. Снимок приносит
//! вызывающая сторона, которой proc разрешён (cli: refresher-поток демона
//! и окна) — фасад только держит готовый снимок и считает индикаторы.
//! Движки не запускаются: снимок — детект (порты/GPU/процессы), правило 4.

use serde::Serialize;
use studio_core::Settings;

/// GPU в снимке health (доступность — честно: нет nvidia-smi → строки нет).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct GpuHealth {
    /// Занято видеопамяти, МБ.
    pub used_mb: u64,
    /// Всего видеопамяти, МБ.
    pub total_mb: u64,
    /// Утилизация GPU, %.
    pub util_pct: u64,
    /// Температура GPU, °C.
    pub temp_c: u32,
    /// Активен троттлинг (Health.cs: reasons & ~0x5).
    pub throttling: bool,
}

/// Процесс студии в снимке (роль — строкой как в C# `GenProcess.Role`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HealthProcess {
    /// PID.
    pub pid: u32,
    /// Роль по-русски («`ComfyUI`», «Озвучка», …).
    pub role: String,
    /// «Что делает» (описание роли).
    pub what: String,
    /// RAM, МБ.
    pub ram_mb: u64,
}

/// Сколько последних инцидентов держит снимок (полный журнал остаётся файлом;
/// в UI — только хвост для владельца, тостов/пушей нет).
pub const INCIDENTS_TAIL: usize = 5;

/// Один инцидент watchdog из `<AiRoot>/logs/incidents.jsonl` (формат пишет
/// [`crate::guard`]).
///
/// `ts` мс от эпохи, `kind`, `channel`, `actor`, `action`,
/// `count`, `windowSec`, `limit` — краткая причина срабатывания.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IncidentEntry {
    /// Когда сработал watchdog, мс от эпохи.
    pub ts_ms: u64,
    /// Вид инцидента (`watchdog`).
    pub kind: String,
    /// Канал вызова (`mcp`/`acp`/`http`).
    pub channel: String,
    /// Кто звал (имя клиента или id сессии).
    pub actor: String,
    /// Действие, которое зациклилось.
    pub action: String,
    /// Повторов за окно на момент срабатывания (`count` в файле).
    pub count: Option<u64>,
    /// Порог повторов из конфига на момент срабатывания.
    pub limit: Option<u64>,
    /// Окно watchdog, с.
    pub window_sec: Option<u64>,
}

impl IncidentEntry {
    /// Одна короткая строка причины для владельца (UI/HTTP): действие, кто,
    /// повторы/лимит/окно — что есть в записи, без выдумок.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.action.is_empty() {
            parts.push(self.action.clone());
        }
        if !self.kind.is_empty() {
            parts.push(self.kind.clone());
        }
        if !self.channel.is_empty() || !self.actor.is_empty() {
            parts.push(format!("{}/{}", self.channel, self.actor));
        }
        if let Some(count) = self.count {
            match (self.limit, self.window_sec) {
                (Some(limit), Some(window)) => {
                    parts.push(format!("повторов {count} (лимит {limit}, окно {window} с)"));
                }
                _ => parts.push(format!("повторов {count}")),
            }
        }
        parts.push(format!("ts={}", self.ts_ms));
        parts.join(" · ")
    }
}

/// Сводка инцидентов в снимке: всего валидных записей в файле + хвост последних.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IncidentsHealth {
    /// Всего валидных записей в `incidents.jsonl` (битые строки не считаются).
    pub total: usize,
    /// Последние [`INCIDENTS_TAIL`] записей в порядке файла (хронология).
    pub recent: Vec<IncidentEntry>,
}

/// Прочитать хвост `<AiRoot>/logs/incidents.jsonl` (путь — [`crate::guard::logs_dir`]
/// от `AiRoot` из настроек, НЕ хардкод и не `Settings::log_dir()` — у охраны свой
/// каталог журналов).
///
/// Файла нет / не читается → пустая сводка; битые строки
/// пропускаются (журнал дописывает живой процесс — хвост может быть недописан).
#[must_use]
pub fn read_incidents(ai_root: &str) -> IncidentsHealth {
    let path = crate::guard::logs_dir(ai_root).join("incidents.jsonl");
    match std::fs::read_to_string(path) {
        Ok(text) => parse_incidents(&text),
        Err(_) => IncidentsHealth::default(),
    }
}

/// Разобрать текст журнала: не-объекты и не-JSON пропускаются; отсутствие
/// отдельных полей — пусто/`None`, запись при этом считается валидной.
#[must_use]
pub fn parse_incidents(text: &str) -> IncidentsHealth {
    let mut valid: Vec<IncidentEntry> = Vec::new();
    for line in text.strip_prefix('\u{FEFF}').unwrap_or(text).lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(obj) = value.as_object() else {
            continue;
        };
        let str_field = |key: &str| {
            obj.get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let u64_field = |key: &str| obj.get(key).and_then(serde_json::Value::as_u64);
        valid.push(IncidentEntry {
            ts_ms: u64_field("ts").unwrap_or(0),
            kind: str_field("kind"),
            channel: str_field("channel"),
            actor: str_field("actor"),
            action: str_field("action"),
            count: u64_field("count"),
            limit: u64_field("limit"),
            window_sec: u64_field("windowSec"),
        });
    }
    let total = valid.len();
    let skip = total.saturating_sub(INCIDENTS_TAIL);
    IncidentsHealth {
        total,
        recent: valid.into_iter().skip(skip).collect(),
    }
}

/// Снимок состояния ПК/движков на момент сбора (наполняет cli из studio-proc).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HealthSnapshot {
    /// GPU (None — nvidia-smi не отдал данные).
    pub gpu: Option<GpuHealth>,
    /// Свободная RAM, ГБ (None — не прочиталась; C# тогда шлёт 99 — здесь честнее).
    pub free_ram_gb: Option<f64>,
    /// Свободно на диске `OutputRoot`, ГБ.
    pub disk_free_gb: Option<f64>,
    /// Имя диска (корень пути), напр. `D:\`.
    pub disk_name: String,
    /// `ComfyUI` отвечает (порт из конфига слушается).
    pub comfy_alive: bool,
    /// Процесс `ComfyUI` виден, но не отвечает — «запускается» (`Health.cs:95–97`).
    pub comfy_proc_visible: bool,
    /// `Ollama` отвечает.
    pub ollama_alive: bool,
    /// Модели Ollama в видеопамяти: суммарно ГБ.
    pub llm_loaded_gb: f64,
    /// Имена загруженных моделей Ollama.
    pub llm_loaded_names: Vec<String>,
    /// Интернет доступен (None — ещё не проверялся).
    pub net_ok: Option<bool>,
    /// Процессы студии (роли) на момент сбора.
    pub processes: Vec<HealthProcess>,
    /// Инциденты watchdog (хвост `incidents.jsonl`): тот же снимок — второго
    /// канала для UI/HTTP нет. Наполняет ридер [`read_incidents`] (cli при
    /// сборе; фасад перезаполняет из своих `Settings` при приёме снимка).
    #[serde(default)]
    pub incidents: IncidentsHealth,
    /// Сбои записи аудита процессом демона (Guard фасада; мосты MCP/ACP — отдельные
    /// процессы со своими счётчиками, сюда не суммируются).
    #[serde(default)]
    pub audit_write_failures: u64,
}

/// Уровень индикатора (Health.cs `Level`: ok|warn|bad).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthLevel {
    /// Всё в норме.
    Ok,
    /// Внимание.
    Warn,
    /// Плохо.
    Bad,
}

/// Один значок состояния (Health.cs `Indicator`): подпись текстом + уровень;
/// кнопок-действий в Rust нет (правило 4 — действия владельца вне индикаторов).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HealthIndicator {
    /// Ключ (`vram`/`temp`/`ram`/`disk`/`net`/`comfy`/`llm`).
    pub key: &'static str,
    /// Подпись по-русски.
    pub label: &'static str,
    /// Уровень.
    pub level: HealthLevel,
    /// Значение одной строкой.
    pub value: String,
    /// Подсказка «что, почему, что сделать» (Health.cs Tip).
    pub tip: String,
}

fn gb(mb: u64) -> f64 {
    f64::from(u32::try_from(mb).unwrap_or(u32::MAX)) / 1024.0
}

/// Индикаторы по снимку и порогам настроек (Health.cs:35–113, тексты/пороги —
/// дословно C#, числа — `health_*` из конфига).
///
/// `queue_running` — флаг снимка
/// очереди (аналог `Live.Running`; в демоне без воркера всегда false).
#[must_use]
pub fn indicators(
    snap: &HealthSnapshot,
    settings: &Settings,
    queue_running: bool,
) -> Vec<HealthIndicator> {
    let mut list = Vec::new();
    gpu_indicators(snap, settings, queue_running, &mut list);
    pc_indicators(snap, settings, &mut list);
    list.push(HealthIndicator {
        key: "comfy",
        label: "Генератор",
        level: if snap.comfy_alive {
            HealthLevel::Ok
        } else if queue_running {
            HealthLevel::Warn
        } else {
            HealthLevel::Ok
        },
        value: if snap.comfy_alive {
            "ComfyUI работает".to_owned()
        } else if snap.comfy_proc_visible {
            "загружается".to_owned()
        } else {
            "выключен".to_owned()
        },
        tip: if snap.comfy_alive {
            "ComfyUI работает с обычным приоритетом. Загрузится сам, когда нажмёшь «Создать».".to_owned()
        } else if snap.comfy_proc_visible {
            "ComfyUI запускается (обычно 10 с, при занятом диске до 5 мин). Если висит дольше 5 минут — перезапусти его из «Что запущено».".to_owned()
        } else {
            "ComfyUI выключен и не занимает память. Запустится сам, когда нажмёшь «Создать».".to_owned()
        },
    });
    list.push(HealthIndicator {
        key: "llm",
        label: "Переписчик",
        level: if snap.ollama_alive {
            HealthLevel::Ok
        } else {
            HealthLevel::Warn
        },
        value: if !snap.ollama_alive {
            "выключен".to_owned()
        } else if snap.llm_loaded_gb > 0.0 {
            format!("{} · {:.1} ГБ", settings.llm_model, snap.llm_loaded_gb)
        } else {
            format!("{} · спит", settings.llm_model)
        },
        tip: if !snap.ollama_alive {
            "Ollama не отвечает — текст переписать локально нельзя. Что сделать: запусти Ollama из меню Пуск, или выбери «веб-чат» / «как есть» в поле «Переписывает».".to_owned()
        } else if snap.llm_loaded_gb > 0.0 {
            format!(
                "{} в памяти ({:.1} ГБ) — выгрузится сама перед генерацией.",
                settings.llm_model, snap.llm_loaded_gb
            )
        } else {
            format!(
                "{} спит: сервер Ollama ждёт, модель не в памяти. Загрузится сама, когда понадобится.",
                settings.llm_model
            )
        },
    });
    list
}

fn gpu_indicators(
    snap: &HealthSnapshot,
    settings: &Settings,
    queue_running: bool,
    list: &mut Vec<HealthIndicator>,
) {
    if let Some(gpu) = snap.gpu.filter(|g| g.total_mb > 0) {
        let used_gb = gb(gpu.used_mb);
        let total_gb = gb(gpu.total_mb);
        let warn_frac = settings.health_vram_warn_frac;
        if !queue_running && used_gb > total_gb * warn_frac {
            list.push(HealthIndicator {
                key: "vram",
                label: "Видеопамять",
                level: HealthLevel::Warn,
                value: format!("{used_gb:.1}/{total_gb:.0} ГБ"),
                tip: format!(
                    "Видеопамять уже занята на {used_gb:.1} ГБ, хотя генерация не идёт. Генерации нужно 8–15 ГБ: если не хватит, модель уйдёт в обычную память и всё станет в 3–10 раз медленнее. Что сделать: закрой игры и видео в браузере или нажми «Освободить ПК» — выгрузит модели прошлых задач."
                ),
            });
        } else {
            list.push(HealthIndicator {
                key: "vram",
                label: "Видеопамять",
                level: HealthLevel::Ok,
                value: format!("{used_gb:.1}/{total_gb:.0} ГБ"),
                tip: if queue_running {
                    format!(
                        "Идёт генерация, занято {used_gb:.1} из {total_gb:.0} ГБ — это нормально. Загрузка видеокарты {}%.",
                        gpu.util_pct
                    )
                } else {
                    format!("Свободно {:.1} ГБ — хватит на любую модель.", total_gb - used_gb)
                },
            });
        }
        let bad = i64::from(gpu.temp_c) >= i64::from(settings.health_temp_bad_c);
        let warn = bad || i64::from(gpu.temp_c) >= i64::from(settings.health_temp_warn_c);
        let throttling = gpu.throttling && queue_running;
        let hot = if bad {
            HealthLevel::Bad
        } else if warn || throttling {
            HealthLevel::Warn
        } else {
            HealthLevel::Ok
        };
        let tip = if hot == HealthLevel::Ok {
            format!("Видеокарта {}°C — в норме.", gpu.temp_c)
        } else {
            format!(
                "Видеокарта {}°C{}. Горячая карта сама замедляется — генерация идёт дольше. Что сделать: не закрывай корпус и вентиляторы, убери пыль; на время генерации закрой игры.",
                gpu.temp_c,
                if throttling {
                    ", частоты снижены (троттлинг)"
                } else {
                    ""
                }
            )
        };
        list.push(HealthIndicator {
            key: "temp",
            label: "Температура",
            level: hot,
            value: format!("{}°C", gpu.temp_c),
            tip,
        });
    }
}

fn pc_indicators(snap: &HealthSnapshot, settings: &Settings, list: &mut Vec<HealthIndicator>) {
    if let Some(free_ram) = snap.free_ram_gb {
        let level = if free_ram < settings.health_ram_bad_gb {
            HealthLevel::Bad
        } else if free_ram < settings.health_ram_warn_gb {
            HealthLevel::Warn
        } else {
            HealthLevel::Ok
        };
        list.push(HealthIndicator {
            key: "ram",
            label: "Память",
            level,
            value: format!("{free_ram:.0} ГБ своб."),
            tip: if free_ram >= settings.health_ram_warn_gb {
                format!("Свободно {free_ram:.1} ГБ оперативной памяти — достаточно.")
            } else {
                format!(
                    "Свободно всего {free_ram:.1} ГБ оперативной памяти. Видео (LTX) держит часть модели в обычной памяти — при нехватке Windows начнёт сбрасывать её на диск и всё «встанет». Что сделать: закрой браузер с кучей вкладок, игры, Blender; затем повтори."
                )
            },
        });
    }
    if let Some(free_gb) = snap.disk_free_gb {
        let level = if free_gb < settings.health_disk_bad_gb {
            HealthLevel::Bad
        } else if free_gb < settings.health_disk_warn_gb {
            HealthLevel::Warn
        } else {
            HealthLevel::Ok
        };
        list.push(HealthIndicator {
            key: "disk",
            label: "Диск",
            level,
            value: format!("{free_gb:.0} ГБ своб."),
            tip: if free_gb >= settings.health_disk_warn_gb {
                format!("На диске {} свободно {free_gb:.0} ГБ.", snap.disk_name)
            } else {
                format!(
                    "На диске {} осталось {free_gb:.0} ГБ. Видео и подкачка памяти пишут на диск — при нехватке генерация упадёт. Что сделать: очисти Корзину (там удалённые модели и тесты), удали ненужное в Галерее.",
                    snap.disk_name
                )
            },
        });
    }
    if let Some(net_ok) = snap.net_ok {
        list.push(HealthIndicator {
            key: "net",
            label: "Интернет",
            level: if net_ok { HealthLevel::Ok } else { HealthLevel::Warn },
            value: if net_ok { "есть".to_owned() } else { "нет".to_owned() },
            tip: if net_ok {
                "Интернет есть. Для генерации он не нужен — только для скачивания новых моделей.".to_owned()
            } else {
                "Нет связи с интернетом. Генерации это не мешает — всё работает на этом ПК. Мешает только скачиванию моделей. Что сделать: проверь Wi-Fi/кабель и VPN; если Ollama качает через прокси 127.0.0.1:10809 — включи этот прокси (VPN-клиент).".to_owned()
            },
        });
    }
    // Инциденты watchdog (logs/incidents.jsonl): видны всегда — пустой журнал это тоже ответ;
    // сбои записи аудита видны той же строкой (best-effort не молчит).
    let inc = &snap.incidents;
    let mut inc_value = if inc.total == 0 {
        "нет".to_owned()
    } else if let Some(last) = inc.recent.last() {
        format!("{} · последний: {}", inc.total, last.summary())
    } else {
        format!("всего {}", inc.total)
    };
    if snap.audit_write_failures > 0 {
        inc_value = format!(
            "{inc_value} · аудит не записан: {}",
            snap.audit_write_failures
        );
    }
    list.push(HealthIndicator {
        key: "incidents",
        label: "Инциденты",
        level: if inc.total == 0 && snap.audit_write_failures == 0 {
            HealthLevel::Ok
        } else {
            HealthLevel::Warn
        },
        value: inc_value,
        tip: "Журнал срабатываний watchdog: logs/incidents.jsonl. Зацикленные вызовы охрана блокирует сама; подробности по каждому срабатыванию — в файле журнала.".to_owned(),
    });
}

/// Карточка службы «Что работает» (Health.cs `ServicesAsync` Card): без
/// emoji-иконок C# (анти-слоп порта) и без кнопок-действий (правило 4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServiceCard {
    /// Ключ службы (`comfy`/`llm`/`tts`/pid).
    pub key: String,
    /// Имя службы.
    pub name: String,
    /// Состояние (`off`/`busy`/`idle`/`loaded`/`sleep`/`nodata`).
    pub state: String,
    /// Состояние текстом.
    pub state_text: String,
    /// Детали одной строкой.
    pub detail: String,
    /// PID (если процесс виден).
    pub pid: Option<u32>,
    /// RAM процесса, МБ.
    pub ram_mb: Option<u64>,
}

/// Карточки служб по снимку (Health.cs `ServicesAsync`, без Live-стадий:
/// стадий генерации в Rust-демоне пока нет — `busy` только по живому процессу).
#[must_use]
pub fn service_cards(snap: &HealthSnapshot, settings: &Settings) -> Vec<ServiceCard> {
    let find = |role: &str| snap.processes.iter().find(|p| p.role == role);
    let mut cards = Vec::new();
    let comfy = find("ComfyUI");
    cards.push(ServiceCard {
        key: "comfy".to_owned(),
        name: "Генератор · ComfyUI".to_owned(),
        state: if snap.comfy_alive {
            "idle".to_owned()
        } else if comfy.is_some() {
            "busy".to_owned()
        } else {
            "off".to_owned()
        },
        state_text: if snap.comfy_alive {
            "ждёт".to_owned()
        } else if comfy.is_some() {
            "запускается".to_owned()
        } else {
            "выключен".to_owned()
        },
        detail: if snap.comfy_alive {
            "Запущен, моделей в памяти нет — следующая задача загрузит сама.".to_owned()
        } else if comfy.is_some() {
            "Поднимается (обычно 10 с, при занятом диске до 5 мин).".to_owned()
        } else {
            "Не занимает память. Запустится сам по кнопке «Создать».".to_owned()
        },
        pid: comfy.map(|p| p.pid),
        ram_mb: comfy.map(|p| p.ram_mb),
    });
    cards.push(ServiceCard {
        key: "llm".to_owned(),
        name: format!("Переписчик · {}", settings.llm_model),
        state: if !snap.ollama_alive {
            "off".to_owned()
        } else if snap.llm_loaded_gb > 0.0 {
            "loaded".to_owned()
        } else {
            "sleep".to_owned()
        },
        state_text: if !snap.ollama_alive {
            "Ollama выключена".to_owned()
        } else if snap.llm_loaded_gb > 0.0 {
            format!("в памяти {:.1} ГБ", snap.llm_loaded_gb)
        } else {
            "спит".to_owned()
        },
        detail: if !snap.ollama_alive {
            "Текст локально не переписать. Запусти Ollama из меню Пуск или выбери «веб-чат» / «как есть».".to_owned()
        } else if snap.llm_loaded_gb > 0.0 {
            format!(
                "Загружено: {}. Освободится само через пару минут.",
                snap.llm_loaded_names.join(", ")
            )
        } else {
            "Сервер Ollama ждёт; модель не в памяти и видеопамять не занимает. Загрузится сама, когда понадобится.".to_owned()
        },
        pid: None,
        ram_mb: None,
    });
    let tts = find("Озвучка");
    cards.push(ServiceCard {
        key: "tts".to_owned(),
        name: "Голос · Qwen3-TTS".to_owned(),
        state: if tts.is_some() { "busy" } else { "sleep" }.to_owned(),
        state_text: if tts.is_some() {
            "озвучивает".to_owned()
        } else {
            "спит".to_owned()
        },
        detail: if tts.is_some() {
            "Синтез речи и проверка дублей Whisper.".to_owned()
        } else {
            "Запускается только на время озвучки и сам закрывается — памяти не держит.".to_owned()
        },
        pid: tts.map(|p| p.pid),
        ram_mb: tts.map(|p| p.ram_mb),
    });
    for proc in &snap.processes {
        if matches!(
            proc.role.as_str(),
            "ComfyUI" | "Ollama" | "Озвучка" | "AI Studio"
        ) {
            continue;
        }
        cards.push(ServiceCard {
            key: format!("p{}", proc.pid),
            name: proc.role.clone(),
            state: "busy".to_owned(),
            state_text: "работает".to_owned(),
            detail: proc.what.clone(),
            pid: Some(proc.pid),
            ram_mb: Some(proc.ram_mb),
        });
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap() -> HealthSnapshot {
        HealthSnapshot {
            gpu: Some(GpuHealth {
                used_mb: 8192,
                total_mb: 16384,
                util_pct: 40,
                temp_c: 90,
                throttling: false,
            }),
            free_ram_gb: Some(2.0),
            disk_free_gb: Some(10.0),
            disk_name: "D:\\".to_owned(),
            comfy_alive: true,
            comfy_proc_visible: true,
            ollama_alive: true,
            llm_loaded_gb: 5.0,
            llm_loaded_names: vec!["gemma4:12b".to_owned()],
            net_ok: Some(false),
            processes: vec![HealthProcess {
                pid: 7,
                role: "Озвучка".to_owned(),
                what: "синтез".to_owned(),
                ram_mb: 100,
            }],
            incidents: IncidentsHealth::default(),
            audit_write_failures: 0,
        }
    }

    #[test]
    fn indicators_thresholds_from_settings() {
        let settings = Settings::default();
        let list = indicators(&snap(), &settings, false);
        let by_key = |key: &str| list.iter().find(|i| i.key == key).expect(key);
        // 90°C ≥ bad 84 (дефолт конфига) → bad; RAM 2 < 4 → bad; диск 10 < 15 → bad.
        assert_eq!(by_key("temp").level, HealthLevel::Bad);
        assert_eq!(by_key("ram").level, HealthLevel::Bad);
        assert_eq!(by_key("disk").level, HealthLevel::Bad);
        assert_eq!(by_key("net").level, HealthLevel::Warn);
        // VRAM 50% при простое > warn 45% → warn.
        assert_eq!(by_key("vram").level, HealthLevel::Warn);
        assert_eq!(by_key("llm").level, HealthLevel::Ok);
    }

    #[test]
    fn indicators_ok_when_healthy_and_absent_data_skipped() {
        let settings = Settings::default();
        let mut healthy = snap();
        healthy.gpu = Some(GpuHealth {
            used_mb: 1024,
            total_mb: 16384,
            util_pct: 0,
            temp_c: 50,
            throttling: false,
        });
        healthy.free_ram_gb = Some(32.0);
        healthy.disk_free_gb = Some(500.0);
        healthy.net_ok = Some(true);
        let list = indicators(&healthy, &settings, false);
        assert!(list.iter().all(|i| i.level == HealthLevel::Ok), "{list:?}");
        // Нет данных GPU/RAM/диска — строк нет, а не выдуманные нули.
        healthy.gpu = None;
        healthy.free_ram_gb = None;
        healthy.disk_free_gb = None;
        let list = indicators(&healthy, &settings, false);
        assert!(
            list.iter()
                .all(|i| !matches!(i.key, "vram" | "temp" | "ram" | "disk"))
        );
    }

    #[test]
    fn parse_incidents_skips_broken_lines_and_keeps_tail() {
        let text = "\
{\"ts\":1000,\"kind\":\"watchdog\",\"channel\":\"mcp\",\"actor\":\"a\",\"action\":\"cancel\",\"count\":3,\"windowSec\":60,\"limit\":3}\n\
{битая строка\n\
{\"ts\":2000,\"kind\":\"watchdog\",\"channel\":\"acp\",\"actor\":\"s1\",\"action\":\"prompt\",\"count\":5,\"windowSec\":30,\"limit\":5}\n\
[не объект]\n";
        let parsed = parse_incidents(text);
        assert_eq!(parsed.total, 2, "битая и не-объект пропущены: {parsed:?}");
        assert_eq!(parsed.recent.len(), 2);
        let last = &parsed.recent[1];
        assert_eq!(last.action, "prompt");
        assert_eq!(last.count, Some(5));
        assert_eq!(last.window_sec, Some(30));
        assert!(
            last.summary().contains("prompt") && last.summary().contains("повторов 5"),
            "краткая причина: {}",
            last.summary()
        );
    }

    #[test]
    fn service_cards_states() {
        let settings = Settings::default();
        let cards = service_cards(&snap(), &settings);
        assert_eq!(cards[0].state, "idle");
        assert_eq!(cards[1].state, "loaded");
        assert_eq!(cards[2].state, "busy");
        assert_eq!(cards[2].pid, Some(7));
    }
}
