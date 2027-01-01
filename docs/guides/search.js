// All lines are in the HTML. A search never leaves this page.
const en = document.documentElement.lang === "en";
const input = document.getElementById("keyword");
const controls = document.getElementById("controls");
const all = document.getElementById("all");
const list = document.getElementById("lines");
const count = document.getElementById("count");
const choices = controls.querySelectorAll("button");
const rows = Array.from(list.children, li => ({ li, text: li.querySelector("p").textContent }));

for (const [i, { li }] of rows.entries()) {
  const context = document.createElement("details");
  const label = document.createElement("summary");
  label.textContent = en ? "Context" : "看上下文";
  context.append(label);
  for (const n of [i - 1, i + 1]) {
    if (!rows[n]) continue;
    const line = document.createElement("p");
    const { li: other, text } = rows[n];
    line.textContent = [other.querySelector("time").textContent, other.querySelector("b").textContent, text].join(" · ");
    context.append(line);
  }
  li.append(context);
}

function filterLines() {
  const word = input.value.trim().toLowerCase();
  let hits = 0;
  for (const { li, text } of rows) {
    const at = text.toLowerCase().indexOf(word);
    li.hidden = at === -1;
    if (li.hidden) continue;
    hits++;
    const context = li.querySelector("details");
    context.open = false;
    context.hidden = !word;
    const line = li.querySelector("p");
    line.textContent = text;
    if (word) {
      const mark = document.createElement("mark");
      mark.textContent = text.slice(at, at + word.length);
      line.replaceChildren(text.slice(0, at), mark, text.slice(at + word.length));
    }
  }
  for (const button of choices) {
    button.setAttribute("aria-pressed", String(word === button.value));
  }
  count.textContent = en
    ? (hits ? hits + (hits === 1 ? " line" : " lines") : "No matches. Try “email” or show all lines.")
    : (hits ? "共 " + hits + " 句" : "没找到。试试「邮箱」，或者点「看全部」。");
}

for (const button of choices) {
  button.addEventListener("click", () => {
    input.value = button.value;
    filterLines();
  });
}
input.addEventListener("input", filterLines);
window.addEventListener("pageshow", filterLines);
filterLines();
all.before(list);
all.hidden = true;
controls.hidden = false;
