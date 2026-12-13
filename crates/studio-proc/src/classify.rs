//! Классификация процесса → роль студии (паритет Procs.cs:53–71; роли — parity-map:143).
//!
//! 11 ролей: `ComfyUI` / Озвучка / Тест голоса / Python / Ollama / Очередь (legacy) /
//! Меню (legacy) / Blender / Node-Remotion / ffmpeg / AI Studio. Порядок проверок —
//! семантика (первое совпадение побеждает): правило «Python из `AiRoot`» стоит ПОСЛЕ
//! точных правил `ComfyUI`/TTS, иначе python.exe из `D:\AI` с `ComfyUI\main.py` в
//! командной строке стал бы «Python» вместо «`ComfyUI`».
//!
//! Вход — данные `Get-CimInstance Win32_Process` ([`crate::inventory`]): имя процесса,
//! командная строка, путь исполняемого файла. Имя и командная строка сравниваются в
//! нижнем регистре (C# `ToLowerInvariant`); путь — регистронезависимо
//! (`OrdinalIgnoreCase` ≈ `to_lowercase` для ASCII-путей; кириллица в путях — отклонение
//! зафиксировано в отчёте).

use crate::inventory::ProcInfo;

/// Роль студийного процесса (11 ролей — parity-map:143; имена — дословно из Procs.cs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    /// `python.exe` с `ComfyUI\main.py` — сервер генерации картинок/видео/3D.
    ComfyUi,
    /// `python.exe` с `tts_say.py` или из `tts-venv` — Qwen3-TTS + Whisper.
    VoiceOver,
    /// `python.exe` из `tts-cosyvoice`/`tts-chatterbox` — сравнение голосов.
    VoiceTest,
    /// `python.exe` из `AiRoot` — скрипт студии (возможно, задача legacy-очереди).
    Python,
    /// `ollama*` — сервер/раннер/значок трее.
    Ollama,
    /// `pwsh.exe worker.ps1` — legacy-очередь роликов.
    LegacyQueue,
    /// `pwsh.exe studio\studio.ps1` — меню legacy-студии.
    LegacyMenu,
    /// `blender.exe` — рендер 3D.
    Blender,
    /// `node.exe` с remotion/d:\ai/petprojects — монтаж motion-роликов.
    NodeRemotion,
    /// `ffmpeg.exe` — склейка/кодирование видео.
    Ffmpeg,
    /// `aistudio.exe` — ещё один экземпляр программы.
    AiStudio,
}

impl Role {
    /// Имя роли — дословно из Procs.cs:56–69 (порядок — parity-map:143).
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::ComfyUi => "ComfyUI",
            Self::VoiceOver => "Озвучка",
            Self::VoiceTest => "Тест голоса",
            Self::Python => "Python",
            Self::Ollama => "Ollama",
            Self::LegacyQueue => "Очередь (legacy)",
            Self::LegacyMenu => "Меню (legacy)",
            Self::Blender => "Blender",
            Self::NodeRemotion => "Node/Remotion",
            Self::Ffmpeg => "ffmpeg",
            Self::AiStudio => "AI Studio",
        }
    }
}

/// Описать роль так же, как «Что» в «Диспетчере задач» C# (Procs.cs:56–69).
///
/// Для `Ollama` уточнение зависит от процесса (значок трее / раннер / сервер) —
/// [`classify`] возвращает его вместе с ролью; этот метод — дефолтная формулировка.
#[must_use]
pub const fn describe(role: Role) -> &'static str {
    match role {
        Role::ComfyUi => "сервер генерации картинок/видео/3D",
        Role::VoiceOver => "Qwen3-TTS говорит, Whisper проверяет дубли",
        Role::VoiceTest => "сравнение голосов (CosyVoice/Chatterbox)",
        Role::Python => "скрипт из папки студии",
        Role::Ollama => "сервер переписчика (ждёт запросов)",
        Role::LegacyQueue => "legacy-очередь роликов",
        Role::LegacyMenu => "меню legacy-студии",
        Role::Blender => "рендер 3D",
        Role::NodeRemotion => "монтаж motion-роликов",
        Role::Ffmpeg => "склейка/кодирование видео",
        Role::AiStudio => "ещё один экземпляр программы",
    }
}

