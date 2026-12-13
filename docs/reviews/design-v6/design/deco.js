// deco.js v4.3 — амбиент-мишура (вернут из старого дизайна, п.18):
// 5 схем × random на запуск, ~12 к/с через общий тикер TICK (один rAF
// на всё окно), steps 2px, цвета из токенов темы, reduced-motion — один
// статичный кадр. Дизер вместо градиентов.
"use strict";

const DECO = (() => {
  const CELL = 4;
  let schemeId = null, seed = null;

  function rng(){
    let s = seed;
    return () => (s = (s * 1664525 + 1013904223) >>> 0) / 4294967296;
  }

  function tokens(){
    const cs = getComputedStyle(document.documentElement);
    const g = n => cs.getPropertyValue(n).trim();
    return { bg:g("--c-bg"), bg2:g("--c-bg2"), line:g("--c-line"),
             muted:g("--c-muted"), accent:g("--c-accent"),
             butter:g("--d-butter"), teal:g("--d-teal"),
             mint:g("--d-mint"), text:g("--c-text") };
  }

  const hash = (x, y) => {
    const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453;
    return n - Math.floor(n);
  };

  /* ── схема 1: «дизер-дождь» — пиксели падают по колоннам ─────── */
  function schemeRain(C, rand){
    const cols = [];
    return {
      init(w, h){
        cols.length = 0;
        const n = Math.floor(w / 24);
        for (let i = 0; i < n; i++)
          cols.push({ x: Math.floor(rand()*w), y: Math.floor(rand()*h),
                      spd: 2+Math.floor(rand()*4), len: 2+Math.floor(rand()*4),
                      col: rand() < .8 ? C.line : C.accent });
      },
      frame(ctx, w, h, t){
        ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
        ctx.fillStyle = C.bg2;
        for (let y = 0; y < h; y += 8)
          for (let x = (y/8 % 2)*4; x < w; x += 16) ctx.fillRect(x, y, 4, 4);
        for (const c of cols){
          const y = (c.y + Math.floor(t*c.spd)) % (h+8) - 4;
          for (let k = 0; k < c.len; k++){
            const yy = y - k*4; if (yy < 0) continue;
            ctx.fillStyle = k === 0 ? c.col : C.bg2;
            ctx.fillRect(c.x, yy, 4, 4);
          }
        }
      },
    };
  }

  /* ── схема 2: «лужицы» — аморфные пятна слизи, пульс ─────────── */
  function schemePuddles(C, rand){
    let blobs = [];
    return {
      init(w, h){
        blobs = [];
        const n = 5 + Math.floor(rand()*4);
        for (let i = 0; i < n; i++)
          blobs.push({ x: Math.floor(rand()*w), y: Math.floor(rand()*h),
                       r: 3+Math.floor(rand()*6),
                       col: rand() < .7 ? C.bg2 : (rand() < .5 ? C.teal : C.accent),
                       ph: rand()*Math.PI*2 });
      },
      frame(ctx, w, h, t){
        ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
        for (const b of blobs){
          const pr = b.r + (Math.floor(t*2 + b.ph*10) % 2);   // ±1 клетка
          ctx.fillStyle = b.col;
          for (let dy = -pr; dy <= pr; dy++)
            for (let dx = -pr; dx <= pr; dx++){
              const d = dx*dx + dy*dy;
              if (d <= pr*pr && d > (pr-2)*(pr-2))
                ctx.fillRect(b.x+dx*CELL, b.y+dy*CELL, CELL, CELL);
            }
        }
        const sx = Math.floor(Math.sin(t*.9)*w/2 + w/2), sy = Math.floor(h*.2);
        ctx.fillStyle = C.butter;
        ctx.fillRect(sx, sy, 4, 4);   ctx.fillRect(sx-4, sy, 4, 4);
        ctx.fillRect(sx+4, sy, 4, 4); ctx.fillRect(sx, sy-4, 4, 4);
        ctx.fillRect(sx, sy+4, 4, 4);
      },
    };
  }

  /* ── схема 3: «силуэты котов» — крадущиеся тени ──────────────── */
  function schemeSilhouettes(C, rand){
    const walkers = [];
    const CAT = [
      ".#....#.", ".######.", "########", "##.##.##", "#.#..#.#",
    ];
    return {
      init(w, h){
        walkers.length = 0;
        for (let i = 0; i < 2; i++)
          walkers.push({ x: Math.floor(rand()*w),
                         y: Math.floor(rand()*(h-40))+20,
                         dir: rand() < .5 ? 1 : -1,
                         spd: 1+Math.floor(rand()*2) });
      },
      frame(ctx, w, h, t){
        ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
        ctx.fillStyle = C.bg2;
        for (let y = 0; y < h; y += 12)
          for (let x = (y/12 % 2)*6; x < w; x += 24) ctx.fillRect(x, y, 4, 4);
        for (const wk of walkers){
          const x = ((wk.x + Math.floor(t*wk.spd)*8*wk.dir) % (w+64)
                     + (w+64)) % (w+64) - 32;
          const step = Math.floor(t*wk.spd*2) % 2;
          ctx.fillStyle = C.line;
          for (let gy = 0; gy < 5; gy++)
            for (let gx = 0; gx < 8; gx++){
              if (CAT[gy][gx] !== "#") continue;
              const dx = wk.dir === 1 ? gx : 7-gx;
              ctx.fillRect(x+dx*4, wk.y+gy*4, 4, 4);
            }
          ctx.fillStyle = C.accent;                     // лапки-шаг
          ctx.fillRect(x + (step ? 4 : 16)*wk.dir, wk.y+20, 4, 4);
        }
      },
    };
  }

  /* ── схема 4: «оконная сетка» — мерцающие окна движка ───────── */
  function schemeWindows(C, rand){
    let on = [];
    return {
      init(w, h){
        on = [];
        const cols = Math.floor(w/28), rows = Math.floor(h/22);
        for (let i = 0; i < cols*rows; i++) if (rand() < .22) on.push(i);
      },
      frame(ctx, w, h, t){
        ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
        const cols = Math.floor(w/28), rows = Math.floor(h/22);
        for (let cy = 0; cy < rows; cy++)
          for (let cx = 0; cx < cols; cx++){
            const x = cx*28+8, y = cy*22+8;
            const flicker = Math.sin(cx*3.1 + cy*1.7 + t) > .6;
            if (flicker){ ctx.fillStyle = C.bg2; ctx.fillRect(x, y, 6, 6); }
            ctx.fillStyle = C.bg2; ctx.fillRect(x, y+8, 6, 2);
          }
        const hot = Math.floor(t) % Math.max(1, on.length);
        const idx = on[hot] ?? -1;
        if (idx >= 0){
          const cx = idx % cols, cy = Math.floor(idx/cols);
          ctx.fillStyle = C.accent;
          ctx.fillRect(cx*28+8, cy*22+8, 6, 6);
        }
      },
    };
  }

  /* ── схема 5: «диаграмма» — обои-фабрика: узлы + бегущие пиксели ─ */
  function schemeDiagram(C, rand){
    let N = [];
    return {
      init(w, h){
        N = [];
        for (let i = 0; i < 7; i++){
          const r1 = hash(i, 11), r2 = hash(i, 23), r3 = hash(i, 31);
          N.push({ x: Math.round(3 + r1*(w-18)),
                   y: Math.round(3 + r2*(h-14)),
                   bw: 10 + Math.round(r3*6), bh: 7, ph: r3*10 });
        }
      },
      frame(ctx, w, h, t){
        ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
        ctx.lineWidth = 1; ctx.strokeStyle = C.line; ctx.globalAlpha = .5;
        N.forEach((n, i) => {
          const m2 = N[(i+1) % N.length], mx = n.x + n.bw;
          ctx.beginPath(); ctx.moveTo(mx, n.y+3);
          ctx.lineTo(mx, m2.y+3); ctx.lineTo(m2.x, m2.y+3); ctx.stroke();
        });
        N.forEach((n, i) => {
          const blink = ((t + n.ph) % 4.2) < .22;
          ctx.globalAlpha = .8;
          ctx.strokeStyle = blink ? C.accent : C.muted;
          ctx.strokeRect(n.x, n.y, n.bw, n.bh);
          if (((t + n.ph) % 7) < 3.4){
            ctx.globalAlpha = .3; ctx.fillStyle = C.muted;
            ctx.fillRect(n.x+2, n.y+2, n.bw-4, n.bh-4);
          }
          ctx.globalAlpha = .45; ctx.fillStyle = C.line;
          ctx.fillRect(n.x+2, n.y+3, 6, 1); ctx.fillRect(n.x+2, n.y+5, 4, 1);
        });
        N.forEach((n, i) => {
          const m2 = N[(i+1) % N.length];
          const k = (t*.16 + i*.37) % 1, mx = n.x + n.bw;
          let px, py;
          if (k < .5){ px = mx; py = n.y+3 + (m2.y-n.y)*(k*2); }
          else { px = mx + (m2.x-mx)*((k-.5)*2); py = m2.y+3; }
          ctx.globalAlpha = 1;
          ctx.fillStyle = i % 3 === 0 ? C.accent : C.text;
          ctx.fillRect(Math.round(px), Math.round(py), 1, 1);
        });
        ctx.globalAlpha = 1;
      },
    };
  }

  const SCHEMES = [schemeRain, schemePuddles, schemeSilhouettes,
                   schemeWindows, schemeDiagram];
  const NAMES = ["дизер-дождь", "лужицы", "силуэты котов",
                 "оконная сетка", "диаграмма"];

  function start(canvas, opts = {}){
    const rand0 = opts.rng || Math.random;
    schemeId = opts.scheme ?? Math.floor(rand0()*SCHEMES.length);
    seed = opts.seed ?? Math.floor(rand0()*1e9);
    const rand = rng();
    const ctx = canvas.getContext("2d");
    let W, H, scheme;
    const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;

    function resize(){
      W = canvas.width  = Math.ceil(window.innerWidth/CELL)*CELL;
      H = canvas.height = Math.ceil(window.innerHeight/CELL)*CELL;
    }
    function pick(){
      const C = tokens();
      scheme = SCHEMES[schemeId](C, rand);
      scheme.init(W/CELL, H/CELL);
    }
    function drawOnce(){ scheme.frame(ctx, W, H, performance.now()/1000); }
    resize(); pick();
    const onResize = () => { resize(); pick(); if (reduced) drawOnce(); };
    window.addEventListener("resize", onResize);
    if (reduced){ drawOnce(); }
    else TICK.add("deco", 80, drawOnce);   // v4.3: общий тикер окна, ~12 к/с
    return { stop(){ TICK.remove("deco");
                     window.removeEventListener("resize", onResize); },
             scheme: schemeId, seed,
             setScheme(i){ schemeId = i; pick(); },
             /* смена темы: цвета перекрашиваются сразу (v4.2) */
             repaint(){ pick(); if (reduced) drawOnce(); } };
  }

  return { start, SCHEMES: NAMES };
})();
