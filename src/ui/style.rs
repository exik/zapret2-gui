pub const CSS: &str = r#"
:root {
  color-scheme: dark;
  --bg: #0a0b10;
  --bg-soft: #0e1017;
  --panel: #12151e;
  --panel-2: #171b26;
  --panel-3: #1c2130;
  --line: #262c3b;
  --line-soft: #1e2431;
  --text: #eef1f8;
  --muted: #8d96aa;
  --muted-2: #667087;
  --accent: #6d8cff;
  --accent-2: #9c7bff;
  --accent-soft: rgba(109, 140, 255, .14);
  --ok: #3ddc91;
  --ok-soft: rgba(61, 220, 145, .12);
  --warn: #ffc65c;
  --warn-soft: rgba(255, 198, 92, .12);
  --bad: #ff5d7a;
  --bad-soft: rgba(255, 93, 122, .12);
  --radius: 16px;
  --shadow: 0 18px 60px rgba(0, 0, 0, .42);
}

* { box-sizing: border-box; }

html, body, #main {
  height: 100%;
  margin: 0;
  background: var(--bg);
}

body {
  color: var(--text);
  font-family: "Segoe UI Variable Text", "Segoe UI", system-ui, -apple-system, sans-serif;
  font-size: 13px;
  line-height: 1.45;
  overflow: hidden;
  user-select: none;
  -webkit-font-smoothing: antialiased;
}

button, select, input { font: inherit; }
button { color: inherit; }
h1, h2, h3, p { margin: 0; }
h1 { font-size: 24px; font-weight: 650; letter-spacing: -.4px; }
h2 { font-size: 19px; font-weight: 640; letter-spacing: -.2px; }
h3 { font-size: 13px; font-weight: 650; letter-spacing: .1px; }

.app {
  display: flex;
  height: 100vh;
  overflow: hidden;
  background:
    radial-gradient(900px 500px at 78% -18%, rgba(109, 140, 255, .12), transparent 60%),
    radial-gradient(700px 440px at 10% 115%, rgba(156, 123, 255, .08), transparent 60%),
    var(--bg);
}

