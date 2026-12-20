import { api, meetingPath, type Config, type MeetingDetail } from "../api";
import { $, $$, closeModal, errorMessage, esc, fmt, ICON, openDialog, toast } from "../dom";
import { t } from "../i18n";
import { confirmBox } from "../manage";
import { speakerLabel } from "./speaker-clips";

type Saved = (regenerate: boolean, ms?: number) => void;
type Hit = { ms: number; speaker: string; left: string; right: string };

// Keep the order identical to the engine's non-overlapping literal matches.
function matches(d: MeetingDetail, word: string): Hit[] {
  const hits: Hit[] = [];
  if (!word.trim()) return hits;
  for (const turn of d.turns) {
    const speaker = speakerLabel(d, d.speaker_list[turn.color]);
    for (const clip of turn.clips ?? []) {
      const text = clip.text;
      for (let at = text.indexOf(word); at >= 0; at = text.indexOf(word, at + word.length)) {
        const end = at + word.length;
        hits.push({ ms: clip.start_ms, speaker,
          left: (at > 22 ? "…" : "") + text.slice(Math.max(0, at - 22), at),
          right: text.slice(end, end + 22) + (end + 22 < text.length ? "…" : "") });
      }
    }
  }
  return hits;
}

export function correctionBar(d: MeetingDetail): string {
  const last = d.last_correction;
  return `<div class="fix-bar">
    <button class="btn" id="aCorrect">${ICON.edit}${t("全场纠错", "Find & replace")}</button>
    ${last ? `<button class="btn ghost" id="aUndo" title="${esc(last.from)} → ${esc(last.to)}">${t("撤销上次纠错", "Undo correction")}</button>` : ""}
    <span>${t("选中错词后点「纠错」，可逐处确认", "Select a word, then choose Correct to review matches.")}</span>
  </div>`;
}

export function bindCorrections(d: MeetingDetail, saved: Saved) {
  const selection = () => {
    const sel = getSelection();
    const node = sel?.anchorNode?.parentElement?.closest("#pane .turn .text");
    return node && node.contains(sel?.focusNode ?? null) ? String(sel).trim().slice(0, 120) : "";
  };
  for (const button of $$<HTMLButtonElement>("#aCorrect, [data-correct]")) {
    let selected = "";
    button.onpointerdown = () => { selected = selection(); };
    button.onclick = () => {
      const i = button.dataset.correct;
      show(d, selected || selection(), i === undefined ? undefined : Number(i), saved);
      selected = "";
    };
  }
  const last = d.last_correction;
  if (last) $("#aUndo").onclick = async () => {
    if (!await confirmBox(t("撤销上次纠错？", "Undo last correction?"),
      esc(t(`将 ${last.count} 处「${last.to}」还原为「${last.from}」。已有纪要和热词保持不变。`,
        `Restore ${last.count} changes from “${last.to}” to “${last.from}”. Minutes and hotwords stay unchanged.`)),
      t("撤销", "Undo"), false)) return;
    try {
      await api(meetingPath(d.id, "/corrections"), {json: {action: "undo", revision: d.transcript_revision}});
      toast(t("已撤销上次纠错", "Correction undone"));
      saved(false);
    } catch (e) { toast(errorMessage(e), true); }
  };
}

