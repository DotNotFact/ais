//! Лицензии — `LicenseOk` (Recipes.cs:250–261; parity-map:34,55).
//!
//! Список разрешённых лицензий (CLAUDE.md правило 3): Apache-2.0, MIT, LTX-2 Community,
//! CC0, свои скрипты; программы (GPL/LGPL «программа») — инструмент, а не модель, их
//! ограничение не касается; исключение владельца помечено «исключение» и обязано содержать
//! «dinov3» (`DINOv3`, 02.11.2026) — чтобы произвольное «исключение» не открывало любые
//! лицензии. Всё остальное (GPL-модель, CC-BY-NC…) — нет.
//!
//! Паритет-критично: 7 условий дословно из C#; при порте НЕ сужать и НЕ ослаблять
//! (parity-map:55). «свой» — `StartsWith`, НЕ `Contains` (parity-map:34).

use std::sync::LazyLock;

use regex::Regex;

/// `\bmit\b` (Recipes.cs:260) — дословно регуляркой C# `Regex.IsMatch(t, @"\bmit\b")`.
/// Границы слова \b в .NET и в Rust-крейте regex — Unicode-границы слова: семантика та же.
static MIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    // Паттерн — литерал, заведомо валиден; ошибка компиляции возможна только при defect
    // в самом коде. `unreachable!` с обоснованием — исключение из запрета unwrap/expect
    // (AGENTS.md, studio-core).
    Regex::new(r"\bmit\b").unwrap_or_else(|e| {
        unreachable!("статический паттерн \\bmit\\b — литерал; не компилируется: {e}")
    })
});

/// Лицензия в списке разрешённых (правило 3) — 7 условий дословно Recipes.cs:254–261 +
/// восьмое (13.12.2026).
///
/// FLUX Kommunity только со строкой порога `<$5m` (коммерция <$5M):
/// пусто → false; иначе Contains «apache» | Contains «cc0» | Contains «ltx-2 community» |
/// Contains «программа» | (Contains «исключение» И Contains «dinov3») | `StartsWith` «свой» |
/// (Contains «kommunity» И Contains `<$5m`) | `\bmit\b`.
pub fn license_ok(license: &str) -> bool {
    // C#: var t = license.Trim().ToLowerInvariant(); if (t.Length == 0) return false;
    let t = license.trim().to_lowercase();
    if t.is_empty() {
        return false;
    }
    t.contains("apache")
        || t.contains("cc0")
        || t.contains("ltx-2 community")
        || t.contains("программа")
        || (t.contains("исключение") && t.contains("dinov3"))
        || t.starts_with("свой")
        || (t.contains("kommunity") && t.contains("<$5m"))
        || MIT_RE.is_match(&t)
}

#[cfg(test)]
mod tests {
    use super::license_ok;

