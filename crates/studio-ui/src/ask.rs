//! Pending-ask владельца (A2-UI): чистая модель баннера поверх guard фасада.
//!
//! Источник данных — `ReadFacade::guard()` (`studio_api::guard::Guard`): список
//! висящих запросов (`list_pending_asks`) читается в рендере окна в том же ритме,
//! что и остальные снимки фасада (секундный цикл окна), а решение владельца —
//! `resolve_pending`. Отдельного поллинга здесь нет и не нужно.
//!
//! Полные аргументы guard не хранит (только хеш + превью) — превью и показываем.

use studio_api::guard::{PendingAsk, PendingError};

/// Баннер нужен ровно когда список непуст (пустой — никакого элемента в окне).
#[must_use]
pub const fn banner_visible(asks: &[PendingAsk]) -> bool {
    !asks.is_empty()
}

/// Остаток срока ask-запроса на момент `now_ms` (мс от эпохи): «осталось N с»
/// или «истёк» (fail-closed на стороне guard: просроченный одобрить нельзя).
#[must_use]
pub fn deadline_text(ask: &PendingAsk, now_ms: u64) -> String {
    if ask.expires_at_ms <= now_ms {
        "срок истёк".to_string()
    } else {
        // Округляем вверх: «осталось 1 с» честнее, чем 0 при живых миллисекундах.
        let secs = (ask.expires_at_ms - now_ms).div_ceil(1000);
        format!("осталось {secs} с")
    }
}

/// Одна строка pending-запроса для владельца: актор, действие, превью, срок.
#[must_use]
pub fn pending_row_text(ask: &PendingAsk, now_ms: u64) -> String {
    format!(
        "{} · {} · {} · срок: {}",
        ask.actor,
        ask.action,
        ask.args_preview,
        deadline_text(ask, now_ms)
    )
}

/// Статус после решения владельца: успех — что решили и по какому действию;
/// отказ guard — дословно ([`PendingError`] Display: «уже решён», «истёк», …).
#[must_use]
pub fn resolve_status_text(result: &Result<PendingAsk, PendingError>) -> String {
    match result {
        Ok(ask) if ask.status == studio_api::guard::AskStatus::Approved => {
            format!("Разрешено: {} ({})", ask.action, ask.actor)
        }
        Ok(ask) => format!("Отклонено: {} ({})", ask.action, ask.actor),
        Err(err) => err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_api::guard::AskStatus;

    fn ask(id: &str, expires_at_ms: u64) -> PendingAsk {
        PendingAsk {
            id: id.to_string(),
            actor: "mcp".to_string(),
            action: "generate".to_string(),
            args_hash: "00".to_string(),
            args_preview: "Кот на подоконнике".to_string(),
            created_ms: 1_000,
            expires_at_ms,
            status: AskStatus::Pending,
        }
    }

    #[test]
    fn banner_visible_only_when_pending_nonempty() {
        assert!(!banner_visible(&[]), "пустой список — баннера нет");
        assert!(
            banner_visible(&[ask("ask-1", 121_000)]),
            "висящий запрос — баннер есть"
        );
    }

    #[test]
    fn row_text_shows_actor_action_preview_and_deadline() {
        let text = pending_row_text(&ask("ask-1", 121_000), 61_000);
        assert_eq!(
            text,
            "mcp · generate · Кот на подоконнике · срок: осталось 60 с"
        );
        assert_eq!(
            pending_row_text(&ask("ask-2", 60_000), 61_000),
            "mcp · generate · Кот на подоконнике · срок: срок истёк"
        );
    }

    #[test]
    fn resolve_status_is_outcome_or_verbatim_error() {
        let mut ok = ask("ask-1", 121_000);
        ok.status = AskStatus::Approved;
        assert_eq!(resolve_status_text(&Ok(ok)), "Разрешено: generate (mcp)");
        assert_eq!(
            resolve_status_text(&Err(PendingError::NotFound)),
            "запроса разрешения с таким id нет"
        );
    }
}
