# studio-brief — правила крейта (scoped, hb п.11)

- Задача: переписчик промптов v2 (тикеты 6.4–6.5): `RewriteProfile`, провайдеры
  (`local-llm`, `openai-compat`, `claude`, `plugin-provider`), режимы `quick` / `deep` / `raw`,
  строгая serde-схема брифа (`subject`, `composition`, `style`, `light`, `camera`, `mood`,
  `technical`), гейт лени (клише, длина, повторы слов), fallback `deep → quick`.
- API-ключи провайдеров НЕ хранятся здесь: только keyring через `studio-core` (тикет 3.4).
- Встроенные правила/брифы читаются только через `studio-crypto` API (тикет 8.1) — без записи
  распакованных правил в temp.
- Ошибки — `thiserror`; в UI — «что случилось + что сделать».
- Скелет создан тикетом 0.7: пустой `lib.rs`, без зависимостей.
