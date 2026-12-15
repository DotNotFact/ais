//! Учёт денег студии: цены моделей и usage прогонов (BACKLOG «Цена модели + учёт денег»).
//!
//! Источники — существующие, без нового хранилища:
//! * цены — реестр `Models` настроек ([`ModelEntry`]: цена за 1000 токенов в целых
//!   микроединицах валюты; нет цены — стоимость не считается, честный `None`);
//! * usage — история прогонов `data\runs\*.json` (токены телеметрии `tokensIn`/`tokensOut`).
//!
//! Деньги — ЦЕЛЫЕ микроединицы (не `f64`: см. [`crate::budget`]). Валюта по
//! решению владельца 15.12 — РУБЛИ: UI печатает «₽», реестр цен заполняется в
//! рублях. Имена полей `*MicroUsd*` — легаси-нейминг схемы (значения = микрорубли);
//! переименование полей сломало бы payload-схемы и оставлено на следующий срез.

use serde_json::Value;

use crate::settings::ModelEntry;

/// Микроединиц в одной денежной единице.
pub const MICRO_PER_UNIT: u64 = 1_000_000;

/// Токенов в «миллионе» цен (цена в реестре хранится за 1000 токенов).
const TOKENS_PER_PRICE_STEP: u64 = 1000;

/// Цена записи за 1M токенов (вход, выход) в микроединицах.
///
/// `None` — цен в реестре нет (не выдумываем: неизвестный тариф не равен нулю).
#[must_use]
pub fn price_per_1m_micro(entry: &ModelEntry) -> Option<(u64, u64)> {
    let price_in = entry.price_in_micro_per_1k?;
    let price_out = entry.price_out_micro_per_1k?;
    Some((
        price_in.checked_mul(TOKENS_PER_PRICE_STEP)?,
        price_out.checked_mul(TOKENS_PER_PRICE_STEP)?,
    ))
}

/// Микроединицы → десятичная строка без хвостовых нулей («1500», «1.5», «0.000001»).
#[must_use]
pub fn format_micro(micro: u64) -> String {
    let whole = micro / MICRO_PER_UNIT;
    let frac = micro % MICRO_PER_UNIT;
    if frac == 0 {
        return whole.to_string();
    }
    let frac_full = format!("{frac:06}");
    let frac_str = frac_full.trim_end_matches('0');
    format!("{whole}.{frac_str}")
}

/// Текст цены модели за 1M токенов для UI.
///
/// «цена неизвестна» — записи в реестре нет или цен в ней нет (честно, не выдумка).
#[must_use]
pub fn price_text(entry: Option<&ModelEntry>) -> String {
    match entry.and_then(price_per_1m_micro) {
        Some((input, output)) => format!(
            "{} ₽/1M вход · {} ₽/1M выход",
            format_micro(input),
            format_micro(output)
        ),
        None => "цена неизвестна".to_owned(),
    }
}

/// Usage одного прогона из записи телеметрии (`runs/*.json`).
///
/// `None` — запись без токенов (поля отсутствуют): usage не выдумываем.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunUsage {
    /// Токены входа LLM-стадий.
    pub tokens_in: u64,
    /// Токены выхода LLM-стадий.
    pub tokens_out: u64,
    /// Месяц прогона «ГГГГ-ММ» (из поля `time` записи).
    pub month: String,
    /// Тема прогона (поле `topic`).
    pub topic: String,
    /// Ключ рецепта прогона (поле `recipe`).
    pub recipe: String,
}

/// Usage прогона из записи телеметрии; `None` — записи нет или токенов нет.
#[must_use]
pub fn run_usage(rec: &Value) -> Option<RunUsage> {
    let tokens_in = rec.get("tokensIn").and_then(Value::as_u64)?;
    let tokens_out = rec.get("tokensOut").and_then(Value::as_u64)?;
    let time = rec.get("time").and_then(Value::as_str).unwrap_or("");
    let month = time.get(..7).unwrap_or("").to_owned();
    Some(RunUsage {
        tokens_in,
        tokens_out,
        month,
        topic: rec
            .get("topic")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        recipe: rec
            .get("recipe")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
    })
}

/// Сводка расходов: токены и деньги.
///
/// `cost_micro` — `None`, если хоть для одного прогона цены в реестре нет
/// (сумма неполная — честнее `None`, чем молчаливое занижение); прогон без цены
/// «отравляет» сумму навсегда: вернуть `Some` поздними ценами нельзя.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpendTotals {
    /// Токены входа.
    pub tokens_in: u64,
    /// Токены выхода.
    pub tokens_out: u64,
    /// Деньги в микроединицах (`None` — цены неполные).
    pub cost_micro: Option<u64>,
    /// Прогонов с usage (записи телеметрии без токенов не считаются: usage не выдумываем).
    pub runs: usize,
    /// Был ли прогон без цены (после него сумма денег уже не полная).
    unpriced_run: bool,
}

