// app.js v4.3 — STUDIO.RS DESIGN SYSTEM приложение.
// Бэклог владельца: сворачиваемые сайдбары, контент по рецепту, группы
// плагинов, CRUD рецептов/переписчика, большая кнопка, конвейер, папки,
// избранное, мигающие сравнения, спарклайны, правка настроек.
// Каркас UIX: шапка 48 / нав 200→56 / инспектор 320 / статус 28.
// v4.2 (ревью GLM): фокус-трап и возврат фокуса в диалогах/просмотрщике
// (WAI-APG), гигиена rAF, живые фильтры очереди/результатов, вердикты
// по UIX §4.4, qmenu/gapply — настоящие кнопки, тосты aria-live, проект
// в шапке, F5-снимок, лист инспектора 375.
// v4.3 (ядро performance + UIX): единый пиксельный тикер TICK — один
// rAF-цикл на все анимации с автопаузой при скрытом окне/лоадере;
// делегирование событий (ACTIONS-карта, 3 слушателя на документ вместо
// десятков привязок на каждую перерисовку); роуминг ↑/↓/Home/End по
// спискам (UIX §6); fuzzy-палитра команд с подсветкой; живые ридауты
// (часы инспектора, прогресс генерации); конвейер отражает рецепт;
// память скролла экранов; предзагрузка соседей просмотрщика.
"use strict";

const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const REDUCED = matchMedia("(prefers-reduced-motion: reduce)");

/* ═══ TICK — единый пиксельный тикер (performance-ядро v4.3) ═══
   Один rAF-цикл обслуживает все кадровые задачи (deco, конвейер,
   часы, симуляцию прогресса): частота у каждой своя, пробуждения
   браузера — одно. Скрытое окно или лоадер — кадры не рисуются. */
const TICK = (() => {
  const jobs = new Map();          // name → {ms, fn, last}
  let raf = 0, running = false;
  function loop(now){
    raf = requestAnimationFrame(loop);
    if (document.hidden || $("#app")?.hidden) return;   // экономия: не рисуем зря
    for (const j of jobs.values())
      if (now - j.last >= j.ms){ j.last = now; j.fn(now); }
  }
  return {
    add(name, ms, fn){
      jobs.set(name, { ms, fn, last: 0 });
      if (!running){ running = true; raf = requestAnimationFrame(loop); }
    },
    remove(name){
      jobs.delete(name);
      if (!jobs.size){ cancelAnimationFrame(raf); running = false; }
    },
    get size(){ return jobs.size; },
  };
})();

/* ═══ ПИКСЕЛЬНЫЕ ИКОНКИ 5×5 + ЛОГО 10×8 (chrome.rs) ═══ */
const ICONS = {
  logo:["..#....#..","..##..##..","..######..",".########.",".##.##.##.",
        ".########.","..######..","...####..."],
  create:["..#..","..#..","#####","..#..","..#.."],
  queue:["###..",".....","###..",".....","###.."],
  results:["##.##","##.##",".....","##.##","##.##"],
  compare:["#...#","#...#","#####","#...#","#...#"],
  wish:[".#.#.","#####","#####",".###.","..#.."],
  health:["#...#",".#.#.","..#..",".#.#.","#...#"],
  settings:[".###.","#.#.#","#####","#.#.#",".###."],
  paw:[".#.#.","#####",".###.","..#..","..#.."],
  plus:["..#..","..#..","#####","..#..","..#.."],
  trash:["#####","..#..","..#..","..#..","..#.."],
  play:[".#...","###..",".###.","..###","...#."],
  edit:["...#.","..##.",".##..","#....","....."],
  check:["#....",".#...","..#..","...#.","....#"],
  x:["#...#",".#.#.","..#..",".#.#.","#...#"],
  caret:[".....",".....",".....",".#...","###.."],
  folder:["####.","#...#","#####","#...#","#####"],
  gear:[".###.","#.#.#","#####","#.#.#",".###."],
  star:["..#..",".###.","#####",".###.",".#.#."],
};
function px(name){
  const el = document.createElement("span");
  el.className = "px"; el.setAttribute("aria-hidden","true");
  const m = ICONS[name] || [];
  if (!m.length) return el;
  el.style.gridTemplateColumns = `repeat(${m[0].length},2px)`;
  for (const row of m) for (const ch of row){
    const i = document.createElement("i");
    if (ch === "#") i.className = "on";
    el.appendChild(i);
  }
  return el;
}
const pxHTML = n => px(n).outerHTML;
function renderPx(){
  $$("[data-px]").forEach(el => {
    el.innerHTML = "";
    el.appendChild(px(el.dataset.px));
  });
}

/* ═══ ДАННЫЕ (CRUD-живые) ═══ */
const NAV = [
  {id:"create", name:"Создать", icon:"create"},
  {id:"queue", name:"Очередь", icon:"queue", count:6},
  {id:"results", name:"Результаты", icon:"results"},
  {id:"compare", name:"Сравнить", icon:"compare"},
  {id:"wish", name:"Хочу", icon:"wish", count:3},
  {id:"health", name:"Что работает", icon:"health"},
  {id:"settings", name:"Настройки", icon:"settings"},
];
const PROJECTS = ["Общий", "DanceGames", "Project", "House", "Aura"];
const COMMANDS = [
  {go:"create", t:"Создать", d:"новая задача"},
  {go:"queue", t:"Очередь", d:"задачи и статусы"},
  {go:"results", t:"Результаты", d:"файлы готового"},
  {go:"compare", t:"Сравнить", d:"A или B"},
  {go:"wish", t:"Хочу", d:"идеи на потом"},
  {go:"health", t:"Что работает", d:"движки и ПК"},
  {go:"settings", t:"Настройки", d:"пути и числа"},
  {act:"theme", t:"Сменить тему", d:"тёмная ⇄ светлая"},
  {act:"cleanup", t:"Уборка результатов", d:"неизбранное → корзина"},
  {act:"loader", t:"Показать лоадер", d:"кот и прогресс"},
];
const STATUS_RU = {pending:"ждёт ▶", generating:"идёт", ok:"готово",
                   err:"ошибка", cancelled:"отменено"};

const RECIPES = [
  {n:"Фото — быстро", m:"Z-Image · 35 с", lic:"Apache", ok:true, sel:true,
   model:"Z-Image", vram:"≈ 10 ГБ", time:"≈ 35 с",
   params:{format:"16:9", variants:"2", seed:"1234", steps:"32",
           cfg:"4.5", denoise:"0.62", upscale:"×2", group:"Misc"}},
  {n:"Фото — чисто", m:"FLUX.2 klein · 10 с", lic:"Apache", ok:true, sel:false,
   model:"FLUX.2 klein", vram:"≈ 12 ГБ", time:"≈ 10 с",
   params:{format:"1:1", variants:"1", seed:"777", steps:"24",
           cfg:"3.5", denoise:"0.5", upscale:"×1", group:"Котики"}},
  {n:"Видео со звуком", m:"LTX-2.5 · 3–10 с", lic:"CC-BY", ok:false, sel:false,
   model:"LTX-2.5", vram:"≈ 14 ГБ", time:"≈ 3 мин",
   params:{format:"9:16", variants:"1", seed:"—", steps:"—",
           cfg:"—", denoise:"—", upscale:"×1", group:"Project"}},
  {n:"3D-предмет", m:"Pixal3D · 2 мин", lic:"Apache", ok:true, sel:false,
   model:"Pixal3D", vram:"≈ 8 ГБ", time:"≈ 2 мин",
   params:{format:"2k", variants:"1", seed:"901", steps:"—",
           cfg:"—", denoise:"—", upscale:"×1", group:"House"}},
  {n:"Remotion-ролик", m:"Remotion · 1–4 мин", lic:"MIT", ok:true, sel:false,
   model:"Remotion", vram:"≈ 4 ГБ", time:"≈ 1 мин",
   params:{format:"1080p", variants:"1", seed:"—", steps:"—",
           cfg:"—", denoise:"—", upscale:"×1", group:"Misc"}},
  {n:"Урок с озвучкой", m:"TTS+Qwen · 5 мин", lic:"MIT", ok:true, sel:false,
   model:"Qwen 412b QAT", vram:"≈ 6 ГБ", time:"≈ 5 мин",
   params:{format:"мд", variants:"1", seed:"—", steps:"—",
           cfg:"—", denoise:"—", upscale:"—", group:"Уроки"}},
];
// группы плагинов — папки (п.5): применить группу целиком
const PLUGIN_GROUPS = [
  {folder:"фото", open:true, items:[
    {n:"фото-ремоушен", t:"удаляет фон · comfy-нода"},
    {n:"дизер-град", t:"байеровский градиент"},
    {n:"upscale ×2", t:"img2img · 2 прохода"},
  ]},
  {folder:"видео", open:false, items:[
    {n:"видео-стабилизация", t:"сглаживает тряску · 1.1"},
    {n:"slowzoom 1.2×", t:"медленный зум"},
    {n:"loop-timeline", t:"бесшовный цикл"},
  ]},
  {folder:"3d", open:false, items:[
    {n:"3d-ретопо", t:"упрощает сетку · beta"},
    {n:"hdri-студия", t:"свет-окружение"},
  ]},
];
// workflow/lora/ноды для сайдбара (п.5)
const SIDEBAR_ASSETS = {
  workflows:[
    {n:"wf-portrait-v4.json", t:"comfy · 32 ноды"},
    {n:"wf-dithervid.json", t:"ltx + байер"},
    {n:"wf-mug-print.json", t:"blender + remotion"},
  ],
  loras:[
    {n:"pixel-cat-lora", t:"слой 12 · 144 МБ"},
    {n:"film-grain-4pct", t:"зерно · 96 МБ"},
    {n:"voice-warm", t:"tts · тембр"},
  ],
  nodes:[
    {n:"KSampler", t:"seed · cfg · steps"},
    {n:"VAEDecode", t:"latent → png"},
    {n:"BayerDither", t:"плагин · 4×4"},
    {n:"LTXAudio", t:"звук к видео"},
  ],
};
// переписчик (п.5): смена сервиса + сохранение шаблонов
const REWRITERS = [
  {n:"Qwen 412b QAT", d:"локально · порт 11434 · 4.1 c"},
  {n:"Qwen 72b Instruct", d:"локально · 2.3 c · проще"},
  {n:"EI-DeepSeek R1", d:"внешний EI-сервис · переключение"},
];
const RW_TEMPLATES = [
  {n:"суперпромпт v3", d:"детализация · свет · дизер"},
  {n:"краткий", d:"суть в 1 строку"},
  {n:"художественный", d:"ссылки на школы живописи"},
];
const QUEUE = [
  {name:"Фото · DanceGames", grp:"DanceGames", st:"generating", eta:"42 % · 18 с",
   pct:42, sel:true, cur:1, total:3,
   prompt:"котик-слизень в шапке, дизер-фон, 16:9, два варианта",
   thumb:"assets/cats/sit-dark.svg"},
  {name:"Видео · Project", grp:"Project", st:"pending", eta:"≈ 3 мин", pct:0,
   sel:false, cur:0, total:4,
   prompt:"видеоролик заставки, 9:16, звук",
   thumb:"assets/cats/fly-dark.svg"},
  {name:"3D · House", grp:"House", st:"pending", eta:"≈ 2 мин", pct:0,
   sel:false, cur:0, total:2,
   prompt:"модель кружки, low-poly, 2k текстуры",
   thumb:"assets/cats/stretch-dark.svg"},
  {name:"Фото · Aura", grp:"Aura", st:"ok", eta:"готово", pct:100, sel:false,
   cur:3, total:3, done:true,
   prompt:"скетч лица углём",
   thumb:"assets/cats/back-dark.svg"},
  {name:"Видео · Mist", grp:"Mist", st:"err", eta:"сбой движка", pct:63,
   sel:false, cur:2, total:5,
   prompt:"туман над рекой, 12 сек",
   thumb:"assets/cats/ball-dark.svg"},
  {name:"3D · Echo", grp:"Echo", st:"cancelled", eta:"отменено", pct:10,
   sel:false, cur:1, total:2,
   prompt:"монета с рельефом",
   thumb:"assets/cats/jar-dark.svg"},
];
// результаты: папки-группы + избранное (п.7)
const FOLDERS = [
  {folder:"DanceGames", files:[
    {f:"dance-games-01.png", t:"фото", d:"сегодня", star:true,
     path:"D:\\AI\\app\\runs\\DanceGames\\01.png",
     src:"assets/cats/sit-dark.svg", alt:"Котик-слизь сидит"},
    {f:"dance-games-02.png", t:"фото", d:"сегодня", star:false,
     path:"D:\\AI\\app\\runs\\DanceGames\\02.png",
     src:"assets/cats/fly-dark.svg", alt:"Котик и бабочка"},
  ]},
  {folder:"Project", files:[
    {f:"project-04.mp4", t:"видео", d:"вчера", star:false,
     path:"D:\\AI\\app\\runs\\Project\\04.mp4", src:"", alt:""},
    {f:"project-loop.mp4", t:"видео", d:"неделю", star:true,
     path:"D:\\AI\\app\\runs\\Project\\loop.mp4", src:"", alt:""},
  ]},
  {folder:"House", files:[
    {f:"house-mug.glb", t:"3d", d:"2 дня", star:false,
     path:"D:\\AI\\app\\runs\\House\\mug.glb", src:"", alt:""},
  ]},
  {folder:"Aura", files:[
    {f:"aura-sketch.png", t:"фото", d:"3 дня", star:false,
     path:"D:\\AI\\app\\runs\\Aura\\sketch.png",
     src:"assets/cats/back-dark.svg", alt:"Котик-слизь доволен"},
    {f:"aura-notes.md", t:"md", d:"неделю", star:false,
     path:"D:\\AI\\app\\runs\\Aura\\notes.md", src:"", alt:""},
  ]},
];
const CMP_CARDS = [
  {name:"котики · 2 варианта", st:"ждёт решения", ok:false, sel:true,
   a:{tag:"A · сид 1234 · Z-Image · 35 с", src:"assets/cats/sit-dark.svg",
      alt:"Вариант A: котик-слизь сидит"},
   b:{tag:"B · сид 4321 · FLUX.2 klein · 10 с", src:"assets/cats/stretch-dark.svg",
      alt:"Вариант B: котик-слизь потягивается"}},
  {name:"город · 4 варианта", st:"лучше A", ok:true, sel:false,
   a:{tag:"A · сид 777 · FLUX.2 klein", src:"assets/thumbs/city-fog.png",
      alt:"Вариант A: город в тумане"},
   b:{tag:"B · сид 778 · Z-Image", src:"assets/thumbs/dither-wave.png",
      alt:"Вариант B: дизер-волна"}},
  {name:"README.md · v1/v2", st:"ждёт решения", ok:false, sel:false, md:true,
   a:{tag:"A · 4 КБ · вчера", src:"", alt:""},
   b:{tag:"B · 5 КБ · сегодня", src:"", alt:""}},
];
const ENGINES = [
  {n:"ComfyUI", st:"ok", port:"8188", pid:"4021", vram:"1.5 ГБ", up:"2 ч"},
  {n:"Ollama", st:"pending", port:"11434", pid:"—", vram:"—", up:"—"},
  {n:"Демон студии", st:"ok", port:"8191", pid:"118", vram:"—", up:"1:24"},
  {n:"Старая студия (C#)", st:"err", port:"8190", pid:"—", vram:"—", up:"—"},
  {n:"Blender", st:"ok", port:"—", pid:"2200", vram:"12 ГБ", up:"3 ч"},
];
const SETTINGS_GROUPS = [
  {name:"Пути", rows:[["app","D:\\AI\\app"], ["выход","D:\\AI\\app\\out"]],
   fields:["app","выход"]},
  {name:"Порты", rows:[["ComfyUI","8188"], ["Ollama","11434"]],
   fields:["ComfyUI","Ollama"]},
  {name:"Очередь", rows:[["групповой лимит","500"], ["авто-повтор сбоя","выключен"]],
   fields:["групповой лимит","авто-повтор"]},
  {name:"Движки", rows:[["VRAM-мьютекс","14.4 ГБ"], ["таймаут LLM","60 с"]],
   fields:["VRAM-мьютекс","таймаут LLM"]},
  {name:"Здоровье", rows:[["VRAM warn","> 45 %"], ["CPU warn / bad","78 / 84 °C"],
   ["память warn / bad","< 8 / < 4 ГБ"], ["диск warn / bad","< 40 / < 15 ГБ"]],
   fields:["VRAM warn","CPU warn / bad","память warn / bad","диск warn / bad"]},
  {name:"Демон", rows:[["порт","8191"]], fields:["порт"]},
];
const IDEAS = [
  {t:"котик-слизень в шапке", done:true},
  {t:"логотип: дизер-волна", done:false},
  {t:"плейлист для рендера", done:false},
];

