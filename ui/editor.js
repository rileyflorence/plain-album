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
    ["saturation", "Saturation"],
    ["vibrance", "Vibrance"],
  ];
  const slider = ([k, label, max = 100]) => `<div class="setting">
<label for="adjust-${k}">${label}</label><button data-reset="${k}" title="Reset ${label.toLowerCase()}" aria-label="Reset ${label.toLowerCase()}"></button>
<input id="adjust-${k}" type="range" data-field="${k}" min="${k === "sharpness" ? 0 : -max}" max="${max}" value="0" /></div>`;
  const control = (key, label, ic = "", title = "", attr = "") =>
    `<button type="button" data-edit="${key}" ${attr} ${title ? 'title="' + title + '"' : ""}>${ic ? icon(ic) : ""}${label}</button>`;
  function markup(it) {
    return `<div class="editbar">
    <b>Edit photo</b><span class="edit-name">${esc(it.name)}</span><div class="spacer"></div>
    ${control("undo", "", "undo", "Undo (Ctrl + Z)")}${control("redo", "", "redo", "Redo (Ctrl + Y)")}
    ${control("before", "Original", "compare", "Show original (Space)", 'aria-pressed="false"')}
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
     <div class="editTabs">${control("adjust", "Adjust", "controls")}${control("crop", "Crop", "crop")}</div>
     <div id="editTools">
      <div id="toning">
       ${control("auto", "Auto enhance", "magic", "Suggest light and color adjustments")}
       <h3>Light</h3>${light.map(slider).join("")}
       <h3>Color</h3>${color.map(slider).join("")}
       ${control("mono", "Black & white", "mono")}
       <h3>Detail</h3>${slider(["sharpness", "Sharpen"])}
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
  function display() {
    const s = session;
    if (!s?.token) return;
    const e = s.edit;
    for (const input of all("[data-field]", panel)) {
      const k = input.dataset.field,
        v = e[k];
      input.value = v;
      const value =
        (v > 0 ? "+" : "") +
        (k === "angle"
          ? (v / 10).toFixed(1) + "°"
          : k === "exposure"
            ? (v / 100).toFixed(2)
            : String(v));
      input.previousElementSibling.textContent = value;
      input.previousElementSibling.disabled = v === 0;
      input.setAttribute("aria-valuetext", value);
      input.disabled = e.mono && ["saturation", "vibrance"].includes(k);
    }
    $("toning").hidden = s.crop;
    $("framing").hidden = !s.crop;
    for (const [k, on] of Object.entries({
      before: s.before,
      adjust: !s.crop,
      crop: s.crop,
      mono: e.mono,
    })) {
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
      case "adjust":
      case "crop":
        s.crop = k === "crop";
        s.showCrop = s.before = false;
        display();
        requestFrame();
        return;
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
    if (b.dataset.reset) return update({ [b.dataset.reset]: 0 });
    run(b.dataset.edit);
  };
  panel.oninput = (ev) => {
    const key = ev.target.dataset.field;
    if (key) update({ [key]: +ev.target.value }, true);
  };
  panel.onchange = (ev) => {
    if (ev.target.dataset.field) {
      checkpoint();
      display();
      requestFrame();
    } else if (ev.target.id === "cropRatio") cropPreset();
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
    if (k === " " && !ev.target.matches("select")) {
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
      crop: false,
      before: false,
      ratio: 0,
      pos: 0,
    });
    cmd("editing");
    viewer.inert = true;
    $("shell").inert = true;
    $("windowClose").title = "Back to photo";
    panel.innerHTML = markup(it);
    panel.hidden = false;
    panel.inert = false;
    $("editSidebar").inert = true;
    $("cropBox").onpointerdown = dragCrop;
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
      display();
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
