// Sorting and filtering for the page of many checklist runs
// (checkout_runs.rs puts this in it). Each run is a table body. Without
// scripts the page still shows every run. Written by Claude.
"use strict";
(() => {
  const table = document.querySelector("table.runs");
  const runs = [...table.tBodies];
  const words = runs.map((run) => run.textContent.toLowerCase());
  const search = document.querySelector("#search");
  const count = document.querySelector("#count");
  const picks = [...document.querySelectorAll(".tools select")];
  const heads = [...table.tHead.querySelectorAll("button")];
  // Q2 comes before Q10.
  const order = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

  function filter() {
    const wanted = search.value.toLowerCase().split(/\s+/).filter(Boolean);
    let shown = 0;
    runs.forEach((run, i) => {
      const fits = picks.every((p) => p.value === "*" || run.dataset[p.name] === p.value.slice(1));
      run.hidden = !(fits && wanted.every((word) => words[i].includes(word)));
      shown += run.hidden ? 0 : 1;
    });
    count.textContent = `${shown} of ${runs.length} runs`;
  }

  function sort(button) {
    const head = button.closest("th");
    const down = head.getAttribute("aria-sort") === "ascending";
    heads.forEach((b) => b.closest("th").removeAttribute("aria-sort"));
    head.setAttribute("aria-sort", down ? "descending" : "ascending");
    const key = button.name;
    const sorted = [...runs].sort((a, b) => {
      const [x, y] = [a.dataset[key], b.dataset[key]];
      // Those with nothing there go last, whichever way.
      if (!x || !y) return (x ? 0 : 1) - (y ? 0 : 1);
      return order.compare(x, y) * (down ? -1 : 1);
    });
    table.append(...sorted);
  }

  for (const pick of picks) {
    const values = new Set(runs.map((run) => run.dataset[pick.name]));
    for (const value of [...values].sort(order.compare)) {
      pick.append(new Option(value || "(none)", "=" + value));
    }
    pick.addEventListener("change", filter);
  }
  search.addEventListener("input", filter);
  heads.forEach((b) => b.addEventListener("click", () => sort(b)));
  const all = document.querySelector("#details");
  all.addEventListener("click", () => {
    const open = all.getAttribute("aria-pressed") !== "true";
    all.setAttribute("aria-pressed", open);
    all.textContent = open ? "Close all details" : "Open all details";
    table.querySelectorAll("details").forEach((d) => (d.open = open));
  });
  document.querySelector(".tools").hidden = false;
  filter();
})();