/* ═══ СОСТОЯНИЕ ═══ */
const S = {
  screen:"create", theme: localStorage.getItem("theme") || "dark",
  cmdkSel:0, cmdkItems:[], viewerIdx:null, viewerOpener:null, cmdkOpener:null,
  deco:null, diagrams:[], scene3d:null,
  rail:false, inspOn:true,            // сворачиваемые сайдбары (п.5)
  rwIdx:0,                            // выбранный переписчик
  cmpDel:[],                          // скрытые карточки сравнения
  proj:0,                             // активный проект (UIX §1)
  qGroup:"все",                       // фильтр группы очереди
  resF:{vid:"все", proj:"все", date:"все"},  // фильтры результатов
};

/* ═══ ХЕЛПЕРЫ ═══ */
function lamp(st){
  return `<span class="lamp ${st === "generating" ? "gen" : st}"></span>`;
}
function stText(st){
  return `<span class="tst ${st}">${lamp(st)}${STATUS_RU[st]}</span>`;
}
function esc(s){
  return String(s).replace(/&/g,"&amp;").replace(/</g,"&lt;")
    .replace(/>/g,"&gt;").replace(/"/g,"&quot;");
}
function catImg(){
  return `assets/sleep_cat-${S.theme}.svg`;
}
function emptyCatHTML(what, hint){
  return `<div class="empty">
    <span class="empty-cat"><img src="${catImg()}"
      alt="Спящий кот-слизь" draggable="false"
      style="width:100%;height:100%;object-fit:contain">
      <span class="snore" aria-hidden="true"></span></span>
    <p>${what}</p>
    ${hint ? `<p class="sub">${hint}</p>` : ""}
  </div>`;
}
function scrHeader(kicker, title, sub){
  return `<div class="screen-hdr"><div class="kicker">${kicker}</div>
    <h1>${title}</h1><div class="sub">${sub}</div></div>`;
}

/* ═══ ЭКРАН: СОЗДАТЬ (п.5) ═════════════════════════════════ */
function selRecipe(){ return RECIPES.find(r => r.sel) || RECIPES[0]; }

function screenCreate(){
  const r = selRecipe();
  return scrHeader("AI STUDIO / NO. 04 · RUST GPUI", "Новая задача",
      `${r.model} · ${r.m} · ${r.params.variants} варианта`)
  + `
  <div class="cr-grid">
    <div class="cr-side" id="crSide">
      <div class="card">
        <h2 class="side-h">Рецепты</h2>
        <div role="listbox" aria-label="Рецепты">
        ${RECIPES.map((rc,i)=>`
          <div class="recipe ${rc.sel?"is-on":""}" role="option"
            aria-selected="${!!rc.sel}" tabindex="0" data-r="${i}">
            <span class="prev">${pxHTML("paw")}<button class="prev-edit" data-act="recipe-edit"
              aria-label="Изменить рецепт ${esc(rc.n)}"
              title="Изменить рецепт">${pxHTML("edit")}</button></span>
            <span class="rmain"><span class="rname">${esc(rc.n)}</span>
              <span class="rmeta">${rc.m}</span></span>
            <span class="badge ${rc.ok?"ok":""}">${rc.lic}</span>
          </div>`).join("")}
        </div>
        <div class="cr-tools" style="margin-top:var(--sp-8)">
          <button class="btn sm" data-act="recipe-add">${pxHTML("plus")} Новый рецепт</button>
          <button class="btn sm danger" data-act="recipe-del">${pxHTML("trash")} Удалить</button>
        </div>
      </div>

      <div class="card">
        <h2 class="side-h">Переписчик</h2>
        <div class="rewriter">
          <span class="rw-cur" id="rwCur">сервис: <b>${REWRITERS[S.rwIdx].n}</b><br>
            <span class="sub">${REWRITERS[S.rwIdx].d}</span></span>
          <button class="btn sm" data-act="rw-swap" aria-label="Заменить переписчик">${pxHTML("settings")} Заменить</button>
        </div>
        <div class="btnrow" style="margin-top:var(--sp-8)">
          <button class="btn sm" data-act="rw-tpl">${pxHTML("folder")} Шаблоны</button>
          <button class="btn sm" data-act="rw-save">${pxHTML("check")} Сохранить</button>
          <button class="btn sm danger" data-act="rw-del">${pxHTML("trash")} Удалить</button>
        </div>
      </div>
    </div>

    <div>
      <div class="sec" style="margin-top:0"><h2>Текст задачи</h2>
        <textarea aria-label="Текст задачи" id="taskText"
          placeholder="Опиши одним абзацем: что получить (например: портрет в стиле pixel-art, 16:9, два варианта, мягкий дизер, янтарная лужа)"></textarea>
      </div>

      <div class="sec"><h2>Параметры рецепта «${esc(r.n)}»</h2>
        <div class="params" id="paramsBox">
          <span class="params__summary">формат ${r.params.format} · ${r.params.variants} варианта ·
            сид ${r.params.seed} · группа «${r.params.group}»</span>
          <button class="btn sm" data-act="toggle-params" aria-expanded="false">Изменить</button>
          <div class="params__form">
            <label class="field"><span class="field__label">Формат</span>
              <input class="input" value="${r.params.format}" aria-label="Формат"></label>
            <label class="field"><span class="field__label">Варианты</span>
              <input class="input" value="${r.params.variants}" aria-label="Варианты"></label>
            <label class="field"><span class="field__label">Сид</span>
              <input class="input" value="${r.params.seed}" aria-label="Сид" inputmode="numeric"></label>
            <label class="field"><span class="field__label">Шаги</span>
              <input class="input" value="${r.params.steps}" aria-label="Шаги"></label>
            <label class="field"><span class="field__label">CFG</span>
              <input class="input" value="${r.params.cfg}" aria-label="CFG"></label>
            <label class="field"><span class="field__label">Denoise</span>
              <input class="input" value="${r.params.denoise}" aria-label="Denoise"></label>
            <label class="field"><span class="field__label">Апскейл</span>
              <input class="input" value="${r.params.upscale}" aria-label="Апскейл"></label>
            <label class="field"><span class="field__label">Группа</span>
              <input class="input" value="${r.params.group}" aria-label="Группа"></label>
          </div>
        </div>
      </div>

      <div class="sec"><h2>Плагины к рецепту — группы-папки</h2>
        ${PLUGIN_GROUPS.map((g,gi)=>`
        <div class="plg-group ${g.open?"":"is-closed"}" data-g="${gi}">
          <div class="plg-head">
            <button type="button" class="plg-toggle" data-act="plg-toggle"
              aria-expanded="${!!g.open}">
              <span class="px" data-px="caret" aria-hidden="true"></span>
              <span>${esc(g.folder)}</span>
              <span class="gcount">${g.items.length}</span>
            </button>
            <button type="button" class="gapply" data-act="plg-apply" data-g="${gi}"
              aria-label="Применить всю группу «${esc(g.folder)}»">применить группу</button>
          </div>
          <div class="plg-list">
          ${g.items.map((p,pi)=>`
            <div class="plg">
              <span class="lamp ok"></span>
              <span class="plg__name">${esc(p.n)}</span>
              <span class="plg__meta">${esc(p.t)}</span>
              <button type="button" class="plg-x" data-act="plg-del" data-g="${gi}" data-p="${pi}"
                aria-label="Удалить плагин ${esc(p.n)}">${pxHTML("x")}</button>
            </div>`).join("")}
          </div>
        </div>`).join("")}
        <div class="btnrow">
          <button class="btn sm" data-act="plg-add">${pxHTML("plus")} Добавить плагин</button>
          <button class="btn sm" data-act="plg-newfolder">${pxHTML("folder")} Новая группа</button>
        </div>
      </div>

      <div class="sec"><h2>Workflow · LoRA · ноды</h2>
        <div class="wide-grid">
          <div class="card"><h2 class="side-h">WORKFLOW</h2>
            ${SIDEBAR_ASSETS.workflows.map(w=>`
              <div class="readout"><span>${esc(w.n)}</span>
                <span class="v sub">${esc(w.t)}</span></div>`).join("")}
          </div>
          <div class="card"><h2 class="side-h">LORA</h2>
            ${SIDEBAR_ASSETS.loras.map(w=>`
              <div class="readout"><span>${esc(w.n)}</span>
                <span class="v sub">${esc(w.t)}</span></div>`).join("")}
          </div>
          <div class="card"><h2 class="side-h">НОДЫ ГРАФА</h2>
            ${SIDEBAR_ASSETS.nodes.map(w=>`
              <div class="readout"><span>${esc(w.n)}</span>
                <span class="v sub">${esc(w.t)}</span></div>`).join("")}
          </div>
        </div>
      </div>

      <div class="sec"><h2>Пайплайн — живой конвейер</h2>
        <div class="diagram-container" id="diagPipeline"></div>
      </div>

      <div class="sec enqueue-sec">
        <button class="btn primary big" data-act="enqueue">${pxHTML("play")} Поставить в очередь</button>
        <span class="sub"><kbd>Ctrl</kbd>+<kbd>Enter</kbd> — поставить ·
          <kbd>Ctrl</kbd>+<kbd>K</kbd> — команды</span>
      </div>
    </div>
  </div>`;
}

/* ═══ ЭКРАН: ОЧЕРЕДЬ — один блок-лист слева (п.6) ═══════════ */
/* карточка деталей выбранной задачи — отдельный шаблон (v4.3):
   выбор строки обновляет ТОЛЬКО её, список не перерисовывается */
function queueDetailHTML(sel){
  return `
      <div style="font-size:var(--fs-16)">${esc(sel.name)}</div>
      <div class="sub" style="margin:var(--sp-2) 0 var(--sp-8)">
        группа «${esc(sel.grp)}» · ${stText(sel.st)}</div>
      ${sel.st === "err" ? `
      <div class="errcard" style="margin-bottom:var(--sp-12)">
        <div class="what">Что случилось: LTX-2.5 не ответил за 30 с (порт 8188).</div>
        <div class="fix">Что сделать: проверь движок в «Что работает» и нажми «Снова».</div>
        <button class="btn sm danger">${pxHTML("play")} Снова</button>
      </div>` : ""}
      <div class="steps" aria-label="Шаги: ${sel.cur} из ${sel.total}">
        ${Array.from({length:sel.total},(_,k)=>
          `<i class="steps__dot ${sel.done||k<sel.cur?"is-done":k===sel.cur?"is-cur":""}"
             aria-hidden="true"></i>` +
          (k<sel.total-1?`<i class="steps__line" aria-hidden="true"></i>`:"")).join("")}
        <span class="steps__label">${sel.done?"все шаги готовы":sel.cur>0?`шаги: ${sel.cur} из ${sel.total}`:"ждёт ▶"}</span>
      </div>
      <div class="pbar ${sel.st==="generating"?"is-gen":""}" role="progressbar"
           aria-valuenow="${sel.pct}" aria-valuemin="0" aria-valuemax="100"
           aria-label="Прогресс задачи">
        <div class="fill" style="width:${sel.pct}%"></div>
        <span class="pct">${sel.pct} %</span>
      </div>
      <div class="pbar-label"><span>${sel.pct} %</span><span>${esc(sel.eta)}</span></div>
      <div class="qprev" aria-label="Предпросмотр">
        <img src="${sel.thumb}" alt="Превью задачи" loading="lazy" decoding="async">
        ${sel.st==="generating"?`<span class="scanline" aria-hidden="true"></span>`:""}
      </div>
      <h3 class="side-h" style="margin-top:var(--sp-12)">ПРОМПТ</h3>
      <textarea id="qPrompt" aria-label="Промпт задачи" style="min-height:4rem">${esc(sel.prompt)}</textarea>
      <div class="btnrow" style="margin-top:var(--sp-8)">
        <button class="btn sm" data-act="q-rewrite">${pxHTML("edit")} Переписать (${esc(REWRITERS[S.rwIdx].n.split(" ")[0])})</button>
        <button class="btn sm" data-act="q-edit">Изменить</button>
        <button class="btn sm" data-act="q-dup">Дублировать</button>
        <button class="btn sm danger" data-act="q-cancel">Отменить</button>
      </div>
  `;
}

function screenQueue(){
  const sel = QUEUE.find(q => q.sel) || QUEUE[0];
  const waiting = QUEUE.filter(q => q.st === "pending").length;
  const going = QUEUE.filter(q => q.st === "generating").length;
  const groups = ["все", ...new Set(QUEUE.map(q => q.grp))];
  const shown = S.qGroup === "все" ? QUEUE : QUEUE.filter(q => q.grp === S.qGroup);
  return scrHeader("AI STUDIO / NO. 04", "Очередь",
      `${waiting} ждут ▶ · ${going} идёт · ${QUEUE.length} всего`)
  + `
  <div class="filters" style="margin-bottom:var(--sp-16)">
    <button class="btn sm" data-act="q-group" aria-haspopup="dialog">Группа: ${esc(S.qGroup)} ▾</button>
    <button class="btn sm primary" data-act="q-run-group">${pxHTML("play")} Запустить группу</button>
    <button class="btn sm" data-act="q-new">${pxHTML("plus")} Новая задача</button>
  </div>
  <div class="qgrid">
    <div class="qpanel" role="listbox" aria-label="Задачи">
      <div class="qpanel__hdr">
        <span>задачи</span>
        <span class="grow">${shown.length} строк · клик — выбрать · двойной — открыть файл</span>
      </div>
      ${shown.map(q => {
        const i = QUEUE.indexOf(q);
        return `
        <div class="qrow" role="option" tabindex="0" aria-selected="${!!q.sel}"
          data-q="${i}">
          ${lamp(q.st)}
          <span class="qname">${esc(q.name)}</span>
          <span class="qgrp">${esc(q.grp)}</span>
          <span class="qeta">${esc(q.eta)}</span>
          <button type="button" class="qmenu" data-act="qmenu" data-q="${i}"
            aria-label="Меню задачи ${esc(q.name)}" aria-haspopup="dialog">⋯</button>
        </div>`;
      }).join("")}
      ${shown.length === 0 ? emptyCatHTML(
        `В группе «${esc(S.qGroup)}» задач нет`,
        "смени группу или создай задачу в «Создать»") : ""}
    </div>
    <div class="card" data-detail>${queueDetailHTML(sel)}</div>
  </div>`;
}

/* ═══ ЭКРАН: РЕЗУЛЬТАТЫ — папки + избранное (п.7) ═══════════ */
function resFileVisible(fo, f){
  const {vid, proj, date} = S.resF;
  if (vid !== "все" && f.t !== vid) return false;
  if (proj !== "все" && fo.folder !== proj) return false;
  if (date === "сегодня" && f.d !== "сегодня") return false;
  return true;
}
function screenResults(){
  const folders = FOLDERS.map(fo => ({...fo,
    files: fo.files.filter(f => resFileVisible(fo, f))}));
  const total = folders.reduce((a,f)=>a+f.files.length,0);
  const starred = FOLDERS.reduce((a,f)=>a+f.files.filter(x=>x.star).length,0);
  const fActive = S.resF.vid !== "все" || S.resF.proj !== "все" || S.resF.date !== "все";
  return scrHeader("AI STUDIO / NO. 04", "Результаты",
      `${total} файлов · ${starred} в избранном · избранные живут вечно`)
  + `
  <div class="filters" style="margin-bottom:var(--sp-16)">
    <select aria-label="Вид" data-f="vid">
      <option value="все" ${S.resF.vid==="все"?"selected":""}>вид: всё</option>
      <option value="фото" ${S.resF.vid==="фото"?"selected":""}>фото</option>
      <option value="видео" ${S.resF.vid==="видео"?"selected":""}>видео</option>
      <option value="3d" ${S.resF.vid==="3d"?"selected":""}>3d</option>
      <option value="md" ${S.resF.vid==="md"?"selected":""}>md</option></select>
    <select aria-label="Проект" data-f="proj">
      <option value="все" ${S.resF.proj==="все"?"selected":""}>проект: все</option>
      <option value="DanceGames" ${S.resF.proj==="DanceGames"?"selected":""}>DanceGames</option>
      <option value="Project" ${S.resF.proj==="Project"?"selected":""}>Project</option>
      <option value="House" ${S.resF.proj==="House"?"selected":""}>House</option>
      <option value="Aura" ${S.resF.proj==="Aura"?"selected":""}>Aura</option></select>
    <select aria-label="Дата" data-f="date">
      <option value="все" ${S.resF.date==="все"?"selected":""}>дата: всё</option>
      <option value="сегодня" ${S.resF.date==="сегодня"?"selected":""}>сегодня</option>
      <option value="за неделю" ${S.resF.date==="за неделю"?"selected":""}>за неделю</option></select>
    <button class="btn sm" data-act="fav-filter" aria-pressed="false">${pxHTML("star")} только избранное</button>
    <button class="btn sm" data-act="cleanup">${pxHTML("trash")} Уборка</button>
    ${fActive ? `<button class="btn sm" data-act="res-clear">сбросить фильтры</button>` : ""}
  </div>
  ${FOLDERS.map((fo, fiReal) => {
    const files = fo.files.filter(f => resFileVisible(fo, f));
    if (fActive && !files.length) return "";   // пустые папки под фильтром прячем
    const closed = fiReal === 1 && !fActive;
    return `
  <div class="folder-group ${closed?"is-closed":""}" data-f="${fiReal}">
    <button class="folder-head" data-act="folder-toggle" aria-expanded="${!closed}">
      <span class="px" data-px="folder" aria-hidden="true"></span>
      <span class="caret px" data-px="caret" aria-hidden="true"></span>
      <span class="fname">${esc(fo.folder)}</span>
      <span class="fcount">${files.length} файлов</span>
    </button>
    <div class="rgrid">
      ${files.map((f)=>{
        const ii = fo.files.indexOf(f);
        return `
      <div class="rcard" data-file="${fiReal}:${ii}">
        <div class="thumb" data-act="viewer" data-file="${fiReal}:${ii}"
          role="button" tabindex="0" aria-label="Открыть ${esc(f.f)}"
          title="Открыть просмотрщик · клик — открыть, клик по имени — копировать">
          ${f.src?`<img src="${f.src}" alt="${esc(f.alt)}" loading="lazy" decoding="async">`:esc(f.t)}
        </div>
        <div class="fmeta">
          <span class="fname copyable" data-copy="${esc(f.f)}" role="button" tabindex="0"
            title="Клик — копировать имя файла">${esc(f.f)}</span>
          <button class="star ${f.star?"on":""}" data-act="fav" data-file="${fiReal}:${ii}"
            aria-pressed="${f.star}" aria-label="Избранное: ${esc(f.f)}"
            title="${f.star?"снять звезду":"в избранное"}">${f.star?"★":"☆"}</button>
        </div>
        <div class="fmeta">
          <span class="copyable" data-copy="${esc(f.t)} · ${esc(f.d)}">${esc(f.t)} · ${esc(f.d)}</span>
        </div>
      </div>`;
      }).join("")}
    </div>
  </div>`;
  }).join("")}
  ${total === 0 ? emptyCatHTML("Под фильтры ничего не попало",
      "сбрось фильтры или создай что-нибудь — результат появится здесь") : ""}
  <div class="sec"><h2>Сколько живёт неизбранное</h2>
    <div class="diagram-container" id="diagCleanup"></div>
  </div>`;
}

/* ═══ ЭКРАН: СРАВНИТЬ (п.9) ═════════════════════════════════ */
/* сцена сравнения A/B — отдельный шаблон (v4.3): выбор карточки
   перерисовывает только сцену, список не трогается */
function compareStageHTML(c){
  const selC = c;
  return `      <div class="cwrap">
        <div class="cpanel ${c_val(selC)?"is-win":""}">
          <p class="cpanel__tag">${esc(selC.a.tag)}</p>
          ${selC.md ? `<div class="cimg" style="display:flex;align-items:center;
              justify-content:center;font-size:var(--fs-32);color:var(--c-accent)">Aa</div>`
            : `<img class="cimg" src="${selC.a.src}" alt="${esc(selC.a.alt)}"
                loading="lazy" decoding="async">`}
        </div>
        <div class="cpanel">
          <p class="cpanel__tag">${esc(selC.b.tag)}</p>
          ${selC.md ? `<div class="cimg" style="display:flex;align-items:center;
              justify-content:center;font-size:var(--fs-32);color:var(--c-accent)">Aa</div>`
            : `<img class="cimg" src="${selC.b.src}" alt="${esc(selC.b.alt)}"
                loading="lazy" decoding="async">`}
        </div>
      </div>
      <label class="field"><span class="field__label">Комментарий к сравнению</span>
        <textarea style="min-height:3rem" aria-label="Комментарий"
          placeholder="чем лучше — одной строкой, попадёт в отзыв вкуса"></textarea></label>
      <div class="verdict" role="group" aria-label="Вердикт">
        <button class="btn primary" data-act="verdict" data-verdict="a">Лучше A</button>
        <button class="btn" data-act="verdict" data-verdict="b">Лучше B</button>
        <button class="btn" data-act="verdict" data-verdict="same">Одинаково</button>
        <button class="btn danger" data-act="verdict" data-verdict="bad">Оба плохо</button>
      </div>`;
}

function screenCompare(){
  const visible = CMP_CARDS.filter((c,i)=>!S.cmpDel.includes(i));
  const selC = visible.find(c => c.sel) || visible[0];
  return scrHeader("AI STUDIO / NO. 04", "Сравнить",
      `Карточка ${visible.length?visible.indexOf(selC)+1:0} из ${visible.length} · фото и md читаются одинаково`)
  + `
  <div class="cmp">
    <div class="cmp__list" role="listbox" aria-label="Кандидаты сравнения">
      ${visible.map(c=>{
        const ci = CMP_CARDS.indexOf(c);
        return `
        <div class="cmp__item ${c.sel?"is-on":""}" role="option" tabindex="0"
          aria-selected="${!!c.sel}" data-cmp="${ci}">
          ${c.md ? `<span class="cmp__md" aria-hidden="true">Aa</span>`
                 : `<img src="${c.a.src}" alt="" loading="lazy" decoding="async">`}
          <span class="cmp__meta">${esc(c.name)}
            <em>${c.ok?'<i class="lamp ok"></i>':'<i class="lamp gen"></i>'} ${esc(c.st)}</em>
          </span>
          <button class="cmp__del" data-act="cmp-del" data-cmp="${ci}"
            aria-label="Удалить из сравнения: ${esc(c.name)}"
            title="Удалить из сравнения">${pxHTML("x")}</button>
        </div>`;
      }).join("")}
      ${visible.length === 0 ? emptyCatHTML(
        "Сравнение закончилось — вердикты в «Результатах»",
        "добавь новые карточки из результатов") : ""}
    </div>
    ${selC ? `<div class="cmp__stage">${compareStageHTML(selC)}</div>` : ""}
  </div>`;
}
function c_val(c){ return c.ok; }

/* ═══ ЭКРАН: ХОЧУ ════════════════════════════════════════════ */
function screenWish(){
  const done = IDEAS.filter(i => i.done).length;
  const word = n => { const m10=n%10, m100=n%100;
    return (m10===1&&m100!==11)?"идея":([2,3,4].includes(m10)&&![12,13,14].includes(m100))?"идеи":"идей"; };
  return scrHeader("AI STUDIO / NO. 04", "Хочу",
      `${IDEAS.length} ${word(IDEAS.length)} · ${done} сделано`)
  + `
  <div class="filters" style="margin-bottom:var(--sp-16)">
    <input type="text" id="ideaInput" style="flex:1;min-width:10rem"
      placeholder="Новая идея" aria-label="Новая идея">
    <button class="btn primary sm" data-act="wish-add">${pxHTML("plus")} Добавить</button>
  </div>
  ${IDEAS.length === 0 ? emptyCatHTML(
      "Запиши идею на потом — она попадёт в wishlist.json",
      "идея не ставит задачу в очередь, просто не теряется") : `
  <div class="qpanel" role="list" aria-label="Идеи">
    ${IDEAS.map((it,i)=>`
    <div class="wrow" role="listitem">
      <input type="checkbox" class="wrow__check" ${it.done?"checked":""}
        data-act="wish-done" data-i="${i}"
        aria-label="${esc(it.t)}: ${it.done?"сделано":"не сделано"}">
      <span class="wrow__text ${it.done?"tst cancelled":""}">${esc(it.t)}</span>
      <span class="pri ${i===0?"pri--hi":""}">${i===0?"важно":"потом"}</span>
      <button class="btn sm" data-act="wish-togo" data-i="${i}">${pxHTML("play")} в задачу</button>
      <button class="btn sm icon" data-act="wish-del" data-i="${i}"
        aria-label="Удалить ${esc(it.t)}">${pxHTML("trash")}</button>
    </div>`).join("")}
  </div>`}
  <div class="sec"><h2>Котик-генератор идей</h2>
    <div class="empty" style="border:var(--bdr) solid var(--c-line)">
      <span class="empty-cat small"><img src="${catImg()}"
        alt="Кот-слизь" draggable="false"
        style="width:100%;height:100%;object-fit:contain"></span>
      <p>Котик подкидывает идеи из твоих заметок и рецептов.
         Вдохновение — локальное, без облака.</p>
      <button class="btn sm" data-act="idea-gen">Подкинь идею</button>
    </div>
  </div>`;
}

/* ═══ ЭКРАН: ЧТО РАБОТАЕТ (п.10) ════════════════════════════ */
function screenHealth(){
  return scrHeader("AI STUDIO / NO. 04", "Что работает",
      "ComfyUI работает · Ollama выключен · VRAM 1.5 / 16 ГБ")
  + `
  <div class="filters" style="margin-bottom:var(--sp-16)">
    <button class="btn sm" data-act="health-refresh">${pxHTML("gear")} Обновить</button>
    <button class="btn sm danger" data-act="health-free">Освободить ПК</button>
  </div>
  <div class="wide-grid">
    <div class="hpanel">
      <div class="qpanel__hdr"><span>движки</span>
        <span class="grow">инвентаризация: 11 ролей · сирот 0 · watchdog 60 с</span></div>
      <div class="hrow hrow--head" aria-hidden="true">
        <span>движок</span><span>состояние</span><span>порт</span>
        <span>PID</span><span>VRAM</span><span>аптайм</span></div>
      ${ENGINES.map(e=>`
      <div class="hrow">
        <span>${esc(e.n)}</span>
        <span>${lamp(e.st)}<span class="tst ${e.st}">${STATUS_RU[e.st]||e.st}</span></span>
        <span class="muted mono">${e.port}</span><span class="muted mono">${e.pid}</span>
        <span class="muted mono">${e.vram}</span><span class="muted mono">${e.up}</span>
      </div>`).join("")}
    </div>
    <div class="hpc">
      <div class="qpanel__hdr"><span>ПК · пороги из настроек</span></div>
      <div class="hpc__row"><span>VRAM</span><span class="mono">1.5 / 16 ГБ</span>
        <span class="hpc__lim">порог 45 %</span><i class="lamp ok"></i></div>
      <div class="hpc__row"><span>CPU</span><span class="mono">62 °C</span>
        <span class="hpc__lim">warn 78 · bad 84</span><i class="lamp ok"></i></div>
      <div class="hpc__row"><span>память</span><span class="mono">12 / 32 ГБ</span>
        <span class="hpc__lim">warn 8 · bad 4</span><i class="lamp ok"></i></div>
      <div class="hpc__row"><span>диск D:</span><span class="mono">210 ГБ</span>
        <span class="hpc__lim">warn 40 · bad 15</span><i class="lamp ok"></i></div>
    </div>
    <div class="bezel">
      <p class="readout-clk lbl" style="padding:0">отклик ComfyUI, мс</p>
      <div class="spark" role="img" aria-label="Спарклайн отклика: 8 значений от 4 до 16 мс">
        <i style="height:12px"></i><i style="height:8px"></i><i style="height:16px"></i>
        <i style="height:8px"></i><i class="hi" style="height:4px"></i>
        <i style="height:12px"></i><i style="height:8px"></i><i style="height:16px"></i>
      </div>
    </div>
    <div class="scene-wrap">
      <div class="scene" id="scene3d" tabindex="0" role="application"
        aria-label="3D-комната студии: тяни мышью или стрелки">
        <div class="scene__room" id="sceneRoom">
          <div class="scene__face scene__wall-b"></div>
          <div class="scene__face scene__wall-l"></div>
          <div class="scene__face scene__wall-r"></div>
          <div class="scene__face scene__floor"></div>
          <div class="scene__monitor">QUEUE 42%</div>
        </div>
      </div>
      <div class="scene__hint"><span>Тянуть мышью — вращать</span>
        <span>← → ↑ ↓ — шаг 4°</span><span>двойной клик — сброс</span></div>
    </div>
  </div>
  <div class="sec"><h2>Слои студии</h2>
    <div class="diagram-container" id="diagLayers"></div>
  </div>`;
}

/* ═══ ЭКРАН: НАСТРОЙКИ (п.11) ═══════════════════════════════ */
function screenSettings(){
  return scrHeader("AI STUDIO / NO. 04", "Настройки",
      "пути и числа · правка по группам на месте")
  + `
  <div class="wide-grid">
    ${SETTINGS_GROUPS.map((g)=>`
    <div class="sgroup">
      <div class="sgroup__head">
        <p class="sgroup__name">${esc(g.name)}</p>
        <button class="btn sm" data-act="toggle-group" aria-expanded="false">Изменить</button>
      </div>
      ${g.rows.map(([k,v])=>`
      <div class="srow"><span class="srow__label">${esc(k)}</span>
        <span class="srow__value mono copyable" data-copy="${esc(v)}"
          role="button" tabindex="0" title="Клик — копировать значение">${esc(v)}</span></div>`).join("")}
      <div class="sgroup__form">
        ${g.fields.map(f=>{
          const cur = g.rows.find(([k]) => k === f);
          return `
        <label class="field"><span class="field__label">${esc(f)}</span>
          <input class="input" value="${cur ? esc(cur[1]) : ""}" aria-label="${esc(f)}"></label>`;
        }).join("")}
      </div>
    </div>`).join("")}
  </div>
  <div class="sec"><h2>Состояние задачи</h2>
    <div class="diagram-container" id="diagState"></div>
  </div>
  <div class="danger-zone">
    <div style="font-size:var(--fs-12);color:var(--c-err)">Опасная зона</div>
    <div class="consequence">Сброс настроек удалит пути и порты.
      Очередь и результаты не тронутся.</div>
    <button class="btn danger" data-act="reset-confirm">Сбросить настройки…</button>
  </div>`;
}

const SCREENS = {create:screenCreate, queue:screenQueue, results:screenResults,
  compare:screenCompare, wish:screenWish, health:screenHealth, settings:screenSettings};

/* ═══ КАРКАС ═══ */
const app = $("#app"), main = $("#main"), nav = $("#nav"),
      navbar = $("#navbar"), insp = $("#insp"), status = $("#status");

function renderNav(){
  NAV.forEach(n => {
    if (n.id === "queue") n.count = QUEUE.length;
    if (n.id === "wish") n.count = IDEAS.length;
  });
  nav.innerHTML = NAV.map(n=>`
    <button data-go="${n.id}" ${S.screen===n.id?'aria-current="true"':''}>
      ${pxHTML(n.icon)}<span>${n.name}</span>
      ${n.count!=null?`<span class="nav-count">${n.count}</span>`:""}
    </button>`).join("");
  navbar.innerHTML = NAV.map(n=>`
    <button data-go="${n.id}" ${S.screen===n.id?'aria-current="true"':''}>
      ${pxHTML(n.icon)}<span>${n.name}</span></button>`).join("");
  $$("#nav button").forEach(b => b.onclick = () => go(b.dataset.go));
  $$("#navbar button").forEach(b => b.onclick = () => go(b.dataset.go));
}
function renderInsp(){
  const r = selRecipe();
  // значения копируются кликом — обработчик делегирован (v4.3)
  const ro = (k, v, acc) =>
    `<div class="readout"><span>${k}</span>
      <span class="v ${acc||""} copyable" data-copy="${esc(String(v).replace(/<[^>]*>/g,""))}"
        role="button" tabindex="0" title="Клик — копировать">${esc(String(v))}</span></div>`;
  insp.innerHTML = `
    <h2>Что будет использовано</h2>
    ${ro("рецепт", r.n, "acc")}
    ${ro("модель", r.model)}
    ${ro("лицензия", r.lic)}
    ${ro("VRAM", r.vram)}
    ${ro("время", r.time)}
    ${ro("плагины", PLUGIN_GROUPS.reduce((a,g)=>a+g.items.length,0))}
    <div class="sec-i"><h2>Переписчик</h2>
      ${ro("сервис", REWRITERS[S.rwIdx].n, "acc")}
      ${ro("шаблон", "суперпромпт v3")}</div>
    <div class="sec-i"><h2>Состояние</h2>
      <div class="readout-clk" id="inspClkBox">
        <span class="lbl">местное время</span>
        <span class="big" id="inspClk">--:--:--</span>
      </div>
      ${ro("очередь", `${QUEUE.filter(q=>q.st==="pending").length} ждут ▶`)}
      <div class="readout"><span>идёт</span>
        <span class="v acc copyable" id="inspGoing"
          data-copy="DanceGames · 42 %" role="button" tabindex="0"
          title="Клик — копировать">DanceGames · 42 %</span></div>
    </div>`;
  drawClock();   // мгновенное значение, дальше — тикер 1 Гц
}
/* живые ридауты: часы и прогресс генерации (одна задача TICK) */
function drawClock(){
  const el = $("#inspClk");
  if (el) el.textContent =
    new Date().toLocaleTimeString("ru-RU", { hour12: false });
}
function drawQueueLive(){
  const q = QUEUE.find(x => x.st === "generating");
  if (!q) return;
  q.pct = Math.min(100, q.pct + 1);
  const i = QUEUE.indexOf(q);
  const row = $(`[data-q="${i}"] .qeta`);
  if (row) row.textContent = q.pct + " %";
  if (q.sel){
    const bar = $("[data-detail] .pbar");
    if (bar){
      bar.setAttribute("aria-valuenow", q.pct);
      const fill = bar.querySelector(".fill"); if (fill) fill.style.width = q.pct + "%";
      const pct = bar.querySelector(".pct"); if (pct) pct.textContent = q.pct + " %";
      const lab = $("[data-detail] .pbar-label span"); if (lab) lab.textContent = q.pct + " %";
    }
  }
  const going = $("#inspGoing");
  if (going){ going.textContent = `${q.grp} · ${q.pct} %`;
    going.dataset.copy = going.textContent; }
}
function renderStatus(){
  const st = (cls, txt) =>
    `<span class="${cls}" title="${esc(txt)}">${txt}</span>`;
  status.innerHTML =
    `${st("st-acc","3 задачи ждут ▶")}<span class="sep">·</span>
     ${st("st-muted","VRAM 1.5 / 16 ГБ")}<span class="sep">·</span>
     ${st("st-err","TTS выключен")}<span class="sep">·</span>
     ${st("st-muted","тема: "+(S.theme === "dark" ? "тёмная" : "светлая"))}`;
}
function stopDiagrams(){
  S.io?.disconnect(); S.io = null;   // ленивые наблюдатели не утекают
  S.diagrams.forEach(d => d && d()); S.diagrams = [];
  if (S.scene3d){ S.scene3d(); S.scene3d = null; }
}
/* фокус не теряется при перерисовке экрана (UIX §6):
   запоминаем элемент по стабильным data-атрибутам и возвращаем фокус */
function focusKey(el){
  if (!el || !el.closest || !el.closest("#main, #navbar, #nav")) return null;
  if (el.id) return "#" + el.id;
  const attrs = ["data-r","data-q","data-cmp","data-i","data-file","data-f",
    "data-verdict","data-g","data-p"].filter(a => el.getAttribute(a) != null)
    .map(a => `[${a}="${el.getAttribute(a)}"]`).join("");
  const act = el.getAttribute("data-act");
  if (!attrs && !act) return null;
  return `#main ${el.tagName.toLowerCase()}${attrs}${act ? `[data-act="${act}"]` : ""}`;
}
function renderScreen(){
  const fk = focusKey(document.activeElement);
  stopDiagrams();   // гигиена: старые rAF-циклы гаснут до новой вставки
  main.innerHTML = `<div class="screen">${SCREENS[S.screen]()}</div>`;
  renderPx();
  bindScreen();
  if (fk){ const el = document.querySelector(fk);
    if (el && el.focus) el.focus({ preventScroll: true }); }
}
/* память скролла: экран помнит, докуда доскроллили (v4.3);
   восстановление мгновенное — новый контент не «плывёт» анимацией */