impl SpendTotals {
    /// Добавить прогон: токены всегда, деньги — только если цена известна.
    pub fn add_run(&mut self, usage: &RunUsage, price: Option<&ModelEntry>) {
        self.runs += 1;
        self.tokens_in = self.tokens_in.saturating_add(usage.tokens_in);
        self.tokens_out = self.tokens_out.saturating_add(usage.tokens_out);
        match price.and_then(|entry| entry.cost_micro_usd(usage.tokens_in, usage.tokens_out)) {
            Some(cost) if !self.unpriced_run => {
                let acc = self.cost_micro.get_or_insert(0);
                *acc = acc.saturating_add(cost);
            }
            _ => {
                self.unpriced_run = true;
                self.cost_micro = None;
            }
        }
    }

    /// Всего токенов (вход + выход).
    #[must_use]
    pub const fn tokens_total(&self) -> u64 {
        self.tokens_in.saturating_add(self.tokens_out)
    }
}

/// Сводка по записям прогонов: записи без usage пропускаются (не выдумываем).
#[must_use]
pub fn sum_runs<'a>(
    records: impl Iterator<Item = &'a Value>,
    price: Option<&ModelEntry>,
) -> SpendTotals {
    let mut totals = SpendTotals::default();
    for rec in records {
        if let Some(usage) = run_usage(rec) {
            totals.add_run(&usage, price);
        }
    }
    totals
}

/// Отчёт по расходам: общая сводка + агрегация по месяцам и по темам задач.
///
/// Агрегация из тех же данных (телеметрия прогонов + цены реестра), без нового
/// хранилища. Ключи отсортированы (BTreeMap): месяц «ГГГГ-ММ», тема — строка.
/// Темы без прогонов с usage не попадают в `by_topic` (прогон без темы — не задача).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpendReport {
    /// Общая сводка.
    pub totals: SpendTotals,
    /// По месяцам («ГГГГ-ММ» из поля `time` прогонов).
    pub by_month: Vec<(String, SpendTotals)>,
    /// По темам задач.
    pub by_topic: Vec<(String, SpendTotals)>,
}

