//! Песочница входных файлов — `InProject` (Program.cs:216–225; parity-map:14,30–32,62).
//!
//! Текст файла промпта/урока/доп. материала уходит в промпт LLM — разрешены только файлы
//! корня студии (`AiRoot`, пример значения `D:\AI`) и папок зарегистрированных проектов
//! (`folder`/`outputRoot` в projects.json). Ссылка (симлинк/junction) разрешается в конечную
//! цель, но не компоненты пути. Референс-картинка (`image`) вне песочницы намеренно — выбор
//! владельца из любой папки (known-bugs Р30; Program.cs:214–215).
//!
//! Чистая логика (studio-core): ФС не читается. Факты о диске приходят параметрами от
//! вызывающей стороны (задача 3.4 подключит конфиг и реальные проверки существования):
//! [`FsFacts`] — существует ли файл, куда ведёт симлинк/junction. В тестах — временный
//! каталог (`std::env::temp_dir`), вне `src/`.

use std::path::{Component, Path, PathBuf};

/// Факты о файловой системе для проверки песочницы (Program.cs:218–219).
///
/// Вызывающая сторона (3.4) реализует их через `File.Exists` и
/// `File.ResolveLinkTarget(full, true)`; в тестах — временный каталог.
pub trait FsFacts {
    /// C#: `File.Exists(p)` (Program.cs:243/251).
    fn exists(&self, path: &Path) -> bool;

    /// C#: `File.ResolveLinkTarget(full, true)` — конечная цель ссылки (симлинк/junction),
    /// рекурсивно. Нет файла или не реперс-точка → `None` (Program.cs:219: «проверяем как есть»).
    fn resolve_link_target(&self, path: &Path) -> Option<PathBuf>;
}

/// Реестр проектов — корни песочницы (`projects.json`: Projects.cs). В `BuildJob` используется
/// только [`Project::roots`] (Program.cs:221–223); остальные поля — для последующих задач.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Project {
    pub id: String,
    pub name: String,
    /// Рабочая папка проекта (projects.json `folder`; пусто — не корень песочницы).
    pub folder: String,
    /// Папка результатов проекта (`outputRoot`; пусто — общая output, не корень здесь).
    pub output_root: String,
    /// Подмешивать правила бренда (Projects.cs:90 `Brand`).
    pub brand: bool,
    /// Приписка проекта к промпту (Projects.cs:89 `Style`).
    pub style: String,
}

impl Project {
    /// Корни песочницы проекта: непустые `folder` и `outputRoot` (Program.cs:222–223:
    /// `is { Length: > 0 }` — пустая строка корнем НЕ является).
    #[must_use]
    pub fn roots(&self) -> Vec<&str> {
        let mut v = Vec::new();
        if !self.folder.is_empty() {
            v.push(self.folder.as_str());
        }
        if !self.output_root.is_empty() {
            v.push(self.output_root.as_str());
        }
        v
    }
}

/// Нормализация пути как `Path.GetFullPath` (Program.cs:218): `..`/`.` сворачиваются,
/// относительный путь резолвится от текущего каталога процесса. На Windows — case-insensitive.
///
/// Отличие от C#: UNC-корень (`\\server\share`) .NET нормализует в `\\?\UNC\...`; здесь UNC
/// сохраняется как есть (в песочнице не встречается; UNKNOWN зафиксирован в отчёте 3.2).
#[must_use]
pub fn full_path(p: &str) -> PathBuf {
    let path = Path::new(p);
    if path.is_absolute() {
        normalize(path)
    } else {
        normalize(&current_dir().join(path))
    }
}