const SCROLLS = {};
function go(id){
  SCROLLS[S.screen] = main.scrollTop;
  stopDiagrams();
  S.screen = id;
  renderAll();
  main.scrollTo({ top: SCROLLS[id] || 0, behavior: "instant" });
}
function renderAll(){
  renderNav(); renderScreen(); renderInsp(); renderStatus(); layout();
}

/* ═══ ПРИВЯЗКА ДЕЙСТВИЙ ЭКРАНА ═══ */
/* ═══ ДЕЛЕГИРОВАНИЕ СОБЫТИЙ (ядро v4.3) ══════════════════════
   Один слушатель на документ вместо десятков привязок на каждую
   перерисовку: renderScreen не тратит время на bind, DOM-перестановки
   не рвут обработчики, экран переключается быстрее. Действия — в
   ACTIONS-карте; выбор строк — data-q/data-r/data-cmp; копирование —
   .copyable; Enter/Space — не-нативные интерактивы; ↑/↓/Home/End —
   роуминг по спискам (UIX §6). */
function copyText(el){
  const text = el.dataset.copy || el.textContent.trim();
  if (navigator.clipboard)
    navigator.clipboard.writeText(text)
      .then(() => toast(`Скопировано: ${text.slice(0,48)}`, "ok"))
      .catch(() => toast("Браузер запретил буфер — текст выделен", "err"));
  else toast("Выделено: " + text.slice(0,48), "ok");
}
function pickRow(row){
  if (row.hasAttribute("data-q")){
    /* очередь: выделение НА МЕСТЕ — список живёт, панель деталей
       перерисовывается одна (v4.3). dblclick и ↑/↓ работают без
       перерисовки, скролл и фокус не дёргаются */
    const i = +row.dataset.q;
    QUEUE.forEach((q,k) => q.sel = k === i);
    $$("[role=option][data-q]", main).forEach(r =>      // строки, не кнопки ⋯
      r.setAttribute("aria-selected", String(+r.dataset.q === i)));
    const detail = $("[data-detail]");
    if (detail) detail.innerHTML = queueDetailHTML(QUEUE[i]);
  } else if (row.hasAttribute("data-r")){
    RECIPES.forEach(r => r.sel = false);
    RECIPES[+row.dataset.r].sel = true;
    renderScreen(); renderInsp();   // рецепт меняет параметры и конвейер
  } else if (row.hasAttribute("data-cmp")){
    const i = +row.dataset.cmp;
    CMP_CARDS.forEach((c,k) => c.sel = k === i);
    const list = row.closest("[role=listbox]");
    $$("[role=option]", list).forEach(o => {
      o.classList.toggle("is-on", o === row);
      o.setAttribute("aria-selected", String(o === row));
    });
    const stage = $(".cmp__stage");
    if (stage && CMP_CARDS[i]) stage.innerHTML = compareStageHTML(CMP_CARDS[i]);
  }
}