/* Sidebar */
.sidebar {
  width: 194px;
  flex: 0 0 194px;
  display: flex;
  flex-direction: column;
  padding: 18px 12px 14px;
  background: linear-gradient(180deg, #12151e, #0b0d13);
  border-right: 1px solid var(--line-soft);
  position: relative;
  z-index: 2;
}

.sidebar::after {
  content: "";
  position: absolute;
  inset: 0 0 auto;
  height: 1px;
  background: linear-gradient(90deg, transparent, rgba(109, 140, 255, .35), transparent);
}

.nav { display: flex; flex-direction: column; gap: 4px; }

.nav-item {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 9px 11px;
  border: 1px solid transparent;
  border-radius: 10px;
  background: transparent;
  color: var(--muted);
  text-align: left;
  cursor: pointer;
  transition: color .15s ease, background .15s ease, border-color .15s ease;
}

.nav-item:hover { color: var(--text); background: rgba(255, 255, 255, .035); }

.nav-item.active {
  color: var(--text);
  background: linear-gradient(90deg, rgba(109, 140, 255, .17), rgba(109, 140, 255, .055));
  border-color: rgba(109, 140, 255, .18);
}

.nav-item.active::before {
  content: "";
  position: absolute;
  left: -12px;
  top: 9px;
  bottom: 9px;
  width: 3px;
  border-radius: 0 3px 3px 0;
  background: linear-gradient(180deg, var(--accent), var(--accent-2));
  box-shadow: 0 0 14px rgba(109, 140, 255, .65);
}

.nav-icon { width: 16px; text-align: center; font-size: 14px; color: var(--accent); }

.sidebar-spacer { flex: 1; }

.sidebar-foot { padding: 10px 8px 0; border-top: 1px solid var(--line-soft); }
.admin-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 8px;
  border-radius: 999px;
  font-size: 10.5px;
  font-weight: 600;
  letter-spacing: .15px;
  border: 1px solid var(--line);
  color: var(--muted);
  background: rgba(255, 255, 255, .025);
}
.admin-pill.ok { color: var(--ok); border-color: rgba(61, 220, 145, .25); background: var(--ok-soft); }
.admin-pill.warn { color: var(--warn); border-color: rgba(255, 198, 92, .25); background: var(--warn-soft); }
.admin-pill .dot, .chip .dot, .head-state .dot {
  width: 6px; height: 6px; border-radius: 50%; background: currentColor;
  box-shadow: 0 0 8px currentColor;
}
.side-note { margin-top: 9px; font-size: 10.5px; color: var(--muted-2); }
.side-note.dim { color: #4f586d; margin-top: 2px; }
.side-link { color: var(--accent); text-decoration: none; cursor: pointer; }
.side-link:hover { text-decoration: underline; }

/* Main area */
.main {
  flex: 1;
  min-width: 0;
  overflow-y: auto;
  padding: 20px 24px 28px;
  scrollbar-width: thin;
  scrollbar-color: #2c3345 transparent;
}
.main::-webkit-scrollbar { width: 8px; }
.main::-webkit-scrollbar-thumb { background: #2c3345; border-radius: 99px; border: 2px solid transparent; background-clip: content-box; }
.main::-webkit-scrollbar-track { background: transparent; }

.page-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 16px;
}
.page-head p { color: var(--muted); margin-top: 4px; font-size: 12px; }
.head-state { display: flex; gap: 8px; flex-wrap: wrap; justify-content: flex-end; padding-top: 3px; }

.chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 9px;
  border-radius: 999px;
  border: 1px solid var(--line);
  background: rgba(255, 255, 255, .025);
  color: var(--muted);
  font-size: 10.5px;
  font-weight: 600;
  white-space: nowrap;
}
.chip.ok { color: var(--ok); border-color: rgba(61, 220, 145, .3); background: var(--ok-soft); }
.chip.info { color: var(--accent); border-color: rgba(109, 140, 255, .3); background: var(--accent-soft); }
.chip.warn { color: var(--warn); border-color: rgba(255, 198, 92, .3); background: var(--warn-soft); }
.chip-sep { color: var(--muted-2); }

.banner {
  display: flex;
  gap: 10px;
  align-items: flex-start;
  padding: 10px 12px;
  border-radius: 12px;
  margin-bottom: 14px;
  border: 1px solid rgba(255, 198, 92, .24);
  background: linear-gradient(90deg, rgba(255, 198, 92, .09), rgba(255, 198, 92, .035));
  color: #e9d9b2;
  font-size: 11.5px;
}
.banner strong { color: var(--warn); }
.banner.settings-banner { align-items: center; }
.banner-copy { flex: 1; line-height: 1.45; }
.banner.settings-banner .btn { flex: 0 0 auto; margin-left: 8px; }
.banner-icon {
  flex: 0 0 18px;
  width: 18px; height: 18px;
  display: grid; place-items: center;
  border-radius: 50%;
  background: var(--warn-soft);
  color: var(--warn);
  font-weight: 800;
  font-size: 11px;
}

