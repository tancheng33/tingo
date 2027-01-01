import { $, $$, esc, errorMessage, fmt, ICON, toast } from "../dom";
import { t } from "../i18n";
import { confirmBox } from "../manage";
import { kinds, NoteStore, type Kind, type Note } from "../note-store";
import "./quick-notes.css";

interface Options {
  id: string;
  recording?: { job: string; time: () => number; resize: () => void };
  jump?: (ms: number) => void;
  readOnly?: boolean;
  summarize?: (revision: string) => void;
}

const label = (kind: Kind) => ({
  todo: t("待办", "Task"), decision: t("决定", "Decision"), question: t("问题", "Question"),
})[kind];

export interface NotePad {
  finish: () => Promise<boolean>;
  release: () => void;
  dispose: () => void;
}

export function mountNotes(host: HTMLElement, options: Options): NotePad {
  const { recording, id } = options;
  const events = new AbortController();
  const { signal } = events;
  let store: NoteStore | undefined;
  let notes: Note[] = [];
  let editing = -1;
  let kind: Kind | undefined;
  let started: number | undefined;
  let composing = false;
  let accepted = "";
  let loadError = "";
  let locked = !!options.readOnly;

  host.hidden = !recording;
  host.innerHTML = `
    <button class="qn-toggle" type="button" aria-controls="qnBody" aria-expanded="false">
      ${ICON.edit}<b></b><span class="qn-count"></span><span class="qn-last"></span>${ICON.chevron}
    </button>
    <div class="qn-body" id="qnBody" hidden>
      <div class="qn-list"></div>
      <fieldset class="qn-editor" disabled>
        <div class="qn-types">${kinds.map(k => `<button type="button" data-kind="${k}" aria-pressed="false">${label(k)}</button>`).join("")}
          <span class="qn-stamp"></span>
          <button class="qn-cancel" hidden>${t("取消", "Cancel")}</button>
        </div>
        <div class="qn-line">
          <input aria-label="${t("笔记内容", "Note text")}" placeholder="${t("写点什么，按回车记下", "Type a note and press Enter")}" autocomplete="off">
          <button class="btn primary qn-add" disabled></button>
        </div>
      </fieldset>
      <div class="qn-bottom">
        <small role="status"></small>
        <button class="btn qn-use" hidden>${ICON.spark}${t("带笔记生成纪要", "Generate minutes with notes")}</button>
      </div>
    </div>
    <div class="qn-error" role="alert" hidden><span></span>
      <button class="qn-retry">${t("重试", "Retry")}</button>
      <button class="qn-reload" hidden>${t("重新读取", "Reload")}</button>
    </div>`;

  const get = <T extends HTMLElement = HTMLElement>(sel: string) => $<T>(sel, host);
  const toggle = get<HTMLButtonElement>(".qn-toggle");
  const body = get(".qn-body");
  const list = get(".qn-list");
  const editor = get<HTMLFieldSetElement>("fieldset");
  const input = get<HTMLInputElement>("input");
  const add = get<HTMLButtonElement>(".qn-add");
  const use = get<HTMLButtonElement>(".qn-use");
  const cancel = get<HTMLButtonElement>(".qn-cancel");

  function status(): void {
    if (signal.aborted) return;
    const error = store?.error ?? loadError;
    host.hidden = !recording && !notes.length && !store?.dirty && !error;
    get(".qn-error").hidden = !error;
    get(".qn-error span").textContent = error;
    get(".qn-reload").hidden = !store?.conflict || locked;
    get<HTMLButtonElement>(".qn-retry").disabled = locked && !!store;
    get("small").textContent = loadError ? t("读取失败", "Could not load notes")
      : !store ? t("读取笔记中…", "Loading notes…")
      : error ? t("尚未保存", "Unsaved") : store.dirty ? t("保存中…", "Saving…")
      : recording ? t("仅保存在本机，按开始输入的时间定位", "Saved locally at the time you start typing")
      : t("原笔记单独保存，重新生成纪要不会改动", "Saved separately from generated minutes");
    use.hidden = !options.summarize || !notes.length || locked || editing >= 0;
    use.disabled = !store || store.dirty;
  }

  function updateEditor(): void {
    editor.hidden = !recording && editing < 0;
    input.disabled = editing < 0 && notes.length >= 300;
    input.placeholder = input.disabled ? t("已达 300 条上限", "300-note limit reached") : t("写点什么，按回车记下", "Type a note and press Enter");
    add.disabled = composing || !input.value.trim();
    add.textContent = editing < 0 ? t("记下", "Add") : t("保存", "Save");
    cancel.hidden = editing < 0;
    get(".qn-stamp").textContent = started === undefined ? "" : fmt(started);
    $$("button[data-kind]", editor).forEach(b => b.setAttribute("aria-pressed", String(b.dataset.kind === kind)));
    status();
  }

  function draw(): void {
    const last = notes.at(-1);
    get("b").textContent = recording && body.hidden ? t("记一笔", "Quick note") : t("我的笔记", "My notes");
    get(".qn-count").textContent = last ? String(notes.length) : "";
    get(".qn-last").textContent = !body.hidden ? "" : last
      ? `${fmt(last.ms)}  ${last.kind ? label(last.kind) + " · " : ""}${last.text}`
      : t("记录待办、决定或问题", "Capture a task, decision or question");
    list.innerHTML = notes.map((n, i) => `
      <div class="qn-row" data-index="${i}">
        <button class="qn-time" ${options.jump ? "" : "disabled"}>${fmt(n.ms)}</button>
        ${n.kind ? `<span data-kind="${n.kind}">${label(n.kind)}</span>` : ""}
        <span class="qn-text">${esc(n.text)}</span>
        ${locked ? "" : `<button class="qn-edit" aria-label="${t("编辑笔记", "Edit note")}">${ICON.edit}</button>
        <button class="qn-delete" aria-label="${t("删除笔记", "Delete note")}">${ICON.trash}</button>`}
      </div>`).join("");
    updateEditor();
  }

  function reset(): void {
    started = kind = undefined;
    editing = -1;
    accepted = input.value = "";
    updateEditor();
  }

  function snapshot(): Note[] {
    if (started === undefined || !input.value.trim()) return notes;
    const draft = { ms: started, text: input.value.trim(), kind };
    return editing < 0 ? [...notes, draft].sort((a,b) => a.ms - b.ms)
      : notes.map((n, i) => i === editing ? draft : n);
  }

  function commit(): void {
    if (!store || (started === undefined && editing < 0)) return;
    if (composing) {
      composing = false;
      change();
    }
    notes = snapshot();
    const isNew = editing < 0;
    reset();
    store.update(notes, true);
    draw();
    if (isNew) list.scrollTop = list.scrollHeight;
    recording?.resize();
  }

  function expand(open: boolean): void {
    if (!open) commit();
    body.hidden = !open;
    toggle.setAttribute("aria-expanded", String(open));
    draw();
    if (open && recording) {
      list.scrollTop = list.scrollHeight;
      input.focus({ preventScroll: true });
    }
    recording?.resize();
  }

  function change(): void {
    if (!store || locked) return;
    if (!composing) {
      // 超限时撤回这一整个输入，保留之前的内容，不能静默截掉粘贴文字的后半段。
      if ([...input.value].length > 500) {
        input.value = accepted;
        toast(t("这次输入超过 500 字，未添加。请分成几条记。", "That edit exceeded 500 characters. Split it into shorter notes."), true);
      }
      accepted = input.value;
    }
    if (input.value.trim()) started ??= recording?.time();
    else if (editing < 0) started = undefined;
    if (!composing) store.update(snapshot());
    updateEditor();
  }

  input.addEventListener("compositionstart", () => { composing = true; });
  input.addEventListener("compositionend", () => { composing = false; change(); });
  input.oninput = change;
  input.onkeydown = e => {
    if (composing || e.isComposing || e.keyCode === 229) return;
    if (e.key === "Enter") {
      e.preventDefault();
      if (!add.disabled) commit();
    } else if (e.key === "Escape") {
      e.stopPropagation();
      if (editing >= 0) cancel.click();
      else expand(false);
    }
  };
  toggle.onclick = () => expand(body.hidden);
  add.onclick = () => { commit(); input.focus({ preventScroll: true }); };
  cancel.onclick = () => { reset(); store?.update(notes, true); };
  $$("button[data-kind]", editor).forEach(b => {
    b.onclick = () => {
      kind = b.dataset.kind === kind ? undefined : b.dataset.kind as Kind;
      if (started !== undefined) change();
      else updateEditor();
      input.focus({ preventScroll: true });
    };
  });
  list.onclick = async e => {
    const btn = (e.target as HTMLElement).closest("button");
    if (!btn || !store) return;
    const row = Number(btn.closest<HTMLElement>(".qn-row")?.dataset.index);
    let n = notes[row];
    if (btn.matches(".qn-time")) return options.jump?.(n.ms);
    if (locked || editor.disabled) return;
    const same = row === editing;
    commit();
    if (same) n = notes[row];
    const index = notes.indexOf(n);
    if (index < 0) return;
    if (btn.matches(".qn-edit")) {
      editing = index;
      kind = n.kind;
      started = n.ms;
      accepted = input.value = n.text;
      updateEditor();
      input.focus();
    } else if (await confirmBox(t("删除这条笔记？", "Delete this note?"), esc(n.text), t("删除", "Delete"))) {
      if (signal.aborted || locked || !notes.includes(n)) return;
      notes = notes.filter(row => row !== n);
      store.update(notes, true);
      draw();
    }
  };
  use.onclick = () => { if (store && !store.dirty) options.summarize?.(store.revision); };

  async function load(): Promise<void> {
    loadError = "";
    status();
    try {
      const opened = await NoteStore.open(id, recording?.job);
      if (signal.aborted) return;
      store = opened;
      notes = store.notes;
      store.onStatus = status;
      editor.disabled = locked;
      draw();
      if (recording && !body.hidden) input.focus({ preventScroll: true });
    } catch (e) {
      loadError = errorMessage(e);
      status();
    }
  }
  get(".qn-retry").onclick = () => { if (store) void store.flush(); else void load(); };
  get(".qn-reload").onclick = async () => {
    if (!store || locked || !await confirmBox(t("重新读取笔记？", "Reload notes?"),
      t("尚未保存的改动会丢失，请先复制要保留的文字。", "Unsaved edits will be lost. Copy any text you want to keep first."),
      t("重新读取", "Reload")) || signal.aborted) return;
    setLocked(true);
    try {
      await store.reload();
      notes = store.notes;
      reset();
    } catch (e) { toast(errorMessage(e), true); }
    finally { setLocked(false); }
  };
  draw();
  void load();

  const save = () => { commit(); return store?.flush() ?? Promise.resolve(true); };
  function setLocked(value: boolean): void {
    locked = value;
    editor.disabled = locked || !store;
    draw();
  }
  window.addEventListener("blur", () => { if (!composing) void save(); }, { signal });
  document.addEventListener("visibilitychange", () => { if (document.hidden) void save(); }, { signal });
  return {
    async finish() {
      const saved = save();
      setLocked(true);
      // 等最后一次写盘，服务失联时至多等一秒，仍然允许用户停止录音。
      return recording ? Promise.race([saved, new Promise<boolean>(resolve => setTimeout(() => resolve(false), 1000))]) : saved;
    },
    release() { setLocked(false); },
    dispose() {
      events.abort();
      if (store) store.onStatus = undefined;
      void save().then(ok => { if (!ok) toast(t("笔记尚未保存，请回到这场会议重试", "Notes not saved. Reopen this meeting to retry."), true); });
    },
  };
}