const ACTIONS = {
  /* — создание — */
  "toggle-params": b => {
    const p = b.closest(".params");
    const open = p.classList.toggle("is-open");
    b.setAttribute("aria-expanded", String(open));
  },
  "plg-toggle": b => {
    const g = b.closest(".plg-group");
    const closed = g.classList.toggle("is-closed");
    b.setAttribute("aria-expanded", String(!closed));
  },
  "plg-apply": b => {
    const g = PLUGIN_GROUPS[+b.dataset.g];
    g.open = true;
    toast(`Группа «${g.folder}» применена: ${g.items.length} плагина в рецепте`, "ok");
  },
  "plg-del": b => {
    const {g, p} = b.dataset;
    const item = PLUGIN_GROUPS[+g].items[+p];
    PLUGIN_GROUPS[+g].items.splice(+p, 1);
    toast(`Плагин «${item.n}» удалён из рецепта`, "ok");
    renderScreen();
  },
  "rw-swap": () =>
    dialog({ title:"Заменить переписчик",
      bodyHTML:`<p>Текущий: <b>${esc(REWRITERS[S.rwIdx].n)}</b>. Выбери новый сервис —
        промпты будут переписывать его. Шаблоны сохраняются.</p>`,
      list: REWRITERS.map((rw)=>({ label:rw.n, sub:rw.d,
        run:()=>{ S.rwIdx = REWRITERS.indexOf(rw);
          renderScreen(); renderInsp();
          toast(`Переписчик: ${rw.n}`, "ok"); } })),
    }),
  "rw-tpl": () =>
    dialog({ title:"Шаблоны переписчика",
      bodyHTML:`<p>Шаблон — правило, по которому текст превращается в суперпромпт.
        Сохранённые шаблоны живут в <b>app\\rewriters\\</b>.</p>`,
      list: RW_TEMPLATES.map(t=>({ label:t.n, sub:t.d,
        run:()=>toast(`Шаблон «${t.n}» применён`, "ok") })),
    }),
  "rw-save": () =>
    toast("Шаблон переписчика сохранён: app\\rewriters\\superv3.json", "ok"),
  "rw-del": () =>
    dialog({ title:`Удалить сервис «${REWRITERS[S.rwIdx].n}»?`, err:true,
      bodyHTML:"Переписчик исчезнет из списка. Текущие промпты не пострадают.",
      okLabel:"Удалить", okClass:"danger", onOK:()=>{
        if (REWRITERS.length > 1){
          REWRITERS.splice(S.rwIdx, 1);
          S.rwIdx = 0;
          renderScreen(); renderInsp();
        }
        toast("Сервис удалён из списка", "err");
      }}),
  "recipe-add": () =>
    dialog({ title:"Новый рецепт",
      bodyHTML:`<label class="field"><span class="field__label">Имя</span>
        <input class="input" id="nrName" placeholder="например: Аватарки — шапки" aria-label="Имя рецепта"></label>
        <p class="dlg__note">Рецепт появится в списке: клик — выбрать, карандаш на превью — изменить.</p>`,
      okLabel:"Добавить", onOK:()=>{
        const name = $("#nrName")?.value.trim() || "Новый рецепт";
        RECIPES.push({n:name, m:"модель · время", lic:"MIT", ok:true,
          sel:false, model:"—", vram:"—", time:"—",
          params:{format:"16:9", variants:"2", seed:"—", steps:"—",
            cfg:"—", denoise:"—", upscale:"×1", group:"Misc"}});
        renderScreen(); renderInsp();
        toast("Рецепт добавлен — нажми на него, чтобы выбрать", "ok");
      }}),
  "recipe-edit": b => {
    const r = RECIPES[+(b.closest("[data-r]")?.dataset.r ?? 0)] || selRecipe();
    dialog({ title:`Изменить «${r.n}»`,
      bodyHTML:`<label class="field"><span class="field__label">Имя</span>
        <input class="input" id="reName" value="${esc(r.n)}" aria-label="Имя рецепта"></label>
        <label class="field"><span class="field__label">Модель · время</span>
        <input class="input" id="reMeta" value="${esc(r.m)}" aria-label="Модель и время"></label>`,
      okLabel:"Сохранить", onOK:()=>{
        r.n = $("#reName")?.value.trim() || r.n;
        r.m = $("#reMeta")?.value.trim() || r.m;
        renderScreen(); renderInsp();
        toast("Рецепт обновлён", "ok");
      }});
  },
  "recipe-del": () =>
    dialog({ title:`Удалить «${selRecipe().n}»?`, err:true,
      bodyHTML:"Рецепт исчезнет из списка. Задачи в очереди не тронутся.",
      okLabel:"Удалить", okClass:"danger", onOK:()=>{
        const i = RECIPES.indexOf(selRecipe());
        RECIPES.splice(i, 1);
        if (RECIPES[0]) RECIPES[0].sel = true;
        renderScreen(); renderInsp();
        toast("Рецепт удалён", "err");
      }}),
  "plg-add": () =>
    dialog({ title:"Добавить плагин",
      bodyHTML:`<p>Плагин — comfy-нода или скрипт, встраивается в рецепт
        и появляется в его параметрах.</p>
        <input class="input" placeholder="поиск: ремоушен, видео, 3d…" aria-label="Поиск">`,
      list:[
        {label:"фото-ремоушен", sub:"удаляет фон", run:()=>toast("Плагин добавлен", "ok")},
        {label:"видео-стабилизация", sub:"сглаживает · 1.1", run:()=>toast("Плагин добавлен", "ok")},
        {label:"3d-ретопо", sub:"упрощает сетку · beta", run:()=>toast("Плагин добавлен", "ok")},
      ]}),
  "plg-newfolder": () =>
    dialog({ title:"Новая группа плагинов",
      bodyHTML:`<label class="field"><span class="field__label">Имя папки</span>
        <input class="input" id="ngName" placeholder="например: анимации" aria-label="Имя группы"></label>
        <p class="dlg__note">Группу можно применить к рецепту целиком одной кнопкой.</p>`,
      okLabel:"Создать", onOK:()=>{
        const name = $("#ngName")?.value.trim() || "новая группа";
        PLUGIN_GROUPS.push({folder:name, open:true, items:[]});
        renderScreen(); toast("Группа создана", "ok");
      }}),
  "enqueue": b => {
    b.classList.add("is-loading");
    setTimeout(() => {
      b.classList.remove("is-loading");
      toast("Задача в очереди: id 8cd10000 — запусти её ▶ в «Очереди»", "ok");
    }, 800);
  },

  /* — очередь — */
  "q-group": b =>
    dialog({ title:"Группа очереди", opener:b,
      bodyHTML:`<p>Показать задачи одной группы или все. Порядок в списке не меняется.</p>`,
      list: ["все", ...new Set(QUEUE.map(q => q.grp))].map(g => ({ label:g,
        sub: g === "все" ? `${QUEUE.length} задач` :
          `${QUEUE.filter(q => q.grp === g).length} задач · группа`,
        isCur: S.qGroup === g,
        run:() => { S.qGroup = g; renderScreen();
          toast(g === "все" ? "Очередь: все группы" : `Очередь: группа «${g}»`, "ok"); } })),
    }),
  "q-run-group": () =>
    toast("▶ принадлежит владельцу — правило 4: запуск из панели владельца, витрина не запускает", "err"),
  "q-new": () => go("create"),
  "q-rewrite": () => {
    const ta = $("#qPrompt");
    ta.value = `СУПЕРПРОМПТ(${REWRITERS[S.rwIdx].n.split(" ")[0].toLowerCase()}): ` +
      ta.value.slice(0,60) + " — детализация, свет, дизер";
    toast("Промпт переписан локальным переписчиком", "ok");
  },
  "q-edit": () =>
    dialog({ title:"Промпт задачи",
      bodyHTML:`<label class="field"><span class="field__label">Текст промпта</span>
        <textarea class="textarea" rows="3" aria-label="Текст промпта">${esc($("#qPrompt")?.value || "")}</textarea></label>`,
      okLabel:"Сохранить", onOK:()=>toast("Промпт задачи сохранён", "ok") }),
  "q-dup": () => toast("Задача продублирована в конец группы", "ok"),
  "q-cancel": () => toast("Задача отменена — вернётся в «ждёт ▶»", "err"),
  "qmenu": b =>
    dialog({ title:"Меню задачи", opener:b, list:[
      {label:"Пауза", sub:"держать в очереди", run:()=>toast("Задача на паузе")},
      {label:"Переместить вверх", sub:"порядок в группе", run:()=>toast("Задача поднята")},
      {label:"Группа", sub:"сменить группу задачи", run:()=>toast("Группа: Misc")},
    ]}),

  /* — результаты — */
  "res-clear": () => {
    S.resF = {vid:"все", proj:"все", date:"все"};
    renderScreen();
    toast("Фильтры результатов сброшены", "ok");
  },
  "folder-toggle": b => {
    const g = b.closest(".folder-group");
    const closed = g.classList.toggle("is-closed");
    b.setAttribute("aria-expanded", String(!closed));
  },
  "fav": b => {
    const [fi, ii] = b.dataset.file.split(":").map(Number);
    const f = FOLDERS[fi]?.files[ii];
    if (!f) return;
    f.star = !f.star;
    b.textContent = f.star ? "★" : "☆";
    b.classList.toggle("on", f.star);
    b.setAttribute("aria-pressed", String(f.star));
    toast(f.star ? "В избранном — уборка не тронет" : "Снято с избранного", "ok");
  },
  "fav-filter": b => {
    const on = b.getAttribute("aria-pressed") === "true";
    b.setAttribute("aria-pressed", String(!on));
    $$(".rcard").forEach(c => {
      const [fi, ii] = c.dataset.file.split(":").map(Number);
      const f = FOLDERS[fi] && FOLDERS[fi].files[ii];
      c.hidden = on && !(f && f.star);
    });
  },
  "viewer": b => openViewer(b.dataset.file),
  "cleanup": () => openCleanup(),

  /* — сравнение — */
  "cmp-del": b => {
    const i = +b.dataset.cmp;
    S.cmpDel.push(i);
    const rest = CMP_CARDS.filter((c,ci)=>!S.cmpDel.includes(ci));
    if (rest.length){ rest.forEach(c => c.sel = false); rest[0].sel = true; }
    toast(`Карточка «${CMP_CARDS[i].name}» удалена из сравнения`, "err");
    renderScreen();
  },
  "verdict": b => {
    $$("[data-verdict]").forEach(x => x.removeAttribute("aria-pressed"));
    b.setAttribute("aria-pressed", "true");
    const v = {a:"Лучше A — карточка закрыта, A в «Результатах»",
      b:"Лучше B — карточка закрыта, B в «Результатах»",
      same:"Одинаково — вердикт записан, карточка закрыта",
      bad:"Оба плохо — результат в корзину"}[b.dataset.verdict];
    toast(v, b.dataset.verdict === "bad" ? "err" : "ok");
  },

  /* — хочу — */
  "wish-add": () => {
    const inp = $("#ideaInput");
    if (inp && inp.value.trim()){
      IDEAS.push({t:inp.value.trim(), done:false}); renderScreen();
      toast("Идея записана в wishlist.json", "ok");
    } else inp?.focus();
  },
  "wish-del": b => {
    IDEAS.splice(+b.dataset.i, 1); renderScreen();
    toast("Идея удалена", "err");
  },
  "wish-togo": b => {
    toast(`Идея стала задачей: «${IDEAS[+b.dataset.i].t}» — заполнена в «Создать»`, "ok");
    go("create");
  },
  "idea-gen": () =>
    toast("Котик: «сгенерить лого из дизер-волны как рецепт фото»", "ok"),

  /* — что работает — */
  "health-refresh": () => {
    const list = $(".hpanel");
    if (!list) return;
    list.innerHTML = `<div class="skel skel--row"></div>
      <div class="skel skel--row"></div><div class="skel skel--row"></div>`;
    setTimeout(() => { renderScreen(); toast("Снимок обновлён", "ok"); }, 600);
  },
  "health-free": () =>
    dialog({ title:"Освободить ПК?", err:true,
      bodyHTML:"Завершит процессы движков и очистит VRAM. Запущенные задачи остановятся.",
      okLabel:"Освободить", okClass:"danger",
      onOK:()=>toast("ПК освобождён (демо витрины)", "err") }),

  /* — настройки — */
  "toggle-group": b => {
    const g = b.closest(".sgroup");
    const open = g.classList.toggle("is-open");
    b.setAttribute("aria-expanded", String(open));
    b.textContent = open ? "Закрыть" : "Изменить";
  },
  "reset-confirm": () =>
    dialog({ title:"Сбросить настройки?", err:true,
      bodyHTML:"Пути и порты вернутся к значениям по умолчанию. Очередь и результаты не тронутся.",
      okLabel:"Сбросить", okClass:"danger",
      onOK:()=>toast("Настройки сброшены (демо витрины)", "err") }),
};

