//! Локальный импорт фото. Файлы неизменяемы, переключается только список пар.
//! Имена в хранилище выводятся из хешей. Внешние пути в очередь не попадают.
mod checkpoint;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;
use studio_core::custom_graph::prepare_photo_graph;
use studio_core::filelock::FileLock;
use studio_core::{BrokenEntry, Component, Recipe, Settings, lab::sha256_hex};

const DEFAULT_GRAPH: &str = include_str!("custom_photo/standard.json");
pub(crate) const PREFIX: &str = "custom-photo-";
const MAX_TEXT: u64 = 256 * 1024;
/// Кэш проверенных моделей на время сессии: ключ = (путь, длина, время
/// изменения). Файлы неизменяемы по контракту импорта (publish create-only);
/// смена len/mtime = подмена → ключ меняется → повторная проверка. Граница
/// угрозы: противник с правом записи в хранилище может подделать mtime — но
/// он может подменить файл и без кэша; кэш эту границу не расширяет
/// (решение 27.12.2026 в docs/decisions.md). Ёмкость ограничена: переполнение
/// очищает кэш (модели редки, повторная проверка дешевеет только на хите).
const VERIFY_CACHE_CAP: usize = 8;
type VerifyKey = (PathBuf, u64, Option<SystemTime>);

fn verify_cache() -> &'static Mutex<HashMap<VerifyKey, String>> {
    static CACHE: OnceLock<Mutex<HashMap<VerifyKey, String>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn cache_lock() -> std::sync::MutexGuard<'static, HashMap<VerifyKey, String>> {
    // Отравленный мьютекс кэша не ломает инвариант данных — берём содержимое.
    verify_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

// На Windows persist_noclobber вызывает Win32 напрямую. У длинного профиля
// оба пути должны быть в расширенном формате. Имя файла не разрешаем как ссылку.
fn publish_path(path: &Path) -> io::Result<PathBuf> {
    #[cfg(windows)]
    if let (Some(dir), Some(name)) = (path.parent(), path.file_name()) {
        return Ok(dir.canonicalize()?.join(name));
    }
    Ok(path.to_owned())
}

