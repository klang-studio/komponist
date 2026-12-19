const choices = document.querySelectorAll(".picker button");
choices.forEach(
  (choice) =>
    (choice.onclick = () => {
      for (const button of choices) {
        button.setAttribute("aria-pressed", button === choice);
        document.getElementById(button.getAttribute("aria-controls")).hidden =
          button !== choice;
      }
    }),
);

const views = document.querySelectorAll("[data-view]"),
  shots = document.querySelectorAll("#workspace .shot");
views.forEach(
  (button, i) =>
    (button.onclick = () => {
      views.forEach((item, j) => item.setAttribute("aria-pressed", j === i));
      shots.forEach((shot, j) => (shot.hidden = j !== i));
    }),
);
const dialog = document.querySelector("dialog");
document.querySelector("#enlarge").onclick = () => {
  const img = document.querySelector("#workspace .shot:not([hidden]) img");
  const expanded = dialog.querySelector(".shot");
  expanded.replaceChildren(img.cloneNode());
  const original = img.nextElementSibling;
  const copy = original.cloneNode();
  copy.removeAttribute("src");
  copy.classList.remove("playing");
  expanded.append(copy);
  observe(copy, original.currentTime);
  dialog.showModal();
  const viewport = dialog.querySelector(".wide");
  viewport.scrollTop = 0;
  viewport.scrollLeft = (viewport.scrollWidth - viewport.clientWidth) / 2;
};
dialog.onclick = (e) => {
  if (e.target === dialog) dialog.close();
};
dialog.addEventListener("close", () => {
  const copy = dialog.querySelector("video");
  if (copy) {
    const original = document.querySelector(
      "#workspace .shot:not([hidden]) video",
    );
    if (copy.readyState >= 2 && original.readyState >= 1)
      original.currentTime = copy.currentTime;
    observer.unobserve(copy);
    visible.delete(copy);
    copy.pause();
    copy.remove();
  }
  sync();
});
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
let reduceMotion = reduced.matches;
let paused = reduceMotion;
const motion = document.querySelector("#motion");
const visible = new Set();
// Rendered width can change when opening the workspace or switching displays.
function loadPreview(video) {
  const width = video.previousElementSibling.naturalWidth;
  const pixels = video.clientWidth * window.devicePixelRatio;
  const high =
    !video.dataset.standardOnly &&
    window.devicePixelRatio > 1 &&
    (!width || pixels > width);
  const base = "previews/" + video.dataset.clip;
  const src = base + (high ? "@2x.mp4" : ".mp4");
  if (video.getAttribute("src") === src) return;
  const time = video.currentTime;
  video.classList.remove("playing");
  video.src = src;
  if (time) video.currentTime = time;
}

function update(video) {
  const active =
    visible.has(video) &&
    !paused &&
    !document.hidden &&
    dialog.open === dialog.contains(video) &&
    video.isConnected;
  if (!active) {
    video.pause();
    return;
  }
  loadPreview(video);
  if (video.paused) video.play().catch(() => video.classList.remove("playing"));
}
function sync() {
  const label = paused ? "Play animations" : "Pause animations";
  motion.textContent = paused ? "▶" : "Ⅱ";
  motion.title = label;
  motion.setAttribute("aria-label", label);
  document.body.classList.toggle("paused", paused);
  if (reduced.matches) {
    document.querySelector("#cursor")?.setAttribute("visibility", "hidden");
    document
      .querySelectorAll("figure .on")
      .forEach((rect) => rect.classList.remove("on"));
  }
  document
    .querySelectorAll(".pause-link")
    .forEach((button) => (button.textContent = label));
  document.querySelectorAll("video").forEach(update);
}
const observer = new IntersectionObserver(
  (entries) => {
    for (const entry of entries) {
      if (entry.isIntersecting) visible.add(entry.target);
      else visible.delete(entry.target);
      update(entry.target);
    }
  },
  { threshold: 0.01 },
);
function observe(video, start = 0) {
  video.muted = true;
  if (start)
    video.addEventListener(
      "loadedmetadata",
      () => (video.currentTime = start),
      { once: true },
    );
  video.addEventListener("playing", () => video.classList.add("playing"));
  video.addEventListener("error", () => {
    video.classList.remove("playing");
    if (video.getAttribute("src")?.endsWith("@2x.mp4")) {
      video.dataset.standardOnly = "true";
      update(video);
    }
  });
  observer.observe(video);
}
document.querySelectorAll("video").forEach((video) => observe(video));
document.querySelectorAll("#motion,.pause-link").forEach((button) => {
  button.onclick = () => {
    paused = !paused;
    sync();
  };
});
reduced.onchange = (e) => {
  reduceMotion = e.matches;
  paused = reduceMotion;
  sync();
  start();
};
window.addEventListener("resize", () => visible.forEach(update));
document.addEventListener("visibilitychange", sync);
dialog.addEventListener("toggle", sync);
sync();

// Same FM shape as the Surf wavetable recipe in komponist-device-dsp.
const surface = document.querySelector("#surf");
const shapes = [];
function frame(p) {
  let path = "";
  for (let i = 0; i <= 280; i++) {
    const t = i / 280,
      phase = 2 * Math.PI * t;
    const x = 6 + 482 * t + 146 * p;
    const y = 188 - 118 * p - 61 * Math.sin(phase + 6 * p * Math.sin(phase));
    path += (i ? "L" : "M") + x.toFixed(1) + " " + y.toFixed(1);
  }
  return path;
}
for (let i = 31; i >= 0; i--) {
  const p = i / 31,
    line = document.createElementNS(surface.namespaceURI, "path");
  line.setAttribute("d", frame(p));
  line.style.setProperty("stroke", "hsl(" + (157 + 55 * p) + " 70% 65%)");
  line.setAttribute("stroke-width", "1.45");
  line.setAttribute("stroke-opacity", 0.5 + 0.32 * (1 - p));
  line.setAttribute("fill", "#101c31");
  line.setAttribute("fill-opacity", ".20");
  surface.append(line);
  shapes[i] = line;
}
const highlight = shapes[0].cloneNode();
highlight.setAttribute("fill", "none");
highlight.style.setProperty("stroke", "#c6ffef");
highlight.setAttribute("stroke-width", "3.2");
highlight.setAttribute("stroke-opacity", "1");
surface.append(highlight);
function draw(p) {
  highlight.setAttribute("d", frame(p));
}
let elapsed = 0,
  previous = 0;
draw(0.44);
function animate(time) {
  if (
    paused ||
    reduceMotion ||
    document.hidden ||
    surface.getBoundingClientRect().bottom < 0
  ) {
    previous = 0;
    return;
  }
  if (time - previous > 32) {
    if (previous) elapsed += Math.min(60, time - previous);
    previous = time;
    draw(0.5 + 0.43 * Math.sin(elapsed * 0.00067 - 0.14));
  }
  pending = requestAnimationFrame(animate);
}
let pending;
function start() {
  cancelAnimationFrame(pending);
  previous = 0;
  pending = requestAnimationFrame(animate);
}
const watch = new IntersectionObserver((entries) => {
  if (entries[0].isIntersecting) start();
  else cancelAnimationFrame(pending);
});
watch.observe(surface);
document.addEventListener("visibilitychange", start);
document
  .querySelectorAll("#motion,.pause-link")
  .forEach((b) => b.addEventListener("click", start));