/* клик: действие → копирование → навигация → выбор строки */
document.addEventListener("click", e => {
  const el = e.target instanceof Element ? e.target : null;
  if (!el) return;
  const act = el.closest("[data-act]");
  if (act){ const fn = ACTIONS[act.dataset.act]; if (fn){ fn(act, e); return; } }
  const copy = el.closest(".copyable");
  if (copy){ copyText(copy); return; }
  const navBtn = el.closest("#nav button[data-go], #navbar button[data-go]");
  if (navBtn){ go(navBtn.dataset.go); return; }
  const row = el.closest("[data-q],[data-r],[data-cmp]");
  if (row) pickRow(row);
});

/* двойной клик по строке очереди: готовая задача — открыть файл (UIX §4.2) */
document.addEventListener("dblclick", e => {
  const el = e.target instanceof Element ? e.target : null;
  const row = el?.closest("[data-q]");
  if (!row) return;
  const q = QUEUE[+row.dataset.q];
  if (!q) return;
  if (q.done) toast(`Открываю файл задачи «${q.name}» — D:\\AI\\output\\…`, "ok");
  else toast(`Задача «${q.name}» ещё не готова — файла нет`, "err");
});

/* change: селекты фильтров и чекбоксы (состояние читаем после клика) */
document.addEventListener("change", e => {
  const el = e.target;
  if (!(el instanceof Element)) return;
  if (el.matches(".filters select[data-f]")){
    S.resF[el.dataset.f] = el.value; renderScreen(); return;
  }
  if (el.matches("[data-act='wish-done']")){
    IDEAS[+el.dataset.i].done = el.checked; renderScreen();
  }
});

