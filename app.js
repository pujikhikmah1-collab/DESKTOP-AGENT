const apps = [
  { name: "Berkas", category: "Produktivitas", icon: "files", keywords: "file folder dokumen", color: "#d8c178", tint: "rgba(216, 193, 120, .13)" },
  { name: "Catatan", category: "Produktivitas", icon: "notes", keywords: "notes tulis memo", color: "#c5e486", tint: "rgba(197, 228, 134, .12)" },
  { name: "Kalender", category: "Produktivitas", icon: "calendar", keywords: "tanggal jadwal agenda", color: "#e5a89a", tint: "rgba(229, 168, 154, .12)" },
  { name: "Terminal", category: "Sistem", icon: "terminal", keywords: "command shell kode", color: "#a7c7ed", tint: "rgba(167, 199, 237, .12)" },
  { name: "Pengaturan", category: "Sistem", icon: "settings", keywords: "setelan konfigurasi system", color: "#c9b2e8", tint: "rgba(201, 178, 232, .12)" },
  { name: "Musik", category: "Hiburan", icon: "music", keywords: "audio lagu player", color: "#e5a2c6", tint: "rgba(229, 162, 198, .12)" },
  { name: "Kamera", category: "Kreatif", icon: "camera", keywords: "foto video", color: "#8fd1c5", tint: "rgba(143, 209, 197, .12)" },
  { name: "Jelajah", category: "Internet", icon: "browser", keywords: "browser web internet", color: "#a8c9ec", tint: "rgba(168, 201, 236, .12)" },
];

const form = document.querySelector(".search");
const input = document.querySelector("#app-search");
const results = document.querySelector("#app-results");
const grid = document.querySelector("#app-grid");
const resultCount = document.querySelector("#results-count");
const emptyState = document.querySelector("#empty-state");
const helper = document.querySelector("#search-helper");
const clearButton = document.querySelector(".clear-search");
const launchMessage = document.querySelector("#launch-message");

function getMatches(query) {
  const normalizedQuery = query.trim().toLocaleLowerCase("id");
  if (!normalizedQuery) return [];

  return apps.filter((app) =>
    `${app.name} ${app.category} ${app.keywords}`
      .toLocaleLowerCase("id")
      .includes(normalizedQuery),
  );
}

function renderResults() {
  const query = input.value.trim();
  const matchingApps = getMatches(query);
  const hasQuery = query.length > 0;

  results.hidden = !hasQuery;
  input.setAttribute("aria-expanded", String(hasQuery));
  clearButton.hidden = !hasQuery;
  helper.classList.toggle("is-hidden", hasQuery);
  launchMessage.textContent = "";
  resultCount.textContent = `${matchingApps.length} ditemukan`;
  emptyState.hidden = matchingApps.length > 0;
  grid.replaceChildren();

  for (const app of matchingApps) {
    const button = document.createElement("button");
    button.className = "app-result";
    button.type = "button";
    button.style.setProperty("--icon-color", app.color);
    button.style.setProperty("--icon-bg", app.tint);
    button.setAttribute("aria-label", `Buka ${app.name}`);

    const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    icon.setAttribute("aria-hidden", "true");
    const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
    use.setAttribute("href", `#icon-${app.icon}`);
    icon.append(use);

    const iconBox = document.createElement("span");
    iconBox.className = "app-icon";
    iconBox.append(icon);

    const copy = document.createElement("span");
    copy.className = "app-copy";

    const name = document.createElement("span");
    name.className = "app-name";
    name.textContent = app.name;

    const category = document.createElement("span");
    category.className = "app-category";
    category.textContent = app.category;
    copy.append(name, category);

    const arrow = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    arrow.setAttribute("class", "result-arrow");
    arrow.setAttribute("aria-hidden", "true");
    const arrowUse = document.createElementNS("http://www.w3.org/2000/svg", "use");
    arrowUse.setAttribute("href", "#icon-arrow");
    arrow.append(arrowUse);

    button.append(iconBox, copy, arrow);
    button.addEventListener("click", () => {
      launchMessage.textContent = `${app.name} dipilih`;
      input.focus();
    });
    grid.append(button);
  }
}

form.addEventListener("submit", (event) => {
  event.preventDefault();
  const firstResult = grid.querySelector(".app-result");
  if (firstResult) firstResult.click();
});

input.addEventListener("input", renderResults);

clearButton.addEventListener("click", () => {
  input.value = "";
  renderResults();
  input.focus();
});

document.addEventListener("keydown", (event) => {
  if (event.key === "/" && document.activeElement !== input) {
    event.preventDefault();
    input.focus();
  }

  if (event.key === "Escape" && document.activeElement === input) {
    input.value = "";
    renderResults();
    input.blur();
  }
});
