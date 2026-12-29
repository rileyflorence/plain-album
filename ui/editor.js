"use strict";
// Work on a draft until Save. The native session holds one decoded source.
// Only the latest requested frame is queued while a slider is moving.
(() => {
  if (second) return;
  Object.assign(shapes, {
    crop: "M6 2v14q0 2 2 2h14M2 6h14q2 0 2 2v14",
    rotate: "M20 12a8 8 0 1 1-3-6.2L20 9M20 3v6h-6",
    flip: "M12 3v18M3 19l6-13v13ZM21 19 15 6v13Z",
    magic:
      "M10 4q0 7 7 9-7 1-7 8-1-7-8-8 7-2 8-9ZM18 2v6M15 5h6M19 16v5M16.5 18.5h5",
    mono: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 3v18M15 4v16M18 6v12",
    undo: "M8 4 3 9l5 5M3 9h11a6 6 0 0 1 0 12h-3",
    redo: "M16 4l5 5-5 5M21 9H10a6 6 0 0 0 0 12h3",
    palette:
      "M12 3a9 9 0 1 0 0 18q2.4 0 1.7-2.4-.7-2.6 2-2.6H18q3 0 3-4a9 9 0 0 0-9-9ZM8 11v.1M12 7.5v.1M16 10v.1",
    pencil: "M4 20l1-4.5L16.5 4 20 7.5 8.5 19ZM14 6.5 17.5 10",
    trash: "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5",
  });
  const panel = $("editor");
  let session = null;
  const light = [
    ["exposure", "Exposure", 200],
    ["contrast", "Contrast"],
    ["highlights", "Highlights"],
    ["shadows", "Shadows"],
  ];
  const color = [
    ["warmth", "Warmth"],
    ["tint", "Tint"],
    ["saturation", "Saturation"],
    ["vibrance", "Vibrance"],
  ];
  const finish = [
    ["warmth", "Warmth"],
    ["tint", "Tint"],
    ["fade", "Fade", 100, 0],
    ["grain", "Film grain", 100, 0],
  ];
  const tabs = [
    ["looks", "Looks"],
    ["grade", "Grade"],
    ["adjust", "Adjust"],
    ["crop", "Crop"],
  ];
  const zones = ["shadows", "midtones", "highlights"];
  const title = (s) => s[0].toUpperCase() + s.slice(1);
  // The same setting can appear on two tabs, so ids carry the tab's name.
  const slider = ([k, label, max = 100, min = -max], tab = "adjust") => `<div class="setting">
<label for="${tab}-${k}">${label}</label><button type="button" data-reset="${k}" title="Reset ${label.toLowerCase()}" aria-label="Reset ${label.toLowerCase()}"></button>
<input id="${tab}-${k}" type="range" ${k === "lum" ? "data-lum" : `data-field="${k}"`} min="${min}" max="${max}" value="0" /></div>`;
  const control = (key, label, ic = "", title = "", attr = "") =>
    `<button type="button" data-edit="${key}" ${attr} ${title ? 'title="' + title + '"' : ""}>${ic ? icon(ic) : ""}${label}</button>`;
  function markup(it) {
    return `<div class="editbar">
    <div class="editbar-drag"><b>Edit photo</b><span class="edit-name">${esc(it.name)}</span></div>
    <div class="editbar-actions">${control("undo", "", "undo", "Undo (Ctrl + Z)")}${control("redo", "", "redo", "Redo (Ctrl + Y)")}${control("before", "Original", "compare", "Show original (Space)", 'aria-pressed="false"')}</div>
    </div>
    <div id="photoStage">
      <div id="paper" hidden>
        <canvas id="proof" aria-label="Photo preview"></canvas>
        <div id="cropBox" hidden>
          ${["nw", "ne", "sw", "se", "n", "e", "s", "w"].map((dir) => `<i data-grip="${dir}"></i>`).join("")}
        </div>
      </div>
      <span id="editHint" role="status">Opening photo…</span>
    </div>
    <div id="editSidebar">
     <div class="editTabs">${tabs.map(([k, label]) => control(k, label)).join("")}</div>
     <div id="editTools">
      <div id="looks">
       ${control("match", "Match a look from photos…", "palette", "Copy the color and mood of photos you like")}
       <div id="lookPanel" hidden>
        <b id="lookName"></b>
        <div id="lookMatch"><div class="lookSwatches" id="lookSwatches"></div><p id="lookSummary"></p></div>
        ${slider(["look_strength", "Strength", 100, 0], "looks")}
        <div id="lookTone">${slider(["match_tone", "Match tone & contrast", 100, 0], "looks")}</div>
        <div class="lookButtons">${control("savePreset", "Save as preset")}${control("clearLook", "Clear")}</div>
       </div>
       <div class="lookFilters" role="group" aria-label="Show looks">${[
         ["all", "All"],
         ["film", "Film stocks"],
         ["lut", "Film LUTs"],
         ["everyday", "Everyday"],
         ["custom", "My looks"],
       ]
         .map(
           ([k, label]) =>
             `<button type="button" data-filter="${k}">${label}</button>`,
         )
         .join("")}</div>
       <div id="lookMine" hidden><p>Save your settings as a look to reuse them on other photos, or bring in 3D LUTs. You can also drop .cube files here.</p><div class="lookMineButtons">${control("savePreset", "Save current look", "add")}${control("importLuts", "Import .cube LUT…", "import", "Add .cube or .lut16 files to My looks")}</div></div>
       <div id="lookGrid"></div>
      </div>
      <div id="grading" hidden>
       <h3>Color balance</h3>
       <div class="editTabs zoneTabs" role="group" aria-label="Tonal range">${zones.map((z) => `<button type="button" data-zone="${z}"><i></i>${title(z)}</button>`).join("")}</div>
       <canvas id="gradeWheel" width="${WHEEL * 2}" height="${WHEEL * 2}" tabindex="0" role="slider" aria-valuemin="0" aria-valuemax="100" title="Drag to tint. Double-click to reset."></canvas>
       <div class="wheelInfo"><span id="wheelInfo"></span>${control("resetZone", "Reset zone")}</div>
       ${slider(["lum", "Luminance"], "grade")}
       <h3>Film finish</h3>${finish.map((f) => slider(f, "grade")).join("")}
       <div class="lookButtons">${control("savePreset", "Save as preset…")}${control("resetGrade", "Reset color grade")}</div>
      </div>
      <div id="toning" hidden>
       ${control("auto", "Auto enhance", "magic", "Suggest light and color adjustments")}
       <h3>Light</h3>${light.map((f) => slider(f)).join("")}
       <h3>Color</h3>${color.map((f) => slider(f)).join("")}
       ${control("mono", "Black & white", "mono")}
       <h3>Detail</h3>${slider(["sharpness", "Sharpen", 100, 0])}
      </div>
      <div id="framing" hidden>
       <div class="geometry">${control("rotate", "Rotate", "rotate", "Rotate 90° clockwise")}${control("flip", "Flip", "flip", "Flip horizontally")}</div>
       ${slider(["angle", "Straighten", 150])}
       <h3><label for="cropRatio">Aspect ratio</label></h3>
       <select id="cropRatio">
         <option value="0">Free</option><option value="source">Original</option>
         <option value="1">Square</option>
         ${[
           [3, 2],
           [4, 3],
           [5, 4],
           [16, 9],
           [2, 3],
           [3, 4],
           [4, 5],
           [9, 16],
         ]
           .map(([a, b]) => `<option value="${a / b}">${a} × ${b}</option>`)
           .join("")}
       </select>
       <p>Drag the corners to crop. Drag inside the frame to move it.</p>
       ${control("uncrop", "Reset crop")}
      </div>
     </div>
     <div class="editFoot">
       ${control("reset", "Revert to original")}
       <div>${control("cancel", "Cancel")}${control("save", "Save", "", "Save edits (Ctrl + S)", 'class="primary"')}</div>
     </div>
    </div>`;
  }
  const WHEEL = 172; // CSS pixels, painted at twice the size
  const action = (k) => panel.querySelector('[data-edit="' + k + '"]');
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
  const dirty = (s) => !same(s.edit, s.initial);
  let stageW = 0,
    stageH = 0;
  function fit() {
    const paper = $("paper"),
      stage = $("photoStage"),
      canvas = $("proof");
    if (!stage || paper.hidden || !canvas.width || !canvas.height) return;
    if (!stageW || !stageH) {
      stageW = stage.clientWidth;
      stageH = stage.clientHeight;
    }
    const scale = Math.min(
      (stageW - 52) / canvas.width,
      (stageH - 52) / canvas.height,
    );
    paper.style.width = canvas.width * scale + "px";
    paper.style.height = canvas.height * scale + "px";
  }
  new ResizeObserver(() => {
    const stage = $("photoStage");
    if (stage) {
      stageW = stage.clientWidth;
      stageH = stage.clientHeight;
    }
    fit();
  }).observe(panel);
  function cropOverlay() {
    const s = session;
    if (!s?.token) return;
    const box = $("cropBox");
    box.hidden = !s.crop || s.before || !s.showCrop;
    if (box.hidden) return;
    box.classList.toggle("locked", !!s.ratio);
    const [x, y, w, h] = s.edit.crop;
    Object.assign(box.style, {
      left: x * 100 + "%",
      top: y * 100 + "%",
      width: w * 100 + "%",
      height: h * 100 + "%",
    });
  }
  function paintCanvas(s, w, h, drawFn, job) {
    const canvas = $("proof");
    if (!s.ctx) s.ctx = canvas.getContext("2d", { alpha: false });
    const resized = canvas.width !== w || canvas.height !== h;
    if (resized) {
      canvas.width = w;
      canvas.height = h;
    }
    drawFn(s.ctx);
    const paper = $("paper");
    const wasHidden = paper.hidden;
    paper.hidden = false;
    $("editHint").hidden = !s.before;
    $("editHint").textContent = s.before ? "Original" : "";
    s.showCrop = job.crop;
    if (resized || wasHidden) fit();
    cropOverlay();
  }
  async function render(s) {
    if (s.rendering) return;
    s.rendering = true;
    try {
      while (session === s && s.pending) {
        const job = s.pending;
        s.pending = null;
        // Instant 0ms original/edited toggle when cached full-quality bitmap matches.
        if (!job.quick && job.before && s.beforeBitmap) {
          paintCanvas(
            s,
            s.beforeBitmap.width,
            s.beforeBitmap.height,
            (ctx) => ctx.drawImage(s.beforeBitmap, 0, 0),
            job,
          );
          continue;
        }
        const jobKey = !job.quick && !job.before ? JSON.stringify(job.edit) : "";
        if (jobKey && s.editedBitmap && s.editedKey === jobKey) {
          paintCanvas(
            s,
            s.editedBitmap.width,
            s.editedBitmap.height,
            (ctx) => ctx.drawImage(s.editedBitmap, 0, 0),
            job,
          );
          continue;
        }
        const endpoint =
          "/adjust/" + s.token + (job.quick ? "?raw=1" : "");
        const res = await fetch(endpoint, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ edit: job.edit, quick: job.quick }),
        });
        if (!res.ok) throw new Error(await res.text());
        if (job.quick) {
          const w = +res.headers.get("X-Width"),
            h = +res.headers.get("X-Height");
          const buf = await res.arrayBuffer();
          if (
            session !== s ||
            s.saving ||
            job.before !== s.before ||
            job.crop !== s.crop
          )
            continue;
          const imgData = new ImageData(new Uint8ClampedArray(buf), w, h);
          paintCanvas(s, w, h, (ctx) => ctx.putImageData(imgData, 0, 0), job);
        } else {
          const image = await createImageBitmap(await res.blob());
          let keep = false;
          try {
            if (
              session !== s ||
              s.saving ||
              job.before !== s.before ||
              job.crop !== s.crop
            )
              continue;
            paintCanvas(
              s,
              image.width,
              image.height,
              (ctx) => ctx.drawImage(image, 0, 0),
              job,
            );
            if (job.before) {
              s.beforeBitmap?.close();
              s.beforeBitmap = image;
              keep = true;
            } else if (jobKey) {
              s.editedBitmap?.close();
              s.editedBitmap = image;
              s.editedKey = jobKey;
              keep = true;
            }
          } finally {
            if (!keep) image.close();
          }
        }
      }
    } catch (e) {
      if (session === s && !s.saving) failure(e);
    } finally {
      s.rendering = false;
    }
  }
  function requestFrame(quick = false) {
    const s = session;
    if (!s?.token) return;
    const edit = { ...(s.before ? s.base : s.edit) };
    if (s.crop) edit.crop = s.base.crop;
    s.pending = { edit, quick, before: s.before, crop: s.crop };
    render(s);
  }
  // ---- Looks ----
  const geometry = ["turns", "flip", "angle", "crop"];
  const recipeOf = (edit) =>
    Object.fromEntries(
      Object.entries(edit).filter(([k]) => !geometry.includes(k)),
    );
  // Replace the active look. Grain that arrived with the old one leaves with it.
  const lookPatch = (e, patch = {}) => ({
    look: "",
    match_look: null,
    custom_lut: null,
    look_strength: 100,
    match_tone: 100,
    ...(e.look || e.match_look || e.custom_lut ? { grain: 0 } : {}),
    ...patch,
  });
  const customLook = (s) => {
    const recipe = recipeOf(s.edit);
    return s.customPresets.find((p) => same(p.recipe, recipe));
  };
  // The saved look an imported LUT came from, whatever its strength is now.
  const lutLook = (s) =>
    s.edit.custom_lut &&
    s.customPresets.find((p) => p.recipe.custom_lut === s.edit.custom_lut);
  function lookKey(s) {
    const custom = customLook(s) || lutLook(s);
    if (custom) return "custom:" + custom.id;
    if (s.edit.custom_lut) return "";
    if (s.edit.look) return "builtin:" + s.edit.look;
    return s.edit.match_look ? "" : "none";
  }
  const lookTile = (s, key, name, category, note = name, id = 0) =>
    `<div class="lookTile" data-category="${category}"><button type="button" data-look="${key}" title="${esc(note)}" aria-pressed="false"><img alt="" loading="lazy" src="/look-thumb/${s.token}/${key}"><span>${esc(name)}</span></button>${
      id
        ? `<div class="lookTools"><button type="button" data-rename="${id}" title="Rename" aria-label="Rename ${esc(name)}">${icon("pencil")}</button><button type="button" data-delete="${id}" title="Delete" aria-label="Delete ${esc(name)}">${icon("trash")}</button></div>`
        : ""
    }</div>`;
  function drawLooks(s) {
    $("lookGrid").innerHTML =
      lookTile(s, "none", "Original", "none", "No look") +
      s.builtinLooks
        .map((p) =>
          lookTile(s, "builtin:" + p.id, p.name, p.category, p.subtitle),
        )
        .join("");
    drawCustomLooks(s);
  }
  // Built-in thumbnails stay put when a saved look changes.
  function drawCustomLooks(s) {
    const grid = $("lookGrid");
    all('[data-category="custom"]', grid).forEach((el) => el.remove());
    grid.insertAdjacentHTML(
      "beforeend",
      s.customPresets
        .map((p) =>
          lookTile(s, "custom:" + p.id, p.name, "custom", p.name, p.id),
        )
        .join(""),
    );
    display();
  }
  function applyLook(key) {
    const s = session,
      [kind, id] = key.split(":");
    if (kind === "custom") {
      const preset = s.customPresets.find((p) => p.id === +id);
      if (preset) update({ ...recipeOf(s.base), ...preset.recipe });
    } else if (kind === "builtin") {
      const preset = s.builtinLooks.find((p) => p.id === id);
      update(lookPatch(s.edit, { look: id, grain: preset.default_grain }));
    } else
      update(customLook(s) ? recipeOf(s.base) : lookPatch(s.edit));
  }
  function swatches(el, look) {
    el.replaceChildren(
      ...look.swatches.map((hex, i) => {
        const dot = document.createElement("i");
        dot.style.background = hex;
        dot.title = ["Shadows", "Midtones", "Highlights", "Accent"][i];
        return dot;
      }),
    );
  }
  function displayLooks(s) {
    const e = s.edit,
      look = e.match_look,
      active = lookKey(s);
    $("lookPanel").hidden = !e.look && !look && !e.custom_lut;
    $("lookMatch").hidden = $("lookTone").hidden = !look;
    $("lookName").textContent =
      look?.label ||
      s.builtinLooks.find((p) => p.id === e.look)?.name ||
      (e.custom_lut
        ? (customLook(s) || lutLook(s))?.name || "Imported LUT"
        : "");
    if (look) {
      swatches($("lookSwatches"), look);
      $("lookSummary").textContent = look.summary;
    }
    $("lookMine").hidden = s.filter !== "custom";
    for (const b of all("[data-filter]", panel)) {
      b.classList.toggle("active", b.dataset.filter === s.filter);
      b.setAttribute("aria-pressed", String(b.dataset.filter === s.filter));
    }
    for (const tile of all(".lookTile", panel)) {
      const b = tile.firstChild,
        on = b.dataset.look === active;
      tile.hidden = !["none", "all", tile.dataset.category].includes(
        tile.dataset.category === "none" ? "none" : s.filter,
      );
      tile.classList.toggle("active", on);
      b.setAttribute("aria-pressed", String(on));
    }
  }

  // ---- Color balance ----
  const byte = (v) =>
    255 * (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);
  function oklch(l, c, degrees) {
    const h = (degrees * Math.PI) / 180,
      a = c * Math.cos(h),
      b = c * Math.sin(h);
    const x = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3,
      y = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3,
      z = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
    return [
      4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z,
      -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z,
      -0.0041960863 * x - 0.7034186147 * y + 1.707614701 * z,
    ].map((v) => byte(clamp(v, 0, 1)));
  }
  const tintColor = (w) =>
    `rgb(${oklch(0.72, 0.05 + w.sat * 0.0011, w.hue).map(Math.round)})`;
  const reach = WHEEL - 15; // Distance from the center to full saturation
  let wheelFace;
  function paintWheelFace() {
    const face = document.createElement("canvas"),
      size = (face.width = face.height = WHEEL * 2),
      ctx = face.getContext("2d"),
      img = ctx.createImageData(size, size);
    for (let y = 0, i = 0; y < size; y++)
      for (let x = 0; x < size; x++, i += 4) {
        const dx = x + 0.5 - WHEEL,
          dy = WHEEL - y - 0.5,
          d = Math.hypot(dx, dy);
        if (d > WHEEL) continue;
        const hue = (Math.atan2(dy, dx) * 180) / Math.PI;
        img.data.set(oklch(0.76, Math.min(1, d / reach) * 0.14, hue), i);
        img.data[i + 3] = 255 * Math.min(1, WHEEL - d);
      }
    ctx.putImageData(img, 0, 0);
    return face;
  }
  const zoneKey = (s) => "grade_" + s.zone;
  function displayGrade(s) {
    for (const b of all("[data-zone]", panel)) {
      const w = s.edit["grade_" + b.dataset.zone],
        on = b.dataset.zone === s.zone,
        dot = b.firstChild;
      b.classList.toggle("active", on);
      b.setAttribute("aria-pressed", String(on));
      dot.hidden = !w.sat && !w.lum;
      dot.style.background = w.sat ? tintColor(w) : "var(--soft)";
    }
    const w = s.edit[zoneKey(s)],
      canvas = $("gradeWheel"),
      ctx = canvas.getContext("2d");
    const readout = w.sat ? `Hue ${w.hue}° · Sat ${w.sat}` : "No tint";
    $("wheelInfo").textContent = readout;
    canvas.setAttribute("aria-label", title(s.zone) + " color");
    canvas.setAttribute("aria-valuenow", w.sat);
    canvas.setAttribute("aria-valuetext", readout);
    action("resetZone").disabled = !w.sat && !w.lum;
    const lum = $("grade-lum");
    lum.value = w.lum;
    lum.previousElementSibling.textContent = (w.lum > 0 ? "+" : "") + w.lum;
    lum.previousElementSibling.disabled = !w.lum;
    wheelFace ||= paintWheelFace();
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(wheelFace, 0, 0);
    ctx.strokeStyle = "#0003";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(WHEEL, 24);
    ctx.lineTo(WHEEL, WHEEL * 2 - 24);
    ctx.moveTo(24, WHEEL);
    ctx.lineTo(WHEEL * 2 - 24, WHEEL);
    ctx.stroke();
    const h = (w.hue * Math.PI) / 180,
      d = (w.sat / 100) * reach;
    ctx.beginPath();
    ctx.arc(WHEEL + Math.cos(h) * d, WHEEL - Math.sin(h) * d, 13, 0, 7);
    ctx.fillStyle = w.sat ? tintColor(w) : "#b5b1ab";
    ctx.shadowColor = "#0007";
    ctx.shadowBlur = 9;
    ctx.fill();
    ctx.shadowBlur = 0;
    ctx.strokeStyle = "#fff";
    ctx.lineWidth = 5;
    ctx.stroke();
  }
  function setWheel(patch, quick = false) {
    const s = session,
      wheel = { ...s.edit[zoneKey(s)], ...patch };
    if (!wheel.sat) wheel.hue = 0;
    update({ [zoneKey(s)]: wheel }, quick);
  }
  function dragWheel(ev) {
    const s = session;
    if (!s?.token || ev.button !== 0 || s.saving) return;
    ev.preventDefault();
    const canvas = $("gradeWheel"),
      box = canvas.getBoundingClientRect();
    canvas.focus({ preventScroll: true });
    canvas.setPointerCapture(ev.pointerId);
    const move = (e) => {
      if (s !== session) return;
      const dx = e.clientX - box.left - box.width / 2,
        dy = box.top + box.height / 2 - e.clientY;
      const sat = Math.round(
        Math.min(1, Math.hypot(dx, dy) / (reach / 2)) * 100,
      );
      const hue = Math.round((Math.atan2(dy, dx) * 180) / Math.PI + 360) % 360;
      // The middle is easy to hit, so an accidental tint is easy to undo.
      setWheel(sat < 3 ? { hue: 0, sat: 0 } : { hue, sat }, true);
    };
    canvas.onpointermove = move;
    canvas.onlostpointercapture = () => {
      canvas.onpointermove = null;
      if (s === session) commit();
    };
    move(ev);
  }
  const wheelKeys = {
    ArrowLeft: ["hue", 3],
    ArrowRight: ["hue", -3],
    ArrowUp: ["sat", 2],
    ArrowDown: ["sat", -2],
  };
  function wheelKey(ev) {
    const step = wheelKeys[ev.key],
      s = session;
    if (!step || !s?.token || s.saving) return;
    ev.preventDefault();
    const w = s.edit[zoneKey(s)];
    setWheel(
      step[0] === "hue"
        ? { hue: (w.hue + step[1] + 360) % 360 }
        : { sat: clamp(w.sat + step[1], 0, 100) },
      true,
    );
  }

  // ---- Saved looks ----
  function presetForm(heading, name, submit, save) {
    showDialog(
      heading,
      `<form id="presetForm"><input id="presetName" maxlength="60" aria-label="Preset name" placeholder="Summer at the lake" value="${esc(name)}" required>
   <div class="btns">${btn("dismiss", "Cancel", "", "type=button")}<button class="primary" type="submit">${submit}</button></div></form>`,
    );
    $("presetName").focus();
    $("presetName").select();
    $("presetForm").onsubmit = async (e) => {
      e.preventDefault();
      const button = e.target.querySelector(".primary");
      button.disabled = true;
      try {
        await save($("presetName").value.trim());
        closeDialog();
      } finally {
        button.disabled = false;
      }
    };
  }
  function savePreset(name = "") {
    const s = session,
      recipe = recipeOf(s.edit);
    if (same(recipe, recipeOf(s.base)))
      return toast("Choose a look or adjust the photo first.");
    presetForm("Save as preset", name, "Save preset", async (name) => {
      const preset = await api("savePreset", { name, recipe });
      toast("Saved to My looks");
      if (session !== s) return;
      s.customPresets.unshift(preset);
      drawCustomLooks(s);
    });
  }
  function renamePreset(id) {
    const s = session,
      preset = s.customPresets.find((p) => p.id === id);
    presetForm("Rename look", preset.name, "Rename", async (name) => {
      Object.assign(preset, await api("renamePreset", { id, name }));
      if (session === s) drawCustomLooks(s);
    });
  }
  function deletePreset(id) {
    const s = session,
      preset = s.customPresets.find((p) => p.id === id);
    showDialog(
      "Delete this look?",
      `<p>“${esc(preset.name)}” will leave My looks. Photos you already saved with it keep their edits.</p>
   <div class="btns">${btn("dismiss", "Cancel")}<button type="button" class="primary" id="presetDelete">Delete</button></div>`,
    );
    $("presetDelete").onclick = async () => {
      const left = await api("deletePreset", { id });
      closeDialog();
      if (session !== s) return;
      s.customPresets = left;
      drawCustomLooks(s);
    };
  }

  // ---- Imported LUTs ----
  async function upload(path, file) {
    // Read first, so a folder or an unreadable file fails before anything is sent.
    const body = await file.arrayBuffer();
    const res = await fetch(path, {
      method: "POST",
      headers: { "X-Filename": encodeURIComponent(file.name) },
      body,
    });
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  }
  function showLuts(s, presets, added, skipped) {
    if (session === s && presets) {
      s.customPresets = presets;
      if (added.length) s.filter = "custom";
      drawCustomLooks(s);
    }
    const notes = [];
    if (added.length)
      notes.push(
        added.length === 1
          ? `Added “${added[0].name}” to My looks`
          : `Added ${added.length} LUTs to My looks`,
      );
    if (skipped.length === 1)
      notes.push(`Skipped ${skipped[0].name}. ${skipped[0].error}`);
    else if (skipped.length)
      notes.push("Skipped " + skipped.map((x) => x.name).join(", "));
    if (notes.length) toast(notes.join(" · "), skipped.length ? 8000 : 4200);
  }
  async function importLuts() {
    const s = session;
    if (s.importing) return;
    s.importing = true;
    try {
      const r = await api("importLuts");
      showLuts(s, r.customPresets, r.imported, r.skipped);
    } finally {
      s.importing = false;
    }
  }
  async function dropLuts(s, files) {
    const luts = files.filter((f) => /\.(cube|lut16)$/i.test(f.name));
    if (!luts.length)
      return toast(
        "Drop .cube or .lut16 files here. To use photos, open Match a look first.",
      );
    let presets = null;
    const added = [],
      skipped = [];
    for (const file of luts) {
      try {
        const r = await upload("/lut-upload", file);
        presets = r.customPresets;
        added.push(r.preset);
      } catch (e) {
        skipped.push({ name: file.name, error: e.message });
      }
    }
    showLuts(s, presets, added, skipped);
  }

  // ---- Match a look ----
  let matcher = null;
  function endMatch() {
    const m = matcher;
    dragging(0);
    if (!m) return;
    matcher = null;
    if (session === m.s)
      api("clearSamples", { token: m.s.token }).catch(() => {});
  }
  modal.addEventListener("close", endMatch);
  async function matchFrame(m, edit) {
    const res = await fetch("/adjust/" + m.s.token + "?raw=1", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ edit, quick: true }),
    });
    if (!res.ok) throw new Error(await res.text());
    return new ImageData(
      new Uint8ClampedArray(await res.arrayBuffer()),
      +res.headers.get("X-Width"),
      +res.headers.get("X-Height"),
    );
  }
  function drawMatch(m) {
    if (matcher !== m) return;
    $("matchSamples").innerHTML = m.samples
      .map(
        (x) =>
          `<div title="${esc(x.name)}"><img alt="${esc(x.name)}" src="/sample-thumb/${m.s.token}/${x.key}"><button type="button" data-remove="${x.key}" title="Remove" aria-label="Remove ${esc(x.name)}">${icon("close")}</button></div>`,
      )
      .join("");
    drawMatchState(m);
  }
  function drawMatchState(m) {
    if (matcher !== m) return;
    const ready = !!m.look && !m.running,
      skipped = m.missed.concat(m.skipped);
    $("matchStatus").textContent = m.adding
      ? "Adding photos…"
      : m.running
        ? "Reading color and tone…"
        : [
            skipped.length
              ? "Skipped unreadable photos: " + skipped.join(", ")
              : "",
            m.full ? "Only the first 16 photos are used." : "",
          ]
            .filter(Boolean)
            .join(" · ");
    $("matchResult").hidden = !m.look;
    $("matchApply").disabled = $("matchSave").disabled = !ready;
    $("matchBefore").classList.toggle("active", m.before);
    $("matchBefore").setAttribute("aria-pressed", String(m.before));
    for (const b of all("[data-pick]", modal))
      b.classList.toggle(
        "active",
        m.samples.some((x) => x.id === +b.dataset.pick),
      );
    if (!m.look) return;
    swatches($("matchSwatches"), m.look);
    $("matchSummary").textContent = m.look.summary;
    const frame = m.before ? m.original : m.matched;
    if (!frame) return;
    const canvas = $("matchPreview");
    canvas.width = frame.width;
    canvas.height = frame.height;
    canvas.getContext("2d").putImageData(frame, 0, 0);
  }
  // One analysis at a time. Changes made meanwhile replace its result.
  async function analyze(m) {
    m.again = true;
    if (m.running) return;
    m.running = true;
    while (m.again && matcher === m) {
      m.again = false;
      modal.querySelector(".error")?.remove();
      drawMatchState(m);
      try {
        const keys = m.samples.map((x) => x.key);
        let look = null,
          skipped = [],
          frame = null;
        if (keys.length) {
          const result = await api("matchLook", { token: m.s.token, keys });
          if (m.again || matcher !== m) continue;
          look = result.match_look;
          skipped = result.skipped;
          m.original ||= await matchFrame(m, m.s.edit);
          frame = await matchFrame(m, {
            ...m.s.edit,
            ...lookPatch(m.s.edit, { match_look: look }),
          });
          if (m.again) continue;
        }
        Object.assign(m, { look, skipped, matched: frame });
      } catch (e) {
        m.look = null;
        if (matcher === m && !m.again) failure(e);
      }
    }
    m.running = false;
    drawMatchState(m);
  }
  async function addSamples(m, request, id) {
    const found = [].concat((await request) || []);
    if (matcher !== m) {
      if (session === m.s)
        for (const x of found)
          await api("removeSample", { token: m.s.token, key: x.key });
      return;
    }
    const fresh = found.filter((x) => !m.samples.some((y) => y.key === x.key));
    if (!fresh.length) return;
    m.samples.push(...fresh.map((x) => ({ ...x, id })));
    drawMatch(m);
    await analyze(m);
  }
  // Photos from File Explorer. Everything readable joins one analysis.
  async function sendSamples(m, files) {
    const found = [];
    for (const file of files) {
      if (matcher !== m) break;
      if (m.samples.length + found.length >= MAX_SAMPLES) {
        m.full = true;
        break;
      }
      try {
        // The server's limit. Skip reading a file it would refuse.
        if (file.size > 64 * 1024 * 1024) throw new Error("Too large");
        found.push(await upload("/sample-upload/" + m.s.token, file));
      } catch {
        m.missed.push(file.name);
      }
    }
    return found;
  }
  function dropSamples(m, files) {
    m.adding++;
    drawMatchState(m);
    // A second drop waits for the first, so the limit counts every photo.
    m.drops = m.drops
      .then(async () => {
        m.missed = [];
        m.full = false;
        const found = await sendSamples(m, files);
        m.adding--;
        await addSamples(m, found);
        drawMatchState(m);
      })
      .catch(failure);
  }
  async function removeSample(m, key) {
    m.samples = m.samples.filter((x) => x.key !== key);
    drawMatch(m);
    await Promise.all([
      api("removeSample", { token: m.s.token, key }),
      analyze(m),
    ]);
  }
  function drawMatchLibrary(m) {
    const words = $("matchFind").value.toLowerCase().split(/\s+/);
    const photos = items.filter((it) => {
      if (it.video || it.status || it.id === m.s.id) return false;
      const month = monthsLower[+it.date.slice(5, 7) - 1];
      const text = `${it.name} ${it.date.slice(0, 10)} ${month} ${it.date.slice(0, 4)}`;
      return words.every((w) => text.toLowerCase().includes(w));
    });
    // Favorites first, then the library's own newest-first order.
    const shown = photos
      .filter((it) => it.fav)
      .concat(photos.filter((it) => !it.fav))
      .slice(0, 80);
    $("matchLibraryStrip").innerHTML =
      shown
        .map(
          (it) =>
            `<button type="button" data-pick="${it.id}" title="${esc(it.name)} · ${it.day}"><img alt="${esc(it.name)}" loading="lazy" src="${url(it)}"></button>`,
        )
        .join("") || "<p>No photos found.</p>";
    drawMatchState(m);
  }
  function openMatch() {
    const s = session;
    const m = (matcher = {
      s,
      samples: [],
      skipped: [], // Named by the analysis
      missed: [], // Dropped files that were not usable photos
      full: false,
      adding: 0,
      drops: Promise.resolve(),
      look: null,
      original: null,
      matched: null,
      before: false,
      running: false,
      again: false,
    });
    showDialog(
      "Match a look from photos",
      `<p>Choose up to 16 photos with the color and mood you want. Plain Album blends their look and applies it to yours. The sample photos stay unchanged.</p>
   <div class="matchAdd"><button type="button" class="tint" id="matchPick">${icon("add")}Choose photos from computer…</button><button type="button" id="matchBrowse" aria-expanded="false">${icon("image")}Pick from library…</button></div>
   <p id="matchDrop">Drop photos here from your file manager, or use the buttons above</p>
   <div id="matchLibrary" hidden><input id="matchFind" type="search" autocomplete="off" placeholder="Filename, month or date" aria-label="Find a library photo"><div class="matchStrip" id="matchLibraryStrip"></div></div>
   <div class="matchStrip" id="matchSamples"></div>
   <p id="matchStatus" role="status"></p>
   <div id="matchResult" hidden><canvas id="matchPreview" aria-label="Matched preview"></canvas>
    <div><div class="lookSwatches" id="matchSwatches"></div><p id="matchSummary"></p><button type="button" id="matchBefore" aria-pressed="false">${icon("compare")}Before</button></div></div>
   <div class="btns">${btn("dismiss", "Cancel")}<button type="button" id="matchSave" disabled>Apply & save preset…</button><button type="button" class="primary" id="matchApply" disabled>Apply look</button></div>`,
      true,
    );
    const token = s.token;
    const apply = () => {
      update(lookPatch(s.edit, { match_look: m.look }));
      endMatch();
    };
    $("matchPick").onclick = async (ev) => {
      const button = ev.currentTarget;
      button.disabled = true;
      try {
        await addSamples(m, api("pickSamples", { token }));
      } finally {
        button.disabled = false;
      }
    };
    $("matchBrowse").onclick = (ev) => {
      const box = $("matchLibrary");
      box.hidden = !box.hidden;
      ev.currentTarget.classList.toggle("active", !box.hidden);
      ev.currentTarget.setAttribute("aria-expanded", String(!box.hidden));
      if (!box.hidden) {
        drawMatchLibrary(m);
        $("matchFind").focus();
      }
    };
    $("matchFind").oninput = () => drawMatchLibrary(m);
    $("matchLibraryStrip").onclick = async (ev) => {
      const id = +ev.target.closest("[data-pick]")?.dataset.pick;
      if (!id) return;
      const known = m.samples.find((x) => x.id === id);
      if (known) return removeSample(m, known.key);
      await addSamples(m, api("addLibrarySample", { token, id }), id);
    };
    $("matchSamples").onclick = (ev) => {
      const key = ev.target.closest("[data-remove]")?.dataset.remove;
      if (key) return removeSample(m, +key);
    };
    $("matchBefore").onclick = () => {
      m.before = !m.before;
      drawMatchState(m);
    };
    $("matchApply").onclick = () => {
      apply();
      closeDialog();
    };
    $("matchSave").onclick = () => {
      apply();
      savePreset(s.edit.match_look.label.slice(0, 60));
    };
  }

  // ---- Files dragged in from Windows ----
  // Drags that start inside the app carry no files and are never touched here.
  const MAX_SAMPLES = 16;
  const hasFiles = (ev) => !!ev.dataTransfer?.types?.includes("Files");
  let dragDepth = 0;
  function dragging(depth) {
    dragDepth = depth;
    $("matchDrop")?.classList.toggle("dropping", !!matcher && depth > 0);
  }
  const dropTarget = () => {
    const s = session;
    if (!s?.token || s.saving) return "";
    if (matcher) return "samples";
    return !modal.open && s.tab === "looks" ? "luts" : "";
  };
  window.addEventListener("dragenter", (ev) => {
    if (editing() && hasFiles(ev)) dragging(dragDepth + 1);
  });
  window.addEventListener("dragleave", (ev) => {
    if (!editing() || !hasFiles(ev)) return;
    // Nothing is entered next when the pointer leaves the window. Start over then, since
    // redrawing the dialog can remove an element before its own dragleave.
    dragging(ev.relatedTarget ? Math.max(0, dragDepth - 1) : 0);
  });
  window.addEventListener("dragover", (ev) => {
    if (!editing() || !hasFiles(ev)) return;
    ev.preventDefault();
    ev.dataTransfer.dropEffect = dropTarget() ? "copy" : "none";
  });
  window.addEventListener("drop", (ev) => {
    if (!hasFiles(ev)) return;
    if (editing()) ev.preventDefault();
    dragging(0);
    if (!editing()) return;
    const files = [...ev.dataTransfer.files],
      target = dropTarget();
    if (!files.length) return;
    if (target === "samples") dropSamples(matcher, files);
    else if (target === "luts") dropLuts(session, files);
  });
  // Pictures in the editor are not drag sources. Dragging one would look like a file.
  window.addEventListener("dragstart", (ev) => {
    if (editing() && ev.target.tagName === "IMG") ev.preventDefault();
  });

  function valueText(k, v) {
    if (k === "look_strength" || k === "match_tone") return v + "%";
    if (k === "fade" || k === "grain") return String(v);
    return (
      (v > 0 ? "+" : "") +
      (k === "angle"
        ? (v / 10).toFixed(1) + "°"
        : k === "exposure"
          ? (v / 100).toFixed(2)
          : String(v))
    );
  }
  function display() {
    const s = session;
    if (!s?.token) return;
    const e = s.edit;
    for (const input of all("[data-field]", panel)) {
      const k = input.dataset.field,
        v = e[k];
      input.value = v;
      const value = valueText(k, v);
      input.previousElementSibling.textContent = value;
      input.previousElementSibling.disabled = v === s.base[k];
      input.setAttribute("aria-valuetext", value);
      input.disabled = e.mono && ["saturation", "vibrance"].includes(k);
    }
    $("looks").hidden = s.tab !== "looks";
    $("grading").hidden = s.tab !== "grade";
    $("toning").hidden = s.tab !== "adjust";
    $("framing").hidden = !s.crop;
    if (s.tab === "looks") displayLooks(s);
    if (s.tab === "grade") displayGrade(s);
    for (const [k, on] of [
      ...tabs.map(([k]) => [k, s.tab === k]),
      ["before", s.before],
      ["mono", e.mono],
    ]) {
      action(k).classList.toggle("active", on);
      action(k).setAttribute("aria-pressed", String(on));
    }
    action("before").title = s.before
      ? "Show edited photo (Space)"
      : "Show original (Space)";
    action("undo").disabled = s.pos === 0;
    action("redo").disabled = s.pos === s.history.length - 1;
    action("reset").disabled = same(e, s.base);
    action("save").disabled = !dirty(s);
    action("uncrop").disabled = same(e.crop, s.base.crop) && !s.ratio;
    cropOverlay();
  }
  function checkpoint() {
    const s = session;
    if (!same(s.edit, s.history[s.pos])) {
      s.history.splice(s.pos + 1);
      s.history.push(s.edit);
      if (s.history.length > 80) s.history.shift();
      s.pos = s.history.length - 1;
    }
  }
  function commit() {
    checkpoint();
    display();
    requestFrame();
  }
  function update(patch, quick = false) {
    const s = session;
    s.before = false;
    s.edit = { ...s.edit, ...patch };
    if (!quick) checkpoint();
    display();
    requestFrame(quick);
  }
  function freeRatio() {
    session.ratio = 0;
    $("cropRatio").value = "0";
  }
  function undo(step) {
    const s = session,
      next = s.pos + step;
    if (!s.history[next]) return;
    freeRatio();
    s.pos = next;
    s.edit = s.history[next];
    s.before = false;
    display();
    requestFrame();
  }
  const normalized = (rect) =>
    rect.map((n) => Math.round(clamp(n, 0, 1) * 1e8) / 1e8);
  function cropPreset() {
    const s = session;
    const value = $("cropRatio").value;
    const aspect = s.edit.turns % 2 ? 1 / s.aspect : s.aspect;
    s.ratio = value === "source" ? 1 : +value / aspect;
    if (!s.ratio) {
      display();
      return;
    }
    const [x, y, w, h] = s.edit.crop;
    const nw = Math.min(1, s.ratio),
      nh = Math.min(1, 1 / s.ratio);
    update({
      crop: normalized([
        clamp(x + (w - nw) / 2, 0, 1 - nw),
        clamp(y + (h - nh) / 2, 0, 1 - nh),
        nw,
        nh,
      ]),
    });
  }
  function dragCrop(ev) {
    const s = session;
    if (!s?.token || ev.button !== 0 || s.saving || s.before) return;
    ev.preventDefault();
    const box = $("cropBox"),
      grip = ev.target.dataset.grip || "move";
    const [x, y, w, h] = s.edit.crop,
      right = x + w,
      bottom = y + h;
    const bounds = $("paper").getBoundingClientRect();
    const minW = clamp(26 / bounds.width, 0.02, 0.35),
      minH = clamp(26 / bounds.height, 0.02, 0.35);
    box.setPointerCapture(ev.pointerId);
    box.onpointermove = (e) => {
      if (s !== session) return;
      const dx = (e.clientX - ev.clientX) / bounds.width,
        dy = (e.clientY - ev.clientY) / bounds.height;
      let rect;
      if (grip === "move") {
        rect = [clamp(x + dx, 0, 1 - w), clamp(y + dy, 0, 1 - h), w, h];
      } else {
        const west = grip.includes("w"),
          north = grip.includes("n");
        let x1 = west ? clamp(x + dx, 0, Math.max(0, right - minW)) : x,
          y1 = north ? clamp(y + dy, 0, Math.max(0, bottom - minH)) : y;
        let x2 = grip.includes("e")
          ? clamp(right + dx, Math.min(1, x + minW), 1)
          : right;
        let y2 = grip.includes("s")
          ? clamp(bottom + dy, Math.min(1, y + minH), 1)
          : bottom;
        if (s.ratio) {
          const r = s.ratio;
          const width = Math.min(
            west ? right : 1 - x,
            (north ? bottom : 1 - y) * r,
            Math.max(
              minW,
              minH * r,
              Math.abs(dx) > Math.abs(dy * r) ? x2 - x1 : (y2 - y1) * r,
            ),
          );
          rect = [
            west ? right - width : x,
            north ? bottom - width / r : y,
            width,
            width / r,
          ];
        } else rect = [x1, y1, x2 - x1, y2 - y1];
      }
      s.edit = { ...s.edit, crop: normalized(rect) };
      cropOverlay();
    };
    box.onlostpointercapture = () => {
      box.onpointermove = null;
      if (s !== session) return;
      checkpoint();
      display();
    };
  }

  function leave(s) {
    if (session !== s) return;
    session = null;
    document.body.classList.remove("editing");
    dragging(0);
    s.beforeBitmap?.close();
    s.editedBitmap?.close();
    s.beforeBitmap = s.editedBitmap = s.ctx = null;
    stageW = stageH = 0;
    panel.hidden = true;
    panel.replaceChildren();
    viewer.inert = false;
    $("shell").inert = false;
    $("windowClose").title = "Close viewer and return to grid";
    cmd("editing-done");
    if (!s.saving && s.token) api("endEdit", { token: s.token });
    wake();
  }
  async function save() {
    const s = session;
    if (!s?.token || s.saving || !dirty(s)) return;
    s.saving = true;
    panel.inert = true;
    closeDialog();
    try {
      const edit = await api("saveEdit", { token: s.token, edit: s.edit });
      const it = byId.get(s.id);
      leave(s);
      if (!it || it.stamp !== s.stamp) {
        await load();
        return;
      }
      it.edit = edit;
      it.w = s.width;
      it.h = s.height;
      it.aspect = edit?.aspect || (it.w && it.h ? it.w / it.h : 1.5);
      drawSidebar();
      layout(visibleItem());
      openViewer(it);
      toast(edit ? "Edits saved · Original kept" : "Original restored");
    } catch (e) {
      s.saving = false;
      panel.inert = false;
      failure(e);
    }
  }
  function cancel() {
    const s = session;
    if (!s || s.saving) return;
    if (!s.token || !dirty(s)) return leave(s);
    showDialog(
      "Save your changes?",
      `<p>Discarding will undo the changes you made this time.</p>
   <div class="btns">${btn("dismiss", "Keep editing")}${btn("discardEdit", "Discard")}${btn("saveDraft", "Save", "", "class=primary")}</div>`,
    );
  }
  function run(k) {
    const s = session;
    if (!s?.token || s.saving) return;
    const e = s.edit,
      [x, y, w, h] = e.crop;
    switch (k) {
      case "save":
        return save();
      case "cancel":
        return cancel();
      case "undo":
        return undo(-1);
      case "redo":
        return undo(1);
      case "before":
        s.before = !s.before;
        s.showCrop = false;
        display();
        requestFrame();
        return;
      case "looks":
      case "grade":
      case "adjust":
      case "crop":
        s.tab = k;
        s.crop = k === "crop";
        s.showCrop = s.before = false;
        $("editTools").scrollTop = 0;
        display();
        requestFrame();
        return;
      case "match":
        return openMatch();
      case "savePreset":
        return savePreset(e.match_look?.label.slice(0, 60));
      case "importLuts":
        return importLuts();
      case "clearLook":
        return update(lookPatch(e));
      case "resetZone":
        return setWheel({ hue: 0, sat: 0, lum: 0 });
      case "resetGrade":
        return update({
          ...lookPatch(e),
          tint: 0,
          fade: 0,
          grain: 0,
          ...Object.fromEntries(
            zones.map((z) => ["grade_" + z, s.base["grade_" + z]]),
          ),
        });
      case "auto":
        return update(s.auto);
      case "mono":
        return update({ mono: !e.mono });
      case "flip":
        return update({
          flip: !e.flip,
          angle: -e.angle,
          crop: normalized([1 - x - w, y, w, h]),
        });
      case "rotate":
        freeRatio();
        return update({
          turns: (e.turns + (e.flip ? 3 : 1)) % 4,
          crop: normalized([1 - y - h, x, h, w]),
        });
      case "uncrop":
        freeRatio();
        return update({ crop: s.base.crop });
      case "reset":
        freeRatio();
        return update(s.base);
    }
  }
  panel.onclick = (ev) => {
    const b = ev.target.closest("button");
    if (!b || !session?.token || session.saving) return;
    const { reset, look, filter, zone, rename, delete: remove } = b.dataset;
    if (reset === "lum") return setWheel({ lum: 0 });
    if (reset) return update({ [reset]: session.base[reset] });
    if (look) return applyLook(look);
    if (rename) return renamePreset(+rename);
    if (remove) return deletePreset(+remove);
    if (filter || zone) {
      if (filter) session.filter = filter;
      else session.zone = zone;
      return display();
    }
    run(b.dataset.edit);
  };
  panel.oninput = (ev) => {
    const key = ev.target.dataset.field;
    if (key) update({ [key]: +ev.target.value }, true);
    else if ("lum" in ev.target.dataset)
      setWheel({ lum: +ev.target.value }, true);
  };
  panel.onchange = (ev) => {
    if (ev.target.dataset.field || "lum" in ev.target.dataset) commit();
    else if (ev.target.id === "cropRatio") cropPreset();
  };
  window.cancelEdit = cancel;
  window.editKey = (ev) => {
    const k = ev.key.toLowerCase();
    if (k === "escape") {
      ev.preventDefault();
      cancel();
      return;
    }
    if (k === "f11") {
      ev.preventDefault();
      actions.full();
      return;
    }
    if (!session?.token || session.saving) return;
    if (ev.ctrlKey && ["s", "z", "y"].includes(k)) {
      ev.preventDefault();
      return run(
        k === "s" ? "save" : k === "y" || ev.shiftKey ? "redo" : "undo",
      );
    }
    // Space compares even after a toolbar click. Enter activates a focused button.
    if (
      k === " " &&
      !ev.target.matches('select, textarea, input:not([type="range"])')
    ) {
      ev.preventDefault();
      if (!ev.repeat) run("before");
    }
  };
  async function start(_, it) {
    if (!it || session) return;
    if (it.video) return toast("Open a photo to edit it.");
    if (it.status)
      return toast("Check the original in Details before editing.");
    if (!current) openViewer(it);
    const s = (session = {
      id: it.id,
      stamp: it.stamp,
      tab: "looks",
      filter: "all",
      zone: "shadows",
      crop: false,
      before: false,
      ratio: 0,
      pos: 0,
    });
    cmd("editing");
    document.body.classList.add("editing");
    viewer.inert = true;
    $("shell").inert = true;
    $("windowClose").title = "Back to photo";
    panel.innerHTML = markup(it);
    panel.hidden = false;
    panel.inert = false;
    $("editSidebar").inert = true;
    $("cropBox").onpointerdown = dragCrop;
    const wheel = $("gradeWheel");
    wheel.onpointerdown = dragWheel;
    wheel.ondblclick = () => setWheel({ hue: 0, sat: 0 });
    wheel.onkeydown = wheelKey;
    wheel.onkeyup = (ev) => {
      if (wheelKeys[ev.key] && session?.token) commit();
    };
    wake();
    try {
      const result = await api("beginEdit", { id: s.id, stamp: s.stamp });
      if (session !== s) {
        await api("endEdit", { token: result.token });
        return;
      }
      Object.assign(s, result, {
        aspect: result.width / result.height,
        initial: result.edit,
        history: [result.edit],
      });
      $("editSidebar").inert = false;
      drawLooks(s);
      requestFrame();
    } catch (e) {
      if (session === s) {
        leave(s);
        failure(e);
      }
    }
  }
  Object.assign(actions, {
    editPhoto: start,
    popEdit: () => {
      closeDialog();
      return start(null, byId.get(lastId));
    },
    discardEdit: () => {
      closeDialog();
      if (session) leave(session);
    },
    saveDraft: save,
  });
})();