/* клавиатура списков: Enter/Space как у кнопок + роуминг ↑/↓/Home/End */
document.addEventListener("keydown", e => {
  const el = e.target instanceof Element ? e.target : null;
  if (!el) return;
  if (e.key === "Enter" || e.key === " "){
    if (el.id === "ideaInput" && e.key === "Enter"){
      e.preventDefault(); ACTIONS["wish-add"](); return;
    }
    if (el.classList.contains("copyable")){
      e.preventDefault(); copyText(el); return;
    }
    if (el.tagName === "BUTTON" || el.tagName === "A" ||
        el.closest("input, textarea, select")) return;   // нативное поведение
    if (el.matches("[role=option]") && el.closest("[data-q],[data-r],[data-cmp]")){
      e.preventDefault(); pickRow(el); return;
    }
    if (el.hasAttribute("data-act") && el.matches("[role=button],[role=option]")){
      e.preventDefault();
      const fn = ACTIONS[el.dataset.act]; fn && fn(el, e);
    }
    return;
  }
  if (["ArrowDown","ArrowUp","Home","End"].includes(e.key) &&
      el.matches("[role=option]") && !el.closest("input, textarea")){
    const list = el.closest("[role=listbox]");
    if (!list) return;
    const opts = $$("[role=option]", list);
    const i = opts.indexOf(el);
    const j = e.key === "ArrowDown" ? Math.min(i+1, opts.length-1)
            : e.key === "ArrowUp"   ? Math.max(i-1, 0)
            : e.key === "Home"      ? 0
            :                          opts.length-1;
    if (j !== i){ e.preventDefault(); opts[j].focus(); pickRow(opts[j]); }
  }
});