/// Отчёт по записям прогонов (записи без usage пропускаются).
#[must_use]
pub fn report<'a>(
    records: impl Iterator<Item = &'a Value>,
    price: Option<&ModelEntry>,
) -> SpendReport {
    let mut totals = SpendTotals::default();
    let mut months: std::collections::BTreeMap<String, SpendTotals> =
        std::collections::BTreeMap::new();
    let mut topics: std::collections::BTreeMap<String, SpendTotals> =
        std::collections::BTreeMap::new();
    for rec in records {
        if let Some(usage) = run_usage(rec) {
            totals.add_run(&usage, price);
            months
                .entry(usage.month.clone())
                .or_default()
                .add_run(&usage, price);
            if !usage.topic.is_empty() {
                topics
                    .entry(usage.topic.clone())
                    .or_default()
                    .add_run(&usage, price);
            }
        }
    }
    SpendReport {
        totals,
        by_month: months.into_iter().collect(),
        by_topic: topics.into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(price_in: Option<u64>, price_out: Option<u64>) -> ModelEntry {
        ModelEntry {
            price_in_micro_per_1k: price_in,
            price_out_micro_per_1k: price_out,
            ..ModelEntry::default()
        }
    }

    #[test]
    fn price_per_1m_is_per_1k_times_thousand() {
        let e = entry(Some(1_500_000), Some(3_000_000));
        assert_eq!(price_per_1m_micro(&e), Some((1_500_000_000, 3_000_000_000)));
        // Нет любой из цен - цены нет (не выдумываем половину).
        assert_eq!(price_per_1m_micro(&entry(Some(1), None)), None);
        assert_eq!(price_per_1m_micro(&entry(None, None)), None);
    }

    #[test]
    fn format_micro_drops_trailing_zeros() {
        assert_eq!(format_micro(0), "0");
        assert_eq!(format_micro(1_500_000), "1.5");
        assert_eq!(format_micro(2_000_000), "2");
        assert_eq!(format_micro(1), "0.000001");
        assert_eq!(format_micro(1_234_567), "1.234567");
    }

    #[test]
    fn price_text_is_honest_without_prices() {
        let e = entry(Some(1_500_000), Some(3_000_000));
        assert_eq!(price_text(Some(&e)), "1500 ₽/1M вход · 3000 ₽/1M выход");
        assert_eq!(price_text(None), "цена неизвестна");
        assert_eq!(
            price_text(Some(&entry(None, None))),
            "цена неизвестна",
            "запись есть, цен нет - всё равно «неизвестна»"
        );
    }

    #[test]
    fn run_usage_reads_telemetry_record() {
        let rec = serde_json::json!({
            "time": "2026-12-15T10:00:00",
            "topic": "Коты",
            "recipe": "photo",
            "tokensIn": 120,
            "tokensOut": 340,
        });
        let usage = run_usage(&rec).expect("usage есть");
        assert_eq!(usage.tokens_in, 120);
        assert_eq!(usage.tokens_out, 340);
        assert_eq!(usage.month, "2026-12");
        assert_eq!(usage.topic, "Коты");
        assert_eq!(usage.recipe, "photo");
        // Запись без токенов - usage не выдумываем.
        assert!(run_usage(&serde_json::json!({"topic": "x"})).is_none());
    }

    #[test]
    fn totals_add_tokens_and_money_only_with_price() {
        let mut totals = SpendTotals::default();
        let usage = RunUsage {
            tokens_in: 100,
            tokens_out: 200,
            month: "2026-12".to_owned(),
            topic: "a".to_owned(),
            recipe: "photo".to_owned(),
        };
        // С ценой - деньги считаются: 100 токенов входа по цене 1 ₽/1k =
        // 100_000 микро; 200 выхода по 2 ₽/1k = 400_000 микро.
        let priced = entry(Some(1_000_000), Some(2_000_000));
        totals.add_run(&usage, Some(&priced));
        assert_eq!(totals.cost_micro, Some(500_000));
        // Прогон без цены - сумма становится неполной: честное None.
        totals.add_run(&usage, None);
        assert_eq!(totals.cost_micro, None, "неполная сумма - честное None");
        // И поздняя цена её не чинит: прогон без цены остался без цены.
        totals.add_run(&usage, Some(&priced));
        assert_eq!(
            totals.cost_micro, None,
            "None - навсегда для неполной суммы"
        );
        // Токены при этом копятся честно.
        assert_eq!(totals.tokens_total(), 900);
        // Свежая сводка без цен - токены копятся, деньги неизвестны.
        let mut unpriced = SpendTotals::default();
        unpriced.add_run(&usage, None);
        assert_eq!(unpriced.tokens_total(), 300);
        assert_eq!(unpriced.cost_micro, None);
    }

    #[test]
    fn sum_runs_counts_usage_records_only() {
        let with_usage = serde_json::json!({
            "time": "2026-12-01T10:00:00", "topic": "a", "recipe": "photo",
            "tokensIn": 10, "tokensOut": 20,
        });
        let without_usage = serde_json::json!({
            "time": "2026-12-02T10:00:00", "topic": "a", "recipe": "photo",
        });
        let records = [with_usage, without_usage];
        let totals = sum_runs(records.iter(), None);
        assert_eq!(totals.runs, 1, "запись без токенов - не usage");
        assert_eq!(totals.tokens_total(), 30);
        let priced = entry(Some(1_000_000), Some(2_000_000));
        let totals = sum_runs(records.iter(), Some(&priced));
        assert_eq!(
            totals.cost_micro,
            Some(10 * 1_000_000 / 1000 + 20 * 2_000_000 / 1000)
        );
    }

    #[test]
    fn report_groups_by_month_and_topic() {
        let rec = |time: &str, topic: &str, tin: u64, tout: u64| {
            serde_json::json!({
                "time": time, "topic": topic, "recipe": "photo",
                "tokensIn": tin, "tokensOut": tout,
            })
        };
        let records = [
            rec("2026-11-20T10:00:00", "Коты", 10, 20),
            rec("2026-12-01T10:00:00", "Коты", 30, 40),
            rec("2026-12-05T10:00:00", "Собаки", 5, 5),
            // Запись без темы - не задача: в by_topic не попадает.
            rec("2026-12-06T10:00:00", "", 1, 1),
        ];
        let report = report(records.iter(), None);
        assert_eq!(report.totals.runs, 4);
        assert_eq!(report.totals.tokens_total(), 112);
        // Месяцы отсортированы и посчитаны верно.
        let months: Vec<(&str, u64)> = report
            .by_month
            .iter()
            .map(|(m, t)| (m.as_str(), t.tokens_total()))
            .collect();
        assert_eq!(months, vec![("2026-11", 30), ("2026-12", 82)]);
        // Темы: без темы не задача; «Коты» - два прогона.
        let topics: Vec<(&str, usize)> = report
            .by_topic
            .iter()
            .map(|(t, s)| (t.as_str(), s.runs))
            .collect();
        assert_eq!(topics, vec![("Коты", 2), ("Собаки", 1)]);
    }
}