/// Классифицировать процесс: роль + «Что» (Procs.cs:53–71, дословно по ветвям).
///
/// `ai_root` — корень студии из конфига (`AiRoot`); правило «Python» смотрит, что
/// исполняемый файл лежит в нём (Procs.cs:60).
///
/// Отклонения от C# (зафиксированы в отчёте): (1) описания «Python» и «Node/Remotion»
/// в C# содержат литералы `D:\AI`/`d:\ai` — здесь описания от `AiRoot` не зависят
/// (числа/пути — из конфига, AGENTS.md:30); (2) регистронезависимость через
/// `to_lowercase` (C# — `OrdinalIgnoreCase`).
#[must_use]
pub fn classify(info: &ProcInfo, ai_root: &str) -> Option<(Role, &'static str)> {
    // Procs.cs:22–24: name/cmd/exe — в нижний регистр.
    let name = info.name.to_lowercase();
    let cmd = info.command_line.to_lowercase();
    let exe = info.executable_path.to_lowercase();
    if name == "python.exe" {
        // Procs.cs:56 — точное правило первым: main.py важнее «лежит в AiRoot».
        if cmd.contains("comfyui\\main.py") {
            return Some((Role::ComfyUi, "сервер генерации картинок/видео/3D"));
        }
        // Procs.cs:57 — tts_say.py в командной строке ИЛИ python из tts-venv.
        if cmd.contains("tts_say.py") || exe.contains("tts-venv") {
            return Some((
                Role::VoiceOver,
                "Qwen3-TTS говорит, Whisper проверяет дубли",
            ));
        }
        // Procs.cs:58–59 — отдельные venv сравнения голосов.
        if exe.contains("tts-cosyvoice") {
            return Some((
                Role::VoiceTest,
                "CosyVoice 3 — сравнение с Qwen3-TTS (отдельная сессия Claude)",
            ));
        }
        if exe.contains("tts-chatterbox") {
            return Some((Role::VoiceTest, "Chatterbox — запасной голос"));
        }
        // Procs.cs:60 — скрипт из AiRoot (после точных правил — порядок семантики).
        if !ai_root.is_empty() && exe.starts_with(&ai_root.to_lowercase()) {
            return Some((
                Role::Python,
                "скрипт из папки студии (может быть задачей legacy-очереди)",
            ));
        }
        return None;
    }
    // Procs.cs:61–63 — ollama.exe / «Ollama app.exe» / раннер.
    if name.starts_with("ollama") {
        let what = if name.contains("app") {
            "значок Ollama в трее — памяти почти не ест"
        } else if cmd.contains("runner") {
            "держит языковую модель в памяти"
        } else {
            "сервер переписчика (ждёт запросов)"
        };
        return Some((Role::Ollama, what));
    }
    // Procs.cs:64–65 — worker.ps1 (очередь) и studio.ps1 (меню) legacy-студии.
    if name == "pwsh.exe" {
        if cmd.contains("worker.ps1") {
            return Some((
                Role::LegacyQueue,
                "studio\\worker.ps1 — legacy-очередь роликов",
            ));
        }
        if cmd.contains("studio\\studio.ps1") {
            return Some((Role::LegacyMenu, "studio\\studio.ps1"));
        }
        return None;
    }
    // Procs.cs:66 — Blender.
    if name == "blender.exe" {
        return Some((Role::Blender, "рендер 3D"));
    }
    // Procs.cs:67 — node.exe: remotion ИЛИ d:\ai ИЛИ petprojects.
    // Отклонение: C# проверяет литерал «d:\ai» — здесь «ai_root»-зависимости нет
    // (буквальный подстроковый поиск сохранён как в C#, без подстановки AiRoot).
    if name == "node.exe"
        && (cmd.contains("remotion") || cmd.contains("d:\\ai") || cmd.contains("petprojects"))
    {
        return Some((Role::NodeRemotion, "монтаж motion-роликов"));
    }
    // Procs.cs:68 — ffmpeg.
    if name == "ffmpeg.exe" {
        return Some((Role::Ffmpeg, "склейка/кодирование видео"));
    }
    // Procs.cs:69 — второй экземпляр AI Studio.
    if name == "aistudio.exe" {
        return Some((
            Role::AiStudio,
            "ещё один экземпляр программы (например, команда агента)",
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str, cmd: &str, exe: &str) -> ProcInfo {
        ProcInfo {
            pid: 1,
            parent_pid: 0,
            name: name.to_string(),
            command_line: cmd.to_string(),
            executable_path: exe.to_string(),
        }
    }

    /// Таблица «процесс → роль» для всех 11 ролей (parity-map:143).
    fn eleven_role_cases() -> Vec<(ProcInfo, Role)> {
        vec![
            (
                info(
                    "python.exe",
                    r"D:\AI\ComfyUI\python_embeded\python.exe D:\AI\ComfyUI\ComfyUI\main.py",
                    r"D:\AI\ComfyUI\python_embeded\python.exe",
                ),
                Role::ComfyUi,
            ),
            (
                info(
                    "python.exe",
                    r"D:\AI\tools\tts_say.py --text привет",
                    r"D:\AI\tts-venv\Scripts\python.exe",
                ),
                Role::VoiceOver,
            ),
            (
                info("python.exe", "", r"D:\AI\tts-cosyvoice\Scripts\python.exe"),
                Role::VoiceTest,
            ),
            (
                info("python.exe", "", r"D:\AI\tts-chatterbox\Scripts\python.exe"),
                Role::VoiceTest,
            ),
            (
                info(
                    "python.exe",
                    r"D:\AI\tools\helper.py",
                    r"D:\AI\tools\python.exe",
                ),
                Role::Python,
            ),
            (
                info(
                    "ollama.exe",
                    "",
                    r"C:\Users\ollama\AppData\Programs\Ollama\ollama.exe",
                ),
                Role::Ollama,
            ),
            (
                info(
                    "pwsh.exe",
                    r"pwsh -File D:\AI\studio\worker.ps1",
                    r"C:\Windows\System32\WindowsPowerShell\v1.0\pwsh.exe",
                ),
                Role::LegacyQueue,
            ),
            (
                info(
                    "pwsh.exe",
                    r"pwsh -File D:\AI\studio\studio.ps1",
                    r"C:\Windows\System32\WindowsPowerShell\v1.0\pwsh.exe",
                ),
                Role::LegacyMenu,
            ),
            (
                info(
                    "blender.exe",
                    r"blender -b scene.blend",
                    r"D:\AI\Blender52\blender.exe",
                ),
                Role::Blender,
            ),
            (
                info(
                    "node.exe",
                    r"node D:\AI\remotion\index.ts",
                    r"C:\Program Files\nodejs\node.exe",
                ),
                Role::NodeRemotion,
            ),
            (
                info(
                    "ffmpeg.exe",
                    r"ffmpeg -i in.mp4 out.mp4",
                    r"C:\Program Files\ShareX\ffmpeg.exe",
                ),
                Role::Ffmpeg,
            ),
            (
                info(
                    "aistudio.exe",
                    r"aistudio.exe",
                    r"D:\AI\app\bin\aistudio.exe",
                ),
                Role::AiStudio,
            ),
        ]
    }

    #[test]
    fn all_eleven_roles_from_parity_map() {
        // parity-map:143 — все 11 ролей распознаются (каждая — своя ветка Procs.cs).
        let ai = r"D:\AI";
        let cases = eleven_role_cases();
        assert_eq!(cases.len(), 12, "11 ролей + ветка TTS-venv в одной роли");
        for (proc, expected) in cases {
            let got = classify(&proc, ai);
            assert_eq!(
                got.map(|(r, _)| r),
                Some(expected),
                "процесс {:?} cmd={:?} exe={:?}",
                proc.name,
                proc.command_line,
                proc.executable_path
            );
        }
    }

    #[test]
    fn rule_order_is_semantic() {
        // Порядок ветв — семантика (Procs.cs:53–71): точные правила раньше общих.
        let ai = r"D:\AI";
        // python.exe из AiRoot с main.py — ComfyUI, а НЕ Python (Procs.cs:56 до :60).
        let comfy = info(
            "python.exe",
            r"python D:\AI\ComfyUI\ComfyUI\main.py",
            r"D:\AI\python_embeded\python.exe",
        );
        assert_eq!(classify(&comfy, ai).map(|(r, _)| r), Some(Role::ComfyUi));
        // tts-venv из AiRoot — Озвучка, а НЕ Python (:57 до :60).
        let tts = info("python.exe", "", r"D:\AI\tts-venv\Scripts\python.exe");
        assert_eq!(classify(&tts, ai).map(|(r, _)| r), Some(Role::VoiceOver));
        // cosyvoice из AiRoot — Тест голоса, а НЕ Python (:58 до :60).
        let cosy = info("python.exe", "", r"D:\AI\tts-cosyvoice\python.exe");
        assert_eq!(classify(&cosy, ai).map(|(r, _)| r), Some(Role::VoiceTest));
    }

    #[test]
    fn ollama_variants_described() {
        // Procs.cs:61–63 — три «Что» для ollama.
        let server = info("ollama.exe", "", r"C:\ollama\ollama.exe");
        assert_eq!(
            classify(&server, r"D:\AI").map(|(_, w)| w),
            Some("сервер переписчика (ждёт запросов)")
        );
        let app = info("ollama app.exe", "", r"C:\ollama\ollama app.exe");
        assert_eq!(
            classify(&app, r"D:\AI").map(|(_, w)| w),
            Some("значок Ollama в трее — памяти почти не ест")
        );
        let runner = info(
            "ollama.exe",
            r"ollama runner --model gemma4:12b",
            r"C:\ollama\ollama.exe",
        );
        assert_eq!(
            classify(&runner, r"D:\AI").map(|(_, w)| w),
            Some("держит языковую модель в памяти")
        );
    }

    #[test]
    fn ai_root_follows_config_not_literal() {
        // Правило «Python» — от AiRoot из конфига: перенесли студию в E:\Studio —
        // python.exe из E:\Studio — «Python», а из D:\AI — уже нет.
        let moved = info("python.exe", "", r"E:\Studio\tools\x.py");
        assert_eq!(
            classify(&moved, r"E:\Studio").map(|(r, _)| r),
            Some(Role::Python)
        );
        assert_eq!(classify(&moved, r"D:\AI"), None);
    }

    #[test]
    fn unknown_processes_are_none() {
        // Чужие процессы (IDE/система/браузер) — не роли студии (Procs.cs:70).
        assert_eq!(
            classify(&info("chrome.exe", "", r"C:\chrome.exe"), r"D:\AI"),
            None
        );
        assert_eq!(
            classify(&info("pwsh.exe", "echo", r"C:\pwsh.exe"), r"D:\AI"),
            None
        );
        assert_eq!(
            classify(
                &info("node.exe", "server.js", r"C:\nodejs\node.exe"),
                r"D:\AI"
            ),
            None
        );
        assert_eq!(
            classify(
                &info("python.exe", "", r"C:\Python312\python.exe"),
                r"D:\AI"
            ),
            None
        );
    }

    #[test]
    fn case_insensitive_like_csharp() {
        // Procs.cs:22 — ToLowerInvariant: имя/командная строка в любом регистре.
        let up = info(
            "PYTHON.EXE",
            r"PYTHON D:\AI\COMFYUI\COMFYUI\MAIN.PY",
            r"D:\AI\COMFYUI\PYTHON_EMBEDED\PYTHON.EXE",
        );
        assert_eq!(classify(&up, r"D:\AI").map(|(r, _)| r), Some(Role::ComfyUi));
        let ollama = info("OLLAMA.EXE", "", r"C:\ollama\ollama.exe");
        assert_eq!(
            classify(&ollama, r"D:\AI").map(|(r, _)| r),
            Some(Role::Ollama)
        );
    }

    #[test]
    fn role_names_verbatim() {
        // Имена ролей — дословно parity-map:143 / Procs.cs (порядок — как в C#).
        let names: Vec<&str> = [
            Role::ComfyUi,
            Role::VoiceOver,
            Role::VoiceTest,
            Role::Python,
            Role::Ollama,
            Role::LegacyQueue,
            Role::LegacyMenu,
            Role::Blender,
            Role::NodeRemotion,
            Role::Ffmpeg,
            Role::AiStudio,
        ]
        .iter()
        .map(Role::as_str)
        .collect();
        assert_eq!(
            names,
            vec![
                "ComfyUI",
                "Озвучка",
                "Тест голоса",
                "Python",
                "Ollama",
                "Очередь (legacy)",
                "Меню (legacy)",
                "Blender",
                "Node/Remotion",
                "ffmpeg",
                "AI Studio"
            ]
        );
    }
}
