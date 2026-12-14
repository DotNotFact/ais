//! Бюджет задачи: потолки токенов, времени и денег с резервированием.
//!
//! Дизайн из независимого разбора (`istok-pack\tasks\08-frontier-review-todo.md`, F9):
//! проверка «после ответа» не удерживает предел для длинного запроса и двух воркеров,
//! поэтому вводится резерв ДО вызова:
//!
//! ```text
//! remaining = limit - settled - reserved
//! admit     = estimate_max <= remaining AND now < work_deadline
//! reserve(task_id, call_id, tokens_upper, cost_upper)  // атомарно
//! settle_once(call_id, actual_usage)                    // ровно один раз
//! release(call_id)                                     // вызов не состоялся
//! ```
//!
//! Инварианты:
//! * деньги - ЦЕЛЫЕ микроединицы валюты (не `f64`: 0.1 + 0.2 != 0.3);
//! * `remaining` никогда не отрицательна (насыщение в ноль);
//! * резерв, оставшийся после падения между отправкой и записью, НЕ исчезает сам:
//!   его снимает только явный `release`/`settle` после сверки;
//! * `settle_once` дважды на один вызов - ошибка (двойной callback не удваивает счёт);
//! * `max_seconds == 0` - время не ограничено; иначе дедлайн от монотонных часов
//!   [`Instant`] с момента принятия задачи (не от системного времени).

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};
use thiserror::Error;

/// Потолки одной задачи. Ноль в поле - «без ограничения» для времени;
/// для токенов и денег ноль означает «ничего нельзя» (строгий режим).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Budget {
    pub max_tokens: u64,
    pub max_micro_usd: u64,
    pub max_seconds: u64,
}

/// Верхняя оценка одного вызова модели (резерв).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reservation {
    pub tokens_upper: u64,
    pub micro_usd_upper: u64,
}

impl Budget {
    /// Дедлайн работы: `start + max_seconds`; `None` при нуле (без ограничения).
    #[must_use]
    pub fn deadline(self, start: Instant) -> Option<Instant> {
        (self.max_seconds > 0).then(|| start + Duration::from_secs(self.max_seconds))
    }
}

/// Вердикт допуска вызова.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admit {
    Allowed,
    TokenLimit,
    MoneyLimit,
    Deadline,
}

/// Ошибки учёта резервов.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BudgetError {
    /// Вызов с таким id уже резервирован (или уже был).
    #[error("вызов «{0}» уже зарезервирован")]
    AlreadyReserved(String),
    /// Нет резерва с таким id (уже снят или не было).
    #[error("нет резерва вызова «{0}»")]
    UnknownCall(String),
    /// Факт по вызову уже записан - второй callback не учитывается.
    #[error("по вызову «{0}» факт уже записан (двойной callback)")]
    AlreadySettled(String),
}

/// Журнал бюджета одной задачи: резервы, факт и дедлайн.#[derive(Debug)]
pub struct BudgetLedger {
    budget: Budget,
    deadline: Instant,
    reserved: BTreeMap<String, Reservation>,
    settled_ids: BTreeSet<String>,
    settled_tokens: u64,
    settled_micro_usd: u64,
}

impl BudgetLedger {
    /// Журнал на задачу: дедлайн считается от `now` монотонным `Instant`.
    #[must_use]
    pub fn new(budget: Budget, now: Instant) -> Self {
        Self {
            budget,
            deadline: now + Duration::from_secs(budget.max_seconds),
            reserved: BTreeMap::new(),
            settled_ids: BTreeSet::new(),
            settled_tokens: 0,
            settled_micro_usd: 0,
        }
    }

    /// Потолки задачи.
    #[must_use]
    pub const fn budget(&self) -> Budget {
        self.budget
    }

    /// Дедлайн работы (монотонные часы).
    #[must_use]
    pub const fn work_deadline(&self) -> Instant {
        self.deadline
    }

    /// Остаток: (токены, микроединицы). Никогда не отрицательный.
    #[must_use]
    pub fn remaining(&self) -> (u64, u64) {
        let reserved_tokens: u64 = self.reserved.values().map(|r| r.tokens_upper).sum();
        let reserved_micro: u64 = self.reserved.values().map(|r| r.micro_usd_upper).sum();
        (
            self.budget
                .max_tokens
                .saturating_sub(self.settled_tokens)
                .saturating_sub(reserved_tokens),
            self.budget
                .max_micro_usd
                .saturating_sub(self.settled_micro_usd)
                .saturating_sub(reserved_micro),
        )
    }

