// The northern sky, turning around the pole star. Positions are right ascension (hours), declination
// (degrees) and brightness (magnitude). Decoration only: the page is complete without it.
"use strict";
(() => {
  const FIGURES = [
    { stars: [[17.54, 86.59, 4.3], [16.77, 82.04, 4.2], [15.73, 77.79, 4.3], [14.85, 74.16, 2.1], [15.35, 71.83, 3], [16.29, 75.76, 4.9]], lines: [[-1, 0], [0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [5, 2]] }, // Little Bear
    { stars: [[11.06, 61.75, 1.8], [11.03, 56.38, 2.4], [11.9, 53.69, 2.4], [12.26, 57.03, 3.3], [12.9, 55.96, 1.8], [13.4, 54.93, 2.2], [13.79, 49.31, 1.9]], lines: [[0, 1], [1, 2], [2, 3], [3, 0], [3, 4], [4, 5], [5, 6]] }, // Plough
    { stars: [[0.15, 59.15, 2.3], [0.68, 56.54, 2.2], [0.95, 60.72, 2.2], [1.43, 60.24, 2.7], [1.91, 63.67, 3.4]], lines: [[0, 1], [1, 2], [2, 3], [3, 4]] }, // Cassiopeia
    { stars: [[21.31, 62.59, 2.5], [21.48, 70.56, 3.2], [23.66, 77.63, 3.2], [22.83, 66.2, 3.5], [22.18, 58.2, 3.4]], lines: [[0, 1], [1, 2], [2, 3], [3, 4], [4, 0], [1, 3]] }, // Cepheus
    { stars: [[17.94, 51.49, 2.2], [17.51, 52.3, 2.8], [17.89, 56.87, 3.8], [19.21, 67.66, 3.1], [17.15, 65.71, 3.2], [16.4, 61.51, 2.7], [15.42, 58.97, 3.3], [14.07, 64.38, 3.7], [12.56, 69.79, 3.9], [11.52, 69.33, 3.8]], lines: [[0, 1], [1, 2], [2, 0], [2, 3], [3, 4], [4, 5], [5, 6], [6, 7], [7, 8], [8, 9]] }, // Dragon
  ];
  const canvas = document.getElementById("sky"), button = document.getElementById("pause");
  const g = canvas.getContext("2d");
  if (!g) return;
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  const TURN = 2 * Math.PI / 900; // one turn in fifteen minutes
  let seed = 7;
  const random = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  const faint = Array.from({ length: 420 }, () => ({ a: random() * 2 * Math.PI, d: 4 + 116 * Math.sqrt(random()), m: 3.6 + 2.6 * random(), p: random() * 7, warm: random() < 0.15 }));
  let w = 0, h = 0, angle = 0.9, last = 0, running = false, paused = false, film = false;

  const size = () => {
    const r = Math.min(devicePixelRatio || 1, 2);
    w = innerWidth; h = innerHeight;
    canvas.width = w * r; canvas.height = h * r;
    g.setTransform(r, 0, 0, r, 0, 0);
    draw();
  };
  const radius = m => Math.max(0.7, 2.9 - 0.5 * m);

  function draw(time = 0) {
    const wide = w > 800, hero = Math.min(scrollY / h, 1);
    // The pole drifts up a little slower than the page, and the figures step back behind the text.
    const x = w * (wide ? 0.78 : 0.74), y = h * (wide ? 0.43 : 0.2) - scrollY * 0.06, scale = Math.max(w * 0.62, h) / 84;
    g.clearRect(0, 0, w, h);
    const at = (a, d) => [x + Math.cos(a) * d * scale, y - Math.sin(a) * d * scale];
    const trail = wide ? 0.16 : 0.1;
    const dot = (a, d, m, colour, alpha) => {
      const [sx, sy] = at(a, d), r = radius(m);
      if (sx < -60 || sy < -60 || sx > w + 60 || sy > h + 60) return;
      g.strokeStyle = g.fillStyle = colour;
      // A trail as on a long exposure, where the star has just been.
      g.globalAlpha = alpha * 0.26;
      g.lineWidth = r * 0.8;
      g.beginPath(); g.arc(x, y, d * scale, -a, -a + trail); g.stroke();
      g.globalAlpha = alpha;
      g.beginPath(); g.arc(sx, sy, r, 0, 7); g.fill();
    };
    for (const s of faint) dot(s.a + angle, s.d, s.m, s.warm ? "#f7dca8" : "#cfe3ea", (0.78 + 0.2 * Math.sin(time / 900 + s.p)) * (1 - 0.45 * hero));
    const strength = (wide ? 1 : 0.6) * (1 - 0.8 * hero);
    for (const f of FIGURES) {
      const p = i => i < 0 ? [x, y] : at(f.stars[i][0] * Math.PI / 12 + angle, 90 - f.stars[i][1]);
      g.strokeStyle = "#8ccbd8"; g.lineWidth = 1; g.globalAlpha = 0.3 * strength;
      g.beginPath();
      for (const [a, b] of f.lines) { g.moveTo(...p(a)); g.lineTo(...p(b)); }
      g.stroke();
      for (const [ra, dec, m] of f.stars) dot(ra * Math.PI / 12 + angle, 90 - dec, m - 0.9, "#eaf1f2", strength);
    }
    // The pole star is Northstar's logo and the only thing that stays where it is. The film has its own.
    if (document.getElementById("film")) { g.globalAlpha = 1; return; }
    const s = wide ? 34 : 22, c = s * 0.1;
    g.globalAlpha = 1 - 0.8 * hero; g.fillStyle = "#f4bc5e";
    g.beginPath(); g.moveTo(x, y - s);
    g.quadraticCurveTo(x + c, y - c, x + s, y); g.quadraticCurveTo(x + c, y + c, x, y + s);
    g.quadraticCurveTo(x - c, y + c, x - s, y); g.quadraticCurveTo(x - c, y - c, x, y - s);
    g.fill();
    g.globalAlpha = 1;
  }
  function frame(t) {
    if (!running) return;
    // Thirty pictures a second are plenty for this speed.
    if (t - last > 32) { angle += TURN * Math.min((t - last) / 1000, 0.1); last = t; draw(t); }
    requestAnimationFrame(frame);
  }
  function update() {
    const go = !paused && !film && !calm.matches && !document.hidden;
    if (go && !running) { running = true; last = performance.now(); requestAnimationFrame(frame); }
    running = go;
    button.hidden = calm.matches;
    button.textContent = paused ? "Let the stars move" : "Hold the stars still";
  }
  button.addEventListener("click", () => { paused = !paused; update(); });
  // The film covers this sky while it plays.
  document.addEventListener("film", e => { if (film !== e.detail) { film = e.detail; update(); } });
  calm.addEventListener("change", () => { update(); draw(); });
  document.addEventListener("visibilitychange", update);
  addEventListener("resize", size);
  addEventListener("scroll", () => { if (!running && !calm.matches) requestAnimationFrame(() => draw()); }, { passive: true });
  size();
  update();
})();