/* конвейер показывает станции выбранного рецепта (правдивый пайплайн) */
function recipeStages(){
  const r = selRecipe();
  return [
    { name:"ПЕРЕПИСЧИК", sub: REWRITERS[S.rwIdx].n.split(" ")[0].toLowerCase() },
    { name:"СБОРКА",    sub:"harness.zip" },
    { name:"ДВИЖОК",    sub: r.model.toLowerCase() },
    { name:"РЕЗУЛЬТАТ", sub:"файл готов" },
  ];
}

function bindScreen(){
  /* диаграммы — ленивые: рисуются при появлении в кадре (IO),
     конвейер — со станциями рецепта; reduced-motion — сразу стоп-кадр */
  const diagMap = {
    diagPipeline: DIAG.pipeline,
    diagCleanup: DIAG.cleanupTimeline,
    diagLayers: DIAG.layers,
    diagState: DIAG.stateMachine,
  };
  const mount = holder => S.diagrams.push(
    diagMap[holder.id](holder,
      holder.id === "diagPipeline" ? { stages: recipeStages() } : undefined));
  if (REDUCED.matches || !("IntersectionObserver" in window)){
    Object.keys(diagMap).forEach(id => {
      const h = document.getElementById(id); if (h) mount(h);
    });
  } else {
    const io = new IntersectionObserver(ents => {
      for (const en of ents){
        if (!en.isIntersecting) continue;
        io.unobserve(en.target);
        if (en.target.isConnected) mount(en.target);
      }
    }, { root: main, rootMargin: "160px" });
    S.io = io;   // stopDiagrams() отключит при смене экрана
    Object.keys(diagMap).forEach(id => {
      const h = document.getElementById(id); if (h) io.observe(h);
    });
  }
  /* 3D-сцена */
  const scene = $("#scene3d");
  if (scene) S.scene3d = initScene(scene);
}

/* ═══ 3D-СЦЕНА (тяни мышью / стрелки) — вернули из старого ═══ */
function initScene(scene){
  const room = $("#sceneRoom");
  if (!room) return () => {};
  let rx = -12, ry = 18, drag = false, px = 0, py = 0;
  const apply = () => room.style.transform =
    `translate(-50%,-50%) rotateX(${rx}deg) rotateY(${ry}deg)`;
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  apply();
  const down = e => { drag = true; px = e.clientX; py = e.clientY;
    scene.setPointerCapture(e.pointerId); };
  const move = e => { if (!drag) return;
    ry = clamp(ry + (e.clientX-px)*.4, -60, 60);
    rx = clamp(rx - (e.clientY-py)*.4, -40, 40);
    px = e.clientX; py = e.clientY; apply(); };
  const up = () => drag = false;
  scene.addEventListener("pointerdown", down);
  scene.addEventListener("pointermove", move);
  scene.addEventListener("pointerup", up);
  scene.addEventListener("dblclick", () => { rx = -12; ry = 18; apply(); });
  scene.addEventListener("keydown", e => {
    const map = { ArrowLeft:() => ry = clamp(ry-4,-60,60),
      ArrowRight:() => ry = clamp(ry+4,-60,60),
      ArrowUp:() => rx = clamp(rx+4,-40,40),
      ArrowDown:() => rx = clamp(rx-4,-40,40) };
    if (map[e.key]){ e.preventDefault(); map[e.key](); apply(); }
  });
  return () => {
    scene.removeEventListener("pointerdown", down);
    scene.removeEventListener("pointermove", move);
    scene.removeEventListener("pointerup", up);
  };
}

/* ═══ ДИАЛОГИ (вернули из старого: esc-стек + фокус) ═════════ */
const escStack = [];
function openOverlay(node, opener){
  document.body.appendChild(node);
  let closed = false;
  const close = () => {
    if (closed) return; closed = true;
    const i = escStack.indexOf(close);
    if (i >= 0) escStack.splice(i, 1);
    node.remove();
    if (opener && opener.isConnected) opener.focus();
  };
  node.addEventListener("keydown", e => {
    if (e.key === "Escape"){ e.stopPropagation(); close(); }
  });
  escStack.push(close);
  return close;
}
function trapTab(container, e){
  // фокус-трап по WAI-APG: Tab/Shift+Tab не покидают диалог
  const f = $$('button, input, select, textarea, a[href], [tabindex="0"]', container)
    .filter(n => !n.disabled && n.offsetParent !== null);
  if (!f.length) return;
  const first = f[0], last = f[f.length-1];
  if (e.shiftKey && document.activeElement === first){ e.preventDefault(); last.focus(); }
  else if (!e.shiftKey && document.activeElement === last){ e.preventDefault(); first.focus(); }
}
function dialog({ title, bodyHTML, list, err, okLabel, okClass, onOK, opener }){
  // opener не передан — запоминаем того, кто открыл (фокус вернётся по Esc)
  if (!opener && document.activeElement instanceof HTMLElement &&
      document.activeElement !== document.body) opener = document.activeElement;
  const back = document.createElement("div");
  back.className = "dlg-back";
  let close;
  back.addEventListener("mousedown", e => { if (e.target === back) close(); });
  const dlg = document.createElement("div");
  dlg.className = "dlg" + (err ? " dlg--err" : "");
  dlg.setAttribute("role", "dialog"); dlg.setAttribute("aria-modal", "true");
  dlg.setAttribute("aria-label", title);
  let inner = `<div class="dlg__head"><p class="dlg__title">${esc(title)}</p>
    <span class="kbd">Esc</span></div>`;
  if (bodyHTML) inner += `<div class="dlg__body">${bodyHTML}</div>`;
  if (list) inner += `<div class="dlg__list">${list.map(it =>
    `<button type="button" data-run class="${it.isCur ? "is-cur" : ""}">${esc(it.label)}<small>${esc(it.sub||"")}</small></button>`).join("")}</div>`;
  inner += `<div class="dlg__foot">
    <button type="button" class="btn sm" data-close>Отмена</button>
    ${okLabel ? `<button type="button" class="btn sm ${okClass||""}" data-ok>${esc(okLabel)}</button>` : ""}
  </div>`;
  dlg.innerHTML = inner;
  back.appendChild(dlg);
  close = openOverlay(back, opener);
  dlg.addEventListener("keydown", e => { if (e.key === "Tab") trapTab(dlg, e); });
  // первый фокус — поле ввода, иначе наименее разрушительная кнопка (Отмена)
  const firstField = dlg.querySelector("input, textarea");
  const firstBtn = dlg.querySelector("button");
  (firstField || firstBtn)?.focus();
  $$("[data-close]", dlg).forEach(b => b.onclick = close);
  // v4.3: OK читает поля ДО закрытия — диалог ещё в DOM, значения не теряются
  $$("[data-ok]", dlg).forEach(b => b.onclick = () => { onOK && onOK(); close(); });
  $$("[data-run]", dlg).forEach((b, i) => b.onclick = () => {
    close(); list[i].run && list[i].run(); });
  return close;
}

/* ═══ УБОРКА ════════════════════════════════════════════════ */
function openCleanup(){
  let count = 0;
  FOLDERS.forEach(fo => fo.files.forEach(f => {
    if (!f.star && ["5 дней","неделю"].includes(f.d)) count++;
  }));
  dialog({ title:"Уборка результатов",
    bodyHTML:`<p>Неизбранное старше 7 дней: <b>${count} файлов</b>.
      Избранное не трогаем.</p>
      <p class="dlg__note">В корзину — можно вернуть. Удалить навсегда — место освобождается сразу.</p>`,
    okLabel:"В корзину", onOK:()=>toast(`Уборка: ${count} файлов → корзина`, "err") });
}

/* ═══ ПРОСМОТРЩИК ═══════════════════════════════════════════ */
function allFiles(){
  const out = [];
  FOLDERS.forEach((fo,fi) => fo.files.forEach((f,ii) =>
    out.push({f, key:`${fi}:${ii}`})));
  return out;
}
function openViewer(key){
  const files = allFiles();
  let i = files.findIndex(x => x.key === key);
  if (i < 0) i = 0;
  S.viewerIdx = i;
  S.viewerOpener = document.activeElement instanceof HTMLElement &&
    document.activeElement !== document.body ? document.activeElement : null;
  drawViewer();
  $("#viewerBack").hidden = false;
  $("#viewer").hidden = false;
  $("#vClose").focus();
}
function drawViewer(){
  const v = allFiles()[S.viewerIdx];
  if (!v) return;
  $("#vName").textContent = v.f.f;
  $("#vPath").textContent = v.f.path;
  $("#vPrompt").textContent = "промпт задачи · сид из очереди · " + v.f.t;
  const img = $("#vImg");
  if (v.f.src){ img.src = v.f.src; img.alt = v.f.alt; img.hidden = false; }
  else img.hidden = true;
  $("#vStar").textContent = v.f.star ? "★ Избранное" : "☆ Избранное";
  preloadNeighbors();   // соседние кадры декодируются заранее — стрелки мгновенны
}
/* предзагрузка соседей просмотрщика (v4.3): decode() в фоне */
function preloadNeighbors(){
  const files = allFiles();
  [S.viewerIdx + 1, S.viewerIdx - 1].forEach(i => {
    const v = files[i];
    if (v?.f.src){
      const im = new Image();
      im.decoding = "async";
      im.src = v.f.src;
      im.decode?.().catch(() => {});
    }
  });
}
function closeViewer(){
  $("#viewerBack").hidden = true;
  $("#viewer").hidden = true;
  if (S.viewerOpener && S.viewerOpener.isConnected) S.viewerOpener.focus();
}
function stepViewer(d){
  const files = allFiles();
  S.viewerIdx = (S.viewerIdx + d + files.length) % files.length;
  drawViewer();
}
$("#vClose").onclick = closeViewer;
$("#vPrev").onclick = () => stepViewer(-1);
$("#vNextB").onclick = () => stepViewer(1);
$("#vFolder").onclick = () => toast("Открываю папку в проводнике (заглушка)", "ok");
$("#vCopy").onclick = () => {
  navigator.clipboard?.writeText($("#vPath").textContent)
    .then(() => toast("Путь скопирован", "ok"));
};
$("#vStar").onclick = () => {
  const v = allFiles()[S.viewerIdx];
  v.f.star = !v.f.star;
  $("#vStar").textContent = v.f.star ? "★ Избранное" : "☆ Избранное";
  toast(v.f.star ? "В избранном — уборка не тронет" : "Снято с избранного", "ok");
};
$("#vTrash").onclick = () => { closeViewer(); toast("Файл в корзине", "err"); };
/* фокус-трап просмотрщика (WAI-APG): Tab не уходит под слой */
$("#viewer").addEventListener("keydown", e => {
  if (e.key === "Tab") trapTab($("#viewer"), e);
});

/* ═══ ПАЛИТРА КОМАНД ════════════════════════════════════════ */
function openCmdk(){
  if (escStack.length) return;          // поверх диалога палитру не открываем
  S.cmdkOpener = document.activeElement instanceof HTMLElement &&
    document.activeElement !== document.body ? document.activeElement : null;
  $("#cmdkBack").hidden = false;
  $("#cmdk").hidden = false;
  $("#cmdkInput").value = "";
  cmdkFilter("");
  $("#cmdkInput").focus();
}
function closeCmdk(){
  $("#cmdkBack").hidden = true;
  $("#cmdk").hidden = true;
  const back = S.cmdkOpener;
  S.cmdkOpener = null;
  if (back && back.isConnected) back.focus();
  else $("#cmdkBtn").focus();
}
/* fuzzy-скоринг (v4.3): префикс > начало слова > подстрока >
   субпоследовательность; возвращает счёт и позиции совпавших букв */
