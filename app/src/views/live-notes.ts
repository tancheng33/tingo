/* 实时纪要：最上面是「正在聊」，下面是决定和待办，再往下是已经聊过的话题（一行一个，点开看要点）。
   每次更新只动变了的地方：没变的节点原样留着，展开的话题不会收起，正在看的那行不会跳。 */

import { esc, fmt } from "../dom";
import { t } from "../i18n";

interface Item {
  id: number;
  text: string;
  ms?: number;
}
interface Todo extends Item {
  owner?: string;
  due?: string;
}
interface Topic {
  id: number;
  title: string;
  start_ms: number;
  gist: string;
  points: Item[];
}
export interface LiveData {
  now: Topic | null;
  past: Topic[];
  decisions: Item[];
  todos: Todo[];
}

/** 决定、待办各先显示最近这么多条，更早的收起来 */
const SHOWN = 5;

const ts = (ms?: number): string => (ms === undefined ? "" : ` <button class="ts" data-ms="${ms}">${fmt(ms)}</button>`);

interface Row {
  key: string;
  html: string;
}

const itemRow = (kind: string, i: Item, extra = ""): Row => ({ key: `${kind}${i.id}`, html: `<span>${esc(i.text)}</span>${extra}${ts(i.ms)}` });

const todoRow = (i: Todo): Row => {
  const who = [i.owner, i.due].filter(Boolean).map((x) => esc(x!)).join(" · ");
  return itemRow("t", i, who && ` <small>${who}</small>`);
};

/** 让 `box` 里的行和 `rows` 一致：按 key 找回原来的节点，内容变了的和新来的闪一下 */
function sync(box: Element, rows: Row[], tag: string, cls: string, flash: boolean): void {
  const old = new Map(Array.from(box.children, (el) => [(el as HTMLElement).dataset.k, el as HTMLElement]));
  const keys = new Set(rows.map((r) => r.key));
  old.forEach((el, k) => keys.has(k!) || el.remove());
  rows.forEach((row, i) => {
    let el = old.get(row.key);
    if (!el) {
      el = document.createElement(tag);
      el.dataset.k = row.key;
      el.className = cls;
      el.onanimationend = (e) => (e.currentTarget as HTMLElement).classList.remove("fresh");
    }
    if (el.dataset.html !== row.html) {
      el.dataset.html = row.html;
      el.innerHTML = row.html;
      if (flash) {
        el.classList.remove("fresh");
        void el.offsetWidth;
        el.classList.add("fresh");
      }
    }
    if (box.children[i] !== el) box.insertBefore(el, box.children[i] ?? null);
  });
}

function syncList(root: Element, name: string, rows: Row[], flash: boolean): void {
  const sec = root.querySelector<HTMLElement>(`[data-sec="${name}"]`)!;
  sec.hidden = !rows.length;
  const cut = Math.max(0, rows.length - SHOWN);
  const older = sec.querySelector<HTMLElement>("details")!;
  older.hidden = !cut;
  older.querySelector("summary")!.textContent = t(`更早的 ${cut} 条`, `${cut} earlier`);
  sync(older.querySelector("ul")!, rows.slice(0, cut), "li", "", false);
  sync(sec.querySelector(":scope > ul")!, rows.slice(cut), "li", "", flash);
}

function skeleton(): string {
  const list = (name: string, title: string) =>
    `<section class="ln-list" data-sec="${name}" hidden><h3>${title}</h3><details class="ln-older" hidden><summary></summary><ul></ul></details><ul></ul></section>`;
  return `
    <section class="ln-now" data-sec="now">
      <div class="ln-label"><span class="live-dot"></span>${t("正在聊", "Now")}</div>
      <div class="ln-head"></div>
      <ul></ul>
    </section>
    ${list("decisions", t("决定", "Decisions"))}
    ${list("todos", t("待办", "Action items"))}
    <section class="ln-past" data-sec="past" hidden><h3>${t("已经聊过", "Covered so far")}</h3><div></div></section>`;
}

export function patchLiveNotes(root: HTMLElement, d: LiveData, scroller: HTMLElement): void {
  const flash = !!root.firstElementChild;
  if (!flash) root.innerHTML = skeleton();
  // 正在看的那一行：更新后把它放回原来的高度
  const top = scroller.getBoundingClientRect().top;
  const anchor =
    scroller.scrollTop > 0 && root.offsetParent
      ? Array.from(root.querySelectorAll<HTMLElement>("[data-k]")).find((el) => el.offsetParent && el.getBoundingClientRect().top >= top + 100)
      : undefined;
  const before = anchor?.getBoundingClientRect().top ?? 0;

  const now = root.querySelector<HTMLElement>('[data-sec="now"]')!;
  now.hidden = !d.now;
  if (d.now) {
    const n = d.now;
    sync(now.querySelector(".ln-head")!, [{ key: `n${n.id}`, html: `<h2>${esc(n.title)}${ts(n.start_ms)}</h2>${n.gist ? `<p>${esc(n.gist)}</p>` : ""}` }], "div", "", false);
    sync(now.querySelector("ul")!, n.points.map((p) => itemRow("p", p)), "li", "", flash);
  }
  syncList(root, "decisions", d.decisions.map((x) => itemRow("d", x)), flash);
  syncList(root, "todos", d.todos.map(todoRow), flash);

  const past = root.querySelector<HTMLElement>('[data-sec="past"]')!;
  past.hidden = !d.past.length;
  const box = past.querySelector("div")!;
  const open = new Set(Array.from(box.querySelectorAll<HTMLDetailsElement>("details[open]"), (el) => el.parentElement!.dataset.k));
  const rows = d.past.map((x) => {
    const head = `<time>${fmt(x.start_ms)}</time><span><b>${esc(x.title)}</b>${x.gist ? `<em>${esc(x.gist)}</em>` : ""}</span>`;
    const points = x.points.map((p) => `<li>${esc(p.text)}${ts(p.ms)}</li>`).join("");
    return { key: `s${x.id}`, html: `<details><summary>${head}</summary><ul>${points}<li class="ln-jump"><button class="ts" data-ms="${x.start_ms}">${t("看这段转写", "Go to transcript")}</button></li></ul></details>` };
  });
  sync(box, rows, "div", "ln-topic", flash);
  // 合并后内容变了的话题重画过，原来展开着的继续展开
  open.forEach((k) => box.querySelector(`[data-k="${k}"] > details`)?.setAttribute("open", ""));

  if (anchor?.isConnected && anchor.offsetParent) scroller.scrollTop += anchor.getBoundingClientRect().top - before;
}