    /// Таблица истинности: все 7 условий allowlist (Recipes.cs:254–261; parity-map:34).
    /// Каждый позитив опирается РОВНО на одно условие — удаление этого условия из
    /// `license_ok` роняет тест (мутационный принцип, скилл rust-testing).
    #[test]
    fn truth_table_all_seven_conditions() {
        // Предусловие C#: пусто после Trim → false.
        for empty in ["", "   ", "\t", "\n "] {
            assert!(
                !license_ok(empty),
                "пустая лицензия должна быть false: {empty:?}"
            );
        }
        // 1. «apache» (Contains).
        assert!(license_ok("Apache-2.0"));
        assert!(
            license_ok("APACHE 2.0"),
            "ToLowerInvariant — регистронезависимо"
        );
        // 2. «cc0» (Contains).
        assert!(license_ok("CC0 1.0 Universal"));
        assert!(license_ok("cc0"));
        // 3. «ltx-2 community» (Contains).
        assert!(license_ok("LTX-2 Community License"));
        // Реальная лицензия из recipes.json (видео-рецепт).
        assert!(license_ok("LTX-2 Community (бесплатно до $10 млн выручки)"));
        // 4. «программа» (Contains).
        assert!(license_ok("GPL-3.0 (программа)"));
        assert!(license_ok("LGPL (программа, не встраивается)"));
        // 5. «исключение» И «dinov3» (оба Contains — одно без другого не открывает).
        assert!(license_ok(
            "DINOv3 License (Meta) — исключение, разрешил владелец 02.11.2026"
        ));
        assert!(license_ok("исключение: dinov3"));
        // 6. «свой» (StartsWith — НЕ Contains, parity-map:34).
        assert!(license_ok("свой"));
        assert!(license_ok("Свой скрипт"));
        assert!(license_ok("  свой  "), "Trim до StartsWith");
        // 7. \bmit\b (граница слова).
        assert!(license_ok("MIT"));
        assert!(license_ok("mit"));
        assert!(license_ok("MIT (.NET)"));
        // Реальная лицензия из recipes.json (урок): «mit» в конце после пробела.
        assert!(license_ok(
            "Remotion: бесплатно для личного/≤3 чел.; Prism — MIT"
        ));
        assert!(license_ok("mit-x"), "дефис — не символ слова, граница есть");
        // 8. FLUX Kommunity ТОЛЬКО со строкой порога <$5M (реальная строка рецепта flux3-klein).
        assert!(license_ok(
            "FLUX Kommunity License v1.0 (коммерция при выручке <$5M)"
        ));
    }

    /// Каждое условие МОЖЕТ уронить результат: near-miss'ы по всем 7 условиям +
    /// реальные неразрешённые лицензии. Если кто-то расширит/сузит условие — тест красный.
    #[test]
    fn truth_table_negatives() {
        // 1. apache: усечённое «apach» — false.
        assert!(!license_ok("apach"));
        // 2. cc0: «cc» без «0» — false (ослабление условия до Contains("cc") запретило бы
        //    CC-BY-NC — нельзя; parity-map:55 «не сужать/не ослаблять»).
        assert!(!license_ok("CC-BY-NC 4.0"));
        assert!(!license_ok("CC-BY-SA"));
        // 3. ltx-2 community: без «2 community» — false.
        assert!(!license_ok("LTX-2"));
        assert!(
            !license_ok("LTX-Community"),
            "без «ltx-2 community» дословно — false"
        );
        // 4. программа: слово «программа» отсутствует — false.
        assert!(!license_ok("GPL-3.0"));
        assert!(!license_ok("AGPL-3.0"));
        // 5. исключение+dinov3: каждая половина поотдельности — false.
        assert!(
            !license_ok("исключение"),
            "«исключение» без dinov3 не открывает лицензию"
        );
        assert!(
            !license_ok("DINOv3 License (Meta)"),
            "dinov3 без «исключение» — false"
        );
        assert!(!license_ok("исключение, разрешил владелец"));
        // 6. свой: StartsWith — «не свой»/«лицензия свой» — false (Contains был бы ослаблением).
        assert!(!license_ok("не свой"));
        assert!(!license_ok("лицензия свой"));
        // 7. \bmit\b: «mit» внутри слова — false (без границы слова).
        assert!(!license_ok("admit"));
        assert!(!license_ok("submitted"));
        assert!(!license_ok("WMIT"));
        assert!(!license_ok("мит"), "кириллица — не латинская «mit»");
        // 8. Kommunity без порога <$5M — false (условие И: оба маркера обязательны).
        assert!(!license_ok("FLUX Kommunity License v1.0"));
        assert!(!license_ok(
            "FLUX Kommunity License v1.0 (коммерция при выручке <$10M)"
        ));
        // Реальные неразрешённые лицензии (правило 3: GPL-модель, CC-BY-NC… — нет).
        assert!(!license_ok("BSD-3-Clause"));
        assert!(!license_ok("Proprietary"));
        assert!(!license_ok("All rights reserved"));
        assert!(!license_ok("Mozilla Public License 2.0"));
    }
}
