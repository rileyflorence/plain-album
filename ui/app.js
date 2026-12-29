"use strict";
const shapes = {
  search: "M19 10.7a8.3 8.3 0 1 1-16.6 0 8.3 8.3 0 1 1 16.6 0 M17 17l5 5",
  heart:
    "M12 21C8.8 18 2 13.7 2 8.4A5.3 5.3 0 0 1 12 5.9 5.3 5.3 0 0 1 22 8.4C22 13.7 15.2 18 12 21Z",
  down: "M6 9l6 6 6-6",
  next: "M9 6l6 6-6 6",
  prev: "M15 6l-6 6 6 6",
  import: "M12 2v13M6.6 9.5 12 15l5.4-5.5M3 14v5q0 2 2 2h14q2 0 2-2v-5",
  add: "M5 12h14M12 5v14",
  sub: "M5 12h14",
  check: "M4 12l5 5L20 6",
  close: "M5 5 19 19M5 19 19 5",
  albums:
    "M8 2h8M5 5h14M4 9h16q1.5 0 1.5 1.5v9Q21.5 21 20 21H4q-1.5 0-1.5-1.5v-9Q2.5 9 4 9Z",
  stack: "m2 16 10 5 10-5M2 12l10 5 10-5M2 8l10-5 10 5-10 5z",
  grid: "M3 3h7v7H3zM14 3h7v7h-7ZM3 14h7v7H3zM14 14h7v7h-7z",
  image:
    "M5 3.5h14q2 0 2 2v13q0 2-2 2H5q-2 0-2-2v-13q0-2 2-2ZM3 17l5-5 3.5 3.5 4.5-5L21 15M8 8a1 1 0 1 0 2 0 1 1 0 0 0-2 0",
  video: "M4 5h10q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM16 10l6-4v12l-6-4",
  pin: "M20 10c0 5.5-8 12-8 12S4 15.5 4 10a8 8 0 1 1 16 0ZM9 10a3 3 0 1 0 6 0 3 3 0 0 0-6 0Z",
  side: "M4 3h16q2 0 2 2v14q0 2-2 2H4q-2 0-2-2V5q0-2 2-2ZM9 3v18",
  monitor:
    "M4 3.5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2ZM12 18v3m-5 .5h10",
  menu: "M3 5h18M3 12h18M3 19h18",
  compare: "M2 5h7v14H2zM15 5h7v14h-7zM12 2v20",
  play: "M6 4.5v15l14-7.5z",
  disk: "M2 14l3-9q.3-1 1.5-1h11q1.2 0 1.5 1l3 9v4q0 2-2 2H4q-2 0-2-2v-4ZM2 14h20M6 17h2",
  offline: "M3 3l18 18M4 9a5 5 0 0 0 1 10h10M9 5a7 7 0 0 1 10 6 4 4 0 0 1 2 6",
  arrow: "M3 12h18M14 5l7 7-7 7",
  back: "M21 12H3M10 5l-7 7 7 7",
  controls:
    "M3 7h5m4 0h9M3 17h10m5 0h3M8 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0M13 17a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0",
};

shapes.moon = "M20.9 14.3A9.4 9.4 0 0 1 9.7 3.1 9.3 9.3 0 1 0 20.9 14.3Z";
shapes.sun =
  "M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0M12 1v2M12 21v2M1 12h2M21 12h2M4 4l2 2M18 18l2 2M20 4l-2 2M6 18l-2 2";
shapes.warn = "M12 3L1.8 21h20.4ZM12 9v5M12 17.5v.5";
shapes.full = "M3 9V3h6M15 3h6v6M21 15v6h-6M9 21H3v-6";
shapes.info = "M21.5 12a9.5 9.5 0 1 1-19 0 9.5 9.5 0 1 1 19 0ZM12 7v.5M12 11v6";
shapes.palette =
  "M12 3a9 9 0 1 0 0 18q2.4 0 1.7-2.4-.7-2.6 2-2.6H18q3 0 3-4a9 9 0 0 0-9-9ZM8 11v.1M12 7.5v.1M16 10v.1";
const $ = (id) => document.getElementById(id),
  all = (q, el = document) => Array.from(el.querySelectorAll(q)),
  esc = (s) =>
    String(s ?? "").replace(/[<>&"']/g, (c) => "&#" + c.charCodeAt(0) + ";");
function icon(name, on = false) {
  return `<svg aria-hidden="true" viewBox="0 0 24 24" fill="${on ? "currentColor" : "none"}" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.75">${name === "dots" ? [4, 12, 20].map((x) => `<circle cx="${x}" cy="12" r="1" fill="currentColor"/>`).join("") : `<path d="${shapes[name]}"/>`}</svg>`;
}
const btn = (act, label = "", ic = "", attr = "") =>
  `<button data-act="${act}" ${attr}>${ic ? icon(ic) : ""}${esc(label)}</button>`;
const cmd = (s) => window.ipc.postMessage(s);
const second = location.pathname === "/second";
const sync = (action, data) => cmd("sync:" + JSON.stringify({ action, data }));
let toastTimeout;
function toast(msg, delay = 4200) {
  $("toast").hidden = false;
  $("toast").textContent = msg;
  clearTimeout(toastTimeout);
  toastTimeout = setTimeout(() => ($("toast").hidden = true), delay);
}
function failure(e) {
  const message = e?.message || String(e);
  if ($("modal").open) {
    let err = $("modal").querySelector(".error");
    if (!err) {
      err = document.createElement("p");
      err.className = "error";
      err.style.color = "var(--accent)";
      $("modal").append(err);
    }
    err.textContent = message;
    err.scrollIntoView({ block: "nearest" });
  } else toast(message, 8000);
}
window.addEventListener("unhandledrejection", (e) => failure(e.reason));
window.addEventListener("error", (e) => {
  if (e.message) failure(e.message);
});
async function api(action, data = {}) {
  const r = await fetch("/api", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ action, ...data }),
  });
  if (!r.ok)
    throw new Error((await r.text()) || "Could not complete this action.");
  return r.json();
}
const clamp = (x, min, max) => Math.max(min, Math.min(max, x)),
  fmt = (n) => n.toLocaleString("en-US");
const countItems = (n) => fmt(n) + (n === 1 ? " item" : " items");
const units = (n) =>
  n >= 1e9 ? (n / 1e9).toFixed(2) + " GB" : (n / 1e6).toFixed(1) + " MB";
const time = (n) =>
  [
    ...(n >= 3600 ? [Math.floor(n / 3600)] : []),
    Math.floor(n / 60) % 60,
    n % 60,
  ]
    .map((n, i) => (i ? String(n).padStart(2, "0") : n))
    .join(":");
const months =
  "January February March April May June July August September October November December".split(
    " ",
  );
const monthsLower = months.map((m) => m.toLowerCase());
const prettyFmt = new Intl.DateTimeFormat("en-US", {
  weekday: "long",
  month: "long",
  day: "numeric",
});
const prettyCache = new Map();
const stamp = (d) => new Date(d + "T12:00:00");
const pretty = (d) => {
  let out = prettyCache.get(d);
  if (out === undefined) {
    out = prettyFmt.format(stamp(d));
    prettyCache.set(d, out);
  }
  return out;
};
const url = (it, size = "thumb") =>
  "/" +
  size +
  "/" +
  it.id +
  "?v=" +
  it.stamp +
  (it.edit ? "-" + it.edit.tag : "");
const editing = () => !$("editor").hidden;
const statuses = {
  missing: "File missing",
  offline: "Folder offline",
  unreadable: "Unreadable",
  changed: "File changed",
  checking: "Checking",
};
const status = (it, cls = "badge status") =>
  it.status
    ? `<span class="${cls}" title="${statuses[it.status]}">${icon(it.status === "offline" ? "offline" : "warn")}${statuses[it.status]}</span>`
    : "";
let items = [],
  byId = new Map(),
  albums = [],
  roots = [],
  settings = {},
  systemTheme = null,
  home = "",
  list = [],
  rows = [],
  positions = new Map(),
  monthRows = [],
  selected = new Set(),
  focus = 0,
  choice = 0,
  albumId = 0,
  page = "all",
  prior = [],
  current = null,
  monitor = false,
  loaded = false;
let order = false,
  filterYear = "",
  rev = 0,
  loading = false,
  busy = false,
  waiting = false,
  lastJob = "",
  lastId = 0,
  jobType = "",
  frames = [],
  cursorTimer,
  memoryItem = null,
  spaceHeight = 0,
  viewHeight = 0,
  lastStep = 1;
const activeAlbum = () => albums.find((a) => a.id === choice);
const openedAlbum = () => albums.find((a) => a.id === albumId);
const sc = $("scroller"),
  space = $("space"),
  modal = $("modal"),
  viewer = $("viewer");
