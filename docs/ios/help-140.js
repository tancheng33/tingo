(() => {
  "use strict";

  const sections = [...document.querySelectorAll("article section")];
  const links = [...document.querySelectorAll(".topics a")];
  const alternate = document.querySelector("[data-language]");
  const input = document.getElementById("find");

  // Only published questions are indexed. Search terms never leave this page.
  if (input) {
    const normalize = text => text.normalize("NFKC").toLowerCase()
      .replace(/[-‐‑–’']/g, "").replace(/\s+/g, " ").trim();
    const questions = [...document.querySelectorAll("details")].map(node => ({
      node,
      text: normalize(node.textContent + " " + node.dataset.terms),
      initial: node.open
    }));
    const search = input.closest(".search");
    const clear = document.getElementById("clear");
    const feedback = document.querySelector(".feedback");
    const matches = document.getElementById("matches");
    const hint = document.getElementById("hint");
    const reset = document.getElementById("reset");
    let filtering = false;
    const fullHint = input.placeholder;
    if ("ResizeObserver" in window) {
      const fitHint = () => {
        const room = input.clientWidth / parseFloat(getComputedStyle(input).fontSize);
        input.placeholder = room < 13 ? input.dataset.compact : fullHint;
      };
      new ResizeObserver(fitHint).observe(input);
    }

    function filter() {
      const query = normalize(input.value);
      const words = query.split(" ");
      let count = 0;
      for (const entry of questions) {
        if (query && !filtering) entry.initial = entry.node.open;
        entry.node.hidden = !words.every(word => entry.text.includes(word));
        if (!entry.node.hidden) count++;
        if (filtering && !query) entry.node.open = entry.initial;
      }
      if (query && count === 1) {
        questions.find(entry => !entry.node.hidden).node.open = true;
      }
      for (const section of sections) {
        if (section.id !== "support") {
          section.hidden = !section.querySelector("details:not([hidden])");
        }
      }
      filtering = Boolean(query);
      clear.hidden = !input.value;
      search.querySelector("kbd").hidden = !clear.hidden;
      feedback.hidden = !filtering;
      hint.hidden = count !== 0;
      matches.textContent = count === 0 ? matches.dataset.empty
        : count === 1 ? matches.dataset.one
        : matches.dataset.count.replace("$", String(count));
      updateTopic();
    }

    function clearFilter() {
      input.value = "";
      filter();
    }

    input.addEventListener("input", event => {
      if (!event.isComposing) filter();
    });
    input.addEventListener("compositionend", filter);
    for (const button of [clear, reset]) {
      button.addEventListener("click", () => {
        clearFilter();
        input.focus();
      });
    }
    document.addEventListener("keydown", event => {
      if (event.isComposing || event.metaKey || event.ctrlKey || event.altKey) return;
      if (event.key === "/" && event.target !== input) {
        event.preventDefault();
        input.focus();
      } else if (event.key === "Enter" && event.target === input && filtering) {
        event.preventDefault();
        const first = document.querySelector("details:not([hidden])");
        if (first) {
          first.open = true;
          first.querySelector("summary").focus();
          first.scrollIntoView({ block: "start" });
        } else {
          reset.focus();
        }
      } else if (event.key === "Escape" && event.target === input) {
        if (input.value) {
          event.preventDefault();
          clearFilter();
        } else {
          input.blur();
        }
      }
    });
    links.forEach(link => link.addEventListener("click", clearFilter));
    window.addEventListener("hashchange", clearFilter);
    window.addEventListener("pageshow", filter);
    search.hidden = false;
    filter();
  }

  function followAnchor() {
    const target = document.getElementById(location.hash.slice(1));
    if (target?.matches("details")) {
      target.open = true;
      target.scrollIntoView({ block: "start" });
    }
    // Equivalent sections have the same ID in both languages.
    alternate.hash = target?.matches("section, details") ? target.id : "";
    updateTopic();
  }

  function updateTopic() {
    const visible = sections.filter(section => !section.hidden);
    const end = window.scrollY + innerHeight >= document.documentElement.scrollHeight - 2;
    let current = visible[0];
    for (const part of visible) {
      if (end || part.getBoundingClientRect().top <= 72) current = part;
    }
    for (const link of links) {
      if (link.hash === "#" + current.id) link.setAttribute("aria-current", "location");
      else link.removeAttribute("aria-current");
    }
  }

  window.addEventListener("hashchange", followAnchor);
  window.addEventListener("scroll", updateTopic, { passive: true });
  window.addEventListener("resize", updateTopic);
  document.addEventListener("toggle", updateTopic, true);
  followAnchor();
})();
