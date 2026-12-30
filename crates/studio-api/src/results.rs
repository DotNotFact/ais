//! Идентичность версии задают задача и порядковый номер выхода.
//! Имя файла и тема могут меняться. Доступ к файлу по-прежнему проверяет песочница.
use crate::{QueueItem, QueueRow, QueueSnapshot};
use studio_core::lab::sha256_hex;

pub(crate) fn result_ids(item: &QueueItem) -> Vec<String> {
    (0..item.files.len())
        .map(|slot| {
            let identity = serde_json::json!(["ais-result-v1", item.id, item.added, slot]);
            sha256_hex(identity.to_string().as_bytes())
        })
        .collect()
}

/// Представление заимствует исходные параметры из снимка, без копирования брифа.
#[derive(Debug)]
pub struct ResultVersion<'a> {
    pub id: &'a str,
    pub job: &'a QueueRow,
    pub path: &'a str,
}

impl ResultVersion<'_> {
    /// Копия настроек для редактирования. Не наследует ключ доставки или запуск.
    #[must_use]
    pub fn draft(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        let mut draft = self.job.payload.as_object()?.clone();
        for field in ["request_id", "start", "auto"] {
            draft.remove(field);
        }
        draft.insert("enqueue".into(), true.into());
        Some(draft)
    }
}

impl QueueSnapshot {
    /// Одна версия на каждый выход задачи, в порядке очереди.
    pub fn results(&self) -> impl Iterator<Item = ResultVersion<'_>> {
        self.rows.iter().flat_map(|job| {
            job.result_ids
                .iter()
                .zip(&job.files)
                .map(move |(id, path)| ResultVersion { id, job, path })
        })
    }

    /// Получение версии не открывает файл и не запускает повтор.
    #[must_use]
    pub fn result(&self, id: &str) -> Option<ResultVersion<'_>> {
        self.results().find(|version| version.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_ignores_path_and_topic_but_separates_jobs_and_outputs() {
        let mut job = QueueItem::new(
            "one".into(),
            None,
            String::new(),
            serde_json::json!({"topic":"урок"}),
            String::new(),
            false,
            "today".into(),
        );
        job.files = vec!["a.png".into(), "b.png".into()];
        let first = result_ids(&job);
        assert_ne!(first[0], first[1]);
        job.payload["topic"] = "rename".into();
        job.files[0] = "moved.png".into();
        assert_eq!(first, result_ids(&job));
        job.id = "two".into();
        assert_ne!(first, result_ids(&job));
    }
}