const navItems = [
  ["all", "image", "All photos"],
  ["favorites", "heart", "Favorites"],
  ["videos", "video", "Videos"],
  ["places", "pin", "Places"],
];
function setting(name, val) {
  settings[name] = String(val);
  return api("setting", { name, value: String(val) });
}
function applyTheme() {
  const root = document.documentElement;
  const mode = settings.theme || (systemTheme ? "system" : "light");
  const useSystem = !!systemTheme && mode === "system";
  const dark = useSystem ? systemTheme.dark : mode === "dark";
  const vars = {
    bg: systemTheme?.bg,
    panel: systemTheme?.panel,
    fg: systemTheme?.fg,
    mid: systemTheme?.mid,
    muted: systemTheme?.muted,
    soft: systemTheme?.soft,
    rule: systemTheme?.rule,
    accent: systemTheme?.accent,
    "accent-fg": systemTheme?.accent_fg,
    tint: systemTheme?.tint,
    rail: systemTheme?.rail,
  };
  for (const [k, v] of Object.entries(vars)) {
    if (useSystem && v) root.style.setProperty("--" + k, v);
    else root.style.removeProperty("--" + k);
  }
  root.classList.toggle("dark", dark);
  const modeBtn = $("mode");
  if (useSystem) {
    modeBtn.innerHTML = icon("palette");
    modeBtn.title = "Theme: Omarchy (switch to Light)";
  } else if (dark) {
    modeBtn.innerHTML = icon("sun");
    modeBtn.title = systemTheme
      ? "Theme: Dark (switch to Omarchy)"
      : "Switch to light theme";
  } else {
    modeBtn.innerHTML = icon("moon");
    modeBtn.title = "Theme: Light (switch to Dark)";
  }
}
window.applySystemTheme = (next) => {
  systemTheme = next || null;
  applyTheme();
};
function applySettings() {
  applyTheme();
  $("size").value = Number(settings.size) || 244;
  document.body.classList.toggle("fold", settings.sidebar === "hidden");
}
function showDialog(title, body, wide = false) {
  modal.classList.toggle("wide", wide);
  modal.innerHTML =
    `<div class="dialogtitle"><h2>${esc(title)}</h2>${btn("dismiss", "", "close", 'title="Close"')}</div>` +
    body;
  if (!modal.open) modal.showModal();
  modal.scrollTop = 0;
}
const closeDialog = () => modal.close();
modal.addEventListener("click", (e) => {
  if (e.target === modal) {
    const r = modal.getBoundingClientRect();
    if (
      e.clientX < r.left ||
      e.clientY < r.top ||
      e.clientX > r.right ||
      e.clientY > r.bottom
    )
      closeDialog();
  }
});
function empty(title, note, act = "", text = "") {
  return `<div class="empty">${icon("image")}<h2>${esc(title)}</h2><p>${esc(note)}</p>${act ? btn(act, text, "", 'class="tint"') : ""}</div>`;
}
function drawSidebar() {
  $("nav").innerHTML = navItems
    .map(([key, ic, l]) =>
      btn(
        "nav",
        l,
        ic,
        `data-page="${key}" class="${page === key ? "active" : ""}"`,
      ),
    )
    .join("");
  $("albums").innerHTML =
    albums
      .map((a) => {
        const cover = byId.get(a.ids[0]);
        return `<button data-act="album" data-id="${a.id}" class="${choice === a.id || albumId === a.id ? "active" : ""}" title="${esc(a.name)} · ${a.ids.length}">${cover ? `<div class="cover"><img alt="" src="${url(cover)}" loading="lazy">${cover.status ? `<em title="${statuses[cover.status]}" aria-label="${statuses[cover.status]}">${icon("warn")}</em>` : ""}</div>` : `<div class="cover">${icon("albums")}</div>`}<span>${esc(a.name)}</span></button>`;
      })
      .join("") ||
    btn("create", "Create an album", "add", 'class="empty-album"');
  const a = memoryItem;
  $("memory").hidden = !a || settings.memories === "off";
  if (!$("memory").hidden)
    $("memory").innerHTML =
      `<img src="${url(a)}" alt=""><span><b>On this day</b><br><small>${new Date().getFullYear() - Number(a.day.slice(0, 4))} years ago</small></span>${icon("next")}`;
}
const today = new Date(),
  anniversary =
    "-" +
    String(today.getMonth() + 1).padStart(2, "0") +
    "-" +
    String(today.getDate()).padStart(2, "0");
function onThisDay(it) {
  return (
    it.day.endsWith(anniversary) && +it.day.slice(0, 4) < today.getFullYear()
  );
}
function warning() {
  const off = roots.filter((r) => !r.online),
    bad = items.filter(
      (i) => i.status && (i.status !== "offline" || !off.length),
    );
  const w = $("warning");
  w.hidden = !(off.length || bad.length);
  w.innerHTML =
    icon("warn") +
    [
      off.length ? "Photo folder offline · Saved previews only" : "",
      bad.length ? fmt(bad.length) + " originals need attention" : "",
    ]
      .filter(Boolean)
      .join(" · ") +
    icon("next");
}
let loadAgain = false;
async function load(initial = false) {
  if (loading) {
    loadAgain = true;
    return;
  }
  loading = true;
  try {
    const data = await api("library");
    const anchor = visibleItem();
    items = data.items.map(
      ([
        id,
        name,
        video,
        date,
        w,
        h,
        duration,
        fav,
        root,
        status,
        stamp,
        lat,
        lon,
      ]) => ({
        id,
        name,
        video,
        date,
        w,
        h,
        duration,
        fav,
        root,
        status,
        stamp,
        lat,
        lon,
        day: date.slice(0, 10),
        edit: data.edits[id],
        aspect: data.edits[id]?.aspect || (w && h ? w / h : 1.5),
      }),
    );
    byId = new Map(items.map((i) => [i.id, i]));
    memoryItem = items.find(onThisDay) || null;
    albums = data.albums.map((a) => ({ ...a, set: new Set(a.ids) }));
    roots = data.roots;
    settings = data.settings;
    systemTheme = data.systemTheme ?? null;
    home = data.home;
    if (!loaded) applySettings();
    else applyTheme();
    loaded = true;
    if (!activeAlbum()) choice = 0;
    if (current) {
      current = byId.get(current.id) || current;
      frames = frames.map((frame) => byId.get(frame.id) || frame);
      refreshViewerButtons();
      frames.forEach(showAvailability);
    }
    if (monitor && byId.has(focus)) sync("photo", byId.get(focus));
    if (!openedAlbum() && page === "album") {
      page = "all";
      albumId = 0;
    }
    drawSidebar();
    warning();
    clearStackJob();
    filter(initial ? 0 : anchor);
    if (stackMode()) findStacks();
  } finally {
    loading = false;
    if (loadAgain) {
      loadAgain = false;
      load();
    }
  }
}
function navigate(next, id = 0) {
  saveCursor();
  choice = 0;
  selected.clear();
  focus = 0;
  albumId = id;
  page = next;
  filterYear = "";
  order = false;
  $("searchBar").hidden = true;
  $("search").value = "";
  drawSidebar();
  filter();
  document.body.classList.remove("smallopen");
}
// Stacking is a reversible view. The full catalog, album IDs, and copy/export
// selections always refer to individual originals.
const foundStacks = new Map(),
  viewStacks = new Map(),
  unfolded = new Set();
let stackEpoch = 0,
  stackProgress = null,
  stackDirty = false,
  stackTimer,
  lastScroll = 0;
const stackMode = () => settings.stacks === "on";
const canStack = () => page === "all" && !$("search").value.trim();
const stackTitle = () =>
  stackMode() ? "Show every photo" : "Stack similar photos";

