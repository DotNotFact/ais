// diagrams.js v4.3 — диаграммы + ЖИВОЙ КОНВЕЙЕР (п.8: «фабрика, блоки едут
// по ленте») + диаграммные обои лоадера (C3).
// Роли палитры — из токенов проекта (не дефолт diagram-design), кэшируются:
// сброс только при смене data-theme (MutationObserver) — getComputedStyle
// не дёргается каждый кадр (v4.3).
// Конвейер: canvas 12 к/с через общий тикер TICK (один rAF на всё окно),
// steps-движение, блоки переезжают по ленте, ремень — дизер-полоса,
// бесконечный цикл, reduced-motion → статичный кадр, станции — из рецепта.
"use strict";

const DIAG = (() => {
  const NS = "http://www.w3.org/2000/svg";
  const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

  // роли из CSS-токенов темы — с кэшем (v4.3): сбрасывается сменой темы
  let ROLES = null;
  if (typeof MutationObserver !== "undefined")
    new MutationObserver(() => { ROLES = null; })
      .observe(document.documentElement,
        { attributes: true, attributeFilter: ["data-theme"] });
  function roles(){
    if (ROLES) return ROLES;
    const cs = getComputedStyle(document.documentElement);
    const g = n => cs.getPropertyValue(n).trim();
    ROLES = { bg:g("--c-bg"), bg2:g("--c-bg2"), surface:g("--c-surface"),
             ink:g("--c-text"), muted:g("--c-muted"), soft:g("--c-line"),
             accent:g("--c-accent"), ok:g("--c-ok"), err:g("--c-err") };
    return ROLES;
  }

  /* ══ ЖИВОЙ КОНВЕЙЕР (п.8) ══════════════════════════════════════════
     Фабрика: 4 станции (Переписчик → Сборка → Движок → Результат),
     по ремню едут пиксель-блоки; на станции блок подсвечивается,
     «работает» лампа, ремень — бегущий дизер. Один акцент — движущийся
     блок на активной станции. */
  function conveyor(canvas, opts = {}){
    const ctx = canvas.getContext("2d");
    const CELL = 4;                    // пиксель-клетка
    let W, H, stop = false;

    // станции конвейера (v4.3: передаются из выбранного рецепта)
    const STAGES = opts.stages || [
      { name:"ПЕРЕПИСЧИК", sub:"qwen 412b" },
      { name:"СБОРКА",    sub:"harness.zip" },
      { name:"ДВИЖОК",    sub:"comfy · vram" },
      { name:"РЕЗУЛЬТАТ", sub:"файл готов" },
    ];
    // наблюдаемость для ui-qa: станции видны в data-атрибуте
    canvas.dataset.stages = STAGES.map(s => s.sub).join("|");
    // блоки на ленте: каждый — пиксель-бокс 5×5 клеток с меткой
    const blocks = [];
    const N = opts.blocks ?? 5;

    function resize(){
      const rect = canvas.parentElement.getBoundingClientRect();
      W = canvas.width  = Math.max(160, Math.floor(rect.width  / CELL) * CELL);
      H = canvas.height = Math.max(72,  Math.floor((rect.width * 0.22) / CELL) * CELL);
      canvas.style.height = H + "px";
    }

    function layout(t){
      blocks.length = 0;
      const beltY = Math.floor(H * 0.62 / CELL) * CELL;
      const gap = Math.floor(W / (N + 1));
      for (let i = 0; i < N; i++){
        const x = ((t * 12 + i * gap) % (W + gap * 1.5)) - gap * 0.75;  // лента едет
        blocks.push({ x, y:beltY, stage:(i + Math.floor(t)) % STAGES.length });
      }
      return beltY;
    }

    function px(x, y, w, h, col){
      ctx.fillStyle = col;
      ctx.fillRect(Math.floor(x/CELL)*CELL, Math.floor(y/CELL)*CELL,
                   Math.floor(w/CELL)*CELL, Math.floor(h/CELL)*CELL);
    }

    function draw(now){
      if (stop) return;
      // гигиена rAF: холст отвязан от DOM (экран перерисовали) — сами гаснем
      if (!canvas.isConnected){ stop = true;
        window.removeEventListener("resize", resize);
        TICK.remove("conveyor"); return; }
      const t = now / 1000;
      const r = roles();                   // тема могла смениться (кэш)
      const beltY = layout(t);

      ctx.fillStyle = r.bg; ctx.fillRect(0, 0, W, H);

      // сетка фона — редкие точки-звёзды
      ctx.fillStyle = r.bg2;
      for (let y = 0; y < H; y += CELL*3)
        for (let x = ((y/(CELL*3))%2)*CELL*3; x < W; x += CELL*6)
          ctx.fillRect(x, y, 2, 2);

      // станции: колонны сверху вниз к ремню
      const colW = Math.floor(W / STAGES.length);
      STAGES.forEach((s, i) => {
        const cx = i * colW + CELL*2;
        const cw = colW - CELL*4;
        const active = Math.floor(t) % STAGES.length === i;
        ctx.strokeStyle = active ? r.accent : r.soft;
        ctx.lineWidth = 1;
        ctx.strokeRect(cx + .5, CELL*2 + .5, cw - 1, beltY - CELL*3);
        ctx.fillStyle = active ? r.accent : r.muted;
        ctx.font = "700 " + (CELL*3) + "px monospace";
        ctx.fillText(s.name, cx + CELL, CELL*7);
        ctx.fillStyle = r.muted;
        ctx.font = (CELL*2) + "px monospace";
        ctx.fillText(s.sub, cx + CELL, CELL*10);
        // лампа станции
        px(cx + cw - CELL*3, CELL*3, CELL, CELL, active ? r.accent : r.soft);
        if (active){                        // дизер-заливка «работает»
          const k = (Math.floor(t*2) % 2) * 2;
          for (let dy = 0; dy < 3; dy++)
            for (let dx = 0; dx < 7; dx++)
              if ((dx + dy + k) % 2 === 0)
                ctx.fillRect(cx + CELL + dx*2, beltY - CELL*5 + dy*2, 2, 2);
          ctx.fillStyle = r.bg2;
        }
      });

      // ремень: бегущий дизер
      const off = Math.floor(t * 8) * 2;
      for (let x = -8; x < W + 8; x += CELL*2)
        ctx.fillRect(x + off, beltY + CELL, 2, 2);
      px(0, beltY, W, 2, r.soft);

      // ролики ремня
      for (let x = CELL*3; x < W; x += Math.floor(W/6))
        px(x, beltY + CELL*2, CELL*2, CELL, r.muted);

      // блоки: пиксель-боксы едут по ленте
      blocks.forEach(b => {
        const bw = CELL*6, bh = CELL*5;
        const onStage = b.x > 0 && b.x < W - bw;
        ctx.strokeStyle = b.stage === 3 ? r.ok : r.ink;
        ctx.lineWidth = 1;
        if (onStage){
          ctx.strokeRect(b.x + .5, b.y - bh - .5, bw, bh);
          ctx.fillStyle = r.bg2;
          ctx.fillRect(b.x + 2, b.y - bh + 2, bw - 4, bh - 4);
          // метка блока — стадии
          const tag = ["Q", "H", "E", "★"][b.stage];
          ctx.fillStyle = b.stage === 3 ? r.ok : (b.stage === 2 ? r.accent : r.muted);
          ctx.font = "700 " + (CELL*3) + "px monospace";
          ctx.fillText(tag, b.x + CELL*2, b.y - CELL*2);
          // тень-дизер под блоком
          ctx.fillStyle = r.soft;
          for (let k = 0; k < bw; k += 4)
            if ((k/4 + Math.floor(b.x/4)) % 2 === 0)
              ctx.fillRect(b.x + k, b.y + 1, 2, 2);
        }
      });
    }

    resize();
    window.addEventListener("resize", resize);
    if (reduced()){                          // один статичный кадр
      draw(performance.now());
      return () => { stop = true;
        window.removeEventListener("resize", resize); };
    }
    TICK.add("conveyor", 80, draw);          // общий тикер, ~12 к/с
    return () => { stop = true; TICK.remove("conveyor");
                   window.removeEventListener("resize", resize); };
  }

  /* ══ ОБОИ ЛОАДЕРА: диаграмма-фабрика на весь экран (C3/F2) ══════ */
  function loaderWall(container){
    const c = roles();
    const svg = document.createElementNS(NS, "svg");
    svg.setAttribute("viewBox", "0 0 960 600");
    svg.setAttribute("preserveAspectRatio", "xMidYMid slice");
    svg.setAttribute("aria-hidden", "true");
    let inner = "";
    const N = [
      { x:60,  y:120, w:170, h:60, t:"Текст",      s:"человеческий" },
      { x:395, y:40,  w:180, h:60, t:"ComfyUI",   s:"фото · VRAM" },
      { x:395, y:270, w:180, h:60, t:"Blender",    s:"3D · рендер" },
      { x:395, y:500, w:180, h:60, t:"Ollama",     s:"qwen · голос" },
      { x:740, y:120, w:170, h:60, t:"Очередь",    s:"queue.json" },
      { x:740, y:270, w:170, h:60, t:"Результат",  s:"runs/*.png" },
    ];
    N.forEach((n, i) => {
      inner += `<rect x="${n.x}" y="${n.y}" width="${n.w}" height="${n.h}" rx="3"
        fill="none" stroke="${i===0?c.accent:c.soft}" stroke-opacity=".9"/>`;
      inner += `<text x="${n.x+n.w/2}" y="${n.y+30}" text-anchor="middle"
        font-size="20" font-family="monospace" fill="${c.ink}" opacity=".8">${n.t}</text>`;
      inner += `<text x="${n.x+n.w/2}" y="${n.y+48}" text-anchor="middle"
        font-size="12" font-family="monospace" fill="${c.muted}" opacity=".7">${n.s}</text>`;
    });
    const E = [
      [230,150,395,70], [230,150,395,300], [230,150,395,530],
      [575,70,740,150], [575,300,740,300], [575,530,740,300],
    ];
    E.forEach((e, i) => {
      const [x1, y1, x2, y2] = e;
      const midx = (x1 + x2) / 2;
      inner += `<path d="M${x1},${y1} H${midx} V${y2} H${x2}" fill="none"
        stroke="${c.soft}" stroke-opacity=".7" stroke-dasharray="6 4">`;
      inner += `<animate attributeName="stroke-dashoffset" from="0" to="-10"
        dur="1s" repeatCount="indefinite"/></path>`;
    });
    svg.innerHTML = inner;
    container.appendChild(svg);
    return () => svg.remove();
  }

  /* ══ SVG-ДИАГРАММЫ (diagram-design: roles/orthogonal/budget) ════ */
  function svgEl(w, h, slug, title, desc){
    const svg = document.createElementNS(NS, "svg");
    svg.dataset.slug = slug;
    svg.setAttribute("viewBox", `0 0 ${w} ${h}`);
    svg.setAttribute("role", "img");
    svg.setAttribute("aria-labelledby", `${slug}-title ${slug}-desc`);
    const c = roles();
    svg.innerHTML =
      `<title id="${slug}-title">${title}</title>` +
      `<desc id="${slug}-desc">${desc}</desc>` +
      `<defs><marker id="arr-${slug}" markerWidth="8" markerHeight="6" refX="7" refY="3"
         orient="auto"><polygon points="0 0, 8 3, 0 6" fill="${c.muted}"/></marker>` +
      `<marker id="arracc-${slug}" markerWidth="8" markerHeight="6" refX="7" refY="3"
         orient="auto"><polygon points="0 0, 8 3, 0 6" fill="${c.accent}"/></marker></defs>`;
    svg.style.width = "100%"; svg.style.display = "block";
    return svg;
  }
  function node(svg, x, y, w, h, name, sub, opts = {}){
    const c = roles();
    const g = document.createElementNS(NS, "g");
    g.innerHTML =
      `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="3"
        fill="${opts.focal ? c.bg2 : c.surface}"
        stroke="${opts.focal ? c.accent : c.soft}" stroke-width="1.2"/>` +
      `<text x="${x+w/2}" y="${y+h/2-3}" text-anchor="middle" font-size="13"
        font-weight="600" fill="${c.ink}">${name}</text>` +
      (sub ? `<text x="${x+w/2}" y="${y+h/2+13}" text-anchor="middle"
        font-size="9" fill="${c.muted}">${sub}</text>` : "");
    svg.appendChild(g);
    return { x, y, w, h, cx:x+w/2, cy:y+h/2 };
  }
  function hline(svg, x1, x2, y, opts = {}){
    const c = roles();
    const l = document.createElementNS(NS, "line");
    l.setAttribute("x1", x1); l.setAttribute("x2", x2);
    l.setAttribute("y1", y); l.setAttribute("y2", y);
    l.setAttribute("stroke", opts.accent ? c.accent : c.soft);
    l.setAttribute("stroke-width", opts.accent ? "1.4" : "1.2");
    if (opts.dashed) l.setAttribute("stroke-dasharray", "4,3");
    l.setAttribute("marker-end",
      `url(#arr${opts.accent ? "acc" : ""}-${svg.dataset.slug})`);
    svg.appendChild(l);
    return l;
  }
  function elbow(svg, x1, y1, x2, y2, opts = {}){
    const c = roles();
    const mid = (x1+x2)/2, dir = y2 > y1 ? 1 : -1;
    const p = document.createElementNS(NS, "path");
    p.setAttribute("d",
      `M ${x1},${y1} H ${mid-8} Q ${mid},${y1} ${mid},${y1+8*dir} V ${y2-8*dir}` +
      ` Q ${mid},${y2} ${mid+8},${y2} H ${x2}`);
    p.setAttribute("fill", "none");
    p.setAttribute("stroke", opts.accent ? c.accent : c.soft);
    p.setAttribute("stroke-width", opts.accent ? "1.4" : "1.2");
    if (opts.dashed) p.setAttribute("stroke-dasharray", "4,3");
    p.setAttribute("marker-end",
      `url(#arr${opts.accent ? "acc" : ""}-${svg.dataset.slug})`);
    svg.appendChild(p);
    return p;
  }
  function arrowLabel(svg, x, y, text){
    const c = roles();
    const w = text.length*6.4+12;
    const g = document.createElementNS(NS, "g");
    g.innerHTML =
      `<rect x="${x-w/2}" y="${y-9}" width="${w}" height="18" fill="${c.bg}"/>` +
      `<text x="${x}" y="${y+4}" text-anchor="middle" font-size="9"
        letter-spacing="1" fill="${c.muted}">${text}</text>`;
    svg.appendChild(g);
  }
  // flow-токен: ОДИН на диаграмму, loop ≥3с (animation.md); v4.3 — на тикере
  function flowToken(svg, pathEl, dur = 3.2){
    if (reduced() || !pathEl) return;
    const c = roles();
    const dot = document.createElementNS(NS, "circle");
    dot.setAttribute("r", "4"); dot.setAttribute("fill", c.accent);
    dot.setAttribute("aria-hidden", "true");
    svg.appendChild(dot);
    const len = pathEl.getTotalLength();
    const t0 = performance.now();
    const step = now => {
      if (!svg.isConnected){ TICK.remove("flow"); return; }
      const t = ((now - t0) % (dur*1000)) / (dur*1000);
      const pt = pathEl.getPointAtLength(t*len);
      dot.setAttribute("cx", pt.x); dot.setAttribute("cy", pt.y);
    };
    TICK.add("flow", 80, step);
  }

  /* ── машина состояний задачи (п.11: красивая) ── */
  function stateMachine(container){
    const svg = svgEl(960, 380, "states", "Состояния задачи",
      "Задача: ждёт, идёт, готово; ошибка возвращает в очередь по кнопке «Снова»");
    container.appendChild(svg);
    const c = roles();
    const dot = document.createElementNS(NS, "circle");
    dot.setAttribute("cx", 56); dot.setAttribute("cy", 150);
    dot.setAttribute("r", 6); dot.setAttribute("fill", c.ink);
    svg.appendChild(dot);
    const n1 = node(svg, 96, 118, 152, 64, "ждёт ▶", "pending");
    const n2 = node(svg, 308, 118, 152, 64, "идёт", "generating · 42 %", {focal:true});
    const n3 = node(svg, 520, 118, 152, 64, "готово", "файл в «Результатах»");
    const n4 = node(svg, 308, 268, 152, 64, "ошибка", "движок не ответил");
    hline(svg, 62, n1.x, 150, {});
    const e2 = hline(svg, n1.x+n1.w, n2.x, 150, {accent:true});
    hline(svg, n2.x+n2.w, n3.x, 150, {});
    const e4 = document.createElementNS(NS, "path");
    e4.setAttribute("d",
      `M ${n2.cx+40},${n2.y+n2.h} V ${n4.y-8} Q ${n2.cx+40},${n4.y} ` +
      `${n2.cx+32},${n4.y} H ${n4.x+n4.w}`);
    e4.setAttribute("fill", "none"); e4.setAttribute("stroke", c.soft);
    e4.setAttribute("stroke-dasharray", "4,3");
    e4.setAttribute("marker-end", `url(#arr-${svg.dataset.slug})`);
    svg.appendChild(e4);
    arrowLabel(svg, (n1.x+n1.w+n2.x)/2, 138, "▶ ЗАПУСК");
    arrowLabel(svg, (n2.x+n2.w+n3.x)/2, 138, "ФАЙЛ ГОТОВ");
    arrowLabel(svg, n2.cx+40, n4.y-20, "СБОЙ");
    flowToken(svg, e2, 3.0);
    return () => svg.remove();
  }

  /* ── таймлайн уборки результатов ── */
  function cleanupTimeline(container){
    const svg = svgEl(960, 300, "cleanup", "Неделя жизни результата",
      "Неизбранное живёт неделю, избранное со звездой остаётся навсегда");
    container.appendChild(svg);
    const c = roles();
    const base = document.createElementNS(NS, "line");
    base.setAttribute("x1", 80); base.setAttribute("x2", 880);
    base.setAttribute("y1", 150); base.setAttribute("y2", 150);
    base.setAttribute("stroke", c.soft); base.setAttribute("stroke-width", "1");
    svg.appendChild(base);
    [{x:120,t:"ПН",sub:"создан"},{x:280,t:"СР",sub:"3 дня"},
     {x:440,t:"ПТ",sub:"5 дней"},{x:600,t:"ВС",sub:"6 дней"},
     {x:800,t:"+7 ДН",sub:"корзина",focal:true}].forEach(d => {
      const isF = !!d.focal;
      const dot = document.createElementNS(NS, "circle");
      dot.setAttribute("cx", d.x); dot.setAttribute("cy", 150);
      dot.setAttribute("r", isF ? 6 : 4);
      dot.setAttribute("fill", isF ? c.accent : c.ink);
      svg.appendChild(dot);
      const t1 = document.createElementNS(NS, "text");
      t1.setAttribute("x", d.x); t1.setAttribute("y", 180);
      t1.setAttribute("text-anchor", "middle");
      t1.setAttribute("font-size", "10"); t1.setAttribute("fill", c.muted);
      t1.textContent = d.t; svg.appendChild(t1);
      const t2 = document.createElementNS(NS, "text");
      t2.setAttribute("x", d.x); t2.setAttribute("y", 118);
      t2.setAttribute("text-anchor", "middle"); t2.setAttribute("font-size", "9");
      t2.setAttribute("fill", isF ? c.accent : c.muted);  /* текст — не line-цвет: гейт 4.5 */
      t2.textContent = d.sub; svg.appendChild(t2);
    });
    const f = document.createElementNS(NS, "text");
    f.setAttribute("x", 80); f.setAttribute("y", 56);
    f.setAttribute("font-size", "9"); f.setAttribute("fill", c.soft);
    f.setAttribute("letter-spacing", "2");
    f.textContent = "ИЗБРАННОЕ ★ — НЕ УДАЛЯЕТСЯ";
    svg.appendChild(f);
    return () => svg.remove();
  }

  /* ── слои студии (п.10) ── */
  function layers(container){
    const svg = svgEl(960, 410, "layers", "Слои студии",
      "Пять слоёв окна студии: интерфейс, фасад, ядро, демон, движки");
    container.appendChild(svg);
    const c = roles();
    const L = [
      ["L5","INTERFACE","окно · иконки · статусы",""],
      ["L4","FACADE","ReadFacade · снимки",""],
      ["L3","CORE","очередь · рецепты · wishlist","ФОКУС"],
      ["L2","DAEMON","порт 8191 · health",""],
      ["L1","ENGINES","ComfyUI · Blender · Remotion",""],
    ];
    const x = 128, w = 736, h = 56, gap = 12;
    L.forEach((ly, i) => {
      const y = 32 + i*(h+gap);
      const focal = ly[0] === "L3";
      const g = document.createElementNS(NS, "g");
      g.innerHTML =
        `<rect x="${x}" y="${y}" width="${w}" height="${h}"
          fill="${focal ? c.bg2 : c.surface}"
          stroke="${focal ? c.accent : c.soft}"
          stroke-width="${focal ? 1.4 : 1}"
          stroke-opacity="${focal ? 1 : .4}" rx="2"/>` +
        `<text x="${x+16}" y="${y+34}" font-size="9" letter-spacing="2" fill="${c.muted}">${ly[0]}</text>` +
        `<text x="${x+72}" y="${y+34}" font-size="15" font-weight="600" fill="${c.ink}">${ly[1]}</text>` +
        `<text x="${x+w-16}" y="${y+34}" text-anchor="end" font-size="9"
          fill="${ly[3] ? c.accent : c.muted}">${ly[3] || ly[2]}</text>`;
      svg.appendChild(g);
    });
    const dir = document.createElementNS(NS, "text");
    dir.setAttribute("x", 36); dir.setAttribute("y", 220);
    dir.setAttribute("font-size", "9"); dir.setAttribute("fill", c.muted);
    dir.setAttribute("letter-spacing", "2");
    dir.textContent = "АБСТРАКЦИЯ ↑";
    svg.appendChild(dir);
    return () => svg.remove();
  }

  /* ── конвейер в контейнере: рисует canvas в переданный div ── */
  function pipeline(container, opts = {}){
    const wrap = document.createElement("div");
    wrap.className = "conveyor-wrap";
    const cap = document.createElement("div");
    cap.className = "conveyor-cap";
    cap.innerHTML = `<span>${opts.title || "КОНВЕЙЕР ЗАДАЧИ"}</span>
      <span>${opts.note || "лента едет · 12 к/с · reduced-motion — стоп-кадр"}</span>`;
    const canvas = document.createElement("canvas");
    wrap.appendChild(canvas); wrap.appendChild(cap);
    container.appendChild(wrap);
    const stop = conveyor(canvas, opts);
    return () => { stop(); wrap.remove(); };
  }

  return { conveyor, pipeline, stateMachine, cleanupTimeline, layers,
           loaderWall, roles, reduced };
})();