function show(d: MeetingDetail, selected: string, index: number | undefined, saved: Saved) {
  const turn = index === undefined ? undefined : d.turns[index];
  openDialog({
    title: t("全场纠错", "Find & replace"),
    description: t("按原文逐句查找，区分大小写。只替换勾选的内容，可撤销。", "Exact, case-sensitive matches within each sentence. Only checked matches change. You can undo later."),
    body: `${turn ? `<div class="fix-source">${esc(turn.text)}</div>` : ""}
      <div class="fix-fields">
        <label>${t("原词", "Find")}<input class="input" id="fixFrom" maxlength="120" value="${esc(selected)}" placeholder="${t("听错的词", "Original text")}"></label>
        <label>${t("改为", "Replace with")}<input class="input" id="fixTo" maxlength="120" placeholder="${t("正确写法", "Correct text")}"></label>
      </div>
      <label class="clip-choice"><input type="checkbox" id="fixAll" checked><span id="fixCount" aria-live="polite"></span></label>
      <div id="fixList" class="speaker-clips"></div>
      <label class="clip-choice"><input type="checkbox" id="fixHot">${t("把正确写法加入热词", "Add the replacement to hotwords")}</label>
      ${d.minutes ? `<label class="clip-choice"><input type="checkbox" id="fixRegen">${t("同时重新生成纪要", "Regenerate minutes after saving")}</label>` : ""}
      <small class="clip-note">${t("原始录音、时间戳和说话人保持不变。", "Audio, timestamps and speakers stay unchanged.")}</small>`,
    actions: `<button class="btn" data-close>${t("取消","Cancel")}</button><button class="btn primary" id="fixSave" disabled>${t("确认修改","Replace")}</button>`,
  });
  const from = $<HTMLInputElement>("#fixFrom");
  const to = $<HTMLInputElement>("#fixTo");
  const save = $<HTMLButtonElement>("#fixSave");
  const list = $("#fixList");
  const all = $<HTMLInputElement>("#fixAll");
  const hot = $<HTMLInputElement>("#fixHot");
  const regen = document.querySelector<HTMLInputElement>("#fixRegen");
  let hits: Hit[] = [];
  let busy = false;
  const chosen = () => $$<HTMLInputElement>("input:checked", list).map(el => Number(el.value));
  function update() {
    const n = chosen().length;
    all.disabled = !hits.length;
    all.checked = n > 0 && n === hits.length;
    all.indeterminate = n > 0 && n < hits.length;
    $("#fixCount").textContent = hits.length ? t(`全选 · 已选 ${n} / ${hits.length} 处`, `Select all · ${n} of ${hits.length}`)
      : from.value.trim() ? t("没有找到相同的文字", "No matches") : t("输入原词预览匹配位置", "Enter text to see matches");
    save.disabled = busy || !n || !to.value.trim() || from.value === to.value;
    save.textContent = t(`修改 ${n} 处`, `Replace (${n})`);
  }
  function draw() {
    hits = matches(d, from.value);
    list.hidden = !hits.length;
    list.innerHTML = hits.map((h, i) => `<label class="clip-choice fix-hit">
      <input type="checkbox" value="${i}" checked><span><small>${esc(h.speaker)} · ${fmt(h.ms)}</small>${esc(h.left)}<mark>${esc(from.value)}</mark><ins></ins>${esc(h.right)}</span></label>`).join("");
    preview();
  }
  function preview() {
    for (const el of $$("ins", list)) el.textContent = to.value ? " → " + to.value : "";
    update();
  }
  from.oninput = draw;
  to.oninput = preview;
  list.onchange = update;
  all.onchange = () => {
    for (const box of $$<HTMLInputElement>("input", list)) box.checked = all.checked;
    update();
  };
  draw();
  (selected ? to : from).focus();
  save.onclick = async () => {
    if (save.disabled) return;
    busy = save.disabled = true;
    const occurrences = chosen();
    const word = to.value;
    const add = hot.checked;
    const generate = !!regen?.checked;
    const ms = hits[occurrences[0]].ms;
    try {
      await api(meetingPath(d.id, "/corrections"), {
        json: {action: "replace", revision: d.transcript_revision, from: from.value, to: word, occurrences},
      });
    } catch (e) {
      busy = false;
      if (save.isConnected) update();
      return toast(errorMessage(e), true);
    }
    if (save.isConnected) closeModal();
    let message = t(`已修改 ${occurrences.length} 处`, `Replaced ${occurrences.length} matches`);
    let warn = false;
    if (add) {
      try {
        const c = await api<Config>("/api/config");
        if (!c.hotwords.includes(word.trim())) await api("/api/config", {
          method: "PUT", json: { base_url:c.base_url, model:c.model, api_key:null,
            hotwords:[...c.hotwords, word.trim()], webhook:c.webhook, secret:null },
        });
        message += t("，已加入热词", ". Hotword saved");
      } catch (e) {
        warn = true;
        message += t("，热词保存失败 ", ". Couldn't save hotword. ") + errorMessage(e);
      }
    }
    toast(message, warn);
    saved(generate, ms);
  };
}