function stackButton() {
  const button = $("stackToggle");
  button.hidden = !canStack();
  button.classList.toggle("active", stackMode());
  button.setAttribute("aria-pressed", String(stackMode()));
  button.classList.toggle("working", !!stackProgress);
  let note = "";
  if (stackProgress) {
    const { done, total } = stackProgress;
    const percent = Math.round((100 * done) / Math.max(1, total));
    button.style.setProperty("--scanned", Math.max(4, percent * 0.76) + "%");
    note = " · Checking for similar photos " + percent + "%";
  }
  const label = choice && stackMode() ? "Hide similarity badges" : stackTitle();
  button.title = label + " (S)" + note;
  button.setAttribute("aria-label", label);
}
function projectStacks(anchor) {
  viewStacks.clear();
  stackButton();
  if (!canStack() || !stackMode()) return anchor;
  for (const group of foundStacks.values()) {
    if (group.some((id) => !byId.has(id) || byId.get(id).status)) continue;
    if (filterYear && !byId.get(group[0]).day.startsWith(filterYear)) continue;
    const ids = order ? group.slice().reverse() : group;
    const cover = ids[0],
      key = group[0];
    // Never hide a selected frame or skip a picture while choosing for a book.
    const open =
      !!choice ||
      unfolded.has(key) ||
      ids.some((id) => id !== cover && selected.has(id));
    const entry = { ids, key, cover, open };
    for (const id of ids) viewStacks.set(id, entry);
    if (!open && ids.includes(anchor)) anchor = cover;
    if (!open && ids.includes(focus) && focus !== cover) {
      focus = cover;
      if (monitor) sync("photo", byId.get(cover));
    }
  }
  list = list.filter((it) => {
    const g = viewStacks.get(it.id);
    return !g || g.open || g.cover === it.id;
  });
  return anchor;
}
function stackBadge(it, narrow) {
  const g = viewStacks.get(it.id);
  if (!g || it.status) return "";
  const n = g.ids.length;
  const label = choice
    ? "Compare similar photos"
    : g.open
      ? "Collapse stack"
      : "Show all " + n + " photos";
  const text = g.open ? g.ids.indexOf(it.id) + 1 + "/" + n : String(n);
  return btn(
    "unfoldStack",
    text,
    choice ? "compare" : "stack",
    `class="badge stack-count${g.open ? " open" : ""}${narrow ? " narrow" : ""}" aria-expanded="${g.open}" aria-label="${label}" title="${label}"`,
  );
}
function toggleOneStack(it) {
  const g = viewStacks.get(it.id);
  if (!g) return;
  if (choice) return compareStack(it);
  if (g.open && g.ids.some((id) => id !== g.cover && selected.has(id)))
    return toast("Clear the selection in this stack before closing it.");
  if (g.open) unfolded.delete(g.key);
  else unfolded.add(g.key);
  const anchor = visibleItem();
  filter(anchor);
  setFocus(byId.get(g.cover), true);
  sc.focus({ preventScroll: true });
}
function compareStack(it) {
  const g = viewStacks.get(it.id);
  if (!g) return;
  if (!g.open) {
    unfolded.add(g.key);
    filter(visibleItem());
  }
  const i = g.ids.indexOf(it.id);
  openViewer(byId.get(g.ids[i === g.ids.length - 1 ? i - 1 : i + 1]), it);
}
function scheduleStackLayout() {
  if (!stackDirty || stackTimer) return;
  const flush = () => {
    stackTimer = 0;
    if (!stackDirty || !stackMode()) return;
    if (
      current ||
      modal.open ||
      loading ||
      dragIds.length ||
      performance.now() - lastScroll < 350
    ) {
      scheduleStackLayout();
      return;
    }
    stackDirty = false;
    if (canStack()) filter(visibleItem());
  };
  stackTimer = setTimeout(flush, 450);
}
function addStacks(groups) {
  for (const ids of groups) foundStacks.set(ids[0], ids);
  if (groups.length) stackDirty = true;
}
function clearStackJob() {
  stackEpoch++;
  stackProgress = null;
  stackDirty = false;
  clearTimeout(stackTimer);
  stackTimer = 0;
  foundStacks.clear();
}
async function findStacks(announce = false) {
  clearStackJob();
  const epoch = stackEpoch;
  stackProgress = { done: 0, total: 0 };
  stackButton();
  try {
    const plan = await api("stackPlan");
    if (epoch !== stackEpoch) return;
    addStacks(plan.groups);
    const pending = new Set(plan.pending);
    const queuedById = new Map();
    for (const run of pending) for (const id of run) queuedById.set(id, run);
    stackProgress.total = queuedById.size;
    let skipped = 0;
    if (announce && pending.size)
      toast(
        choice
          ? "Finding similar shots. Click a numbered badge to compare."
          : "Finding similar shots. Click a numbered stack to see every photo.",
        3400,
      );
    if (stackDirty) scheduleStackLayout();
    while (pending.size) {
      if (epoch !== stackEpoch) return;
      if (busy || waiting || current || document.hidden) {
        await new Promise((resolve) => setTimeout(resolve, 650));
        continue;
      }
      // Analyze visible candidates first. Stop after this short batch if switched off.
      const runs = [];
      let count = 0;
      const take = (run) => {
        if (!run || !pending.has(run) || count + run.length > 48) return;
        pending.delete(run);
        runs.push(run);
        count += run.length;
      };
      const visible = all(".tile", space).map((el) => +el.dataset.id);
      take(queuedById.get(visibleItem()));
      for (const id of visible) take(queuedById.get(id));
      for (const run of pending) {
        if (count >= 24 || count + run.length > 48) break;
        take(run);
      }
      const result = await api("stackBatch", { runs });
      if (epoch !== stackEpoch) return;
      addStacks(result.groups);
      skipped += result.skipped;
      stackProgress.done += count;
      stackButton();
      if (result.groups.some((g) => g.some((id) => visible.includes(id))))
        scheduleStackLayout();
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    if (epoch !== stackEpoch) return;
    if (stackDirty) scheduleStackLayout();
    if (announce || skipped) {
      const n = foundStacks.size;
      toast(
        (n
          ? fmt(n) +
            (n === 1 ? " stack" : " stacks") +
            (choice
              ? " · Click a number to compare."
              : " · Click the number to see each shot.")
          : "No similar shots found.") +
          (skipped ? " Skipped " + fmt(skipped) + " unavailable photos." : ""),
        4600,
      );
    }
  } catch (e) {
    if (epoch === stackEpoch) failure(e);
  } finally {
    if (epoch === stackEpoch) {
      stackProgress = null;
      stackButton();
    }
  }
}
async function toggleStacks() {
  if (!canStack() || current) return;
  closeDialog();
  const enabled = !stackMode();
  const saved = setting("stacks", enabled ? "on" : "off");
  clearStackJob();
  unfolded.clear();
  filter(visibleItem());
  if (enabled) findStacks(true);
  else toast("All photos shown");
  await saved;
}

function filter(anchor = 0) {
  const search = $("search").value.trim().toLowerCase(),
    tokens = search.split(/\s+/);
  const albumMatches = search
    ? new Set(
        albums
          .filter((a) => a.name.toLowerCase().includes(search))
          .flatMap((a) => a.ids),
      )
    : new Set();
  const album = openedAlbum();
  list = items.filter((it) => {
    if (
      (page === "favorites" && !it.fav) ||
      (page === "videos" && !it.video) ||
      (page === "places" && (it.lat === null || it.lon === null)) ||
      (page === "memory" && !onThisDay(it)) ||
      (page === "album" && !album?.set.has(it.id)) ||
      (page === "issues" && !it.status) ||
      (page === "imports" && !prior.includes(it.id))
    )
      return false;
    if (filterYear && !it.day.startsWith(filterYear)) return false;
    if (!search || albumMatches.has(it.id)) return true;
    let str = it._search;
    if (!str) {
      str =
        it.name.toLowerCase() +
        " " +
        it.day +
        " " +
        (monthsLower[+it.day.slice(5, 7) - 1] || "") +
        (it.video ? " video" : " photo") +
        (it.fav ? " favorite" : "");
      it._search = str;
    }
    return tokens.every((x) => str.includes(x));
  });
  if (order) list.reverse();
  anchor = projectStacks(anchor);
  stackDirty = false;
  if (focus && !current && !list.some((i) => i.id === focus)) focus = 0;
  const name = {
    favorites: "Favorites",
    videos: "Videos",
    places: "Photos with coordinates",
    issues: "Originals to check",
    memory: "On this day",
    album: album?.name,
    imports: "Latest import",
  }[page];
  const bar = $("context");
  bar.hidden = !name && !choice && !search && !order && !filterYear;
  bar.innerHTML =
    btn("home", "", "back", 'title="All photos"') +
    `<b>${esc(name || filterYear || "All photos")}</b><small>${countItems(list.length)}</small><div class="spacer"></div>` +
    (page === "album"
      ? btn("book", "Select for album", "add", 'class="tint"') +
        btn("exportAlbum", "Export") +
        btn("editAlbum", "", "dots", 'title="Album options"')
      : btn("reverse", order ? "Oldest first" : "Newest first", "down"));
  layout(anchor);
  actionBar();
}
function actionBar() {
  const bar = $("actions"),
    a = activeAlbum();
  bar.hidden = !choice && !selected.size;
  if (bar.hidden) {
    bar.innerHTML = "";
    return;
  }
  bar.innerHTML =
    (a
      ? icon("albums") +
        `<b>Adding to ${esc(a.name)}</b><small>${countItems(a.ids.length)}</small>`
      : `<b>${selected.size} selected</b>`) +
    '<div class="spacer"></div>' +
    btn("compare", "Compare", "compare", list.length < 2 ? "disabled" : "") +
    (a
      ? btn("finish", "Done", "", 'class="primary"')
      : btn("addAlbum", "Add to album", "albums") +
        (albumId ? btn("remove", "Remove") : btn("exportSelected", "Export")) +
        btn("deselect", "", "close", 'title="Clear selection"'));
}
function visibleItem() {
  return rows[rowIndex(sc.scrollTop + 2)]?.ids[0]?.id || 0;
}
function rowIndex(y) {
  let lo = 0,
    hi = rows.length;
  while (lo < hi) {
    const m = (lo + hi) >> 1;
    if (rows[m].y + rows[m].h < y) lo = m + 1;
    else hi = m;
  }
  return Math.min(lo, rows.length - 1);
}
let inFlight = 0,
  pumping = false,
  loadedThumbs = 0,
  railThrottle = 0;
const MAX_IN_FLIGHT = 12;
function cancelRowLoads(row) {
  for (const img of row.querySelectorAll("img")) {
    if (img._cancel) img._cancel();
  }
}
function dispatchThumbnails() {
  pumping = false;
  if (inFlight >= MAX_IN_FLIGHT) return;
  if ($("rail").classList.contains("drag")) {
    clearTimeout(railThrottle);
    railThrottle = setTimeout(dispatchThumbnails, 70);
    return;
  }
  const top = sc.scrollTop,
    bottom = top + (viewHeight || sc.clientHeight);
  const visible = [],
    nearby = [];
  for (const [i, row] of live) {
    const r = rows[i];
    if (!r || r.day) continue;
    const bucket = r.y + r.h > top && r.y < bottom ? visible : nearby;
    for (const img of row.getElementsByTagName("img")) {
      if (img.dataset.src) bucket.push(img);
    }
  }
  for (const img of visible.concat(nearby)) {
    if (inFlight >= MAX_IN_FLIGHT) break;
    inFlight++;
    let settled = false;
    const done = (e) => {
      if (settled) return;
      settled = true;
      img._cancel = null;
      inFlight = Math.max(0, inFlight - 1);
      if (e.type === "load" && img.isConnected && loadedThumbs < 10) {
        const n = ++loadedThumbs;
        if (n === 1 || n === 10)
          requestAnimationFrame(() =>
            requestAnimationFrame(() =>
              cmd(n === 1 ? "first-thumbnail" : "ten-thumbnails"),
            ),
          );
      }
      queueThumbnails();
    };
    img._cancel = () => {
      if (settled) return;
      settled = true;
      img._cancel = null;
      img.removeEventListener("load", done);
      img.removeEventListener("error", done);
      img.onerror = null;
      img.removeAttribute("src");
      inFlight = Math.max(0, inFlight - 1);
    };
    img.addEventListener("load", done, { once: true });
    img.addEventListener("error", done, { once: true });
    img.src = img.dataset.src;
    delete img.dataset.src;
  }
}
// Dispatch immediately when idle (fast first paint) and batch via rAF during scrolling.
function queueThumbnails() {
  if (pumping || inFlight >= MAX_IN_FLIGHT) return;
  if (inFlight === 0 && !$("rail").classList.contains("drag")) {
    dispatchThumbnails();
    return;
  }
  pumping = true;
  requestAnimationFrame(dispatchThumbnails);
}
let live = new Map(),
  frameReq = 0,
  calendarKey = "",
  probeTimer;
function layout(anchor = 0) {
  const side = sc.clientWidth;
  lastWidth = side;
  viewHeight = sc.clientHeight;
  const previous = positions.get(anchor)?.row;
  const offset =
    previous && anchor === visibleItem() ? sc.scrollTop - previous.y : null;
  const W =
    side -
    parseFloat(getComputedStyle($("actions")).paddingLeft) -
    parseFloat(getComputedStyle($("actions")).paddingRight);
  const gap = 9,
    target = Math.min(+$("size").value, W * 0.65),
    label = side < 1100 ? 47 : 52;
  rows = [];
  positions.clear();
  monthRows = [];
  calendarKey = "";
  for (const row of live.values()) cancelRowLoads(row);
  space.replaceChildren();
  live.clear();
  let y = 0;
  for (let a = 0; a < list.length; ) {
    const date = list[a].day,
      month = date.slice(0, 7);
    if (monthRows.at(-1)?.key !== month)
      monthRows.push({ key: month, y, id: list[a].id });
    const start = a;
    while (a < list.length && list[a].day === date) a++;
    if (y) y += 17;
    rows.push({ y, h: label, day: date, ids: [list[start]], count: a - start });
    y += label;
    let j = start;
    while (j < a) {
      let aspect = 0,
        i = j;
      for (; i < a; i++) {
        const next = aspect + list[i].aspect;
        if (i > j && next * target + (i - j) * gap >= W) {
          const prevH = (W - gap * (i - j - 1)) / aspect,
            nowH = (W - gap * (i - j)) / next;
          if (prevH - target < target - nowH && i + 1 < a) break;
          aspect = next;
          i++;
          break;
        }
        aspect = next;
      }
      const group = list.slice(j, i),
        full = (W - gap * (group.length - 1)) / aspect;
      const h = Math.max(
        1,
        Math.floor(i === a ? Math.min(target * 1.18, full) : full),
      );
      const row = { y, h, ids: group, idx: rows.length };
      for (let index = 0; index < group.length; index++)
        positions.set(group[index].id, { row, index: j + index });
      rows.push(row);
      y += h + gap;
      j = i;
    }
  }
  spaceHeight = Math.ceil(y + 20);
  space.style.height = spaceHeight + "px";
  if (!rows.length) {
    space.innerHTML = items.length
      ? empty(
          "No photos here yet",
          albumId
            ? "Add photos from your library or start choosing for this album."
            : page === "places"
              ? "Only files with embedded GPS coordinates appear here."
              : "Try a different date or return to all photos.",
          albumId ? "book" : "home",
          albumId ? "Select for album" : "All photos",
        )
      : busy
        ? empty(
            "Finding your photos",
            "You can start browsing as soon as the first dates appear.",
          )
        : empty(
            "Welcome to Plain Album",
            "Choose a folder of photos and videos to browse in place. Your files stay right where they are.",
            "addSource",
            "Add a photo folder",
          );
  }
  sc.scrollTop =
    anchor && positions.has(anchor)
      ? Math.max(0, positions.get(anchor).row.y + (offset ?? -label))
      : 0;
  draw();
  railSize();
}
function tile(it, h) {
  const el = document.createElement("div");
  const w = h * it.aspect;
  el.className = "tile";
  el.dataset.id = it.id;
  el.style.width = w + "px";
  el.style.height = h + "px";
  el.title = it.name + " · " + it.day;
  el.draggable = true;
  el.setAttribute("role", "button");
  el.setAttribute("aria-label", el.title);
  const img = new Image();
  img.alt = "";
  img.decoding = "async";
  img.draggable = false;
  img.onerror = () => {
    if (el.isConnected) {
      img.remove();
      let fallback = document.createElement("div");
      fallback.className = "fallback";
      fallback.innerHTML = icon(it.video ? "video" : "image") + esc(it.name);
      el.prepend(fallback);
      if (!it.video && !it.status) {
        it.status = "unreadable";
        paint(el, it, w);
        scheduleProbe();
      }
    }
  };
  el.append(img);
  img.dataset.src = url(it);
  paint(el, it, w, true);
  return el;
}
function paint(el, it, width = 0, fresh = false) {
  if (!el || !it) return;
  const a = activeAlbum(),
    picked = a?.set.has(it.id) || selected.has(it.id);
  el.classList.toggle("selected", !!picked);
  el.classList.toggle("focused", focus === it.id);
  if (!fresh) all(".badge,.love,.check", el).forEach((n) => n.remove());
  const w = width || parseFloat(el.style.width);
  el.insertAdjacentHTML(
    "beforeend",
    status(it) +
      stackBadge(it, w < 112) +
      (it.video
        ? `<span class="badge">${icon("play", true)}${it.duration ? time(it.duration) : "Video"}</span>`
        : "") +
      `<button class="love ${it.fav ? "active" : ""}" data-act="love" title="Toggle favorite (F)">${icon("heart", it.fav)}</button>` +
      `<button class="check" data-act="pick" title="${a ? "Toggle in active album" : "Select"}">${icon(picked ? "check" : "add")}</button>`,
  );
}
function repaint(id) {
  paint(space.querySelector('.tile[data-id="' + id + '"]'), byId.get(id));
}
function draw() {
  frameReq = 0;
  const top = sc.scrollTop,
    vh = viewHeight || sc.clientHeight,
    idx = rowIndex(top + 2),
    row = rows[idx];
  const key = row?.ids[0].day.slice(0, 7) || "empty";
  if (calendarKey !== key) {
    calendarKey = key;
    $("month").innerHTML = row
      ? esc(months[+key.slice(5) - 1]) +
        `<span>${key.slice(0, 4)}</span>` +
        icon("down")
      : "Photos";
  }
  const start = Math.max(0, rowIndex(top - 240)),
    end = rowIndex(top + vh + 480);
  for (const [i, e] of live)
    if (i < start || i > end) {
      cancelRowLoads(e);
      e.remove();
      live.delete(i);
    }
  const frag = document.createDocumentFragment();
  for (let i = start; i <= end; i++) {
    if (live.has(i)) continue;
    const r = rows[i],
      el = document.createElement("div");
    el.className = "row";
    el.style.top = r.y + "px";
    el.style.height = r.h + "px";
    if (r.day) {
      el.classList.add("day");
      el.textContent = pretty(r.day);
      if (page === "places") {
        el.insertAdjacentHTML(
          "beforeend",
          `<small>${icon("pin")}${r.count} with GPS</small>`,
        );
      }
    } else {
      for (const it of r.ids) el.append(tile(it, r.h));
    }
    frag.append(el);
    live.set(i, el);
  }
  if (frag.childNodes.length) space.append(frag);
  queueThumbnails();
  const ratio = top / Math.max(1, spaceHeight - vh);
  $("thumb").style.top = ratio * 90 + "%";
  $("rail").setAttribute("aria-valuenow", Math.round(ratio * 100));
  scheduleProbe();
}
function scheduleProbe() {
  clearTimeout(probeTimer);
  probeTimer = setTimeout(probe, 360);
}
function showAvailability(it) {
  const pane = viewer.querySelector('[data-item="' + it.id + '"]');
  if (pane) {
    pane.querySelector(".overlay")?.remove();
    pane.insertAdjacentHTML("beforeend", status(it, "overlay"));
  }
  if (monitor && it.id === focus)
    sync("availability", { id: it.id, status: it.status });
}
async function probe() {
  if (second || !loaded || document.hidden) return;
  const ids = new Set(all(".tile", space).map((el) => +el.dataset.id));
  frames.forEach((it) => ids.add(it.id));
  if (monitor && focus) ids.add(focus);
  albums.slice(0, 60).forEach((a) => {
    if (a.ids[0]) ids.add(a.ids[0]);
  });
  // A missing original must be visible even when it is behind a cover photo.
  for (const id of [...ids]) {
    const g = viewStacks.get(id);
    if (g && !g.open) for (const member of g.ids) ids.add(member);
  }
  if (!ids.size) return;
  const values = [],
    pending = [...ids];
  for (let i = 0; i < pending.length; i += 512) {
    values.push(...(await api("probe", { ids: pending.slice(i, i + 512) })));
  }
  let changed = false;
  for (const [id, s] of values) {
    const it = byId.get(id);
    if (!it || it.status === s) continue;
    it.status = s;
    changed = true;
    repaint(id);
    showAvailability(it);
    const targetTile = space.querySelector('.tile[data-id="' + id + '"]');
    if (targetTile && !s && targetTile.querySelector(".fallback")) {
      targetTile.replaceWith(tile(it, positions.get(id).row.h));
      queueThumbnails();
    }
  }
  if (changed) {
    warning();
    drawSidebar();
    if (stackMode() && canStack()) {
      if (current) {
        stackDirty = true;
        scheduleStackLayout();
      } else filter(visibleItem());
    }
  }
}
function railSize() {
  const rail = $("rail");
  viewHeight = sc.clientHeight;
  rail.style.top = sc.offsetTop + "px";
  rail.style.height = viewHeight + "px";
  rail.hidden = spaceHeight <= viewHeight;
  const years = Array.from(new Set(monthRows.map((m) => m.key.slice(0, 4))));
  $("ticks").innerHTML = years
    .filter(
      (_, i) =>
        i % Math.max(1, Math.ceil((years.length * 26) / Math.max(1, viewHeight))) === 0,
    )
    .map((y) => "<span>" + y + "</span>")
    .join("");
}
function railMove(e) {
  const r = $("rail").getBoundingClientRect(),
    ratio = clamp((e.clientY - r.top) / r.height, 0, 1),
    y = ratio * Math.max(0, spaceHeight - (viewHeight || sc.clientHeight));
  const d = rows[rowIndex(y)]?.ids[0]?.day;
  if (!d) return;
  $("hint").textContent = months[+d.slice(5, 7) - 1] + " " + d.slice(0, 4);
  $("hint").style.top = clamp(ratio * 100, 4, 96) + "%";
  if ($("rail").classList.contains("drag")) sc.scrollTop = y;
}
$("rail").onpointerdown = (e) => {
  e.currentTarget.setPointerCapture(e.pointerId);
  e.currentTarget.classList.add("drag");
  railMove(e);
};
$("rail").onpointermove = railMove;
$("rail").onlostpointercapture = () => {
  $("rail").classList.remove("drag");
  clearTimeout(railThrottle);
  queueThumbnails();
};
sc.onscroll = () => {
  lastScroll = performance.now();
  if (stackDirty) scheduleStackLayout();
  if (!frameReq) frameReq = requestAnimationFrame(draw);
  if (choice) deferCursor();
};
let resizeTimer,
  lastWidth = 0;
new ResizeObserver(() => {
  if (!loaded) return;
  clearTimeout(resizeTimer);
  if (sc.clientWidth !== lastWidth)
    resizeTimer = setTimeout(() => layout(visibleItem()), 95);
  else {
    railSize();
    if (!frameReq) frameReq = requestAnimationFrame(draw);
  }
}).observe(sc);

function calendar() {
  if (!monthRows.length) return;
  const years = new Map();
  for (const m of monthRows) {
    let k = m.key.slice(0, 4);
    if (!years.has(k)) years.set(k, []);
    years.get(k).push(m);
  }
  showDialog(
    "Jump to a date",
    Array.from(years.entries())
      .map(
        ([year, mm]) =>
          `<div class="line"><b>${year}</b><div class="chips">${mm.map((m) => btn("jump", months[+m.key.slice(5) - 1].slice(0, 3), "", 'data-key="' + m.key + '"' + (calendarKey === m.key ? ' class="active"' : ""))).join("")}</div></div>`,
      )
      .join(""),
  );
  modal.querySelector(".active")?.scrollIntoView({ block: "center" });
}
function settingsView() {
  const sources = roots
    .map(
      (r) =>
        `<div class="line">${icon(r.online ? "disk" : "offline")}<b>${r.online ? "Connected" : "Offline"}</b>${r.dest ? " · Import destination" : !r.path.toLowerCase().includes("captureone") ? btn("destination", "Import here", "", `class="tint" data-id="${r.id}"`) : " · Read only"}</div><div class="path">${esc(r.path)}</div>`,
    )
    .join("");
  showDialog(
    "Settings",
    `<h3>Photo folders</h3>${sources || "<p>Add one or more folders of photos and videos. Files are indexed in place and never modified.</p>"}
 <div class="line">${btn("addSource", "Add folder", "add", 'class="tint"')}${btn("scan", "Check originals")}</div>
 <hr><label class="line"><input type="checkbox" id="auto" ${settings.auto !== "off" ? "checked" : ""}>Open Import when a camera card is inserted while Plain Album is running</label>
 <label class="line"><input type="checkbox" id="memories" ${settings.memories !== "off" ? "checked" : ""}>Show On this day</label>
 <label class="line"><input type="checkbox" id="prepare" ${settings.prepare !== "off" ? "checked" : ""}>Prepare photo previews in the background while idle</label>
 <hr><h3>Local catalog</h3><p>${fmt(items.length)} files · ${fmt(items.filter((i) => i.video).length)} videos · ${fmt(items.filter((i) => i.fav).length)} favorites</p>
 <div class="path">${esc(home)}</div><p>A catalog snapshot backs up your albums, favorites, and edits separately from your photos.</p>
 ${btn("snapshot", "Save catalog snapshot", "disk", 'class="tint"')}
 <hr><div class="line">${btn("licenses", "Licenses & attributions", "info")}</div>`,
  );
  for (const name of ["auto", "memories", "prepare"])
    $(name).onchange = (e) => {
      setting(name, e.target.checked ? "on" : "off");
      drawSidebar();
    };
}
function showMore() {
  const stackAction = canStack()
    ? btn(
        "stackMode",
        choice && stackMode() ? "Hide similarity badges" : stackTitle(),
        "stack",
        stackMode() ? 'class="active"' : "",
      )
    : "";
  const stackInfo =
    stackAction && stackMode()
      ? `<small>${fmt(foundStacks.size)} stacks ${stackProgress ? "· Checking for similar photos…" : ""}</small>`
      : "";
  showDialog(
    "Library",
    `<div class="list">${btn("reverse", order ? "Show newest first" : "Show oldest first", "down")}${stackAction}${stackInfo}${btn("compare", "Compare two photos", "compare", list.length < 2 ? "disabled" : "")}${btn("second", monitor ? "Close second display" : "Show on second display", "monitor")}${btn("scan", "Check originals", "disk")}${btn("issues", "Files needing attention", "warn")}${btn("settings", "Settings", "controls")}</div><hr><p>Double-click to open · Arrows to browse · F to favorite · A to add to an album · S to toggle stacks · Ctrl + wheel to resize thumbnails · Escape to return</p>`,
  );
}
function find() {
  if (current) return;
  $("searchBar").hidden = false;
  $("search").focus();
  $("search").select();
}
$("search").oninput = () => {
  selected.clear();
  focus = 0;
  filter();
};
let sizeRaf = 0,
  sizeAnchor = 0;
function size(delta = 0) {
  if (!sizeRaf) sizeAnchor = visibleItem();
  $("size").value = +$("size").value + delta;
  if (!sizeRaf) {
    sizeRaf = requestAnimationFrame(() => {
      sizeRaf = 0;
      layout(sizeAnchor);
    });
  }
  clearTimeout(size.timer);
  size.timer = setTimeout(() => setting("size", $("size").value), 300);
}
$("size").oninput = () => size();
window.addEventListener(
  "wheel",
  (e) => {
    if (e.ctrlKey && !current) {
      e.preventDefault();
      size(e.deltaY > 0 ? -18 : 18);
    }
  },
  { passive: false },
);
function saveCursor() {
  clearTimeout(cursorTimer);
  if (!choice) return;
  const id =
    current?.id ||
    (focus &&
    positions.has(focus) &&
    Math.abs(positions.get(focus).row.y - sc.scrollTop) < sc.clientHeight
      ? focus
      : visibleItem());
  const a = activeAlbum();
  if (!a || !id) return;
  a.cursor = id;
  a.year = +filterYear;
  return api("cursor", { id: choice, cursor: id, year: a.year });
}
function deferCursor() {
  clearTimeout(cursorTimer);
  cursorTimer = setTimeout(saveCursor, 450);
}
function bookDialog(a) {
  const years = [...new Set(items.map((it) => it.day.slice(0, 4)))];
  if (!years.length) return toast("Add some photos first.");
  showDialog(
    "Choose for " + a.name,
    `<p>Start in January and use A to add or remove a photo. You can stop at any time.</p><div class="chips">${years.map((y) => btn("startBook", y, "", `data-year="${y}"`)).join("")}</div>` +
      (a.cursor && byId.has(a.cursor)
        ? `<div class="btns">${btn("resume", "Resume " + byId.get(a.cursor).day, "", 'class="primary"')}</div>`
        : ""),
  );
}
function beginBook(year, resume = false) {
  const a = openedAlbum();
  closeDialog();
  navigate("all");
  choice = a.id;
  filterYear = String(year);
  order = true;
  focus = resume ? a.cursor : 0;
  drawSidebar();
  filter(focus);
  if (!focus) focus = list[0]?.id || 0;
  repaint(focus);
  deferCursor();
}
function newAlbum(attach = [], rename = false) {
  const a = rename ? openedAlbum() : null;
  showDialog(
    rename ? "Album options" : "New album",
    `<form id="albumForm"><input maxlength="80" id="albumName" placeholder="Summer 2026" value="${esc(a?.name)}" required><div class="btns">${rename ? btn("forget", "Delete album", "", 'type="button"') : ""}<button class="primary" type="submit">${rename ? "Rename" : "Create album"}</button></div></form>`,
  );
  $("albumName").focus();
  $("albumName").select();
  $("albumForm").onsubmit = async (e) => {
    e.preventDefault();
    const name = $("albumName").value.trim();
    const id = await api("album", { name, id: a?.id });
    closeDialog();
    if (a) a.name = name;
    else albums.unshift({ id, name, ids: [], set: new Set() });
    if (attach.length) await membership(id, attach, true);
    drawSidebar();
    if (a) filter(visibleItem());
    else if (!attach.length) navigate("album", id);
  };
}
function chooseAlbum(ids) {
  if (!ids.length) return;
  if (!albums.length) return newAlbum(ids);
  showDialog(
    "Add to album",
    `<div class="list">${albums
      .map((a) => {
        const has = ids.every((id) => a.set.has(id));
        return btn(
          "join",
          a.name,
          has ? "check" : "albums",
          `data-id="${a.id}" ${has ? 'class="active"' : ""}`,
        );
      })
      .join("")}${btn("newWith", "Create album", "add")}</div>`,
  );
  pendingIds = ids;
}
let pendingIds = [];
async function membership(id, ids, on) {
  const a = albums.find((a) => a.id === id);
  if (!a) return;
  await api("membership", { id, ids, on });
  ids.forEach((i) => (on ? a.set.add(i) : a.set.delete(i)));
  a.ids = [...a.set];
  selected.clear();
  all(".tile", space).forEach((el) => paint(el, byId.get(+el.dataset.id)));
  drawSidebar();
  actionBar();
  if (!choice) {
    toast((on ? "Added to " : "Removed from ") + a.name, 1700);
    if (albumId === id) filter(visibleItem());
  }
  refreshViewerButtons();
}
async function favorite(it) {
  if (!it) return;
  it.fav = !it.fav;
  it._search = "";
  repaint(it.id);
  refreshViewerButtons();
  try {
    await api("favorite", { id: it.id, on: it.fav });
  } catch (err) {
    it.fav = !it.fav;
    it._search = "";
    repaint(it.id);
    throw err;
  }
  if (page === "favorites" && !current) filter(visibleItem());
}
function pick(it) {
  if (!it) return;
  if (choice) return membership(choice, [it.id], !activeAlbum().set.has(it.id));
  selected.has(it.id) ? selected.delete(it.id) : selected.add(it.id);
  repaint(it.id);
  actionBar();
}
function setFocus(it, scroll = false) {
  if (!it) return;
  const old = focus;
  focus = it.id;
  if (old !== focus) {
    repaint(old);
    repaint(focus);
  }
  const r = positions.get(focus)?.row;
  if (scroll && r) {
    if (r.y < sc.scrollTop) sc.scrollTop = Math.max(0, r.y - 54);
    else if (r.y + r.h > sc.scrollTop + sc.clientHeight)
      sc.scrollTop = r.y + r.h - sc.clientHeight + 12;
  }
  if (choice) deferCursor();
  if (monitor) sync("photo", it);
}
function changeFocus(delta) {
  if (editing()) return;
  if (delta) lastStep = Math.sign(delta);
  let i = positions.get(focus)?.index;
  if (i === undefined) i = positions.get(visibleItem())?.index || 0;
  else i = clamp(i + delta, 0, list.length - 1);
  const it = list[i];
  if (!it) return;
  if (current) {
    const fixed = frames.length > 1 ? frames[0] : null;
    if (fixed) {
      while (list[i] && (list[i].id === fixed.id || list[i].video))
        i += Math.sign(delta);
    }
    if (!list[i]) return;
    // Stepping back into a collapsed stack must visit its last frame first.
    const stack = viewStacks.get(list[i].id);
    const next =
      delta < 0 && stack && !stack.open ? byId.get(stack.ids.at(-1)) : list[i];
    openViewer(next, fixed);
  } else setFocus(it, true);
}
function details(it) {
  if (!it) return;
  return api("details", { id: it.id }).then((d) => {
    showDialog(
      it.name,
      `<p>${esc(it.date.replace("T", " "))} · ${d.custom ? "Corrected in catalog" : d.estimated ? "Estimated date" : "Capture date"}</p>
 <p>${it.w ? it.w + " × " + it.h + " · " : ""}${units(d.size)}${it.duration ? " · " + time(it.duration) : ""}</p>
 <div class="path">${esc(d.path)}</div>
 ${it.lat != null && it.lon != null ? `<p class="path">${icon("pin")} ${it.lat.toFixed(5)}, ${it.lon.toFixed(5)}</p>` : ""}
 <p>${statuses[d.state] || "Original available"}</p>
 <details><summary>Correct capture date</summary><p>Only changes the catalog.</p><input type="datetime-local" step="1" id="correction" value="${it.date}"><div class="btns">${btn("resetDate", "Reset")}${btn("setDate", "Save date", "", 'class="primary"')}</div></details>
 <div class="btns">${btn("reveal", "Show in folder")}${btn("exportOne", "Export", "", 'class="tint"')}</div>`,
    );
  });
}
let idleTimer,
  linked = true,
  zoomPanes = [];
function wake() {
  document.body.classList.remove("idle");
  clearTimeout(idleTimer);
  if (current && !second && !editing())
    idleTimer = setTimeout(() => {
      if (!modal.open && current) document.body.classList.add("idle");
    }, 2800);
}
window.addEventListener("mousemove", wake);
function refreshViewerButtons() {
  if (!current || second) return;
  frames.forEach((it) => {
    const pane = viewer.querySelector('[data-item="' + it.id + '"]');
    if (!pane) return;
    const has = activeAlbum()?.set.has(it.id);
    pane.querySelector(".viewbottom").innerHTML =
      btn(
        "viewerLove",
        "",
        "heart",
        `title="Favorite (F)" class="${it.fav ? "active" : ""}"`,
      ) +
      btn(
        "viewerAdd",
        choice
          ? has
            ? "In " + activeAlbum().name
            : "Add to " + activeAlbum().name
          : "Add to album",
        has ? "check" : "add",
        has ? 'class="active"' : "",
      ) +
      (it.video && !it.status ? btn("capture", "Save frame", "image") : "") +
      (!it.video && frames.length === 1
        ? btn(
            "editPhoto",
            "Edit",
            "controls",
            'title="Edit photo (E)"' + (it.edit ? ' class="active"' : ""),
          ) + btn("exportCurrent", "", "import", 'title="Export photo"')
        : "") +
      btn("details", "", "info", 'title="Details"');
    if (it.fav)
      pane.querySelector("[data-act=viewerLove]").innerHTML = icon(
        "heart",
        true,
      );
  });
}
const viewerCache = new Map();
const VIEWER_CACHE_MAX = 8;
let paneLoaders = [];
function cacheViewerImage(src, img) {
  viewerCache.delete(src);
  viewerCache.set(src, img);
  while (viewerCache.size > VIEWER_CACHE_MAX) {
    const oldest = viewerCache.keys().next().value;
    viewerCache.delete(oldest);
  }
}
function abortPaneLoads() {
  for (const v of viewer.querySelectorAll("video")) {
    v.pause();
    v.removeAttribute("src");
  }
  for (const loader of paneLoaders) {
    loader.onload = loader.onerror = null;
    if (!loader.complete) loader.removeAttribute("src");
  }
  paneLoaders = [];
}
function makePane(it) {
  const pane = document.createElement("div");
  pane.className = "pane";
  pane.dataset.item = it.id;
  viewer.append(pane);
  const offline = !!it.status;
  pane.innerHTML = status(it, "overlay") + '<div class="viewbottom"></div>';
  const error = (text) => {
    const div = document.createElement("div");
    div.className = "error";
    div.textContent = text;
    pane.append(div);
  };
  if (it.video) {
    if (offline) return error("Reconnect the folder or drive to play this video.");
    const v = document.createElement("video");
    v.controls = true;
    v.autoplay = true;
    v.muted = second;
    v.src = url(it, "video");
    v.poster = url(it);
    v.onerror = () => {
      v.remove();
      error(
        "Video could not play. Check the original and system codec support in Details.",
      );
    };
    pane.append(v);
    return;
  }
  const screenUrl = url(it, "screen");
  const cachedScreen = viewerCache.get(screenUrl);
  const hasScreenReady = !!(
    cachedScreen &&
    cachedScreen.complete &&
    cachedScreen.naturalWidth > 0
  );
  const img = new Image();
  img.decoding = "async";
  img.src = hasScreenReady ? screenUrl : url(it);
  img.draggable = false;
  pane.append(img);
  const z = {
    img,
    x: 0,
    y: 0,
    k: 1,
    full: false,
    draw() {
      const w = pane.clientWidth,
        h = pane.clientHeight,
        ar = it.aspect;
      const dx = Math.max(0, (Math.min(w, h * ar) * this.k - w) / 2),
        dy = Math.max(0, (Math.min(h, w / ar) * this.k - h) / 2);
      this.x = clamp(this.x, -dx, dx);
      this.y = clamp(this.y, -dy, dy);
      img.style.transform = `translate(${this.x}px,${this.y}px) scale(${this.k})`;
      img.style.cursor = this.k > 1 ? "grab" : "zoom-in";
      if (!this.full && this.k > 1 && !offline) {
        this.full = true;
        const big = new Image();
        big.decoding = "async";
        paneLoaders.push(big);
        big.onload = () => {
          const swap = () => {
            if (img.isConnected) img.src = big.src;
          };
          big.decode ? big.decode().then(swap, swap) : swap();
        };
        big.onerror = () => {
          this.full = false;
          if (img.isConnected)
            toast("Full resolution unavailable. Showing the preview.");
        };
        big.src = url(it, "full");
      }
    },
  };
  zoomPanes.push(z);
  let failed = hasScreenReady ? 1 : 0;
  const noPreview = () => {
    if (++failed === 2 && img.isConnected) {
      img.remove();
      error(
        offline
          ? "No preview saved for this photo."
          : "Unable to decode the original. Check Details.",
      );
    }
  };
  img.onerror = noPreview;
  if (!hasScreenReady) {
    const screen = new Image();
    screen.decoding = "async";
    paneLoaders.push(screen);
    screen.onload = () => {
      cacheViewerImage(screenUrl, screen);
      const swap = () => {
        if (img.isConnected && !z.full) img.src = screen.src;
      };
      screen.decode ? screen.decode().then(swap, swap) : swap();
    };
    screen.onerror = noPreview;
    screen.src = screenUrl;
  } else {
    cacheViewerImage(screenUrl, cachedScreen);
  }
  const apply = () => {
    z.draw();
    if (linked)
      zoomPanes
        .filter((p) => p !== z)
        .forEach((p) => {
          p.k = z.k;
          p.x = z.x;
          p.y = z.y;
          p.draw();
        });
  };
  img.onwheel = (e) => {
    e.preventDefault();
    const r = pane.getBoundingClientRect(),
      k = clamp(z.k * Math.exp(-e.deltaY * 0.0018), 1, 16);
    const ratio = k / z.k;
    z.x = z.x * ratio + (e.clientX - r.left - r.width / 2) * (1 - ratio);
    z.y = z.y * ratio + (e.clientY - r.top - r.height / 2) * (1 - ratio);
    z.k = k;
    apply();
  };
  img.ondblclick = () => {
    z.k = z.k > 1 ? 1 : 2.5;
    z.x = z.y = 0;
    apply();
  };
  img.onpointerdown = (e) => {
    img.setPointerCapture(e.pointerId);
    let x = e.clientX,
      y = e.clientY;
    img.onpointermove = (ev) => {
      z.x += ev.clientX - x;
      z.y += ev.clientY - y;
      x = ev.clientX;
      y = ev.clientY;
      apply();
    };
    img.onlostpointercapture = () => (img.onpointermove = null);
  };
}
function openViewer(it, other = null) {
  if (!it) return;
  abortPaneLoads();
  const stack = second ? null : viewStacks.get(it.id);
  if (stack && !stack.open) {
    unfolded.add(stack.key);
    filter(visibleItem());
  }
  if (!second) setFocus(it, !!current || it.id !== focus);
  current = it;
  frames = other ? [other, it] : [it];
  zoomPanes = [];
  viewer.replaceChildren();
  viewer.hidden = false;
  if (!second) $("windowClose").title = "Close viewer and return to grid";
  document.body.classList.add("viewing");
  frames.forEach(makePane);
  if (!second)
    viewer.insertAdjacentHTML(
      "beforeend",
      `<div class="viewtop">${btn("back", "", "back", 'title="Return to library (Esc)"')}<span>${other ? "Compare" : esc(pretty(it.day) + " · " + it.day.slice(0, 4))}</span><div class="spacer"></div>${other ? btn("linked", linked ? "Zoom together" : "Zoom separately", "search") : ""}${btn("full", "", "full", 'title="Full screen (F11)"')}</div>
 ${btn("prev", "", "prev", 'class="arrow prev" title="Previous"')}${btn("next", "", "next", 'class="arrow next" title="Next"')}`,
    );
  refreshViewerButtons();
  if (stack && !other) {
    const counter = document.createElement("small");
    counter.textContent =
      "Stack " + (stack.ids.indexOf(it.id) + 1) + " of " + stack.ids.length;
    viewer.querySelector(".viewtop .spacer").before(counter);
  }
  wake();
  scheduleProbe();
  clearTimeout(openViewer.prefetch);
  if (!second && !other)
    openViewer.prefetch = setTimeout(() => {
      const index = positions.get(it.id)?.index;
      if (index === undefined) return;
      const dir = lastStep || 1;
      for (const offset of [dir, -dir, dir * 2]) {
        const a = list[index + offset];
        if (!a || a.video || a.status) continue;
        const src = url(a, "screen");
        if (viewerCache.has(src)) continue;
        const pre = new Image();
        pre.decoding = "async";
        pre.onload = () => {
          cacheViewerImage(src, pre);
          pre.decode?.().catch(() => {});
        };
        pre.src = src;
      }
    }, 45);
}
function back() {
  if (second) return cmd("close");
  if (frames.length > 1) return openViewer(current);
  closeViewer();
}
function closeViewer() {
  if (!current) return;
  clearTimeout(openViewer.prefetch);
  abortPaneLoads();
  cmd("viewer-closed");
  viewer.hidden = true;
  viewer.replaceChildren();
  $("windowClose").title = "Close Plain Album";
  document.body.classList.remove("viewing", "idle");
  current = null;
  frames = [];
  zoomPanes = [];
  clearTimeout(idleTimer);
  if (page === "favorites" || page === "album") filter(focus);
  sc.focus({ preventScroll: true });
}
function compare() {
  const candidates = [...selected]
    .map((id) => byId.get(id))
    .filter((it) => it && !it.video);
  if (selected.size && candidates.length !== selected.size)
    return toast("Select two still photos to compare.");
  const a = candidates[0] || byId.get(focus) || byId.get(visibleItem());
  if (selected.size > 2) return toast("Choose just two photos to compare.");
  if (!a || a.video) return toast("Choose a still photo first.");
  if (!candidates[1] && viewStacks.has(a.id)) return compareStack(a);
  const idx = positions.get(a.id)?.index ?? 0;
  const b =
    candidates[1] ||
    list.slice(idx + 1).find((it) => !it.video) ||
    list
      .slice(0, idx)
      .reverse()
      .find((it) => !it.video);
  if (!b) return toast("Choose two photographs to compare.");
  openViewer(b, a);
}
window.receive = (raw) => {
  const { action, data } = JSON.parse(raw);
  if (second && action === "photo") openViewer(data);
  if (second && action === "availability" && current?.id === data.id) {
    current.status = data.status;
    showAvailability(current);
  }
  if (!second && action === "ready") {
    monitor = true;
    $("monitor").classList.add("active");
    setFocus(byId.get(focus) || byId.get(visibleItem()));
  }
  if (!second && action === "arrow") changeFocus(data);
};
window.previewClosed = (err) => {
  monitor = false;
  $("monitor").classList.remove("active");
  if (err) toast("Could not open the preview window.");
};
window.waitForCopy = () =>
  toast("Wait for the verified copy to finish before closing.");

let jobSerial = 0;
let batch = null,
  exportIds = [],
  beforeImport = new Set(),
  lastCards = null;
async function task(type, params = {}) {
  if (waiting || busy)
    return toast("Wait for the current operation to finish.");
  waiting = true;
  jobSerial++;
  try {
    const result = await api(type, params);
    if (result) {
      jobType = type;
      busy = true;
      closeDialog();
      lastJob = "";
    }
  } finally {
    waiting = false;
  }
}
async function review() {
  batch = await api("batch");
  if (!batch) return;
  const files = batch.files;
  showDialog(
    "Import photos and videos",
    `<div class="path">${esc(batch.folder)} → ${esc(batch.destination)}</div>
 <p>${fmt(files.length)} new · ${fmt(batch.skipped)} already present or repeated</p>
 ${batch.warnings.length ? `<details open><summary>${batch.warnings.length} need attention</summary><p class="path">${batch.warnings.slice(0, 15).map(esc).join("<br>")}</p></details>` : ""}
 ${
   files.length
     ? `<div class="line"><label><input type="checkbox" id="every" checked> Select all new</label><div class="spacer"></div><span id="importCount"></span></div>
 <div id="importGrid">${files.map((f, i) => `<label title="${esc(f.path)}"><img loading="lazy" src="/incoming/${i}?v=${batch.token}" alt="${f.video ? "Video" : "Photo"}"><input type="checkbox" value="${i}" checked>${esc(f.path.split(/[\\/]/).pop())}</label>`).join("")}</div>`
     : ""
 }
 <p>Files will be copied by date and verified. The source stays intact.</p>
 <div class="btns">${btn("dismiss", files.length ? "Cancel" : "Done")}${files.length ? btn("copy", "Import all", "import", 'class="primary" id="copy"') : ""}</div>`,
    true,
  );
  if (files.length) {
    const update = () => {
      const picked = all("#importGrid input:checked");
      $("copy").disabled = !picked.length;
      $("every").checked = picked.length === files.length;
      $("every").indeterminate = !!picked.length && !$("every").checked;
      $("copy").textContent = $("every").checked
        ? "Import all"
        : "Import selected";
      $("importCount").textContent =
        fmt(picked.length) +
        " selected · " +
        units(picked.reduce((n, el) => n + files[+el.value].bytes, 0));
    };
    $("every").onchange = (e) => {
      all("#importGrid input").forEach((el) => (el.checked = e.target.checked));
      update();
    };
    $("importGrid").onchange = update;
    update();
  }
}
function exportDialog(ids) {
  if (!ids.length) return toast("Choose photos first.");
  exportIds = ids;
  const edits = ids.some((id) => byId.get(id)?.edit);
  showDialog(
    "Export " + countItems(ids.length),
    `<p>Choose a parent folder. Plain Album will create a new folder for your copies.</p>
 <div class="list">${edits ? btn("editedFiles", "With edits", "controls", 'class="tint"') + "<small>Full-resolution JPEGs for edited photos. Other photos and videos are copied unchanged.</small>" : ""}
 ${btn("originals", "Original files", "image", edits ? "" : 'class="tint"')}<small>Untouched files including videos. Keeps embedded metadata.</small>
 ${btn("bookFiles", "Print-ready JPEGs", "albums")}<small>Stills with saved edits, up to 15 MB each (for photobooks & printing).</small></div><p>Newly encoded JPEGs omit camera metadata.</p>`,
  );
}
async function checkCards() {
  if (
    second ||
    settings.auto === "off" ||
    busy ||
    modal.open ||
    current ||
    waiting
  )
    return;
  const cards = await api("cards"),
    newDrive = lastCards && cards.find((s) => !lastCards.includes(s));
  lastCards = cards;
  if (newDrive) task("inspect", { drive: newDrive });
}
async function poll() {
  try {
    if (waiting || loading) return;
    const serial = jobSerial,
      result = await api("progress"),
      job = result.job;
    if (waiting || serial !== jobSerial) return;
    busy = job.busy;
    $("busy").hidden = !busy;
    if (busy)
      $("busy").textContent =
        job.label +
        (job.total ? " · " + fmt(job.done) + " of " + fmt(job.total) : "…");
    const driveChanged =
      loaded && roots.some((r, i) => r.online !== result.volumes[i]);
    if (result.rev !== rev || driveChanged) {
      rev = result.rev;
      await load(!loaded);
    }
    if (!busy && jobType && !waiting && serial === jobSerial) {
      const type = jobType;
      jobType = "";
      if (job.error)
        showDialog(
          "Needs attention",
          `<p>${esc(job.error)}</p>${btn("dismiss", "Close")}`,
        );
      else if (type === "inspect") await review();
      else if (type === "copy") {
        prior = items.filter((i) => !beforeImport.has(i.id)).map((i) => i.id);
        showDialog(
          "Import complete",
          `<p>${esc(job.label)}</p><div class="btns">${btn("dismiss", "Close")}${prior.length ? btn("imports", "View imported files", "", 'class="primary"') : ""}</div>`,
        );
      } else toast(job.label, 7500);
    } else if (!busy && job.error && job.error !== lastJob)
      toast(job.error, 9000);
    lastJob = job.error;
    if (driveChanged && !busy && !waiting && serial === jobSerial)
      await api("scan");
  } catch (e) {
    failure(e);
    rev = 0;
  } finally {
    setTimeout(poll, busy ? 450 : 1850);
  }
}
function finishChoice() {
  const anchor = visibleItem();
  saveCursor();
  choice = 0;
  order = false;
  filterYear = "";
  selected.clear();
  drawSidebar();
  filter(anchor);
}
const targeted = () => current || byId.get(focus);
async function captureFrame(button, it) {
  const video = button.closest(".pane").querySelector("video");
  if (!video || video.readyState < 2)
    return toast("Wait for the video to load, then try again.");
  video.pause();
  const canvas = document.createElement("canvas");
  canvas.width = video.videoWidth;
  canvas.height = video.videoHeight;
  const at = Math.round(video.currentTime * 1000);
  canvas.getContext("2d").drawImage(video, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise((resolve) =>
    canvas.toBlob(resolve, "image/jpeg", 0.96),
  );
  if (!blob) throw new Error("Unable to capture this frame.");
  const result = await fetch("/frame/" + it.id + "?" + at, {
    method: "POST",
    body: blob,
  });
  if (!result.ok) throw new Error(await result.text());
  const saved = await result.json();
  if (saved)
    toast(
      "Saved " + canvas.width + " × " + canvas.height + " frame to " + saved,
      7500,
    );
}
const actions = {
  stackMode: toggleStacks,
  unfoldStack: (_, it) => toggleOneStack(it),
  popStack: () => {
    closeDialog();
    compareStack(byId.get(lastId));
  },
  capture: captureFrame,
  min: () => cmd("min"),
  max: () => cmd("max"),
  close: async () => {
    if (editing()) return window.cancelEdit();
    if (current && !second) return closeViewer();
    await saveCursor();
    cmd("close");
  },
  full: () => cmd(current && !second ? "viewer-fullscreen" : "fullscreen"),
  second: () => {
    closeDialog();
    cmd("second");
  },
  fold: () => {
    if (innerWidth <= 900) document.body.classList.toggle("smallopen");
    else
      setting(
        "sidebar",
        document.body.classList.toggle("fold") ? "hidden" : "shown",
      );
  },
  settings: settingsView,
  more: showMore,
  licenses: () =>
    showDialog(
      "Licenses & attributions",
      `<h3>Plain Album</h3>
<p>MIT License · Copyright (c) 2026 Riley Florence</p>
<p>Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files to deal in the Software without restriction, subject to including the copyright and permission notice. Provided “as is”, without warranty of any kind.</p>
<hr><h3>Bundled Film LUTs</h3>
<p><b>Spectral Film LUT</b> by Jan Lohse (MIT License, Copyright (c) 2026 Jan Lohse). 12 unmodified 33³ spectral 3D LUTs sourced via OpenSourceLuts (Norton0924/OpenSourceLuts). Full license text is included in <code>ATTRIBUTION.txt</code> alongside the app and in the repository under <code>luts/ATTRIBUTION.txt</code>.</p>
<hr><h3>Trademarks</h3>
<p>Film and brand names are used for reference only. Plain Album is not affiliated with or endorsed by any film manufacturer.</p>`,
    ),
  theme: () => {
    const cur = settings.theme || (systemTheme ? "system" : "light");
    const next = systemTheme
      ? { system: "light", light: "dark", dark: "system" }[cur] || "system"
      : cur === "dark"
        ? "light"
        : "dark";
    settings.theme = next;
    applyTheme();
    setting("theme", next);
  },
  smaller: () => size(-30),
  larger: () => size(30),
  calendar,
  jump: (el) => {
    sc.scrollTop = monthRows.find((m) => m.key === el.dataset.key)?.y || 0;
    closeDialog();
  },
  nav: (el) => navigate(el.dataset.page),
  album: (el) => navigate("album", +el.dataset.id),
  home: () => (choice ? finishChoice() : navigate("all")),
  issues: () => {
    closeDialog();
    navigate("issues");
  },
  memory: () => navigate("memory"),
  imports: () => {
    closeDialog();
    navigate("imports");
  },
  find,
  clearSearch: () => {
    $("search").value = "";
    $("searchBar").hidden = true;
    filter();
  },
  reverse: () => {
    closeDialog();
    order = !order;
    filter();
  },
  dismiss: closeDialog,
  love: (el, it) => favorite(it),
  pick: (el, it) => pick(it),
  viewerLove: (el, it) => favorite(it),
  viewerAdd: (el, it) => (choice ? pick(it) : chooseAlbum([it.id])),
  create: () => newAlbum(),
  editAlbum: () => newAlbum([], true),
  forget: () =>
    showDialog(
      "Delete this album?",
      `<p>Photos, videos and other albums will stay in your library.</p><div class="btns">${btn("dismiss", "Cancel")}${btn("confirmForget", "Delete album", "", 'class="primary"')}</div>`,
    ),
  confirmForget: async () => {
    await api("removeAlbum", { id: albumId });
    closeDialog();
    albums = albums.filter((a) => a.id !== albumId);
    navigate("all");
  },
  book: () => bookDialog(openedAlbum()),
  startBook: (el) => beginBook(el.dataset.year),
  resume: () => beginBook(openedAlbum().year, true),
  finish: finishChoice,
  compare: () => {
    closeDialog();
    compare();
  },
  deselect: () => {
    selected.clear();
    all(".tile", space).forEach((el) => paint(el, byId.get(+el.dataset.id)));
    actionBar();
  },
  addAlbum: () => chooseAlbum([...selected]),
  newWith: () => newAlbum(pendingIds),
  join: (el) => {
    const id = +el.dataset.id;
    closeDialog();
    return membership(
      id,
      pendingIds,
      !pendingIds.every((i) => albums.find((a) => a.id === id).set.has(i)),
    );
  },
  remove: () => membership(albumId, [...selected], false),
  exportAlbum: () => exportDialog(openedAlbum().ids),
  exportOne: () => exportDialog([lastId]),
  exportSelected: () => exportDialog([...selected]),
  exportCurrent: (_, it) => exportDialog([it.id]),
  originals: () => task("export", { ids: exportIds, mode: "original" }),
  editedFiles: () => task("export", { ids: exportIds, mode: "edited" }),
  bookFiles: () => task("export", { ids: exportIds, mode: "book" }),
  linked: (el) => {
    linked = !linked;
    el.innerHTML =
      icon("search") + (linked ? "Zoom together" : "Zoom separately");
  },
  prev: () => changeFocus(-1),
  next: () => changeFocus(1),
  back,
  details: (_, it) => {
    lastId = it.id;
    return details(it);
  },
  reveal: () => api("reveal", { id: lastId }),
  setDate: () => correct($("correction").value),
  resetDate: () => correct(""),
  addSource: () => task("addSource"),
  scan: () => task("scan"),
  destination: async (el) => {
    await api("destination", { id: +el.dataset.id });
    await load();
    settingsView();
  },
  snapshot: async () => {
    const path = await api("snapshot");
    closeDialog();
    toast("Saved to " + path, 8000);
  },
  import: () => task("inspect"),
  copy: () => {
    beforeImport = new Set(byId.keys());
    return task("copy", {
      token: batch.token,
      indexes: all("#importGrid input:checked").map((el) => +el.value),
    });
  },
};
async function correct(value) {
  if (value && value.length === 16) value += ":00";
  await api("date", { id: lastId, value });
  closeDialog();
  await load();
  toast("Catalog date updated");
}
document.addEventListener("click", async (e) => {
  const button = e.target.closest("[data-act]"),
    tile = e.target.closest(".tile"),
    it = byId.get(
      +(tile?.dataset.id || e.target.closest(".pane")?.dataset.item),
    );
  if (button) {
    // A double-click on the viewer X must not also quit the library underneath.
    if (button.dataset.act === "close" && e.detail > 1) return;
    if (
      second &&
      ["viewerLove", "viewerAdd", "details"].includes(button.dataset.act)
    )
      return;
    await actions[button.dataset.act]?.(button, it);
    return;
  }
  if (tile && it) {
    if (e.shiftKey && focus && positions.has(focus) && !choice) {
      const indices = [
        positions.get(focus).index,
        positions.get(it.id).index,
      ].sort((a, b) => a - b);
      list.slice(indices[0], indices[1] + 1).forEach((i) => selected.add(i.id));
      all(".tile", space).forEach((el) => repaint(+el.dataset.id));
      actionBar();
    } else if (e.ctrlKey) pick(it);
    else if (selected.size && !selected.has(it.id)) actions.deselect();
    setFocus(it);
    sc.focus({ preventScroll: true });
  }
});
document.addEventListener("dblclick", (e) => {
  const tile = e.target.closest(".tile");
  if (tile && !e.target.closest("button"))
    openViewer(byId.get(+tile.dataset.id));
});
document.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  const el = e.target.closest(".tile");
  if (!el) return;
  const it = byId.get(+el.dataset.id);
  setFocus(it);
  lastId = it.id;
  pendingIds = selected.has(it.id) ? [...selected] : [it.id];
  showDialog(
    it.name,
    `<div class="list">${btn("popOpen", "Open", "image")}${!it.video ? btn("popEdit", "Edit photo", "controls") : ""}${viewStacks.has(it.id) ? btn("popStack", "Compare similar photos", "compare") : ""}${btn("popFavorite", it.fav ? "Remove favorite" : "Favorite", "heart")}${btn("popAdd", "Add to album", "albums")}${btn("popDetails", "Details and date", "info")}${btn("reveal", "Show in folder", "disk")}${btn("popExport", "Export", "import")}</div>`,
  );
});
Object.assign(actions, {
  popOpen: () => {
    closeDialog();
    openViewer(byId.get(lastId));
  },
  popDetails: () => details(byId.get(lastId)),
  popFavorite: () => {
    closeDialog();
    favorite(byId.get(lastId));
  },
  popAdd: () => chooseAlbum(pendingIds),
  popExport: () => exportDialog(pendingIds),
});
let dragIds = [];
space.ondragstart = (e) => {
  const t = e.target.closest(".tile");
  if (!t) return;
  const id = +t.dataset.id;
  dragIds = selected.has(id) ? [...selected] : [id];
  e.dataTransfer.setData("text/plain", "Photos");
  e.dataTransfer.effectAllowed = "copy";
};
space.ondragend = () => {
  dragIds = [];
  all(".drop").forEach((n) => n.classList.remove("drop"));
};
$("albums").ondragover = (e) => {
  const target = e.target.closest("[data-id]");
  if (target && dragIds.length) {
    e.preventDefault();
    target.classList.add("drop");
  }
};
$("albums").ondragleave = (e) =>
  e.target.closest("[data-id]")?.classList.remove("drop");