function fuzzyScore(q, text){
  const t = text.toLowerCase(), s = q.toLowerCase();
  if (!s) return { score: 1, marks: [] };
  const at = t.indexOf(s);
  if (at === 0) return { score: 100, marks: [0, s.length - 1] };
  if (at > 0){
    const word = /[\s(«·—\/-]/.test(t[at - 1]);
    return { score: word ? 80 : 60, marks: [at, at + s.length - 1] };
  }
  let ti = 0; const marks = [];
  for (const ch of s){
    const f = t.indexOf(ch, ti);
    if (f < 0) return { score: 0, marks: [] };
    marks.push(f); ti = f + 1;
  }
  return { score: 30, marks };
}
function markTitle(title, marks){
  if (!marks.length) return esc(title);
  if (marks.length === 2 && typeof marks[0] === "number" && typeof marks[1] === "number"){
    const [a, b] = marks;
    return esc(title.slice(0, a)) + "<mark>" + esc(title.slice(a, b + 1)) + "</mark>" +
      esc(title.slice(b + 1));
  }
  // субпоследовательность: помечаем отдельные буквы
  let out = "", next = 0;
  for (const m of marks){
    out += esc(title.slice(next, m)) + "<mark>" + esc(title[m]) + "</mark>";
    next = m + 1;
  }
  return out + esc(title.slice(next));
}
function cmdkFilter(q){
  const ql = q.trim().toLowerCase();
  S.cmdkItems = COMMANDS
    .map(c => {
      const t = fuzzyScore(ql, c.t);
      const d = ql ? fuzzyScore(ql, c.d) : { score: 0, marks: [] };
      return { c, score: Math.max(t.score, d.score * 0.9), tMarks: t.marks };
    })
    .filter(x => x.score > 0)
    .sort((a, b) => b.score - a.score)
    .map(x => x.c);
  S.cmdkSel = 0;
  $("#cmdkEmpty").hidden = S.cmdkItems.length > 0;
  $("#cmdkList").innerHTML = S.cmdkItems.map((c,i) => {
    const { marks } = fuzzyScore(ql, c.t);
    return `<button class="cmd" role="option" id="cmdk-opt-${i}" data-i="${i}"
      aria-selected="${i===0}">${markTitle(c.t, marks)}<small>${esc(c.d)}</small></button>`;
  }).join("");
  $("#cmdkInput").setAttribute("aria-activedescendant",
    S.cmdkItems.length ? "cmdk-opt-0" : "");
  $$("#cmdkList .cmd").forEach(b => b.onclick = () => cmdkRun(+b.dataset.i));
}
function cmdkRun(i){
  const c = S.cmdkItems[i]; if (!c) return;
  closeCmdk();
  if (c.go) go(c.go);
  else if (c.act === "theme") setTheme(S.theme === "dark" ? "light" : "dark");
  else if (c.act === "cleanup") openCleanup();
  else if (c.act === "loader") Loader.show();
}
$("#cmdkBtn").onclick = openCmdk;
$("#cmdkInput").addEventListener("input", e => cmdkFilter(e.target.value));
function cmdkMove(d){
  S.cmdkSel = Math.min(S.cmdkItems.length-1, Math.max(0, S.cmdkSel+d));
  $$("#cmdkList .cmd").forEach((b,i) =>
    b.setAttribute("aria-selected", String(i === S.cmdkSel)));
  $("#cmdkInput").setAttribute("aria-activedescendant",
    S.cmdkItems.length ? `cmdk-opt-${S.cmdkSel}` : "");
  $(`#cmdkList [data-i="${S.cmdkSel}"]`)?.scrollIntoView({block:"nearest"});
}

/* ═══ ТЕМА: вуаль-дизер, масть кота, перекраска диаграмм ═════ */
function themeVeil(mid){
  if (REDUCED.matches){ mid(); return; }
  const veil = $("#veil");
  veil.classList.add("on");
  setTimeout(() => {
    mid();
    veil.classList.remove("on");
  }, 140);
}
function setTheme(t){
  themeVeil(() => {
    S.theme = t;
    document.documentElement.dataset.theme = t;
    const pill = $("#themePill");
    pill.setAttribute("aria-checked", String(t === "light"));
    pill.setAttribute("aria-label",
      `Тема: ${t === "dark" ? "тёмная" : "светлая"} (включена)`);
    $("#pillTxt").textContent = t === "dark" ? "тёмная" : "светлая";
    localStorage.setItem("theme", t);
    $("#loaderCatImg").src = `assets/sleep_cat-${t}.svg`;   // масть кота
    S.deco?.repaint?.();              // фон-мишура перекрашивается сразу
    stopDiagrams();
    renderScreen(); renderInsp(); renderStatus();
  });
}
$("#themePill").onclick = () => setTheme(S.theme === "dark" ? "light" : "dark");
$("#themePill").addEventListener("keydown", e => {
  if (["ArrowLeft","ArrowRight"," ","Spacebar"].includes(e.key)){
    e.preventDefault();
    setTheme(e.key === "ArrowLeft" ? "dark" :
      e.key === "ArrowRight" ? "light" :
      (S.theme === "dark" ? "light" : "dark"));
  }
});

/* ═══ ТОСТЫ ═════════════════════════════════════════════════ */
function toast(text, kind){
  const el = document.createElement("div");
  el.className = "toast";
  // контейнер #toasts — role=status aria-live=polite (index.html):
  // экранные дикторы читают уведомления
  el.innerHTML = `${lamp(kind || "ok")}<span>${esc(text)}</span>
    <button type="button" class="btn sm" aria-label="Закрыть уведомление"
      style="padding:2px var(--sp-8)">Ок</button>`;
  $("#toasts").appendChild(el);
  el.querySelector("button").onclick = () => el.remove();
  setTimeout(() => {
    if (!el.isConnected) return;
    el.classList.add("is-out");
    setTimeout(() => el.remove(), REDUCED.matches ? 0 : 200);
  }, 4000);
}

/* ═══ СВОРАЧИВАНИЕ САЙДБАРОВ (п.5) ══════════════════════════ */
function closeInspSheet(){
  insp.classList.remove("is-sheet");
  $("#inspBtn").setAttribute("aria-pressed", "false");
}
$("#inspBtn").onclick = () => {
  if (app.classList.contains("narrow")){
    // 375: инспектор — лист поверх контента (UIX §2)
    const open = insp.classList.toggle("is-sheet");
    $("#inspBtn").setAttribute("aria-pressed", String(open));
  } else {
    S.inspOn = !S.inspOn;
    $("#inspBtn").setAttribute("aria-pressed", String(S.inspOn));
    layout();
  }
};
$("#railBtn").onclick = () => {
  S.rail = !S.rail;
  $("#railBtn").setAttribute("aria-pressed", String(S.rail));
  layout();
};

/* ═══ ПРОЕКТ В ШАПКЕ (UIX §1: видно всегда) ═════════════════ */
$("#projBtn").onclick = () =>
  dialog({ title:"Проект", opener:$("#projBtn"),
    bodyHTML:`<p>Проект задаёт папки вывода, голос и бренд. Активный — <b>${esc(PROJECTS[S.proj])}</b>.</p>`,
    list: PROJECTS.map((p,i)=>({ label:p,
      sub: i === 0 ? "контекст по умолчанию" :
        `папка output/${p} · группа «${p}»`,
      isCur: i === S.proj,
      run:()=>{ S.proj = i;
        $("#projBtn").textContent = `${PROJECTS[i]} ▾`;
        toast(`Проект: ${p} — папки и стиль переключены`, "ok"); } })),
  });

/* ═══ ЛОАДЕР: 3 с → кнопка сверху, бар снизу, z-цикл ════════ */
const Loader = {
  stopWall:null, timer:null, active:false,
  show(){
    if (this.active) return;
    this.active = true;
    $("#loader").hidden = false;
    $("#loader").classList.remove("done");
    app.hidden = true;
    $("#deco").hidden = true;
    $("#loaderCatImg").src = `assets/sleep_cat-${S.theme}.svg`;
    if (this.stopWall) this.stopWall();
    this.stopWall = DIAG.loaderWall($("#loaderWall"));
    const fill = $("#lpFill"), pct = $("#lpPct"),
          bar = $("#lpBar"), btn = $("#lpNext");
    btn.hidden = true;
    fill.style.width = "0%";
    bar.setAttribute("aria-valuenow", "0");
    let p = 0;
    clearInterval(this.timer);
    const t0 = performance.now();
    this.timer = setInterval(() => {
      p = Math.min(100, (performance.now() - t0) / 30);   // честные 3 с
      fill.style.width = p + "%";
      pct.textContent = Math.round(p) + " %";
      bar.setAttribute("aria-valuenow", String(Math.round(p)));
      if (p >= 100){
        clearInterval(this.timer);
        $("#loader").classList.add("done");
        btn.hidden = false;       // кнопка вырастает НАД баром (ТЗ)
        btn.focus();
      }
    }, 100);
    btn.onclick = () => this.close();
  },
  close(){
    clearInterval(this.timer);
    if (this.stopWall){ this.stopWall(); this.stopWall = null; }
    this.active = false;
    $("#loader").hidden = true;
    app.hidden = false;
    $("#deco").hidden = false;
    $("#cmdkBtn").focus();
  },
};
$("#logoBtn").onclick = () => Loader.show();

/* ═══ КЛАВИАТУРА ════════════════════════════════════════════ */
document.addEventListener("keydown", e => {
  const mod = e.ctrlKey || e.metaKey;
  if (e.key === "Escape"){
    if (Loader.active){ Loader.close(); return; }
    if (escStack.length){ escStack[escStack.length-1](); return; }
    if (!$("#cmdk").hidden){ closeCmdk(); return; }
    if (insp.classList.contains("is-sheet")){ closeInspSheet(); return; }
    if (!$("#viewer").hidden){ closeViewer(); }
    return;
  }
  if (Loader.active){
    if (e.key === "Enter"){ e.preventDefault(); Loader.close(); }
    return;
  }
  if (mod && e.key.toLowerCase() === "k"){
    e.preventDefault();
    $("#cmdk").hidden ? openCmdk() : closeCmdk();
    return;
  }
  if (mod && e.key === "Enter"){
    const b = $('[data-act="enqueue"]');
    if (b){ e.preventDefault(); b.click(); }
    return;
  }
  if (mod && /^[1-7]$/.test(e.key)){
    e.preventDefault(); go(NAV[+e.key-1].id); return;
  }
  // F5 — обновить снимок «Что работает» (UIX §6)
  if (e.key === "F5" && S.screen === "health"){
    e.preventDefault();
    $('[data-act="health-refresh"]')?.click();
    return;
  }
  if (!$("#cmdk").hidden){
    if (e.key === "ArrowDown"){ e.preventDefault(); cmdkMove(1); }
    else if (e.key === "ArrowUp"){ e.preventDefault(); cmdkMove(-1); }
    else if (e.key === "Home"){ e.preventDefault();
      S.cmdkSel = 0; cmdkMove(0); }
    else if (e.key === "End"){ e.preventDefault();
      S.cmdkSel = S.cmdkItems.length - 1; cmdkMove(0); }
    else if (e.key === "Enter"){ e.preventDefault(); cmdkRun(S.cmdkSel); }
  }
  if (!$("#viewer").hidden){
    if (e.key === "ArrowLeft") stepViewer(-1);
    if (e.key === "ArrowRight") stepViewer(1);
  }
});

/* ═══ БРЕЙКПОИНТЫ: 375 / 768 / 1280 + сайдбары ══════════════ */
function layout(){
  app.classList.remove("rail","compact","narrow","no-insp");
  const w = window.innerWidth;
  if (w <= 480){
    app.classList.add("narrow");
    closeInspSheet();   // узкое окно: инспектор живёт листом, не колонкой
  }
  else if (w <= 1024) app.classList.add("compact");
  else {
    if (S.rail) app.classList.add("rail");
    if (!S.inspOn) app.classList.add("no-insp");
  }
}
window.addEventListener("resize", layout);

/* ═══ СТАРТ ═════════════════════════════════════════════════ */
(function init(){
  document.documentElement.dataset.theme = S.theme;
  const pill = $("#themePill");
  pill.setAttribute("aria-checked", String(S.theme === "light"));
  $("#pillTxt").textContent = S.theme === "dark" ? "тёмная" : "светлая";
  $("#loaderCatImg").src = `assets/sleep_cat-${S.theme}.svg`;
  renderPx();
  renderAll();
  S.deco = DECO.start($("#deco"));
  console.log(`[deco] схема #${S.deco.scheme} «${DECO.SCHEMES[S.deco.scheme]}» · сид ${S.deco.seed}`);
  /* живые ридауты — один тикер на двоих (1 Гц) */
  TICK.add("clock", 1000, drawClock);
  TICK.add("qsim", 1000, drawQueueLive);
  if (!sessionStorage.getItem("loaderShown")){
    sessionStorage.setItem("loaderShown", "1");
    Loader.show();
  }
})();
