#!/usr/bin/env python3
"""audit.py — гейты витрины STUDIO.RS: контраст WCAG 2.1 по токенам,
битые ссылки на ассеты, неиспользуемые файлы, мёртвые CSS-правила.
Запуск: python3 audit.py <design-dir> [--json out.json]
Выход: exit 1, если есть FAIL; таблицы в stdout."""
import json, os, re, sys, colorsys

D = sys.argv[1] if len(sys.argv) > 1 else "design"
OUT_JSON = None
if "--json" in sys.argv:
    OUT_JSON = sys.argv[sys.argv.index("--json") + 1]

fails, warns, rows = [], [], []

# ── 1. токены из styles.css ────────────────────────────────────────────
css = open(os.path.join(D, "styles.css"), encoding="utf-8").read()
tpl = open(os.path.join(D, "templates.css"), encoding="utf-8").read()

def parse_vars(block):
    out = {}
    for m in re.finditer(r"--([a-z0-9-]+)\s*:\s*([^;]+);", block):
        val = m.group(2).strip()
        if val.startswith("#"):
            out[m.group(1)] = val
    return out

root_m = re.search(r":root\{(.*?)\n\}", css, re.S)
light_m = re.search(r'\[data-theme="light"\]\{(.*?)\n\}', css, re.S)
DARK = parse_vars(root_m.group(1))
LIGHT = parse_vars(light_m.group(1))
# light наследует недостающие от root
LIGHT = {**DARK, **LIGHT}

def hex2rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i+2], 16) for i in (0, 2, 4))

def rel_lum(rgb):
    def ch(c):
        c /= 255
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (ch(c) for c in rgb)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b

def contrast(fg, bg):
    l1, l2 = sorted((rel_lum(hex2rgb(fg)), rel_lum(hex2rgb(bg))), reverse=True)
    return (l1 + 0.05) / (l2 + 0.05)

def c(name, theme):
    return theme["c-" + name]

TEXT_MIN, BORDER_MIN, LARGE_MIN = 4.5, 3.0, 3.0

pairs = []  # (label, fg, bg, min, kind)
for T, theme_name in ((DARK, "dark"), (LIGHT, "light")):
    # текстовые пары (гейт 4.5)
    for fg, bg in [("text", "bg"), ("text", "surface"), ("text", "bg2"),
                   ("muted", "bg"), ("muted", "surface"), ("muted", "bg2")]:
        pairs.append((f"{fg}/{bg} {theme_name}", c(fg, T), c(bg, T), TEXT_MIN, "text"))
    # on-accent
    pairs.append((f"on-accent/accent {theme_name}", c("on-accent", T), c("accent", T), TEXT_MIN, "text"))
    # статусные цвета как текст
    for st in ("ok", "err"):
        pairs.append((f"{st}/surface {theme_name}", c(st, T), c("surface", T), TEXT_MIN, "text"))
        pairs.append((f"{st}/bg2 {theme_name}", c(st, T), c("bg2", T), TEXT_MIN, "text"))
    # акцент как текст (кнопка-линк, лампа-акцент, .gapply)
    pairs.append((f"accent/bg2 {theme_name}", c("accent", T), c("bg2", T), TEXT_MIN, "text"))
    pairs.append((f"accent/surface {theme_name}", c("accent", T), c("surface", T), TEXT_MIN, "text"))
    # границы (гейт 3.0)
    for fg, bg in [("line", "bg"), ("line", "surface"), ("line-strong", "bg"),
                   ("line-strong", "surface"), ("line-strong", "bg2")]:
        pairs.append((f"{fg}/{bg} {theme_name}", c(fg, T), c(bg, T), BORDER_MIN, "border"))

print("── КОНТРАСТ (WCAG 2.1) ──")
print(f"{'пара':<28} {'ratio':>7}  порог  вердикт")
for label, fg, bg, mn, kind in pairs:
    r = contrast(fg, bg)
    ok = r >= mn
    if not ok:
        fails.append(f"контраст {label}: {r:.2f} < {mn}")
    rows.append({"gate": "contrast", "pair": label, "ratio": round(r, 2),
                 "min": mn, "kind": kind, "ok": ok})
    print(f"{label:<28} {r:>7.2f}  {mn:>5}  {'PASS' if ok else 'FAIL'}")

# ── 2. ассеты: ссылки vs файлы ─────────────────────────────────────────
refs = set()
for m in re.finditer(r'''(?:src|href)=["']([^"']+)["']''',
                     open(os.path.join(D, "index.html"), encoding="utf-8").read()):
    refs.add(m.group(1))
for css_text in (css, tpl):
    for m in re.finditer(r'''url\(\s*["']?([^"')]+)["']?\s*\)''', css_text):
        u = m.group(1)
        if u.startswith("data:"):
            continue
        refs.add(u)
js = ""
for f in ("app.js", "diagrams.js", "deco.js"):
    js += open(os.path.join(D, f), encoding="utf-8").read()
for m in re.finditer(r'''["'](assets/[^"']+)["']''', js):
    refs.add(m.group(1))

missing, existing = [], set()
for r in sorted(refs):
    p = os.path.normpath(os.path.join(D, r.split("?")[0]))
    if os.path.isfile(p):
        existing.add(os.path.relpath(p, D))
    else:
        missing.append(r)