$("albums").ondrop = (e) => {
  const target = e.target.closest("[data-id]");
  e.preventDefault();
  if (target && dragIds.length) membership(+target.dataset.id, dragIds, true);
};
let hover;
space.onmouseover = (e) => {
  const el = e.target.closest(".tile");
  if (!el || el.contains(e.relatedTarget)) return;
  const it = byId.get(+el.dataset.id);
  if (!it?.video || it.status) return;
  clearTimeout(hover);
  hover = setTimeout(() => {
    if (!el.isConnected || !el.matches(":hover") || current) return;
    const v = document.createElement("video");
    v.muted = true;
    v.loop = true;
    v.autoplay = true;
    v.src = url(it, "video");
    v.onerror = () => v.remove();
    el.append(v);
  }, 430);
};
space.onmouseout = (e) => {
  const el = e.target.closest(".tile");
  if (el && !el.contains(e.relatedTarget)) {
    clearTimeout(hover);
    const v = el.querySelector("video");
    if (v) {
      v.pause();
      v.removeAttribute("src");
      v.remove();
    }
  }
};
window.onkeydown = (e) => {
  if (modal.open) return;
  if (editing()) return window.editKey(e);
  const k = e.key.toLowerCase(),
    delta = k === "arrowleft" ? -1 : k === "arrowright" ? 1 : 0;
  wake();
  if (k === "escape") {
    if (current) back();
    else if (!$("searchBar").hidden) actions.clearSearch();
    else if (selected.size) actions.deselect();
    else if (choice) finishChoice();
    else if (page !== "all") navigate("all");
    return;
  }
  if (k === "f11") {
    e.preventDefault();
    actions.full();
    return;
  }
  if (second) {
    if (delta) sync("arrow", delta);
    return;
  }
  if (e.ctrlKey && k === "f") {
    e.preventDefault();
    find();
    return;
  }
  if (e.target.matches("input,select,textarea") && k !== "escape") return;
  if (
    k === "s" &&
    !e.ctrlKey &&
    !e.altKey &&
    !e.repeat &&
    !current &&
    canStack()
  ) {
    e.preventDefault();
    toggleStacks();
    return;
  }
  if (k === "enter" && e.target.matches("button:focus-visible")) return;
  if (delta) {
    e.preventDefault();
    changeFocus(delta);
  }
  if (!current && (k === "arrowup" || k === "arrowdown")) {
    const p = positions.get(focus) || positions.get(visibleItem());
    if (!p) return;
    let i = p.row.idx + (k === "arrowup" ? -1 : 1);
    if (rows[i]?.day) i += k === "arrowup" ? -1 : 1;
    const r = rows[i];
    if (r) {
      e.preventDefault();
      setFocus(
        r.ids[Math.min(p.row.ids.indexOf(list[p.index]), r.ids.length - 1)],
        true,
      );
    }
  }
  const it = targeted();
  if (!it) return;
  if (k === "e" && !e.ctrlKey && !e.altKey && !e.repeat && frames.length < 2) {
    e.preventDefault();
    actions.editPhoto(null, it);
    return;
  }
  if (k === "enter" && !current) openViewer(it);
  if (k === "f" && !e.ctrlKey) favorite(it);
  if (k === "a" && !e.ctrlKey) {
    e.preventDefault();
    if (!e.repeat) choice ? pick(it) : chooseAlbum([it.id]);
  }
  if (k === "i" && !e.ctrlKey) {
    lastId = it.id;
    details(it);
  }
  if (k === " " && !current) {
    e.preventDefault();
    pick(it);
  }
};
function init() {
  all("[data-icon]").forEach((el) =>
    el.insertAdjacentHTML("afterbegin", icon(el.dataset.icon)),
  );
  for (const dir of ["n", "w", "e", "s", "ne", "nw", "se", "sw"]) {
    const b = document.createElement("div");
    const corner = dir.length > 1;
    Object.assign(b.style, {
      width: dir === "n" || dir === "s" ? "100%" : corner ? "7px" : "4px",
      height: dir === "e" || dir === "w" ? "100%" : corner ? "7px" : "4px",
      cursor: dir + "-resize",
      [dir.includes("e") ? "right" : "left"]: 0,
      [dir.includes("s") ? "bottom" : "top"]: 0,
    });
    b.onmousedown = (e) => {
      if (e.button === 0) cmd("resize:" + dir);
    };
    $("borders").append(b);
  }
  if (!/Windows/i.test(navigator.userAgent)) {
    const isDragZone = (target) => {
      if (
        modal.open ||
        target.closest(
          "button, input, select, a, #tools, .editbar-actions, .win",
        )
      )
        return false;
      if (editing()) return !!target.closest(".editbar-drag");
      if (!current) return !!target.closest("header, .brand");
      return false;
    };
    document.addEventListener("mousedown", (e) => {
      if (e.button === 0 && e.detail === 1 && isDragZone(e.target)) cmd("drag");
    });
    document.addEventListener("dblclick", (e) => {
      if (e.button === 0 && isDragZone(e.target)) cmd("max");
    });
  }
  if (second) {
    $("shell").hidden = true;
    $("windowClose").title = "Close preview window";
    document.body.classList.add("viewing");
    sync("ready");
    return;
  }
  space.innerHTML = empty("Opening library", "Loading your photos…");
  // Load the pre-warmed catalog immediately on boot without waiting for a progress round-trip.
  rev = 1;
  load(true).then(() => poll(), () => { rev = 0; poll(); });
  checkCards();
  setInterval(checkCards, 3200);
  setInterval(probe, 9000);
}
init();