/// Публикуем без перезаписи чужого файла и без второй копии весов.
fn publish_new(temp: tempfile::TempPath, dest: &Path) -> Result<()> {
    temp.persist_noclobber(publish_path(dest)?)
        .map_err(|e| Error::Io(e.error))
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Bad(&'static str),
    #[error("Не удалось прочитать или сохранить файлы фото. Проверьте путь и доступ. {0}")]
    Io(#[from] io::Error),
    #[error("Повреждён JSON. Проверьте данные. {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Graph(#[from] studio_core::custom_graph::PhotoGraphError),
    #[error(transparent)]
    Lock(#[from] studio_core::filelock::LockError),
    #[error(transparent)]
    Patch(#[from] studio_core::PatchError),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Pair {
    model: String,
    graph: String,
    license: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    pairs: Vec<Pair>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Selection {
    pub preview_id: String,
    pub key: String,
    pub checkpoint: String,
    pub workflow: String,
    pub license: String,
}

// Единственный проверенный вариант CreativeML Open RAIL++-M.
// https://huggingface.co/stabilityai/stable-diffusion-xl-base-1.0/blob/main/sd_xl_base_1.0.safetensors
const SDXL_SHA: &str = "31e35c80fc4829d14f90153f4c74cd59c90b779f6afe05a74cd6120b893f7e5b";
const SDXL_FILE: &str = "sd_xl_base_1.0.safetensors";
const SDXL_LICENSE: &str = "OpenRAIL++-M";

/// Labels offered by the editor. The server checks the digest independently.
pub const MODEL_LICENSES: [&str; 5] = ["MIT", "Apache-2.0", "CC0", "свой", SDXL_LICENSE];

fn pair_license_ok(label: &str, digest: &str) -> bool {
    if digest == SDXL_SHA {
        return label == SDXL_LICENSE;
    }
    license_ok(label)
}

fn checkpoint_name(digest: &str) -> String {
    if digest == SDXL_SHA {
        SDXL_FILE.to_owned()
    } else {
        format!("ais-{digest}.safetensors")
    }
}

fn license_ok(label: &str) -> bool {
    matches!(label, "MIT" | "Apache-2.0" | "CC0" | "свой") && studio_core::license_ok(label)
}

impl Pair {
    fn checkpoint(&self) -> String {
        checkpoint_name(&self.model)
    }
    fn key(&self) -> String {
        let id = sha256_hex(format!("{}/{}/{}", self.model, self.graph, self.license).as_bytes());
        format!("{PREFIX}{id}")
    }
    fn selection(&self) -> Selection {
        Selection {
            preview_id: String::new(),
            key: self.key(),
            checkpoint: self.checkpoint(),
            workflow: format!("custom-photo/{}.json", self.graph),
            license: self.license.clone(),
        }
    }
    fn recipe(&self) -> Recipe {
        let current = self.selection();
        Recipe {
            key: current.key,
            title: "Фото · своя модель".into(),
            short: "SD".into(),
            label: "Своя модель".into(),
            sub: format!("Checkpoint {}…", &self.model[..10]),
            workflow: Some(current.workflow),
            uses: vec![Component {
                role: "рисует".into(),
                name: current.checkpoint.clone(),
                file: Some(format!("checkpoints/{}", current.checkpoint)),
                license: current.license,
                ..Component::default()
            }],
            ..Recipe::default()
        }
    }
}

fn base(s: &Settings) -> PathBuf {
    s.data_dir().join("custom-photo")
}
fn checkpoints(s: &Settings) -> PathBuf {
    s.comfy_root().join("models").join("checkpoints")
}

fn ensure_bound(s: &Settings) -> Result<()> {
    if !s.storage_available() {
        return Err(Error::Bad("Сначала подключите хранилище в AIS."));
    }
    Ok(())
}

fn reject_link(p: &Path) -> Result<()> {
    let meta = match p.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    #[cfg(windows)]
    let link = std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0;
    #[cfg(not(windows))]
    let link = meta.is_symlink();
    if link {
        return Err(Error::Bad(
            "Внутри папки импорта обнаружена ссылка. Выберите обычный каталог.",
        ));
    }
    Ok(())
}

fn check_path(s: &Settings, path: &Path) -> Result<()> {
    let root = Path::new(&s.ai_root);
    let rel = path
        .strip_prefix(root)
        .map_err(|_| Error::Bad("Путь выходит за пределы хранилища."))?;
    let mut at = root.to_owned();
    for component in rel.components() {
        if !matches!(component, std::path::Component::Normal(_)) {
            return Err(Error::Bad("Недопустимый путь импорта."));
        }
        at.push(component);
        reject_link(&at)?;
    }
    Ok(())
}

fn read_text(path: &Path) -> Result<String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(Error::Bad("Файл не найден. Проверьте путь."));
        }
        Err(e) => return Err(e.into()),
    };
    if !file.metadata()?.is_file() {
        return Err(Error::Bad("Выберите обычный JSON-файл."));
    }
    let mut text = String::new();
    file.take(MAX_TEXT + 1)
        .read_to_string(&mut text)
        .map_err(|e| {
            if e.kind() == io::ErrorKind::InvalidData {
                Error::Bad("Файл не является текстом UTF-8. Проверьте формат экспорта JSON.")
            } else {
                Error::Io(e)
            }
        })?;
    if text.len() as u64 > MAX_TEXT {
        return Err(Error::Bad(
            "JSON больше 256 КиБ. Проверьте формат экспорта.",
        ));
    }
    Ok(text)
}

fn registry(s: &Settings) -> Result<Registry> {
    ensure_bound(s)?;
    let path = base(s).join("index.json");
    check_path(s, &path)?;
    if !path.try_exists()? {
        return Ok(Registry::default());
    }
    let index: Registry = serde_json::from_str(&read_text(&path)?)?;
    let digest = |x: &str| {
        x.len() == 64
            && x.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    for pair in &index.pairs {
        if !digest(&pair.model)
            || !digest(&pair.graph)
            || !pair_license_ok(&pair.license, &pair.model)
        {
            return Err(Error::Bad(
                "Повреждён список локальных пар. Проверьте index.json.",
            ));
        }
    }
    Ok(index)
}

fn active(index: &Registry) -> Result<&Pair> {
    index.pairs.first().ok_or(Error::Bad(
        "Нет подключённой пары. Выберите модель и укажите лицензию.",
    ))
}

fn graph(s: &Settings, pair: &Pair) -> Result<String> {
    let path = base(s).join(format!("{}.json", pair.graph));
    check_path(s, &path)?;
    let text = read_text(&path)?;
    if sha256_hex(text.as_bytes()) != pair.graph
        || prepare_photo_graph(&text, &pair.checkpoint())? != text
    {
        return Err(Error::Bad(
            "Граф изменён после подключения. Проверьте оригинал и повторите импорт.",
        ));
    }
    Ok(text)
}

fn verify_model(s: &Settings, pair: &Pair) -> Result<()> {
    let path = checkpoints(s).join(pair.checkpoint());
    check_path(s, &path)?;
    let meta = match fs::metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(Error::Bad(
                "Файл модели не найден. Проверьте подключение или верните предыдущую пару.",
            ));
        }
        Err(e) => return Err(e.into()),
    };
    let key: VerifyKey = (path, meta.len(), meta.modified().ok());
    // Веса под исходным именем принадлежат пользователю, проверяем содержимое
    // при каждом запуске даже при неизменных размере и времени изменения.
    if pair.model != SDXL_SHA
        && let Some(hit) = cache_lock().get(&key).cloned()
    {
        return if hit == pair.model {
            Ok(())
        } else {
            Err(Error::Bad(
                "Содержимое модели изменилось. Файл сохранён без перезаписи.",
            ))
        };
    }
    let digest = checkpoint::inspect(&mut File::open(&key.0)?)?;
    if digest != pair.model {
        return Err(Error::Bad(
            "Содержимое модели изменилось. Файл сохранён без перезаписи.",
        ));
    }
    if pair.model == SDXL_SHA {
        return Ok(());
    }
    let mut cache = cache_lock();
    if cache.len() >= VERIFY_CACHE_CAP {
        cache.clear();
    }
    cache.insert(key, digest);
    Ok(())
}

fn find(s: &Settings, key: &str) -> Result<Pair> {
    registry(s)?
        .pairs
        .into_iter()
        .find(|p| p.key() == key)
        .ok_or(Error::Bad(
            "Выбранная пара не зарегистрирована. Проверьте хранилище.",
        ))
}

pub(crate) fn managed(recipe: &Recipe) -> bool {
    recipe
        .key
        .strip_prefix(PREFIX)
        .is_some_and(|id| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        && recipe
            .workflow
            .as_deref()
            .is_some_and(|wf| wf.starts_with("custom-photo/"))
}
pub(crate) fn verified_graph(s: &Settings, key: &str) -> Result<String> {
    let pair = find(s, key)?;
    let text = graph(s, &pair)?;
    verify_model(s, &pair)?;
    Ok(text)
}

pub(crate) fn archived_recipe(s: &Settings, key: &str) -> Option<Recipe> {
    let pair = find(s, key).ok()?;
    graph(s, &pair).ok()?;
    Some(pair.recipe())
}

/// Добавляет активную пару к базовым рецептам, не меняя recipes.json.
pub fn append_active(s: &Settings, recipes: &mut Vec<Recipe>, broken: &mut Vec<BrokenEntry>) {
    if !s.storage_available() {
        return;
    }
    let load = || -> Result<Option<Recipe>> {
        let index = registry(s)?;
        let Some(pair) = index.pairs.first() else {
            return Ok(None);
        };
        let path = checkpoints(s).join(pair.checkpoint());
        check_path(s, &path)?;
        if !path.is_file() {
            return Err(Error::Bad(
                "Нет файла модели. Проверьте подключение или верните предыдущую пару.",
            ));
        }
        graph(s, pair)?;
        if recipes.iter().any(|r| r.key == pair.key()) {
            return Err(Error::Bad("Ключ локального фото занят другим рецептом."));
        }
        Ok(Some(pair.recipe()))
    };
    match load() {
        Ok(Some(recipe)) => recipes.push(recipe),
        Ok(None) => {}
        Err(e) => broken.push(BrokenEntry {
            what: "Своя модель фото".into(),
            why: e.to_string(),
        }),
    }
}

fn lock(s: &Settings) -> Result<FileLock> {
    let dir = base(s);
    check_path(s, &dir)?;
    fs::create_dir_all(&dir)?;
    let journal = dir.join("filelock.log");
    reject_link(&journal)?;
    reject_link(&dir.join("index.json.lock"))?;
    Ok(FileLock::acquire(&dir.join("index.json"), &journal)?)
}

fn commit(s: &Settings, index: &Registry) -> Result<()> {
    let text = serde_json::to_vec(index)?;
    if text.len() as u64 > MAX_TEXT {
        return Err(Error::Bad(
            "Реестр пар заполнен. Предыдущий выбор сохранён.",
        ));
    }
    let dir = base(s);
    let temp = dir.join(format!("index-{}.tmp", nonce()));
    let mut file = File::create_new(&temp)?;
    let result = (|| -> io::Result<()> {
        file.write_all(&text)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, dir.join("index.json"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    Ok(result?)
}

// Создаём только свой новый файл. При отказе прежние файлы и указатель не меняются.
fn write_new(path: &Path, mut source: impl Read) -> Result<()> {
    let mut file = File::create_new(path)?;
    let result = io::copy(&mut source, &mut file).and_then(|_| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    Ok(result?)
}

fn nonce() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
fn publish(s: &Settings, pair: &Pair, source: &Path, text: &str) -> Result<()> {
    let dest = checkpoints(s).join(pair.checkpoint());
    check_path(s, &dest)?;
    if dest.try_exists()? {
        verify_model(s, pair)?;
    } else {
        fs::create_dir_all(checkpoints(s))?;
        let partial =
            s.data_dir()
                .join("partial")
                .join(format!("{}.{}.part", pair.checkpoint(), nonce()));
        check_path(s, &partial)?;
        fs::create_dir_all(s.data_dir().join("partial"))?;
        write_new(&partial, File::open(source)?)?;
        let partial = tempfile::TempPath::try_from_path(publish_path(&partial)?)?;
        if checkpoint::inspect(&mut File::open(&partial)?)? != pair.model {
            return Err(Error::Bad(
                "Модель менялась при копировании. Повторите импорт.",
            ));
        }
        publish_new(partial, &dest)?;
    }
    let wf = base(s).join(format!("{}.json", pair.graph));
    check_path(s, &wf)?;
    if !wf.try_exists()? {
        let tmp = base(s).join(format!("{}.part", nonce()));
        write_new(&tmp, text.as_bytes())?;
        publish_new(tempfile::TempPath::try_from_path(publish_path(&tmp)?)?, &wf)?;
    }
    graph(s, pair)?;
    Ok(())
}

fn choose_model(
    s: &Settings,
    current: Option<&Pair>,
    model: Option<&Path>,
    license: Option<&str>,
) -> Result<(PathBuf, String, String)> {
    if let Some(path) = model {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("safetensors"))
            || !path.is_file()
        {
            return Err(Error::Bad("Выберите обычный файл модели .safetensors."));
        }
        let label=license.filter(|v|*v==SDXL_LICENSE||license_ok(v)).ok_or(Error::Bad(
            "Укажите подтверждённую лицензию модели MIT, Apache-2.0, CC0, свой или OpenRAIL++-M для SDXL Base 1.0.",
        ))?;
        let digest = checkpoint::inspect(&mut File::open(path)?)?;
        if !pair_license_ok(label, &digest) {
            return Err(Error::Bad(
                "Лицензия OpenRAIL++-M доступна только для оригинального SDXL Base 1.0. Сверьте SHA-256 файла и лицензию.",
            ));
        }
        Ok((path.to_owned(), digest, label.into()))
    } else {
        if license.is_some() {
            return Err(Error::Bad("Лицензию указывают вместе с моделью."));
        }
        let pair = current.ok_or(Error::Bad("Для первого подключения выберите файл модели."))?;
        verify_model(s, pair)?;
        Ok((
            checkpoints(s).join(pair.checkpoint()),
            pair.model.clone(),
            pair.license.clone(),
        ))
    }
}

/// Проверка пары с пробной подстановкой. При apply переключает активный рецепт.
///
/// # Errors
/// Ошибка источников, настроек или записи сохраняет старый выбор.
pub fn select(
    s: &Settings,
    model: Option<&Path>,
    workflow: Option<&Path>,
    license: Option<&str>,
    apply: bool,
) -> Result<Selection> {
    select_inner(s, model, workflow, license, apply, None)
}

/// Подключает ровно ту пару, которую пользователь проверил ранее.
///
/// # Errors
/// Отказ при смене источника, хранилища или выбора в другом окне.
pub fn apply_checked(
    s: &Settings,
    model: Option<&Path>,
    workflow: Option<&Path>,
    license: Option<&str>,
    expected: &str,
) -> Result<Selection> {
    select_inner(s, model, workflow, license, true, Some(expected))
}

fn select_inner(
    s: &Settings,
    model: Option<&Path>,
    workflow: Option<&Path>,
    license: Option<&str>,
    apply: bool,
    expected: Option<&str>,
) -> Result<Selection> {
    ensure_bound(s)?;
    if model.is_none() && workflow.is_none() {
        return Err(Error::Bad("Выберите модель или граф."));
    }
    let mut index = registry(s)?;
    let current = index.pairs.first();
    let raw = if let Some(path) = workflow {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            || !path.is_file()
        {
            return Err(Error::Bad("Нужен файл .json в формате API ComfyUI."));
        }
        read_text(path)?
    } else if let Some(pair) = current {
        graph(s, pair)?
    } else {
        DEFAULT_GRAPH.into()
    };
    let (source, model, license) = choose_model(s, current, model, license)?;
    let text = prepare_photo_graph(&raw, &checkpoint_name(&model))?;
    let mut probe = studio_core::parse_workflow(&text)?;
    studio_core::set_prompt(&mut probe, "Проба")?;
    studio_core::set_everywhere(&mut probe, "seed", &serde_json::json!(42));
    let pair = Pair {
        model,
        graph: sha256_hex(text.as_bytes()),
        license,
    };
    let mut report = pair.selection();
    report.preview_id = sha256_hex(&serde_json::to_vec(&(&s.ai_root, &index, &pair))?);
    if expected.is_some_and(|id| id != report.preview_id) {
        return Err(Error::Bad(
            "Изменились файлы или активная пара. Повторите проверку.",
        ));
    }
    if apply {
        let _guard = lock(s)?;
        if registry(s)?.pairs != index.pairs {
            return Err(Error::Bad(
                "Выбор изменился в другом окне. Повторите проверку.",
            ));
        }
        publish(s, &pair, &source, &text)?;
        if index.pairs.first() != Some(&pair) {
            index.pairs.retain(|p| p != &pair);
            index.pairs.insert(0, pair.clone());
            commit(s, &index)?;
        }
    }
    Ok(report)
}

/// # Errors
/// Возвращает ошибку, если активная пара отсутствует или повреждена.
pub fn status(s: &Settings) -> Result<Selection> {
    let index = registry(s)?;
    let pair = active(&index)?;
    graph(s, pair)?;
    verify_model(s, pair)?;
    Ok(pair.selection())
}

/// # Errors
/// Не переключается, если предыдущая пара недоступна.
pub fn rollback(s: &Settings) -> Result<Selection> {
    ensure_bound(s)?;
    let _guard = lock(s)?;
    let mut index = registry(s)?;
    let prev = index
        .pairs
        .get(1)
        .ok_or(Error::Bad("Нет предыдущей пары."))?;
    graph(s, prev)?;
    verify_model(s, prev)?;
    index.pairs.swap(0, 1);
    commit(s, &index)?;
    Ok(active(&index)?.selection())
}