/// Текущий каталог процесса (C#: база `Path.GetFullPath` для относительных путей).
#[must_use]
pub fn current_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Свёртка `.`/`..` без обращения к ФС: компоненты пути, как их хранит .NET после `GetFullPath`.
///
/// «..» сворачивает только обычный компонент поверх якоря (префикс + корень: диск `D:\`
/// или UNC-шара `\\server\share` — якорь `pop()`-ом не съедается, иначе `..` у шары уносил
/// бы саму шару). У корня абсолютного пути «..» отбрасывается молча, как в C#
/// (`D:\..` → `D:\`, `\\server\share\..` → `\\server\share\`); у относительного пути —
/// сохраняется (`..\x`, `a\..\..\x` → `..\x`), иначе относительный путь фабриковал бы
/// выход за свой же старт. Прежний `if !out.pop() { push("..") }` пушил «..» и у корня
/// диска (pop корня = false), вопреки этому комментарию.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    // Обычных компонентов поверх якоря: только их «..» вправе сворачивать.
    let mut depth = 0usize;
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if depth > 0 {
                    out.pop();
                    depth -= 1;
                } else if !path.has_root() {
                    // Относительный путь: ведущий «..» — значим, сохраняем.
                    out.push("..");
                }
                // У абсолютного (есть корень: диск или UNC-шара) — отбросить.
            }
            Component::Normal(_) => {
                out.push(comp.as_os_str());
                depth += 1;
            }
            // Prefix (диск/UNC) и RootDir — якорь, depth не трогаем.
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Проверка песочницы: `Under(root, full)` — Program.cs:220 дословно.
///
/// ```text
/// bool Under(string root) => root.Length > 0
///     && full.StartsWith(Path.GetFullPath(root).TrimEnd(DirectorySeparatorChar) + DirectorySeparatorChar,
///                        StringComparison.OrdinalIgnoreCase);
/// ```
///
/// Пустой корень — НЕ песочница (`root.Length > 0`); хвостовой разделитель корня срезан
/// (`TrimEnd`), поэтому префикс проверяется по границе каталога: `D:\AIfake` вне `D:\AI`.
#[must_use]
pub fn under(root: &str, full: &Path) -> bool {
    if root.is_empty() {
        return false;
    }
    // Хвостовой разделитель корня срезан (C# TrimEnd: PathCheck.cs:12 —
    // `GetFullPath(root).TrimEnd(sep) + sep`, StartsWith(canonical)). Здесь эквивалент
    // принятой в under() форме «префикс + граница-разделитель»: сравниваем со срезанным
    // корнем и требуем разделитель сразу за ним — тот же результат, что StartsWith
    // (TrimEnd + sep). Корневые формы при этом сохраняются именно границей: для корня
    // диска `D:\` срез даёт `D:`, и следующий байт абсолютного пути обязан быть «\»
    // (C#-канон напечатал бы обратно `D:\`); для UNC-шары `\\server\share\` срез —
    // `\\server\share`, граница — тот же разделитель. Без среза корень `D:\` никогда не
    // совпадал: байт за префиксом у файла — имя, а не разделитель.
    let r = full_path(root);
    let Some(r) = r.to_str() else { return false };
    let r = r.trim_end_matches(['\\', '/']);
    // Корень из одних разделителей («\», «\\») после среза пуст: путь с него
    // начинаться не может быть песочницей — fail-closed (ревью волны 4, MINOR).
    if r.is_empty() {
        return false;
    }
    let Some(f) = full.to_str() else { return false };
    // OrdinalIgnoreCase — StringComparison.OrdinalIgnoreCase (Program.cs:220). Байтовое
    // сравнение (не срез str по индексу): срез String паникует на не-char-boundary, а C#
    // StartsWith не паникует никогда (M1; путь из payload может содержать CJK и т.п.).
    let rb = r.as_bytes();
    let fb = f.as_bytes();
    fb.len() > rb.len() && fb[..rb.len()].eq_ignore_ascii_case(rb) && fb[rb.len()] == b'\\'
}

/// Песочница входного файла: [`FsFacts`] + `AiRoot` + корни проектов (Program.cs:216–225).
#[derive(Debug, Clone)]
pub struct Sandbox<'a, F: ?Sized> {
    pub facts: &'a F,
    /// Корень студии (`s.AiRoot`; пример значения `D:\AI` — в коде приходит от вызывающего).
    pub ai_root: &'a str,
    /// Зарегистрированные проекты (projects.json): их `folder`/`outputRoot` — корни песочницы.
    pub projects: &'a [Project],
}

