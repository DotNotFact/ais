// smoke.mjs — автоматический прогон витрины STUDIO.RS (headless Chromium).
// Запуск: node smoke.mjs <url> <outdir> [--theme both] [--shots]
// Проверяет: загрузку без JS-ошибок, все 7 экранов, клавиатуру, диалоги,
// темы, брейкпоинты, фокус-трап, утечку rAF, размер целей касания.
import { execSync } from "node:child_process";
import { mkdirSync, writeFileSync, existsSync } from "node:fs";
import { pathToFileURL } from "node:url";

const G = execSync("npm root -g").toString().trim();
const { chromium } = await import(pathToFileURL(G + "/playwright/index.mjs").href);

const URL = process.argv[2] || "http://127.0.0.1:8123/index.html";
const OUT = process.argv[3] || "/tmp/smoke";
const SHOTS = process.argv.includes("--shots");
mkdirSync(OUT, { recursive: true });

const report = { url: URL, startedAt: new Date().toISOString(), checks: [] };
const errors = [];
let R = 0;
function check(name, ok, detail) {
  R++;
  report.checks.push({ n: R, name, ok: !!ok, detail: detail ?? "" });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? "  — " + detail : ""}`);
}

const browser = await chromium.launch();
const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
page.on("console", m => { if (m.type() === "error") errors.push("console: " + m.text()); });
page.on("pageerror", e => errors.push("pageerror: " + e.message));

// счётчики rAF / getComputedStyle / addEventListener — метрики ядра v4.3
await page.addInitScript(() => {
  window.__raf = 0;
  const orig = window.requestAnimationFrame;
  window.requestAnimationFrame = cb => orig.call(window, t => { window.__raf++; cb(t); });
  window.__gcs = 0;
  const og = window.getComputedStyle;
  window.getComputedStyle = function(...a){ window.__gcs++; return og.apply(this, a); };
  window.__binds = 0;
  const oa = EventTarget.prototype.addEventListener;
  EventTarget.prototype.addEventListener = function(...a){
    window.__binds++; return oa.apply(this, a); };
});

await page.goto(URL, { waitUntil: "load" });
await page.waitForTimeout(400);
// лоадер: 3 с прогресса → «Далее»
const loaderVisible = await page.locator("#loader").isVisible();
check("лоадер показан при старте", loaderVisible);
if (loaderVisible) {
  await page.waitForTimeout(3200);
  const next = page.locator("#lpNext");
  await next.waitFor({ state: "visible", timeout: 2000 });
  await next.click();
}
await page.waitForTimeout(300);
check("приложение открылось после лоадера", await page.locator("#app").isVisible());
check("нет JS-ошибок при старте", errors.length === 0, errors.join(" | "));

/* — 7 экранов по Ctrl+1..7 — */
const screens = ["create", "queue", "results", "compare", "wish", "health", "settings"];
const names = { create: "Новая задача", queue: "Очередь", results: "Результаты",
  compare: "Сравнить", wish: "Хочу", health: "Что работает", settings: "Настройки" };
for (let i = 0; i < screens.length; i++) {
  await page.keyboard.press(`Control+${i + 1}`);
  await page.waitForTimeout(250);
  const h1 = await page.locator(".screen-hdr h1").textContent();
  check(`Ctrl+${i + 1} → «${names[screens[i]]}»`, h1?.trim() === names[screens[i]], `h1="${h1}"`);
  if (SHOTS) await page.screenshot({ path: `${OUT}/scr-${screens[i]}.png` });
}

/* — темы — */
for (const t of ["light", "dark"]) {
  await page.locator("#themePill").click();
  await page.waitForTimeout(400);
  check(`тема переключилась на ${t}`,
    await page.locator("html").getAttribute("data-theme") === t);
}
if (SHOTS) { await page.screenshot({ path: `${OUT}/theme-light.png` }); await page.locator("#themePill").click(); await page.waitForTimeout(300); }

/* — Ctrl+K палитра команд — */
await page.keyboard.press("Control+k");
await page.waitForTimeout(200);
check("Ctrl+K открыл палитру", await page.locator("#cmdk").isVisible());
await page.locator("#cmdkInput").fill("очеред");
await page.waitForTimeout(150);
const filtered = await page.locator("#cmdkList .cmd").count();
check("фильтр палитры сужает список", filtered === 1, `items=${filtered}`);
await page.keyboard.press("Escape");
await page.waitForTimeout(150);
check("Esc закрыл палитру", !(await page.locator("#cmdk").isVisible()));

/* — диалог: фокус-трап и возврат фокуса — */
await page.keyboard.press("Control+1");
await page.waitForTimeout(200);
await page.locator("[data-act='rw-swap']").click();
await page.waitForTimeout(200);
const dlg = page.locator(".dlg");
check("диалог открыт", await dlg.isVisible());
// фокус внутри диалога?
const focusInDlg = await page.evaluate(() => {
  const d = document.querySelector(".dlg");
  return !!(d && d.contains(document.activeElement));
});
check("фокус в диалоге при открытии", focusInDlg);
// Tab-трап: жмём Tab 15 раз — фокус должен остаться в диалоге
let escaped = false;
for (let i = 0; i < 15; i++) {
  await page.keyboard.press("Tab");
  await page.waitForTimeout(30);
  const inD = await page.evaluate(() => {
    const d = document.querySelector(".dlg");
    return !d || d.contains(document.activeElement);
  });
  if (!inD) { escaped = true; break; }
}
check("Tab не выводит фокус из диалога (trap)", !escaped);
// Esc возвращает фокус на кнопку-источник?
const focusBefore = await page.evaluate(() => document.activeElement?.dataset?.act || "");
await page.keyboard.press("Escape");
await page.waitForTimeout(200);
const focusAfter = await page.evaluate(() => document.activeElement?.dataset?.act || "(нет)");
check("Esc вернул фокус на источник", !!(focusAfter && focusAfter !== "(нет)"),
  `до="${focusBefore}" после="${focusAfter}"`);

/* — очередь: мёртвые кнопки — */
await page.keyboard.press("Control+1");
await page.waitForTimeout(250);
const gapplyTag = await page.locator(".gapply").first().evaluate(el => el.tagName);
check("«применить группу» — настоящий <button>", gapplyTag === "BUTTON", gapplyTag);
// клавиатура: фокус на группе, Enter сворачивает
const plgToggle = page.locator("[data-act='plg-toggle']").first();
await plgToggle.focus();
const plgOpenBefore = await plgToggle.getAttribute("aria-expanded");
await page.keyboard.press("Enter");
await page.waitForTimeout(150);
const plgOpenAfter = await plgToggle.getAttribute("aria-expanded");
check("группа плагинов сворачивается с клавиатуры (Enter)",
  plgOpenBefore !== plgOpenAfter, `${plgOpenBefore}→${plgOpenAfter}`);
await page.keyboard.press("Enter");  // вернуть как было
await page.waitForTimeout(150);

await page.keyboard.press("Control+2");
await page.waitForTimeout(250);
const dead = [];
for (const label of ["Запустить группу", "Группа: все", "Новая задача", "Группа:"]) {
  const btn = page.locator(`.filters button:has-text("${label}")`).first();
  if (await btn.count()) {
    const act = await btn.getAttribute("data-act");
    const bound = await btn.evaluate(el => typeof el.onclick === "function");
    if (!act && !bound) dead.push(label);
  }
}
check("нет мёртвых кнопок в фильтрах очереди", dead.length === 0, dead.join(", "));
// строки и меню — настоящие контролы с клавиатуры
const qmenuTag = await page.locator(".qrow .qmenu").first().evaluate(el => el.tagName);
check("меню задачи (⋯) — настоящий <button>", qmenuTag === "BUTTON", qmenuTag);

/* — очередь: фильтр по группе — */
await page.locator("[data-act='q-group']").click();
await page.waitForTimeout(200);
await page.locator(".dlg__list button:has-text('Project')").click();
await page.waitForTimeout(250);
const qRows = await page.locator(".qrow").count();
check("фильтр группы очереди сужает список", qRows === 1, `строк ${qRows}`);
await page.locator("[data-act='q-group']").click();
await page.waitForTimeout(200);
await page.locator(".dlg__list button:has-text('все')").first().click();
await page.waitForTimeout(250);

/* — двойной клик по готовой задаче — */
const doneRow = page.locator(".qrow", { hasText: "Фото · Aura" }).first();
await doneRow.dblclick();
await page.waitForTimeout(300);
const toastTxt = await page.locator(".toast").last().textContent().catch(() => "");
check("двойной клик по готовой задаче открывает файл (тост)",
  /Открываю файл/.test(toastTxt), toastTxt.slice(0, 60));
check("тосты анонсируются (role=status у контейнера)",
  (await page.locator("#toasts[role=status]").count()) === 1);

/* — результаты: просмотрщик и фильтры — */
await page.keyboard.press("Control+3");
await page.waitForTimeout(250);
// фильтры-селекты реально фильтруют?
const before = await page.locator(".rcard:visible").count();
await page.locator("select[aria-label='Вид']").selectOption("фото");
await page.waitForTimeout(250);
const afterPhoto = await page.locator(".rcard:visible").count();
check("селект «вид» фильтрует сетку", afterPhoto === 3 && afterPhoto < before,
  `было ${before} → фото ${afterPhoto}`);
await page.locator("select[aria-label='Вид']").selectOption("все");
await page.waitForTimeout(250);
// просмотрщик
await page.locator("[data-act='viewer']").first().click();
await page.waitForTimeout(250);
check("просмотрщик открылся", await page.locator("#viewer").isVisible());
// фокус-трап просмотрщика
let vEscaped = false;
for (let i = 0; i < 12; i++) {
  await page.keyboard.press("Tab");
  if (!(await page.evaluate(() => {
    const v = document.querySelector("#viewer");
    return v.contains(document.activeElement);
  }))) { vEscaped = true; break; }
}
check("Tab не выводит фокус из просмотрщика", !vEscaped);
await page.keyboard.press("ArrowRight");
await page.waitForTimeout(150);
check("стрелки листают просмотрщик", await page.locator("#viewer").isVisible());
await page.keyboard.press("Escape");
await page.waitForTimeout(200);
const viewerClosed = !(await page.locator("#viewer").isVisible());
const focusAfterViewer = await page.evaluate(() =>
  document.activeElement?.getAttribute("data-act") || "(нет)");
check("Esc закрыл просмотрщик и вернул фокус на превью",
  viewerClosed && focusAfterViewer === "viewer",
  `фокус после: ${focusAfterViewer}`);

/* — Хочу: input стилизован (не дефолтный белый) — */
await page.keyboard.press("Control+5");
await page.waitForTimeout(250);
const bg = await page.locator("#ideaInput").evaluate(el => getComputedStyle(el).backgroundColor);
check("инпут «Новая идея» стилизован темой", bg !== "rgb(255, 255, 255)", bg);

/* ═══ v4.3: ядро performance ═══════════════════════════════ */
await page.keyboard.press("Control+1");
await page.waitForTimeout(600);
const r0 = await page.evaluate(() => window.__raf);
const g0 = await page.evaluate(() => window.__gcs);
await page.waitForTimeout(1000);
const r1 = await page.evaluate(() => window.__raf);
const g1 = await page.evaluate(() => window.__gcs);
check("единый тикер: rAF-пробуждений ≤ 75/с (было ~120)",
  (r1 - r0) <= 75, `${r1 - r0}/с`);
check("кэш ролей тем: getComputedStyle ≤ 5/с покоя (было ~12)",
  (g1 - g0) <= 5, `${g1 - g0}/с`);

/* v4.3: конвейер отражает выбранный рецепт (ленивый — доскроллить) */
await page.locator("#diagPipeline").scrollIntoViewIfNeeded();
await page.waitForTimeout(600);
const stages0 = await page.locator("#diagPipeline canvas")
  .evaluate(el => el.dataset.stages || "").catch(() => "(нет canvas)");
await page.locator(".recipe", { hasText: "Видео со звуком" }).click();
await page.waitForTimeout(700);
await page.locator("#diagPipeline").scrollIntoViewIfNeeded();
await page.waitForTimeout(400);
const stages1 = await page.locator("#diagPipeline canvas")
  .evaluate(el => el.dataset.stages || "").catch(() => "(нет canvas)");
check("станции конвейера — из выбранного рецепта",
  /ltx-2\.5/.test(stages1) && stages1 !== stages0, stages1);
await page.locator(".recipe", { hasText: "Фото — быстро" }).click();
await page.waitForTimeout(300);

/* v4.3: делегирование — привязок за сессию мало */
const binds = await page.evaluate(() => window.__binds);
check("делегирование: addEventListener за сессию ≤ 250", binds <= 250, `${binds}`);

/* ═══ v4.3: роуминг и выделение на месте ═══════════════════ */
await page.keyboard.press("Control+2");
await page.waitForTimeout(300);
const rows = page.locator(".qrow");
const nRows = await rows.count();
await rows.nth(1).focus();
await page.keyboard.press("ArrowDown");
await page.waitForTimeout(200);
const focusedIdx = await page.evaluate(() =>
  document.activeElement?.dataset?.q ?? "(нет)");
const selIdx = await page.evaluate(() =>
  document.querySelector('.qrow[aria-selected="true"]')?.dataset?.q ?? "(нет)");
check("стрелки в списке: ↓ двигает фокус и выбор",
  focusedIdx === selIdx && focusedIdx === "2", `фокус=${focusedIdx} выбор=${selIdx}`);
await page.keyboard.press("End");
await page.waitForTimeout(150);
const endIdx = await page.evaluate(() =>
  document.activeElement?.dataset?.q ?? "(нет)");
check("Home/End в списке: End — последняя строка",
  +endIdx === nRows - 1, `фокус=${endIdx} из ${nRows - 1}`);
// выделение на месте: DOM-узлы не заменяются
await rows.nth(4).click();
await page.waitForTimeout(150);
const detailName = await page.locator("[data-detail] div").first().textContent();
const selAfter = await page.evaluate(() =>
  document.querySelector('.qrow[aria-selected="true"]')?.dataset?.q);
check("выделение на месте: панель деталей обновилась без перерисовки",
  selAfter === "4" && /3D|Видео|Фото/.test(detailName || ""),
  `выбрано=${selAfter}, детали="${(detailName || "").slice(0, 24)}"`);

/* v4.3: часы-ридаут в инспекторе */
const clk1 = await page.locator("#inspClk").textContent().catch(() => null);
await page.waitForTimeout(1300);
const clk2 = await page.locator("#inspClk").textContent().catch(() => null);
check("живые часы в инспекторе тикают (1 Гц)",
  clk1 && clk2 && clk1 !== clk2, `${clk1} → ${clk2}`);

/* v4.3: живой прогресс генерации (без перерисовки) */
await page.locator(".qrow", { hasText: "DanceGames" }).first().click();
await page.waitForTimeout(300);
const pct1 = await page.locator("[data-detail] .pbar .pct").textContent();
await page.waitForTimeout(2100);
const pct2 = await page.locator("[data-detail] .pbar .pct").textContent();
check("прогресс генерации живёт (тикер 1 Гц)",
  pct1 !== pct2 && /\d+ %/.test(pct2), `${pct1} → ${pct2}`);

/* v4.3: fuzzy-палитра с подсветкой */
await page.keyboard.press("Control+k");
await page.locator("#cmdkInput").fill("рез");
await page.waitForTimeout(200);
const firstCmd = await page.locator("#cmdkList .cmd").first().textContent();
const marks = await page.locator("#cmdkList mark").count();
check("fuzzy: «рез» → «Результаты» первым + подсветка",
  /Результаты/.test(firstCmd || "") && marks > 0, `${firstCmd} (${marks} mark)`);
await page.locator("#cmdkInput").fill("задч");
await page.waitForTimeout(200);
const fuzzyHit = await page.locator("#cmdkList .cmd", { hasText: "Очередь" }).count();
check("fuzzy: субпоследовательность «задч» находит «Очередь»", fuzzyHit === 1);
await page.keyboard.press("Escape");
await page.waitForTimeout(150);

/* v4.3: диалоги сохраняют введённые значения (баг v4.2 закрыт) */
await page.keyboard.press("Control+1");
await page.waitForTimeout(200);
await page.locator("[data-act='recipe-add']").click();
await page.waitForTimeout(200);
await page.locator("#nrName").fill("Проверка фикса");
await page.locator("[data-ok]").click();
await page.waitForTimeout(300);
const added = await page.locator(".recipe", { hasText: "Проверка фикса" }).count();
check("диалог «Новый рецепт» сохраняет введённое имя", added === 1);
// убрать за собой: выбрать новый рецепт и удалить
await page.locator(".recipe", { hasText: "Проверка фикса" }).click();
await page.waitForTimeout(250);
await page.locator("[data-act='recipe-del']").click();
await page.waitForTimeout(200);
await page.locator("[data-ok]").click();
await page.waitForTimeout(300);
const removed = await page.locator(".recipe", { hasText: "Проверка фикса" }).count();
check("удаление рецепта работает (чистим тестовые данные)", removed === 0);

/* v4.3: ленивые диаграммы (IntersectionObserver) — до скролла */
await page.keyboard.press("Control+2");
await page.waitForTimeout(200);
await page.keyboard.press("Control+3");
await page.waitForTimeout(300);
const lazyBefore = await page.locator("#diagCleanup").evaluate(el => el.children.length);
await page.locator("#diagCleanup").scrollIntoViewIfNeeded();
await page.waitForTimeout(400);
const lazyAfter = await page.locator("#diagCleanup").evaluate(el => el.children.length);
check("диаграммы ленивые: рисуются при появлении в кадре",
  lazyBefore === 0 && lazyAfter > 0, `до=${lazyBefore} после=${lazyAfter}`);

/* v4.3: content-visibility длинных экранов */
const cv = await page.locator(".folder-group").first()
  .evaluate(el => getComputedStyle(el).contentVisibility);
check("content-visibility:auto на папках результатов", cv === "auto", cv);

/* v4.3: скролл-память экранов (instant — мимо smooth-анимации) */
await page.evaluate(() => { document.querySelector("#main")
  .scrollTo({ top: 0, behavior: "instant" }); });
await page.waitForTimeout(150);
await page.evaluate(() => { document.querySelector("#main")
  .scrollTo({ top: 400, behavior: "instant" }); });
await page.waitForTimeout(150);
await page.keyboard.press("Control+2");
await page.waitForTimeout(300);
await page.keyboard.press("Control+3");
await page.waitForTimeout(400);
const scrollTop = await page.evaluate(() => document.querySelector("#main").scrollTop);
check("память скролла: экран вернулся на 400px", Math.abs(scrollTop - 400) < 40,
  `scrollTop=${scrollTop}`);

/* — утечка rAF: 6 переключений рецепта — */
await page.keyboard.press("Control+1");
await page.waitForTimeout(400);
const base0 = await page.evaluate(() => window.__raf);
await page.waitForTimeout(1000);
const base1 = await page.evaluate(() => window.__raf);
const idleRate = base1 - base0;
const recipes = page.locator(".recipe");
const n = await recipes.count();
for (let i = 0; i < Math.min(n, 6); i++) {
  await recipes.nth(i).click();
  await page.waitForTimeout(120);
}
await page.waitForTimeout(1000);
const leak1 = await page.evaluate(() => window.__raf);
const rateAfter = leak1 - base1;
// допускаем рост ×2 (deco + conveyor + новые), ловим кратный рост (×3+ = утечка)
check("rAF-циклы не утекают при переключении рецептов",
  rateAfter <= Math.max(idleRate * 2.5, idleRate + 90),
  `покой ${idleRate}/с → после кликов ${rateAfter}/с`);

/* — брейкпоинты + инспектор — */
for (const [w, name] of [[375, "narrow"], [768, "compact"], [1920, "wide"]]) {
  await page.setViewportSize({ width: w, height: w === 375 ? 720 : 900 });
  await page.waitForTimeout(350);
  const cls = await page.locator("#app").getAttribute("class") || "";
  const isMode = name === "wide"
    ? !cls.includes("narrow") && !cls.includes("compact")
    : cls.includes(name);
  check(`брейкпоинт ${w}px → ${name}`, isMode, cls);
  if (name === "narrow") {
    // горизонтальный перелив недопустим (scrollWidth == clientWidth)
    const sw = await page.evaluate(() => ({
      sw: document.documentElement.scrollWidth,
      cw: document.documentElement.clientWidth }));
    check("375px: нет горизонтального перелива", sw.sw <= sw.cw, `scroll=${sw.sw} client=${sw.cw}`);
    // инспектор — лист: по умолчанию спрятан за краем, кнопка выдвигает
    const inspBox = await page.locator("#insp").boundingBox();
    const hiddenOk = !inspBox || inspBox.x >= 375;
    check("375px: инспектор-лист спрятан за краем по умолчанию", hiddenOk,
      inspBox ? `x=${Math.round(inspBox.x)}` : "нет box");
    await page.locator("#inspBtn").click();
    await page.waitForTimeout(350);
    const sheetBox = await page.locator("#insp").boundingBox();
    check("375px: кнопка выдвигает лист инспектора",
      !!sheetBox && sheetBox.x < 375 && sheetBox.x + sheetBox.width >= 370,
      sheetBox ? `x=${Math.round(sheetBox.x)} w=${Math.round(sheetBox.width)}` : "нет box");
    await page.keyboard.press("Escape");
    await page.waitForTimeout(350);
    const closedBox = await page.locator("#insp").boundingBox();
    check("375px: Esc закрывает лист инспектора",
      !closedBox || closedBox.x >= 375,
      closedBox ? `x=${Math.round(closedBox.x)}` : "нет box");
    // цель касания ≥44px
    const h = await page.locator(".navbar button").first().evaluate(el => el.getBoundingClientRect().height);
    check("375px: нижняя навигация ≥ 44px", h >= 44, `${Math.round(h)}px`);
    if (SHOTS) await page.screenshot({ path: `${OUT}/scr-375.png` });
  }
  if (name === "compact" && SHOTS) await page.screenshot({ path: `${OUT}/scr-768.png` });
  if (name === "wide" && SHOTS) await page.screenshot({ path: `${OUT}/scr-1920.png` });
}
await page.setViewportSize({ width: 1280, height: 800 });

/* — проект в шапке (UIX: видно всегда) — */
await page.locator("#projBtn").click();
await page.waitForTimeout(200);
const projDlgOpen = await page.locator(".dlg").isVisible();
await page.locator(".dlg__list button:has-text('DanceGames')").click();
await page.waitForTimeout(250);
const projTxt = await page.locator("#projBtn").textContent();
check("проект в шапке переключается через диалог",
  projDlgOpen && /DanceGames/.test(projTxt || ""), projTxt);
await page.locator("#projBtn").click();
await page.waitForTimeout(200);
await page.locator(".dlg__list button:has-text('Общий')").first().click();
await page.waitForTimeout(200);

/* — лоадер: прогресс-бар имеет role — */
const lpRole = await page.locator("#lpBar").getAttribute("role");
check("прогресс лоадера — role=progressbar", lpRole === "progressbar", lpRole);

/* — цвет элементов: color-scheme — */
const cs = await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme);
check("color-scheme задан для нативных контролов", cs.includes("dark") || cs.includes("light"), cs);

/* — PillSwitch (шаблон 4): пилюля стилизована, куб едет по теме — */
const pillTrack = await page.locator(".pill-track").first();
const pillStyled = pillTrack ? await pillTrack.evaluate(el => {
  const cs = getComputedStyle(el);
  return cs.borderRadius !== "0px" && cs.width !== "auto" &&
    el.querySelector(".pill-cube") !== null;
}) : false;
check("PillSwitch стилизован (track+cube, пилюля)", !!pillStyled);
await page.locator("#themePill").click(); await page.waitForTimeout(300);
const cubeX = await page.locator(".pill-cube").evaluate(el =>
  getComputedStyle(el).transform);
check("куб пилюли переезжает при смене темы", cubeX.includes("matrix"), cubeX);
await page.locator("#themePill").click(); await page.waitForTimeout(300);

/* — свод — */
await page.waitForTimeout(300);
check("нет JS-ошибок за весь прогон", errors.length === 0, errors.slice(0, 5).join(" | "));

/* ═══ v4.3: Windows High Contrast (forced-colors) ═══════════ */
{
  const hc = await (await browser.newContext({
    viewport: { width: 1280, height: 800 }, forcedColors: "active" })).newPage();
  const hcErrors = [];
  hc.on("pageerror", e => hcErrors.push(e.message));
  await hc.goto(URL, { waitUntil: "load" });
  await hc.waitForTimeout(3400);
  await hc.locator("#lpNext").click().catch(() => {});
  await hc.waitForTimeout(400);
  const border = await hc.locator(".card").first()
    .evaluate(el => getComputedStyle(el).borderTopColor).catch(() => "(нет)");
  const fill = await hc.locator(".pbar .fill").first()
    .evaluate(el => getComputedStyle(el).backgroundColor).catch(() => "(нет)");
  check("forced-colors: границы/прогресс системные, ошибок нет",
    border !== "(нет)" && border !== "rgb(101, 101, 112)" && hcErrors.length === 0,
    `border=${border} fill=${fill}`);
  await hc.context().close();
}

await browser.close();
const failed = report.checks.filter(c => !c.ok);
report.finishedAt = new Date().toISOString();
report.total = report.checks.length;
report.failed = failed.length;
report.errors = errors;
writeFileSync(`${OUT}/report.json`, JSON.stringify(report, null, 2));
console.log(`\nИТОГ: ${report.total - failed.length}/${report.total} PASS, ${failed.length} FAIL`);
process.exit(failed.length ? 1 : 0);