    /// Допускать ли вызов с оценкой `estimate` в момент `now`.
    #[must_use]
    pub fn admit(&self, estimate: Reservation, now: Instant) -> Admit {
        if self.budget.max_seconds > 0 && now >= self.deadline {
            return Admit::Deadline;
        }
        let (tokens, micro) = self.remaining();
        if estimate.tokens_upper > tokens {
            return Admit::TokenLimit;
        }
        if estimate.micro_usd_upper > micro {
            return Admit::MoneyLimit;
        }
        Admit::Allowed
    }

    /// Атомарно (в одном потоке-владельце): проверить допуск и записать резерв.
    ///
    /// # Errors
    ///
    /// [`BudgetError::AlreadyReserved`] - id уже резервировался.
    pub fn reserve(
        &mut self,
        call_id: &str,
        estimate: Reservation,
        now: Instant,
    ) -> Result<Admit, BudgetError> {
        if self.reserved.contains_key(call_id) || self.settled_ids.contains(call_id) {
            return Err(BudgetError::AlreadyReserved(call_id.to_owned()));
        }
        let verdict = self.admit(estimate, now);
        if verdict == Admit::Allowed {
            self.reserved.insert(call_id.to_owned(), estimate);
        }
        Ok(verdict)
    }

    /// Записать факт ровно один раз: резерв снимается, факт добавляется.
    ///
    /// Факт может превысить резерв (usage больше верхней оценки) - тогда
    /// остаток просто станет нулевым; это честнее, чем скрыть перерасход.
    ///
    /// # Errors
    ///
    /// [`BudgetError::UnknownCall`] - резерва нет (уже снят); [`BudgetError::AlreadySettled`] - двойной callback.
    pub fn settle_once(
        &mut self,
        call_id: &str,
        actual_tokens: u64,
        actual_micro_usd: u64,
    ) -> Result<(), BudgetError> {
        if self.settled_ids.contains(call_id) {
            return Err(BudgetError::AlreadySettled(call_id.to_owned()));
        }
        if self.reserved.remove(call_id).is_none() {
            return Err(BudgetError::UnknownCall(call_id.to_owned()));
        }
        self.settled_ids.insert(call_id.to_owned());
        self.settled_tokens = self.settled_tokens.saturating_add(actual_tokens);
        self.settled_micro_usd = self.settled_micro_usd.saturating_add(actual_micro_usd);
        Ok(())
    }

    /// Снять резерв вызова, который не состоялся (отмена до отправки).
    ///
    /// Возвращает снятый резерв; `None` - снимать нечего.
    pub fn release(&mut self, call_id: &str) -> Option<Reservation> {
        self.reserved.remove(call_id)
    }

    /// Сколько резервов сейчас висит (для отчёта «что неизвестно»).
    #[must_use]
    pub fn reserved_count(&self) -> usize {
        self.reserved.len()
    }
}

/// Десятичная сумма («1.5», «0.000001») в целые микроединицы - без `f64`.
///
/// Точность важнее удобства: 0.1 + 0.2 в `f64` не равно 0.3, а в микроединицах
/// равно. Больше шести знаков после точки отвергается, а не округляется молча.
///
/// # Errors
///
/// Текст причины: пусто, отрицательное, не число или больше шести знаков после точки.
pub fn parse_micro_usd(text: &str) -> Result<u64, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("пустая сумма".to_owned());
    }
    if t.starts_with('-') {
        return Err(format!("отрицательная сумма: «{t}»"));
    }
    let (int_part, frac_part) = match t.split_once('.') {
        Some((i, f)) => (i, f),
        None => (t, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return Err(format!("не число: «{t}»"));
    }
    if frac_part.len() > 6 {
        return Err(format!(
            "больше шести знаков после точки: «{t}» (микроединицы точнее не хранят)"
        ));
    }
    if !int_part.chars().all(|c| c.is_ascii_digit())
        || !frac_part.chars().all(|c| c.is_ascii_digit())
    {
        return Err(format!("не число: «{t}»"));
    }
    let whole: u64 = if int_part.is_empty() {
        0
    } else {
        int_part
            .parse()
            .map_err(|_| format!("слишком большое число: «{t}»"))?
    };
    let frac: u64 = if frac_part.is_empty() {
        0
    } else {
        format!("{frac_part:0<6}")
            .parse()
            .map_err(|_| format!("не число: «{t}»"))?
    };
    whole
        .checked_mul(1_000_000)
        .and_then(|m| m.checked_add(frac))
        .ok_or_else(|| format!("слишком большая сумма: «{t}»"))
}