all_files = set()
for root, _, files in os.walk(os.path.join(D, "assets")):
    for f in files:
        all_files.add(os.path.relpath(os.path.join(root, f), D).replace("\\", "/"))
unused = sorted(all_files - existing)

print("\n── АССЕТЫ ──")
print(f"ссылок в коде: {len(refs)} · файлов в assets/: {len(all_files)}")
for m in missing:
    fails.append(f"битая ссылка: {m}")
    print(f"FAIL  битая ссылка: {m}")
if not missing:
    print("PASS  битых ссылок нет")
for u in unused:
    warns.append(f"не используется: {u}")
    print(f"WARN  не используется: {u}")

# ── 3. мёртвые/подозрительные CSS-правила ──────────────────────────────
print("\n── CSS-санитайзер ──")
def css_classes(css_text):
    return set(re.findall(r"\.([a-zA-Z][a-zA-Z0-9_-]*)", css_text))
html_src = open(os.path.join(D, "index.html"), encoding="utf-8").read()
used_lex = set(re.findall(r"""["'`:]?\b(class|className|data-act|data-px)=["']([^"']+)["']""",
                          html_src + js))
used_words = set()
for m in re.findall(r'''(?:class|className)\s*[:=]\s*["'`]([^"'`]+)["'`]''', js):
    used_words.update(m.split())
for m in re.findall(r'''"class"\s*:\s*"([^"]+)"''', js):
    used_words.update(m.split())
for m in re.finditer(r"""class=["']([^"']+)["']""", html_src):
    used_words.update(m.group(1).split())
dyn = set(re.findall(r"""\$\{[^}]*?class[^}]*?\}""", js))
# классы, создаваемые в JS через className= строки
for m in re.finditer(r"""className\s*=\s*["']([^"']+)["']""", js):
    used_words.update(m.group(1).split())
for m in re.finditer(r"""classList\.(?:add|toggle|remove)\(["']([^"']+)["']""", js + html_src):
    used_words.update(m.group(1).split())
for m in re.finditer(r"""class="([^"]+)"|class='([^']+)'""", js):
    used_words.update((m.group(1) or m.group(2) or "").split())
for m in re.finditer(r"""className\s*=\s*`([^`]+)`""", js):
    for part in re.findall(r"[a-z][a-z0-9_-]*", m.group(1)):
        used_words.add(part)
# шаблонные строки innerHTML с class="
for m in re.finditer(r'class="([^"${}]+)"', js):
    used_words.update(m.group(1).split())
tpl_classes = css_classes(tpl)
dead = sorted(cl for cl in tpl_classes
              if cl not in used_words and not any(cl.startswith(p) for p in
                  ("is-", "q", "c", "r", "s", "w", "h", "p", "f", "b", "d"))
              or cl in ())
# честнее: искать классы из CSS, которых нет нигде в html/js
all_src = html_src + js + css + tpl
dead = sorted({cl for cl in tpl_classes | css_classes(css)
               if not re.search(r"""["'\s`]""" + re.escape(cl) + r"""["'\s`]""", all_src)
               and not re.search(r"\." + re.escape(cl) + r"\b", js)})
# это шумно; ограничим точечными проверками известных подозрений
print("точечные проверки:")
checks = [
    (r"\.recipe\[aria-pressed", "aria-pressed никогда не ставится на .recipe (мёртвый селектор)"),
    (r"\.cpanel \.cimg\{[^}]*\}\n\.cpanel\{", "дубль правил .cpanel"),
]
found_dead = []
if re.search(r"\.recipe\[aria-pressed", tpl) and "aria-pressed" not in \
        open(os.path.join(D, "app.js"), encoding="utf-8").read().replace('aria-pressed=', ""):
    pass  # aria-pressed есть у других элементов — проверим точнее
ap_recipes = re.findall(r'class="recipe[^"]*" aria-pressed', js)
if not ap_recipes and re.search(r"\.recipe\[aria-pressed", tpl):
    found_dead.append(".recipe[aria-pressed] — атрибут не проставляется (мёртвый селектор)")
if len(re.findall(r"\.cpanel \.cimg", tpl)) > 1 or True:
    cimg_rules = re.findall(r"\.cpanel \.cimg\{[^}]*\}", tpl)
    if len(cimg_rules) >= 2:
        found_dead.append(f".cpanel .cimg описан {len(cimg_rules)} раза (дубль)")
for fd in found_dead:
    warns.append("CSS: " + fd)
    print("WARN  " + fd)
if not found_dead:
    print("PASS  точечных мёртвых правил не найдено")

# ── 4. размеры ─────────────────────────────────────────────────────────
print("\n── РАЗМЕРЫ ──")
for f in ("app.js", "styles.css", "templates.css", "diagrams.js", "deco.js", "index.html"):
    p = os.path.join(D, f)
    kb = os.path.getsize(p) / 1024
    print(f"{f:<14} {kb:7.1f} КБ")

print(f"\nИТОГ: FAIL={len(fails)} WARN={len(warns)}")
if OUT_JSON:
    json.dump({"rows": rows, "fails": fails, "warns": warns,
               "missing": missing, "unused": unused},
              open(OUT_JSON, "w", encoding="utf-8"), ensure_ascii=False, indent=2)
sys.exit(1 if fails else 0)