impl<F: FsFacts + ?Sized> Sandbox<'_, F> {
    /// C# `InProject(p)` (Program.cs:216–225): полный путь файла, если он в песочнице, иначе
    /// `None`. Порядок дословно: `GetFullPath` → `ResolveLinkTarget(true)` (конечная цель ссылки,
    /// НЕ компоненты пути; ошибки — «проверяем как есть») → Under(AiRoot) || Under(folder |
    /// outputRoot) каждого проекта.
    #[must_use]
    pub fn in_project(&self, p: &str) -> Option<PathBuf> {
        let mut full = full_path(p);
        if let Some(link) = self.facts.resolve_link_target(&full) {
            full = full_path(&link.to_string_lossy());
        }
        let in_sandbox = under(self.ai_root, &full)
            || self
                .projects
                .iter()
                .any(|j| j.roots().iter().any(|root| under(root, &full)));
        if in_sandbox { Some(full) } else { None }
    }

    /// C#: `File.Exists(pfile)` перед проверкой песочницы (Program.cs:243/251).
    #[must_use]
    pub fn file_exists(&self, p: &str) -> bool {
        self.facts.exists(Path::new(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// Тестовые факты о ФС: существует ли файл (по реальному временному каталогу) +
    /// симлинк-таблица. Мок НЕ подменяет логику песочницы — только факты диска, которых
    /// в чистой логике быть не может (AGENTS.md studio-core: «во время тестов можно
    /// использовать временный каталог»).
    struct TmpFacts {
        links: Vec<(PathBuf, PathBuf)>,
    }

    impl TmpFacts {
        fn new() -> Self {
            Self { links: Vec::new() }
        }
        /// Временный каталог задачи (уникальный — параллельные тесты не мешают друг другу).
        fn dir(tag: &str) -> PathBuf {
            let d = std::env::temp_dir()
                .join(format!("studio-core-sandbox-{}-{tag}", std::process::id()));
            fs::create_dir_all(&d).expect("временный каталог создаётся");
            d
        }
    }

    impl FsFacts for TmpFacts {
        fn exists(&self, path: &Path) -> bool {
            path.exists()
        }
        fn resolve_link_target(&self, path: &Path) -> Option<PathBuf> {
            self.links
                .iter()
                .find(|(from, _)| from == path)
                .map(|(_, to)| to.clone())
        }
    }

    #[test]
    fn under_basic_prefix_and_boundary() {
        // Program.cs:220 дословно: префикс + разделитель; OrdinalIgnoreCase.
        assert!(under(r"D:\AI", Path::new(r"D:\AI\app\prompts\x.md")));
        assert!(under(r"d:\ai", Path::new(r"D:\AI\app\x.md")), "IgnoreCase");
        // Хвостовой разделитель корня срезается (TrimEnd).
        assert!(under(r"D:\AI\", Path::new(r"D:\AI\app\x.md")));
        // Граница каталога: «D:\AIfake» — НЕ внутри «D:\AI».
        assert!(!under(r"D:\AI", Path::new(r"D:\AIfake\x.md")));
        // Сам корень без вложенного файла — не «внутри» (StartsWith(root + sep)).
        assert!(!under(r"D:\AI", Path::new(r"D:\AI")));
        // Пустой корень — не песочница (root.Length > 0).
        assert!(!under("", Path::new(r"D:\AI\x.md")));
        // Граница каталога: «D:\AI2» — НЕ внутри «D:\AI».
        assert!(!under(r"D:\AI", Path::new(r"D:\AI2\x.md")));
    }

    #[test]
    fn under_disk_root() {
        // Корень диска: C#-канон TrimEnd+sep печатает форму обратно (`D:\` → `D:` + `\`),
        // поэтому любой путь этого диска внутри; раньше байт за префиксом `D:\` был именем
        // и совпадения не случалось никогда.
        assert!(under(r"D:\", Path::new(r"D:\a\b")));
        // Trailing-разделители корня (в т.ч. двойной) срезаются так же.
        assert!(under(r"D:\\", Path::new(r"D:\a\b")));
        // Вырожденный случай эталона: канон корня диска `TrimEnd+sep` печатает саму форму
        // `D:\`, поэтому StartsWith(канон) для самого `D:\` — true (в отличие от обычного
        // корня `D:\AI`, где сам корень вне — PathCheck.cs:12).
        assert!(under(r"D:\", Path::new(r"D:\")));
        // Другой диск не совпадает.
        assert!(!under(r"D:\", Path::new(r"C:\a\b")));
        // Корень из одних разделителей после среза пуст — fail-closed, не «всё внутри».
        assert!(!under(r"\", Path::new(r"\a\b")));
        assert!(!under(r"\\", Path::new(r"\a\b")));
    }

    #[test]
    fn under_unc_share_root() {
        // UNC-шара как корень: граница — разделитель после имени шары; trailing «\» срезан.
        assert!(under(
            r"\\server\share",
            Path::new(r"\\server\share\dir\file.md")
        ));
        assert!(under(
            r"\\server\share\",
            Path::new(r"\\server\share\dir\file.md")
        ));
        // Граница каталога: «share2» — не та шара.
        assert!(!under(
            r"\\server\share",
            Path::new(r"\\server\share2\file.md")
        ));
    }

    #[test]
    fn full_path_collapses_dots() {
        // Path.GetFullPath: «..»/«.» сворачиваются.
        let d = TmpFacts::dir("fullpath");
        let p = format!(r"{}\sub\..\x.md", d.display());
        assert_eq!(full_path(&p), d.join("x.md"));
        // Относительный путь резолвится от current_dir.
        let rel = full_path("relative\\x.txt");
        assert!(rel.is_absolute());
    }

    #[test]
    fn normalize_parent_at_root_discarded_relative_kept() {
        // Абсолютный путь, «..» у корня диска: отбрасывается (C# GetFullPath: D:\.. → D:\);
        // прежний код пушил «..» («D:\..\x») вопреки комментарию.
        assert_eq!(
            normalize(Path::new(r"D:\..\x.md")),
            PathBuf::from(r"D:\x.md")
        );
        assert_eq!(
            normalize(Path::new(r"D:\a\..\..\x.md")),
            PathBuf::from(r"D:\x.md")
        );
        assert_eq!(normalize(Path::new(r"D:\..\..")), PathBuf::from(r"D:\"));
        // Тот же случай через публичный full_path.
        assert_eq!(full_path(r"D:\..\x.md"), PathBuf::from(r"D:\x.md"));
        // Корень без диска («\..\x» — от текущего диска): «..» у корня тоже отбросить.
        assert_eq!(normalize(Path::new(r"\..\x.md")), PathBuf::from(r"\x.md"));
        // UNC: «..» у шары НЕ съедает саму шару (якорь pop() не трогает).
        assert_eq!(
            normalize(Path::new(r"\\server\share\..\x.md")),
            PathBuf::from(r"\\server\share\x.md")
        );
        assert_eq!(
            normalize(Path::new(r"\\server\share\dir\..\..\x.md")),
            PathBuf::from(r"\\server\share\x.md")
        );
        assert_eq!(
            full_path(r"\\server\share\..\x.md"),
            PathBuf::from(r"\\server\share\x.md")
        );
        // Относительный путь: ведущий «..» сохраняется (иначе путь молча «поднимется»
        // в старт и покажет не тот файл).
        assert_eq!(normalize(Path::new(r"..\x.md")), PathBuf::from(r"..\x.md"));
        assert_eq!(
            normalize(Path::new(r"..\..\x.md")),
            PathBuf::from(r"..\..\x.md")
        );
        assert_eq!(
            normalize(Path::new(r"a\..\..\x.md")),
            PathBuf::from(r"..\x.md")
        );
        // Обычная свёртка поверх якоря не пострадала.
        assert_eq!(
            normalize(Path::new(r"D:\a\b\..\c.md")),
            PathBuf::from(r"D:\a\c.md")
        );
    }

    #[test]
    fn full_path_unc_string_collapses_dots() {
        // A5 (13.12.2026): UNC-строки в песочнице не встречаются, но
        // нормализация обязана быть чисто строковой и предсказуемой:
        // `..` в UNC-пути сворачивается через границу шары, префикс
        // `\\server\share` сохраняется как есть (отличие от C#
        // `\\?\UNC\...` зафиксировано в доке full_path).
        assert_eq!(
            full_path(r"\\server\share\dir\..\file.md"),
            PathBuf::from(r"\\server\share\file.md")
        );
        assert_eq!(
            full_path(r"\\server\share\.\dir\file.md"),
            PathBuf::from(r"\\server\share\dir\file.md")
        );
        // `under` поверх UNC-корня с нормализацией входной строки вызывающим:
        // full_path UNC-пути внутри шары → внутри; соседняя шара → вне.
        assert!(under(
            r"\\server\share",
            &full_path(r"\\server\share\dir\..\file.md")
        ));
        assert!(!under(
            r"\\server\share",
            &full_path(r"\\other\share\file.md")
        ));
    }

    #[test]
    fn in_project_accepts_ai_root_and_project_roots() {
        let facts = TmpFacts::new();
        let proj_folder = TmpFacts::dir("proj");
        let projects = [Project {
            id: "p".to_string(),
            name: "P".to_string(),
            folder: proj_folder.to_string_lossy().to_string(),
            output_root: String::new(), // пустой outputRoot — НЕ корень (Program.cs:222)
            brand: false,
            style: String::new(),
        }];
        let sb = Sandbox {
            facts: &facts,
            ai_root: r"D:\AI",
            projects: &projects,
        };
        assert!(sb.in_project(r"D:\AI\app\prompts\x.md").is_some());
        assert!(
            sb.in_project(&proj_folder.join("lesson\\doc.md").to_string_lossy())
                .is_some()
        );
        // Вне AiRoot и вне проектов — отказ.
        assert!(sb.in_project(r"C:\Users\someone\x.md").is_none());
        // Пустой outputRoot проекта не открывает корень (иначе «» совпал бы со всем).
        let projects2 = [Project {
            id: "p".to_string(),
            name: "P".to_string(),
            folder: String::new(),
            output_root: String::new(),
            brand: false,
            style: String::new(),
        }];
        let sb2 = Sandbox {
            facts: &facts,
            ai_root: r"D:\AI",
            projects: &projects2,
        };
        assert!(sb2.in_project(r"C:\anywhere\x.md").is_none());
    }

    #[test]
    fn in_project_resolves_link_to_final_target() {
        // Program.cs:219: ResolveLinkTarget(true) — конечная цель; компоненты пути НЕ считаются.
        let mut facts = TmpFacts::new();
        let outside = TmpFacts::dir("outside");
        let inside = TmpFacts::dir("inside");
        // Ссылка «внутри песочницы», ведущая ВНЕ — отказ по конечной цели.
        let link_in = inside.join("link.md");
        let target_out = outside.join("secret.md");
        facts.links.push((link_in.clone(), target_out));
        let projects: [Project; 0] = [];
        {
            let sb = Sandbox {
                facts: &facts,
                ai_root: r"D:\AI",
                projects: &projects,
            };
            assert!(
                sb.in_project(&link_in.to_string_lossy()).is_none(),
                "ссылка внутри песочницы на файл вне — отказ (конечная цель)"
            );
        }
        // Ссылка ВНЕ песочницы, ведущая ВНУТРЬ — ок по конечной цели. AiRoot = внутри-каталог:
        // ссылка лежит вне (outside), а её конечная цель — внутри песочницы.
        let link_out = outside.join("innocent.md");
        let target_in = inside.join("real.md");
        facts.links.push((link_out.clone(), target_in));
        let sb = Sandbox {
            facts: &facts,
            ai_root: &inside.to_string_lossy(),
            projects: &projects,
        };
        assert!(sb.in_project(&link_out.to_string_lossy()).is_some());
    }

    #[test]
    fn under_non_ascii_paths_do_not_panic() {
        // M1: срез str по байтовому индексу паникует на не-char-boundary; C# StartsWith —
        // никогда. Путь из payload (CLI/MCP) может содержать CJK/арабский на позиции среза.
        // ASCII-контроль → false без паники; не-ASCII путь против ASCII-корня → false БЕЗ паники.
        assert!(!under(r"D:\AI", Path::new("D:\\漢字\\prompt.md")));
        assert!(!under(r"D:\AI", Path::new("D:\\а\\b\\c.md")));
        // Не-ASCII путь ВСЁ РАВНО внутри корня (корень тоже с CJK) → true.
        assert!(under(r"D:\漢字", Path::new(r"D:\漢字\app\промпт.md")));
        // Граница каталога сохраняется и для не-ASCII: «D:\AI漢» вне «D:\AI».
        assert!(!under(r"D:\AI", Path::new("D:\\AI漢\\x.md")));
    }

    #[test]
    fn in_project_returns_full_path() {
        // C#: возвращает `full` (нормализованный путь), не исходную строку.
        let facts = TmpFacts::new();
        let projects: [Project; 0] = [];
        let sb = Sandbox {
            facts: &facts,
            ai_root: r"D:\AI",
            projects: &projects,
        };
        assert_eq!(
            sb.in_project(r"D:\AI\app\..\app\prompts\x.md").as_deref(),
            Some(Path::new(r"D:\AI\app\prompts\x.md"))
        );
    }
}