/// Бюджет из payload задачи: ключи `maxTokens`, `maxSeconds`, `maxMicroUsd`.
///
/// Нет ни одного ключа - `None` (задача без бюджета). Значение не целое или
/// отрицательное - ошибка текстом (не молчаливый ноль: неизвестный тариф не равен нулю).
///
/// # Errors
///
/// Текст причины с именем ключа.
pub fn from_payload(
    body: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<Budget>, String> {
    let field = |key: &str| -> Result<u64, String> {
        match body.get(key) {
            None | Some(serde_json::Value::Null) => Ok(0),
            Some(v) => v
                .as_u64()
                .ok_or_else(|| format!("{key}: нужно целое >= 0, а не {v}")),
        }
    };
    let max_tokens = field("maxTokens")?;
    let max_seconds = field("maxSeconds")?;
    let max_micro_usd = field("maxMicroUsd")?;
    if max_tokens == 0 && max_seconds == 0 && max_micro_usd == 0 {
        return Ok(None);
    }
    Ok(Some(Budget {
        max_tokens,
        max_micro_usd,
        max_seconds,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ledger(tokens: u64, micro: u64, secs: u64) -> (BudgetLedger, Instant) {
        let now = Instant::now();
        (
            BudgetLedger::new(
                Budget {
                    max_tokens: tokens,
                    max_micro_usd: micro,
                    max_seconds: secs,
                },
                now,
            ),
            now,
        )
    }

    fn call(tokens: u64, micro: u64) -> Reservation {
        Reservation {
            tokens_upper: tokens,
            micro_usd_upper: micro,
        }
    }

    #[test]
    fn exact_limit_is_allowed_and_one_more_is_refused() {
        let (mut l, now) = ledger(100, 1_000, 60);
        assert_eq!(l.reserve("a", call(100, 1_000), now), Ok(Admit::Allowed));
        assert_eq!(l.remaining(), (0, 0), "ровно на пределе");
        assert_eq!(l.reserve("b", call(1, 0), now), Ok(Admit::TokenLimit));
    }

    #[test]
    fn two_children_cannot_both_reserve() {
        // Лимит 100, две заявки по 70: проходит только одна (пример фронтира).
        let (mut l, now) = ledger(100, 10_000, 60);
        assert_eq!(l.reserve("a", call(70, 100), now), Ok(Admit::Allowed));
        assert_eq!(l.reserve("b", call(70, 100), now), Ok(Admit::TokenLimit));
        assert_eq!(l.reserved_count(), 1, "вторая не зарезервирована");
    }

    #[test]
    fn money_limit_is_separate_from_tokens() {
        let (mut l, now) = ledger(1_000_000, 100, 60);
        assert_eq!(l.reserve("a", call(10, 150), now), Ok(Admit::MoneyLimit));
    }

    #[test]
    fn deadline_blocks_new_calls() {
        let (l, now) = ledger(1000, 1000, 5);
        let later = now + Duration::from_secs(6);
        assert_eq!(l.admit(call(1, 1), later), Admit::Deadline);
        // Ноль секунд - без ограничения по времени.
        let (l2, _) = ledger(1000, 1000, 0);
        assert_eq!(l2.admit(call(1, 1), later), Admit::Allowed);
    }

    #[test]
    fn cancelled_call_returns_its_reservation() {
        let (mut l, now) = ledger(100, 100, 60);
        assert_eq!(l.reserve("a", call(60, 60), now), Ok(Admit::Allowed));
        assert_eq!(l.remaining(), (40, 40));
        let released = l.release("a").expect("резерв был");
        assert_eq!(released, call(60, 60));
        assert_eq!(
            l.remaining(),
            (100, 100),
            "отмена до отправки вернула резерв"
        );
        assert_eq!(l.release("a"), None, "повторно снимать нечего");
    }

    #[test]
    fn crash_between_send_and_write_leaves_the_reservation() {
        // Резерв остаётся висеть (никто не вызвал settle/release) - это и есть
        // защита от «деньги ушли, а счёт неизвестен».
        let (mut l, now) = ledger(100, 100, 60);
        assert_eq!(l.reserve("a", call(100, 100), now), Ok(Admit::Allowed));
        assert_eq!(l.remaining(), (0, 0), "пока резерв висит - остатка нет");
        assert_eq!(l.reserved_count(), 1);
    }

    #[test]
    fn settle_without_usage_counts_zero_but_closes_the_call() {
        let (mut l, now) = ledger(100, 100, 60);
        l.reserve("a", call(50, 50), now).expect("резерв");
        l.settle_once("a", 0, 0).expect("факт без usage");
        assert_eq!(l.remaining(), (100, 100));
        assert_eq!(l.reserved_count(), 0);
    }

    #[test]
    fn actual_above_reservation_is_counted_honestly() {
        let (mut l, now) = ledger(100, 100, 60);
        l.reserve("a", call(10, 10), now).expect("резерв");
        l.settle_once("a", 90, 90).expect("факт больше оценки");
        assert_eq!(l.remaining(), (10, 10));
    }

    #[test]
    fn double_callback_is_refused_and_counted_once() {
        let (mut l, now) = ledger(100, 100, 60);
        l.reserve("a", call(10, 10), now).expect("резерв");
        l.settle_once("a", 10, 10).expect("первый");
        assert_eq!(
            l.settle_once("a", 10, 10),
            Err(BudgetError::AlreadySettled("a".into()))
        );
        assert_eq!(l.remaining(), (90, 90), "второй callback не удвоил счёт");
    }

    #[test]
    fn settle_after_release_is_unknown() {
        let (mut l, now) = ledger(100, 100, 60);
        l.reserve("a", call(10, 10), now).expect("резерв");
        l.release("a");
        assert_eq!(
            l.settle_once("a", 10, 10),
            Err(BudgetError::UnknownCall("a".into()))
        );
    }

    #[test]
    fn deadline_is_none_without_time_limit() {
        let start = Instant::now();
        let with_time = Budget {
            max_tokens: 0,
            max_micro_usd: 0,
            max_seconds: 5,
        };
        assert_eq!(
            with_time.deadline(start),
            Some(start + Duration::from_secs(5))
        );
        let no_time = Budget {
            max_tokens: 10,
            max_micro_usd: 10,
            max_seconds: 0,
        };
        assert_eq!(
            no_time.deadline(start),
            None,
            "ноль секунд - без ограничения"
        );
    }

    #[test]
    fn duplicate_reserve_id_is_refused() {
        let (mut l, now) = ledger(100, 100, 60);
        l.reserve("a", call(10, 10), now).expect("резерв");
        assert_eq!(
            l.reserve("a", call(1, 1), now),
            Err(BudgetError::AlreadyReserved("a".into()))
        );
    }

    #[test]
    fn money_parsing_is_exact_without_floats() {
        assert_eq!(parse_micro_usd("1.5"), Ok(1_500_000));
        assert_eq!(parse_micro_usd("0.000001"), Ok(1));
        assert_eq!(parse_micro_usd("2"), Ok(2_000_000));
        assert_eq!(parse_micro_usd(".5"), Ok(500_000));
        assert!(parse_micro_usd("").is_err());
        assert!(parse_micro_usd("-1").is_err());
        assert!(parse_micro_usd("abc").is_err());
        assert!(
            parse_micro_usd("1.2345678").is_err(),
            "больше шести знаков - отказ, не округление"
        );
    }

    #[test]
    fn payload_budget_parsing() {
        let empty = serde_json::Map::new();
        assert_eq!(from_payload(&empty), Ok(None));
        let body: serde_json::Map<String, serde_json::Value> = serde_json::json!({
            "maxTokens": 300_000, "maxSeconds": 600, "maxMicroUsd": 500_000
        })
        .as_object()
        .expect("объект")
        .clone();
        assert_eq!(
            from_payload(&body),
            Ok(Some(Budget {
                max_tokens: 300_000,
                max_micro_usd: 500_000,
                max_seconds: 600
            }))
        );
        let bad: serde_json::Map<String, serde_json::Value> = serde_json::json!({"maxTokens": -5})
            .as_object()
            .expect("объект")
            .clone();
        assert!(
            from_payload(&bad).is_err(),
            "отрицательное - ошибка, не ноль"
        );
    }
}