/* Cards */
.card {
  background: linear-gradient(180deg, #171b26, #11141d);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  padding: 15px;
  box-shadow: var(--shadow);
  position: relative;
  /* Tooltips extend past the button; cards must not clip them. */
  overflow: visible;
}
.card.subtle { background: #11141d; box-shadow: none; }
.card + .card { margin-top: 12px; }
.card.youtube-ws-card { margin-top: 12px; }
.card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 12px;
}
.card-head p { margin-top: 2px; font-size: 11px; }

.grid-2 {
  display: grid;
  grid-template-columns: minmax(0, 1.06fr) minmax(0, .94fr);
  gap: 12px;
  align-items: start;
}
.grid-2 > .card + .card { margin-top: 0; }
.stack { display: flex; flex-direction: column; gap: 12px; }
.stack .card + .card { margin-top: 0; }

.muted { color: var(--muted); }
.small { font-size: 11px; }
.count {
  min-width: 22px;
  height: 22px;
  padding: 0 7px;
  display: inline-grid;
  place-items: center;
  border-radius: 7px;
  border: 1px solid var(--line);
  background: rgba(255, 255, 255, .03);
  color: var(--muted);
  font-size: 10px;
  font-weight: 650;
  white-space: nowrap;
}

/* Hero */
.hero {
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  padding-top: 16px;
  overflow: hidden;
  background:
    radial-gradient(300px 180px at 50% 24%, rgba(109, 140, 255, .16), transparent 70%),
    linear-gradient(180deg, rgba(23, 27, 38, .96), rgba(15, 18, 26, .96));
}
.hero-glow {
  position: absolute;
  width: 220px; height: 220px;
  top: -110px;
  border-radius: 50%;
  background: radial-gradient(circle, rgba(109, 140, 255, .22), transparent 68%);
  pointer-events: none;
}
.hero-top {
  width: 100%;
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 12px;
  text-align: left;
  position: relative;
}
.eyebrow {
  font-size: 9.5px;
  font-weight: 700;
  letter-spacing: .16em;
  text-transform: uppercase;
  color: var(--accent);
  margin-bottom: 4px;
}
.hero h2 { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.hero .small { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.hero-top > div:first-child { min-width: 0; }

.service-actions { justify-content: center; margin-top: 16px; }
.hero .hint { margin-top: 8px; max-width: 100%; line-height: 1.45; }

.hero-state { width: 100%; margin-top: 14px; display: flex; flex-direction: column; gap: 4px; }
.mini-row {
  display: flex;
  justify-content: space-between;
  gap: 10px;
  padding: 4px 7px;
  border-radius: 6px;
  font-size: 10.5px;
}
.mini-row:nth-child(odd) { background: rgba(255, 255, 255, .018); }
.mini-label { color: var(--muted-2); }
.mini-value { color: var(--muted); }
.mini-value.ok { color: var(--ok); }
.mini-value.warn { color: var(--warn); }

/* Forms */
.select, .input {
  width: 100%;
  height: 34px;
  padding: 0 10px;
  border-radius: 9px;
  border: 1px solid var(--line);
  background: #0e1118;
  color: var(--text);
  outline: none;
  font-size: 12px;
  transition: border-color .15s ease, box-shadow .15s ease;
}
.select:focus, .input:focus { border-color: rgba(109, 140, 255, .55); box-shadow: 0 0 0 3px rgba(109, 140, 255, .12); }
.select:disabled, .input:disabled { opacity: .55; }
.select { appearance: none; padding-right: 28px; background-image: linear-gradient(45deg, transparent 50%, var(--muted) 50%), linear-gradient(135deg, var(--muted) 50%, transparent 50%); background-position: calc(100% - 14px) 14px, calc(100% - 9px) 14px; background-size: 5px 5px, 5px 5px; background-repeat: no-repeat; }
select option { background: #12151e; color: var(--text); }

.tag-row { display: flex; flex-wrap: wrap; gap: 5px; margin-top: 9px; }
.tag {
  padding: 3px 7px;
  border-radius: 6px;
  border: 1px solid var(--line);
  background: rgba(255, 255, 255, .025);
  color: var(--muted);
  font-size: 9.5px;
  white-space: nowrap;
}
.tag.bad { color: var(--bad); border-color: rgba(255, 93, 122, .25); background: var(--bad-soft); }
.tag.ok { color: var(--ok); border-color: rgba(61, 220, 145, .25); background: var(--ok-soft); }

.btn-row { display: flex; gap: 7px; align-items: center; flex-wrap: wrap; }
/* Maintenance card: compact wrapping row so each action keeps its natural
   width based on its own label instead of stretching across the card. */
.btn-row.maintenance-row {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
/* Keep all six maintenance actions on one line when the window is wide:
   compact horizontal padding and no stretching. */
.maintenance-row .btn {
  padding: 6px 8px;
  font-size: 11px;
  white-space: nowrap;
}
.btn {
  height: 33px;
  padding: 0 12px;
  border-radius: 9px;
  border: 1px solid var(--line);
  background: rgba(255, 255, 255, .035);
  color: var(--text);
  cursor: pointer;
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
  transition: background .15s ease, border-color .15s ease, transform .1s ease, opacity .15s ease;
}
.btn:hover:not(:disabled) { background: rgba(255, 255, 255, .07); border-color: #343c50; }
.btn:active:not(:disabled) { transform: translateY(1px); }
.btn:disabled { opacity: .42; cursor: default; }
.btn.primary {
  color: #fff;
  border-color: rgba(109, 140, 255, .4);
  background: linear-gradient(180deg, #7190ff, #5c72e8);
  box-shadow: 0 6px 18px rgba(85, 104, 230, .22);
}
.btn.primary:hover:not(:disabled) { background: linear-gradient(180deg, #7f9bff, #647cef); }
.btn.danger { color: #ff9fb2; border-color: rgba(255, 93, 122, .28); background: rgba(255, 93, 122, .08); }
.btn.danger:hover:not(:disabled) { background: rgba(255, 93, 122, .15); }
.btn.ghost { background: transparent; color: var(--muted); }
.btn.small { height: 28px; padding: 0 9px; font-size: 10.5px; border-radius: 8px; }

/* Hover tooltips for diagnostics buttons. The text lives in both `title`
   and `data-tip`, so it is available even when CSS is disabled. Solid colours
   are used instead of backdrop blur, which is expensive in WebView2. */
.btn.tip { position: relative; }
.btn.tip::after {
  content: attr(data-tip);
  position: absolute;
  left: 0;
  top: calc(100% + 10px);
  bottom: auto;
  transform: translateY(-4px);
  width: max-content;
  max-width: 280px;
  padding: 7px 9px;
  border-radius: 8px;
  border: 1px solid #3a4358;
  background: #171b26;
  color: var(--text);
  font-size: 10.5px;
  font-weight: 500;
  line-height: 1.4;
  text-align: left;
  white-space: normal;
  box-shadow: 0 10px 30px rgba(0, 0, 0, .55);
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
  transition: opacity .12s ease, transform .12s ease;
  z-index: 100;
}
.btn.tip::before {
  content: "";
  position: absolute;
  left: 14px;
  top: calc(100% + 5px);
  bottom: auto;
  transform: none;
  border: 5px solid transparent;
  border-bottom-color: #3a4358;
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
  z-index: 101;
  transition: opacity .12s ease;
}
.btn.tip:hover::after,
.btn.tip:focus-visible::after,
.btn.tip:hover::before,
.btn.tip:focus-visible::before {
  opacity: 1;
  visibility: visible;
}
.btn.tip:hover::after,
.btn.tip:focus-visible::after { transform: translateY(0); }
/* Right-aligned variant for buttons pinned to the card's right edge. */
.btn.tip.tip-right::after { left: auto; right: 0; }
.btn.tip.tip-right::before { left: auto; right: 14px; }

.segmented {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 5px;
  padding: 4px;
  border-radius: 10px;
  border: 1px solid var(--line-soft);
  background: rgba(0, 0, 0, .16);
}
.seg {
  height: 29px;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
  transition: background .15s ease, color .15s ease, border-color .15s ease;
}
.seg:hover { color: var(--text); background: rgba(255, 255, 255, .04); }
.seg.active {
  color: var(--text);
  border-color: rgba(109, 140, 255, .3);
  background: linear-gradient(180deg, rgba(109, 140, 255, .24), rgba(109, 140, 255, .13));
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, .07);
}

.field-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-top: 11px; }
.field-grid + .btn-row { margin-top: 14px; }
.field { display: flex; flex-direction: column; gap: 5px; min-width: 0; }
.field > span { font-size: 10.5px; color: var(--muted); font-weight: 600; }
.hint { color: var(--muted-2); font-size: 9.5px; }
.field .btn-row { margin-top: 2px; }

.choice-list { display: flex; flex-direction: column; gap: 5px; }
.choice {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  width: 100%;
  padding: 8px 9px;
  text-align: left;
  border-radius: 9px;
  border: 1px solid var(--line-soft);
  background: rgba(255, 255, 255, .015);
  cursor: pointer;
  transition: background .15s ease, border-color .15s ease;
}
.choice:hover { background: rgba(255, 255, 255, .04); }
.choice.active { border-color: rgba(109, 140, 255, .32); background: var(--accent-soft); }
.choice-radio {
  flex: 0 0 13px;
  width: 13px;
  height: 13px;
  margin-top: 2px;
  border-radius: 50%;
  border: 1.5px solid #414a60;
  position: relative;
}
.choice.active .choice-radio { border-color: var(--accent); box-shadow: 0 0 0 3px rgba(109, 140, 255, .12); }
.choice.active .choice-radio::after {
  content: "";
  position: absolute;
  inset: 2px;
  border-radius: 50%;
  background: var(--accent);
}
.choice-copy { display: flex; flex-direction: column; gap: 1px; }
.choice-copy strong { font-size: 11.5px; font-weight: 600; }
.choice-copy small { color: var(--muted-2); font-size: 10px; }

/* Compact radio-style choices that keep cards sized to their content. */
.choice-list.compact { gap: 4px; }
.choice-list.compact .choice { align-items: center; padding: 5px 9px; }
.choice-list.compact .choice-radio { margin-top: 0; }
.choice-list.compact .choice-copy { gap: 0; }
.choice-list.compact .choice-copy strong { font-size: 11px; }
.choice-list.compact .choice-copy small { font-size: 9.5px; }

.check { display: inline-flex; align-items: center; gap: 6px; color: var(--muted); font-size: 10.5px; cursor: pointer; }
.check input { accent-color: var(--accent); }

.kv {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding: 5px 0;
  font-size: 10.5px;
  border-bottom: 1px solid var(--line-soft);
}
.kv:last-child { border-bottom: 0; }
.kv span { color: var(--muted-2); }
.kv code {
  max-width: 68%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--muted);
  font-family: "Cascadia Mono", "Consolas", monospace;
  font-size: 9.5px;
}

.hint-box {
  display: flex;
  gap: 8px;
  align-items: flex-start;
  margin-top: 11px;
  padding: 8px 9px;
  border-radius: 9px;
  border: 1px solid var(--line-soft);
  background: rgba(109, 140, 255, .05);
  color: var(--muted);
  font-size: 10px;
}
.hint-box strong { color: var(--text); font-weight: 600; }
.hint-icon {
  flex: 0 0 16px;
  width: 16px; height: 16px;
  display: grid; place-items: center;
  border-radius: 50%;
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 700;
  font-size: 10px;
}

/* Logs */
.logs-card { margin-top: 12px; }
.live-dot {
  width: 7px; height: 7px;
  border-radius: 50%;
  background: var(--ok);
  box-shadow: 0 0 10px rgba(61, 220, 145, .7);
  margin-top: 4px;
}
.log-list, .test-console {
  display: flex;
  flex-direction: column;
  gap: 2px;
  max-height: 128px;
  overflow-y: auto;
}
.test-console { margin-top: 10px; max-height: 96px; }
.log-line {
  padding: 4px 7px;
  border-radius: 5px;
  color: var(--muted);
  font-family: "Cascadia Mono", "Consolas", monospace;
  font-size: 9.8px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  background: rgba(0, 0, 0, .14);
}
.log-line:nth-child(even) { background: rgba(255, 255, 255, .015); }

/* Diagnostics */
.diag-list { display: flex; flex-direction: column; gap: 5px; max-height: 264px; overflow-y: auto; }
.diag-row {
  display: grid;
  grid-template-columns: 16px 1fr auto;
  gap: 8px;
  align-items: center;
  padding: 7px 8px;
  border-radius: 8px;
  border: 1px solid var(--line-soft);
  background: rgba(255, 255, 255, .018);
}
.diag-row.ok { border-color: rgba(61, 220, 145, .15); background: rgba(61, 220, 145, .035); }
.diag-row.warn { border-color: rgba(255, 198, 92, .18); background: rgba(255, 198, 92, .04); }
.diag-row.bad { border-color: rgba(255, 93, 122, .2); background: rgba(255, 93, 122, .045); }
.diag-row.info { border-color: rgba(109, 140, 255, .16); background: rgba(109, 140, 255, .04); }
.diag-mark {
  width: 16px; height: 16px;
  display: grid; place-items: center;
  border-radius: 50%;
  font-size: 9px;
  font-weight: 800;
  color: var(--muted);
  background: rgba(255, 255, 255, .06);
}
.diag-row.ok .diag-mark { color: var(--ok); background: var(--ok-soft); }
.diag-row.warn .diag-mark { color: var(--warn); background: var(--warn-soft); }
.diag-row.bad .diag-mark { color: var(--bad); background: var(--bad-soft); }
.diag-row.info .diag-mark { color: var(--accent); background: var(--accent-soft); }
.diag-copy { display: flex; flex-direction: column; gap: 1px; min-width: 0; }
.diag-copy strong { font-size: 10.5px; font-weight: 600; }
.diag-copy small { color: var(--muted-2); font-size: 9.6px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.diag-status { font-size: 8.5px; font-weight: 700; color: var(--muted-2); letter-spacing: .06em; }

.empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  min-height: 132px;
  padding: 14px;
  text-align: center;
  color: var(--muted);
  border-radius: 10px;
  border: 1px dashed var(--line);
  background: rgba(255, 255, 255, .012);
}
.empty.compact { min-height: 90px; }
.empty small { color: var(--muted-2); font-size: 10px; max-width: 380px; }
.empty-icon {
  width: 30px; height: 30px;
  display: grid; place-items: center;
  border-radius: 50%;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 13px;
  margin-bottom: 2px;
}

.spinner {
  width: 20px; height: 20px;
  border-radius: 50%;
  border: 2px solid rgba(109, 140, 255, .2);
  border-top-color: var(--accent);
  animation: spin .8s linear infinite;
  margin-bottom: 4px;
}
@keyframes spin { to { transform: rotate(360deg); } }

/* Tester */
.tester-card { margin-top: 12px; }
.tester-controls { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; justify-content: flex-end; }
.progress-wrap { margin: 2px 0 10px; }
.progress-meta { display: flex; justify-content: space-between; gap: 10px; margin-bottom: 5px; color: var(--muted); font-size: 10px; }
.progress-meta span:first-child { max-width: 70%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.progress { height: 6px; border-radius: 99px; background: #1b2030; overflow: hidden; border: 1px solid #232a3a; }
.progress-bar {
  height: 100%;
  border-radius: inherit;
  background: linear-gradient(90deg, #6d8cff, #9c7bff);
  box-shadow: 0 0 12px rgba(109, 140, 255, .45);
  transition: width .3s ease;
}
.report-list { display: flex; flex-direction: column; gap: 6px; max-height: 300px; overflow-y: auto; }
.report {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 118px;
  gap: 10px;
  align-items: center;
  padding: 8px 9px;
  border-radius: 9px;
  border: 1px solid var(--line-soft);
  background: rgba(255, 255, 255, .018);
}
.report.ok { border-color: rgba(61, 220, 145, .18); }
.report.warn { border-color: rgba(255, 198, 92, .18); }
.report.bad { border-color: rgba(255, 93, 122, .17); }
.report-main { min-width: 0; }
.report-title { display: flex; align-items: center; gap: 6px; min-width: 0; }
.report-title strong { font-size: 11px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.best {
  padding: 1px 5px;
  border-radius: 4px;
  font-size: 7.5px;
  font-weight: 800;
  letter-spacing: .08em;
  color: #07130d;
  background: linear-gradient(180deg, #69f0b0, #3ddc91);
}
.report-meta { display: flex; gap: 5px; color: var(--muted-2); font-size: 9.5px; margin-top: 2px; flex-wrap: wrap; }
.best-summary {
  display: flex;
  align-items: center;
  gap: 7px;
  margin: 0 0 10px;
  padding: 8px 10px;
  border-radius: 9px;
  border: 1px solid rgba(61, 220, 145, .26);
  background: linear-gradient(90deg, rgba(61, 220, 145, .12), rgba(61, 220, 145, .03));
  color: #bdf7d9;
  font-size: 11px;
  font-weight: 600;
}
.best-summary-dot {
  width: 6px; height: 6px;
  border-radius: 50%;
  background: var(--ok);
  box-shadow: 0 0 8px var(--ok);
}
.report-error { grid-column: 1 / -1; margin-top: 2px; color: #ff9aae; font-size: 9.5px; }
.fail-list { grid-column: 1 / -1; display: flex; flex-wrap: wrap; gap: 4px; margin-top: 1px; }
.fail-chip {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding: 2px 5px;
  border-radius: 4px;
  color: #ffb0be;
  background: rgba(255, 93, 122, .08);
  border: 1px solid rgba(255, 93, 122, .14);
  font-size: 8.8px;
}
.score { display: flex; flex-direction: column; gap: 4px; align-items: flex-end; }
.score > span { font-size: 10.5px; font-weight: 650; color: var(--muted); }
.score-track { width: 100%; height: 4px; border-radius: 99px; background: #1c2230; overflow: hidden; }
.score-fill { height: 100%; border-radius: inherit; background: linear-gradient(90deg, #6d8cff, #3ddc91); }

/* DPI checker (TCP 16-20 freeze) */
.dpi-card { margin-top: 12px; }
/* Before the first run the card is just a compact bar: title on the left,
   action button on the right, no empty-state box underneath. */
.dpi-card.idle .card-head { margin-bottom: 0; align-items: center; }
.segmented.test-kind { width: 218px; }
.segmented.test-kind .seg { height: 25px; font-size: 9.8px; }
.dpi-report {
  display: flex;
  flex-direction: column;
  gap: 7px;
  padding: 9px 10px;
  border-radius: 10px;
  border: 1px solid var(--line-soft);
  background: rgba(255, 255, 255, .018);
}
.dpi-report.ok { border-color: rgba(61, 220, 145, .18); }
.dpi-report.warn { border-color: rgba(255, 198, 92, .2); }
.dpi-report.bad { border-color: rgba(255, 93, 122, .22); background: rgba(255, 93, 122, .03); }
.dpi-report-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}
.dpi-report-title { display: flex; align-items: center; gap: 7px; min-width: 0; }
.dpi-report-title strong { font-size: 11px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.dpi-report-meta { color: var(--muted); font-size: 9.5px; }
.dpi-targets { display: flex; flex-direction: column; gap: 4px; max-height: 360px; overflow-y: auto; }
.dpi-target {
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: 6px 7px;
  border-radius: 8px;
  border: 1px solid var(--line-soft);
  background: rgba(0, 0, 0, .12);
}
.dpi-target.warn { border-color: rgba(255, 198, 92, .2); background: rgba(255, 198, 92, .03); }
.dpi-target.bad { border-color: rgba(255, 93, 122, .22); background: rgba(255, 93, 122, .04); }
.dpi-target-head { display: flex; align-items: center; gap: 8px; min-width: 0; }
.dpi-country { flex: 0 0 auto; font-size: 12px; line-height: 1; }
.dpi-target-copy { display: flex; flex-direction: column; gap: 0; min-width: 0; flex: 1; }
.dpi-target-copy strong { font-size: 10px; font-weight: 600; }
.dpi-target-copy small { color: var(--muted-2); font-size: 9px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.dpi-target-status {
  font-size: 8px;
  font-weight: 800;
  letter-spacing: .05em;
  color: var(--muted-2);
  white-space: nowrap;
}
.dpi-target.bad .dpi-target-status { color: var(--bad); }
.dpi-target.warn .dpi-target-status { color: var(--warn); }
.dpi-checks { display: flex; flex-wrap: wrap; gap: 4px; }
.dpi-check {
  display: flex;
  align-items: baseline;
  gap: 5px;
  padding: 2px 6px;
  border-radius: 5px;
  border: 1px solid var(--line-soft);
  background: rgba(255, 255, 255, .02);
  font-size: 8.7px;
  color: var(--muted);
}
.dpi-check-label { font-weight: 700; color: var(--text); }
.dpi-check-code { font-weight: 700; }
.dpi-check small { color: var(--muted-2); font-size: 8.4px; }
.dpi-check.ok { border-color: rgba(61, 220, 145, .16); }
.dpi-check.ok .dpi-check-code { color: var(--ok); }
.dpi-check.unsup { border-color: rgba(255, 198, 92, .14); }
.dpi-check.unsup .dpi-check-code { color: var(--warn); }
.dpi-check.bad { border-color: rgba(255, 93, 122, .16); }
.dpi-check.bad .dpi-check-code { color: var(--bad); }
.dpi-check.blocked {
  border-color: rgba(255, 198, 92, .34);
  background: rgba(255, 198, 92, .08);
  box-shadow: 0 0 8px rgba(255, 198, 92, .12);
}
.dpi-check.blocked .dpi-check-code { color: var(--warn); }

/* Close-confirmation modal */
.modal-overlay {
  position: fixed;
  inset: 0;
  z-index: 200;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(4, 6, 12, .68);
}
.modal {
  width: min(420px, calc(100vw - 48px));
  padding: 18px;
  border-radius: 14px;
  border: 1px solid #333c52;
  background: linear-gradient(180deg, #1a1f2c, #12151e);
  box-shadow: 0 26px 70px rgba(0, 0, 0, .62);
  animation: toastIn .18s ease-out;
}
.modal-head h3 { font-size: 15px; font-weight: 650; }
.modal-text { margin-top: 6px; color: var(--muted); font-size: 11.5px; }
.modal-actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 16px; }
.modal-check { margin-top: 12px; }

/* Toast */
.toast {
  position: fixed;
  right: 18px;
  bottom: 18px;
  z-index: 50;
  max-width: 440px;
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 10px 12px;
  border-radius: 11px;
  border: 1px solid var(--line);
  background: #151923;
  box-shadow: 0 18px 50px rgba(0, 0, 0, .5);
  color: var(--text);
  font-size: 11px;
  cursor: pointer;
  animation: toastIn .22s ease-out;
}
.toast:hover { border-color: #3b4763; }
@keyframes toastIn { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }
.toast-mark {
  flex: 0 0 18px;
  width: 18px; height: 18px;
  display: grid; place-items: center;
  border-radius: 50%;
  font-size: 10px;
  font-weight: 800;
  background: rgba(255, 255, 255, .06);
}
.toast.ok { border-color: rgba(61, 220, 145, .3); }
.toast.ok .toast-mark { color: var(--ok); background: var(--ok-soft); }
.toast.bad { border-color: rgba(255, 93, 122, .32); }
.toast.bad .toast-mark { color: var(--bad); background: var(--bad-soft); }
.toast.info { border-color: rgba(109, 140, 255, .3); }
.toast.info .toast-mark { color: var(--accent); background: var(--accent-soft); }

@media (max-width: 760px) {
  .grid-2 { grid-template-columns: 1fr; }
  .sidebar { width: 168px; flex-basis: 168px; }
  .main { padding: 16px; }
  .field-grid { grid-template-columns: 1fr; }
}
"#;
