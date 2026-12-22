// The film on the home page: 30 seconds, drawn with WebGL 2, without any library or outside artwork.
// film.py opens this page in a hidden browser, which sends back pictures and sound. See README.md.
"use strict";
const Q = new URLSearchParams(location.search), num = (k, d) => Q.has(k) ? +Q.get(k) : d, BARE = Q.has("bare"); // bare: only the sky, without avatar and launcher

const W = num("w", 1920), H = num("h", 1080), FPS = num("fps", 60), SUB = num("sub", 8), PHONE = Q.get("end") === "phone";
const LENGTH = 30;

// ---------------------------------------------------------------- small maths
const V = { add: (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]], sub: (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], mul: (a, k) => [a[0] * k, a[1] * k, a[2] * k], dot: (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], cross: (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], len: a => Math.hypot(a[0], a[1], a[2]), norm: a => V.mul(a, 1 / (V.len(a) || 1)), mix: (a, b, k) => a.map((x, i) => x + (b[i] - x) * k) };
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), lerp = (a, b, k) => a + (b - a) * k;
const step = (a, b, x) => { const k = clamp((x - a) / (b - a)); return k * k * (3 - 2 * k); };
const out = k => 1 - Math.pow(1 - clamp(k), 3);
const pulse = (t, at, fall) => t < at ? 0 : Math.exp(-(t - at) / fall);
const rng = s => () => (s = s * 16807 % 2147483647) / 2147483647;
const hex = s => [1, 3, 5].map(i => Math.pow(parseInt(s.substr(i, 2), 16) / 255, 2.2));
const M = {
  id: () => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1],
  mul(...m) { return m.reduce((a, b) => { const r = new Array(16); for (let c = 0; c < 4; c++) for (let i = 0; i < 4; i++) r[c * 4 + i] = a[i] * b[c * 4] + a[4 + i] * b[c * 4 + 1] + a[8 + i] * b[c * 4 + 2] + a[12 + i] * b[c * 4 + 3]; return r; }); },
  move: (x, y, z) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1],
  size: (x, y = x, z = x) => [x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0, 0, 0, 0, 1],
  rx: a => { const c = Math.cos(a), s = Math.sin(a); return [1, 0, 0, 0, 0, c, s, 0, 0, -s, c, 0, 0, 0, 0, 1]; },
  ry: a => { const c = Math.cos(a), s = Math.sin(a); return [c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 0, 0, 0, 1]; },
  rz: a => { const c = Math.cos(a), s = Math.sin(a); return [c, s, 0, 0, -s, c, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]; },
  at: (m, p) => [0, 1, 2].map(i => m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i]),
};

// ---------------------------------------------------------------- the story and its times, in seconds
//  0 on Earth   4.2 crouch   4.9 jump   6.5 clouds   8 space   12 first star ... 20.75 last star
// 21 the Northstar   25 last jump   26.1 through its centre   27.7 the star opens into the launcher   29 at rest
const CROUCH = 4.1, JUMP = 4.9, GO = 25.0, THROUGH = 26.1, OPENS = 27.65, RESTS = 28.95;
const UNIT = 0.35, GAPS = [3, 2, 3, 3, 2, 3, 3, 2, 4], LAST = GAPS.length; // the music runs on the same small beats
const LAND = [12]; for (const g of GAPS) LAND.push(LAND[LAND.length - 1] + g * UNIT);
const LEAVE = GAPS.map((g, i) => LAND[i] + { 2: 0.28, 3: 0.46, 4: 0.5 }[g]);
const ARCS = [1.3, 0.9, 2.0, 1.2, 1.3, 1.1, 2.4, 0.8, 3.4]; // how high each jump rises above its path
const STARS = [[-2.6, 12, -10], [3.5, 13.4, -16], [-2.2, 17.2, -20.5], [5.4, 18.0, -28], [-4.9, 21.8, -33], [2.7, 26.4, -37], [-5.8, 27.6, -45.5], [3.9, 32.4, -50.5], [-2.9, 37.0, -56], [0, 39.6, -64.5]];
const LIT = STARS.map((_, i) => 9.5 + 0.2 * i);          // the path appears during the climb
const NORTH = [0, 52.2, -83.5], NORTH_R = 11;
const north = t => ({ scale: NORTH_R * (0.17 + 0.83 * Math.pow(step(8.5, 20.8, t), 1.4)), glow: (0.85 + 0.05 * Math.sin(t * 2.6) + 0.04 * Math.sin(t * 4.3 + 1)) * lerp(1, 0.9, step(8, 12, t)) + 0.45 * step(20.8, 25.5, t) });

// Earth is a ball of this size. "climb" is how far the land lies below the place where the story is told.
const RADIUS = 6000, climb = t => { const s = Math.max(0, t - JUMP), g = 26 * s + 34 * s * s; return 12000 * (1 - Math.exp(-g / 12000)); };
const BELOW = V.norm([-0.66, -0.56, -0.28]); // later Earth stands to the left and below, so that the whole journey fits into one picture
const earth = t => V.mul(V.norm(V.mix([0, -1, 0], BELOW, step(12, 21.5, t))), RADIUS + climb(t));

// Smooth lines through given points. They never swing past a point.
function flow(keys, t) {
  const n = keys.length; let i = 0; while (i < n - 2 && t > keys[i + 1][0]) i++;
  const a = keys[i], b = keys[i + 1], h = b[0] - a[0], u = clamp((t - a[0]) / h), uu = u * u, v = 1 - u, vv = v * v, r = [];
  const bend = (k, j) => { if (k === 0 || k === n - 1) return 0; const p = keys[k - 1], q = keys[k], s = keys[k + 1], g = q[0] - p[0], w = s[0] - q[0], d = (q[j] - p[j]) / g, e = (s[j] - q[j]) / w; return d * e <= 0 ? 0 : 3 * (g + w) / ((2 * w + g) / d + (w + 2 * g) / e); };
  for (let j = 1; j < a.length; j++) r.push((1 + 2 * u) * vv * a[j] + u * vv * h * bend(i, j) + uu * (3 - 2 * u) * b[j] - uu * v * h * bend(i + 1, j));
  return r;
}

// ---------------------------------------------------------------- the avatar: where it is and how it holds itself
const DECK = 0.15, top = i => V.add(STARS[i], [0, DECK, 0]), FRONT = V.add(STARS[LAST], [0, DECK, -1.0]);
const heading = (a, b) => Math.atan2(-(b[0] - a[0]), -(b[2] - a[2]));
const boost = s => 1 - Math.pow(1 - clamp(s), 1.6); // most of the way is covered at once
const arc = (a, b, h, s) => { const p = V.mix(a, b, s); p[1] += h * 4 * s * (1 - s); return p; };
const CLIMB = [[JUMP, [0, 0, 0], [0, 15, 0]], [6.0, [0, 6.8, -0.4], [0, 2.4, -0.5]], [8.5, [0.2, 11, -2], [0.1, 1.6, -0.9]], [10.8, [-1.0, 15, -6.2], [-0.8, 0.9, -2.6]], [LAND[0], top(0), [-1.4, -5, -3.4]]]; // time, place, speed
function place(t) {
  if (t <= JUMP) return [0, 0, 0];
  if (t < LAND[0]) { let i = 0; while (t > CLIMB[i + 1][0]) i++; const [ta, a, va] = CLIMB[i], [tb, b, vb] = CLIMB[i + 1], h = tb - ta, u = (t - ta) / h, v = 1 - u; return [0, 1, 2].map(j => (1 + 2 * u) * v * v * a[j] + u * v * v * h * va[j] + u * u * (3 - 2 * u) * b[j] - u * u * v * h * vb[j]); }
  for (let i = 0; i < LAST; i++) { if (t < LEAVE[i]) return top(i); if (t < LAND[i + 1]) return arc(top(i), top(i + 1), ARCS[i], boost((t - LEAVE[i]) / (LAND[i + 1] - LEAVE[i]))); }
  if (t < GO) return V.mix(top(LAST), FRONT, step(23.2, 24.0, t));
  const s = (t - GO) / (THROUGH - GO), goal = V.add(NORTH, [0, -0.95, 0]);
  return s < 1 ? arc(FRONT, goal, 2.0, 0.6 * s + 0.4 * s * s) : V.add(goal, [0, 0.35 * step(0, 1, t - THROUGH), flow(DIVE, t)[0] - flow(DIVE, THROUGH)[0] + 2.9 * step(THROUGH, 26.75, t) - 30 * Math.pow(clamp((t - 27.1) / 0.7), 2)]);
}
const turnTo = (a, b, k) => { let d = (b - a) % (2 * Math.PI); if (d > Math.PI) d -= 2 * Math.PI; if (d < -Math.PI) d += 2 * Math.PI; return a + d * k; };
const blend = (a, b, k) => { const r = {}; for (const n in a) r[n] = lerp(a[n], b[n] ?? a[n], k); return r; };
const reachOf = (thigh, knee) => 6 * Math.cos(thigh) + 6 * Math.cos(thigh + knee);
const STILL = { legL: 0, legR: 0, armL: 0, armR: 0, outL: 0.07, outR: 0.07, headYaw: 0, headUp: 0, lean: 0, low: 0, kneeL: 0, kneeR: 0, elbowL: 0.12, elbowR: 0.12, twist: 0, hop: 0 };
function bearing(t) {
  const dir = i => i < 0 ? heading([-1, 0, -6.2], STARS[0]) : i < LAST ? heading(STARS[i], STARS[i + 1]) : 0;
  if (t < LAND[0]) return turnTo(0, dir(-1), step(9.8, 11.3, t));
  let i = 0; while (i < LAST && t >= LAND[i + 1]) i++;
  return turnTo(dir(i - 1), dir(i), step(LAND[i] + 0.03, (i < LAST ? LEAVE[i] : LAND[i] + 0.5) + 0.06, t));
}
function pose(t) {
  const breath = Math.sin(t * 2.1);
  let p = { ...STILL, armL: 0.05 * breath, armR: -0.04 * breath, outL: 0.09 + 0.015 * breath, outR: 0.09 + 0.015 * breath, legL: 0.05, legR: -0.05, headUp: 0.2 + 0.28 * step(1.2, 2.8, t) };
  const leap = (from, to, k, pace = [0, 0.16, 0.35, 0.62, 0.72, 0.93]) => {
    if (t < from - 0.2 || t > to + 0.34) return;
    const s = (t - from) / (to - from), side = k % 2 ? 1 : -1;
    const crouch = { legL: 0.85, legR: 0.45, kneeL: -1.35, kneeR: -1.2, armL: -0.85, armR: -0.85, elbowL: 0.5, elbowR: 0.5, twist: 0, hop: 0, outL: 0.25, outR: 0.25, lean: 0.42, low: 0.35, headUp: 0.3, headYaw: 0 };
    const rise = { kneeL: side > 0 ? -0.15 : -0.95, kneeR: side > 0 ? -0.95 : -0.15, elbowL: side > 0 ? 0.05 : 0.5, elbowR: side > 0 ? 0.5 : 0.05, twist: 0, hop: 0, legL: -0.25 - side * 0.2, legR: -0.25 + side * 0.2, armL: side > 0 ? 2.85 : -0.5, armR: side > 0 ? -0.5 : 2.85, outL: 0.14, outR: 0.14, lean: 0.2, low: 0, headUp: 0.5, headYaw: 0 };
    const glide = { ...rise, legL: -0.3 + side * 0.3, legR: -0.3 - side * 0.3, outL: 0.35, outR: 0.35, headUp: 0.35 };
    const reach = { legL: 0.75, legR: 0.5, kneeL: -0.6, kneeR: -0.75, elbowL: 0.25, elbowR: 0.25, twist: 0, hop: 0, armL: 0.9, armR: 0.9, outL: 0.8, outR: 0.8, lean: -0.06, low: 0, headUp: -0.3, headYaw: 0 };
    const landed = { legL: 0.95, legR: 0.6, kneeL: -1.5, kneeR: -1.35, elbowL: 0.4, elbowR: 0.4, twist: 0, hop: 0, armL: 0.35, armR: 0.35, outL: 0.65, outR: 0.65, lean: 0.38, low: 0.35, headUp: 0.1, headYaw: 0 };
    p = blend(p, crouch, step(from - 0.2, from - 0.05, t));
    p = blend(p, rise, step(pace[0], pace[1], s)); p = blend(p, glide, step(pace[2], pace[3], s)); p = blend(p, reach, step(pace[4], pace[5], s));
    p = blend(p, landed, step(to - 0.02, to + 0.07, t)); p = blend(p, STILL, step(to + 0.09, to + 0.34, t));
  };
  if (t < LAND[0] + 0.34) {
    // Down on one knee, the right fist on the ground, the head low. It looks up just before the start.
    const kneel = { legL: 1.4, legR: -0.12, kneeL: -1.5, kneeR: -1.7, armR: 1.12, armL: -0.75, elbowR: 0, elbowL: 0.5, outR: 0.02, outL: 0.35, lean: 1.08, low: 0.12, headUp: lerp(-0.5, 0.35, step(JUMP - 0.28, JUMP - 0.02, t)), headYaw: 0, twist: 0, hop: 0 };
    // Straight up like an arrow: one fist ahead, the other arm at the side, the legs together.
    const hum = 0.02 * Math.sin(t * 31), fly = { legL: -0.06 + hum, legR: 0.16 - hum, kneeL: -0.06, kneeR: -0.62, armR: 3.0 + hum, armL: -0.12, elbowR: 0.02, elbowL: 0.3, outR: -0.1, outL: 0.2, lean: 0.04, low: 0, headUp: 0.35, headYaw: 0, twist: -0.14, hop: 0 };
    // Above the Earth it slows down and opens its arms wide.
    const w = Math.sin(t * 1.5), x = Math.cos(t * 1.2), open = { legL: 0.02 + 0.04 * w, legR: 0.2 - 0.04 * x, kneeL: -0.14 - 0.04 * w, kneeR: -0.62 + 0.05 * x, armL: -0.22, armR: -0.22, elbowL: 0.12, elbowR: 0.12, outL: 1.5 + 0.05 * x, outR: 1.5 + 0.05 * w, lean: -0.13, low: 0, headUp: 0.42, headYaw: 0, twist: 0, hop: 0 };
    p = blend(p, kneel, step(CROUCH, CROUCH + 0.42, t));
    const keep = p; leap(JUMP, LAND[0], 0, [0, 0.02, 0.1, 0.2, 0.9, 0.985]);
    if (t < JUMP) p = keep;
    else { p = blend(p, fly, step(JUMP, JUMP + 0.16, t) * (1 - step(10.9, 11.5, t))); p = blend(p, open, step(7.5, 8.7, t) * (1 - step(10.6, 11.4, t))); }
  }
  for (let i = 0; i < LAST; i++) if (t >= LAND[i] + 0.1 && t <= LAND[i + 1] + 0.34) leap(LEAVE[i], LAND[i + 1], i + 1);
  if (t > LAND[LAST] + 0.3) {
    const walk = step(23.1, 23.25, t) * (1 - step(23.85, 24.05, t)), a = Math.sin((t - 23.2) * 11), lift = Math.cos((t - 23.2) * 11) * walk;
    p = { ...STILL, kneeL: -0.8 * Math.max(0, lift), kneeR: -0.8 * Math.max(0, -lift), elbowL: 0.12 + 0.25 * walk, elbowR: 0.12 + 0.25 * walk, legL: 0.5 * a * walk, legR: -0.5 * a * walk, armL: -0.45 * a * walk + 0.03 * breath, armR: 0.45 * a * walk - 0.03 * breath, headUp: 0.5 * step(21, 22, t) };
    const open = step(21.6, 22.6, t) * (1 - step(23.0, 23.3, t)); p.outL = p.outR = 0.07 + 0.32 * open; p.armL += 0.22 * open; p.armR += 0.22 * open; // towards the light
    p = blend(p, { legL: 1.1, legR: 0.8, kneeL: -1.8, kneeR: -1.65, armL: -1.1, armR: -1.1, elbowL: 0.35, elbowR: 0.35, outL: 0.28, outR: 0.28, lean: 0.6, low: 0.3, headUp: 0.5 }, step(24.3, 24.8, t));
    p = blend(p, { armL: 2.75, armR: 2.6, outL: 0.2, outR: 0.2, legL: 0.3, legR: -0.35, kneeL: -0.9, kneeR: -0.2, elbowL: 0.05, elbowR: 0.1, lean: 0.35, low: 0, headUp: 0.5 }, step(GO, GO + 0.16, t));
    p = blend(p, { legL: -0.12 + 0.12 * Math.sin(t * 9), legR: -0.12 - 0.12 * Math.sin(t * 9), kneeL: -0.15, kneeR: -0.15, armL: 2.95, armR: 2.95, lean: 0.1 }, step(THROUGH - 0.1, THROUGH + 0.4, t));
  }
  return p;
}
const airborne = t => { for (let i = 0; i < LAST; i++) if (t > LEAVE[i] && t < LAND[i + 1]) return [i, (t - LEAVE[i]) / (LAND[i + 1] - LEAVE[i])]; return [-1, 0]; };
const PITCH = [[JUMP, 0], [5.6, -0.10], [7.3, -0.16], [8.8, 0.10], [10.4, 0.06], [11.3, -0.08], [12, 0]];
function tip(t) { // forward and backward turn of the whole body
  if (t < LAND[0]) return flow(PITCH, t)[0];
  if (t > THROUGH - 0.4) return -0.42 * step(THROUGH - 0.4, THROUGH + 0.35, t);
  const [i, f] = airborne(t); if (i < 0) return 0;
  const s = clamp((f - 0.1) / 0.72), roll = i === LAST - 1 ? -2 * Math.PI * s * s * (3 - 2 * s) : 0; // one somersault, on the longest jump
  return roll - 0.6 * Math.pow(Math.sin(Math.PI * Math.pow(f, 0.6)), 1.2);
}

// ---------------------------------------------------------------- the camera
const bell = Array.from({ length: 13 }, (_, i) => { const x = (i - 6) / 6; return [x, Math.exp(-x * x * 3)]; });
const average = (f, t, wide) => { let s = null, n = 0; for (const [x, w] of bell) { const v = f(t + x * wide); s = s ? s.map((a, i) => a + v[i] * w) : v.map(a => a * w); n += w; } return s.map(a => a / n); };
// Time, then camera and aim (both seen from the avatar), then the angle of view.
const SHOTS = [
  [0, 3.3, 0.85, 7.6, -1.2, 3.7, -9, 50], [3.3, 2.5, 0.75, 5.4, -0.8, 3.1, -8, 50],                               // on Earth
  [4.55, 3.5, 0.62, 2.6, -0.5, 0.95, -2.2, 50], [4.9, 3.5, 0.5, 2.9, -0.3, 1.2, -2.0, 54], [5.5, 3.2, 1.0, 5.2, 0, 1.4, -1.6, 60], [6.6, 3.4, 4.3, 5.6, 0, 0.4, -1.2, 62], // up, with the land below
  [7.7, 3.2, 3.4, 5.6, -0.3, 0.3, -2.6, 56], [9.3, 1.5, 2.1, 5.3, -0.3, 0.5, -4.4, 54], [10.7, 4.4, 2.2, 9.6, -0.7, 1.4, -7, 56], // the curve of Earth
  [12.1, 1.7, 2.5, 9.6, 0, 2.7, -9, 55], [13.8, -1.6, 2.7, 10.2, 0, 2.5, -10, 56],                                  // behind it
  [15.5, 11.5, 1.6, 1.6, -0.4, 1.0, -1.6, 54], [16.7, 12, 2.6, 6.0, -0.6, 1.9, -4.0, 54],                           // beside it
  [18.3, 15, 3.0, 19, 0, 7.0, -14, 60],                                                                             // the whole route ahead
  [19.8, 2.9, 1.2, 6.6, -0.3, 1.9, -7, 55], [21.0, 1.8, 0.7, 6.9, 0, 4.6, -12, 56],                                 // close
  [22.8, 46, -12.5, 70, 0, -13.5, 22, 58],                                                                          // back, with Earth and the Northstar
  [24.4, 3.0, 0.5, 6.2, -0.4, 4.4, -13, 54], [25.3, 1.8, -0.1, 8.4, 0, 3.6, -14, 56], [26.4, 0.4, 0.8, 7, 0, 1.5, -14, 60], [30, 0.4, 0.8, 7, 0, 1.5, -14, 60]];
const DIVE = [[25.6, 24], [26.3, 0], [27.0, -27], [27.8, -54], [28.6, -64], [30, -66]]; // through the star, seen from its centre
function rawCamera(t) {
  const s = average(place, Math.min(t, THROUGH), lerp(0.3, 0.75, step(6, 9, t))), f = flow(SHOTS, t), x = 1 - 0.66 * step(10, 12, t);
  const c = [s[0] * x + f[0], s[1] + f[1], s[2] + f[2], s[0] * lerp(1, 0.5, step(10, 12, t)) + f[3], s[1] + f[4], s[2] + f[5], f[6]];
  const dive = step(25.45, 26.2, t); if (dive <= 0) return c;
  const z = NORTH[2] + flow(DIVE, t)[0], d = [NORTH[0], NORTH[1], z, NORTH[0], NORTH[1], z - 20, lerp(60, 64, step(26, 27, t))];
  return c.map((v, i) => lerp(v, d[i], dive));
}
function camera(t) {
  if (Q.has("side")) { const p = place(t); return frameOf([p[0] + 5, p[1] + 1.3, p[2] - 1.2], [p[0], p[1] + 0.95, p[2]], 34, 0, t); }
  const c = average(rawCamera, t, 0.3), v = average(rawCamera, t + 0.1, 0.3), on = step(12, 13, t) * (1 - step(20, 21, t));
  return frameOf(c.slice(0, 3), c.slice(3, 6), c[6], clamp((v[0] - c[0]) * 0.08, -0.03, 0.03) * on - 0.16 * Math.sin(Math.PI * step(26, 28.2, t)), t);
}
function frameOf(eye, aim, fov, roll, t) {
  const f = V.norm(V.sub(aim, eye)); let r = V.norm(V.cross(f, [0, 1, 0])), u = V.cross(r, f);
  [r, u] = [V.add(V.mul(r, Math.cos(roll)), V.mul(u, Math.sin(roll))), V.sub(V.mul(u, Math.cos(roll)), V.mul(r, Math.sin(roll)))];
  const from = V.sub(eye, earth(t)); // seen from the middle of Earth
  return { eye, f, r, u, tan: Math.tan(fov * Math.PI / 360), from, alt: Math.max(0.2, V.len(from) - RADIUS) };
}
function matrix(c, jx, jy) {
  const n = 0.08, far = 2600, a = W / H, e = 1 / c.tan;
  const view = [c.r[0], c.u[0], -c.f[0], 0, c.r[1], c.u[1], -c.f[1], 0, c.r[2], c.u[2], -c.f[2], 0, -V.dot(c.r, c.eye), -V.dot(c.u, c.eye), V.dot(c.f, c.eye), 1];
  return M.mul([e / a, 0, 0, 0, 0, e, 0, 0, jx, jy, (far + n) / (n - far), -1, 0, 0, 2 * far * n / (n - far), 0], view);
}

// ---------------------------------------------------------------- WebGL
const MOON = V.norm([-0.93, 0.27, -0.36]), MOON_R = 0.12;
const canvas = document.getElementById("film"); canvas.width = W; canvas.height = H;
const gl = canvas.getContext("webgl2", { antialias: false, alpha: false, preserveDrawingBuffer: true, powerPreference: "high-performance" });
if (!gl || !gl.getExtension("EXT_color_buffer_float")) throw new Error("WebGL 2 with float targets is needed");
gl.getExtension("OES_texture_float_linear");
function program(vs, fs) {
  const p = gl.createProgram();
  for (const [k, s] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) { const x = gl.createShader(k); gl.shaderSource(x, "#version 300 es\nprecision highp float;precision highp int;\n" + s); gl.compileShader(x); if (!gl.getShaderParameter(x, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(x)); gl.attachShader(p, x); }
  gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  const u = {}; for (let i = 0, n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i < n; i++) { const a = gl.getActiveUniform(p, i); u[a.name] = gl.getUniformLocation(p, a.name); }
  return { p, u };
}
const FULL = "out vec2 uv;void main(){uv=vec2(gl_VertexID&1,gl_VertexID>>1)*2.;gl_Position=vec4(uv*2.-1.,0,1);}";
const NOISE = `float hash(vec3 p){p=fract(p*.3183099+.1);p*=17.;return fract(p.x*p.y*p.z*(p.x+p.y+p.z));}
float noise(vec3 x){vec3 i=floor(x),f=fract(x);f=f*f*(3.-2.*f);return mix(mix(mix(hash(i),hash(i+vec3(1,0,0)),f.x),mix(hash(i+vec3(0,1,0)),hash(i+vec3(1,1,0)),f.x),f.y),mix(mix(hash(i+vec3(0,0,1)),hash(i+vec3(1,0,1)),f.x),mix(hash(i+vec3(0,1,1)),hash(i+vec3(1,1,1)),f.x),f.y),f.z);}
float fbm(vec3 p){float s=0.,a=.5;for(int i=0;i<5;i++){s+=a*noise(p);p=p*2.03+7.1;a*=.5;}return s;}`;
// Earth and its air. The sky and the land use the same rules, so the blocks near the avatar run on into the round planet.
const EARTH = `uniform vec3 from;uniform float alt;const float RAD=${RADIUS}.,THIN=120.;const vec3 DAWN=vec3(.33,-.12,-.94);
vec3 air(vec3 d){vec2 q=normalize(d.xz+1e-5);float s=pow(max(dot(q,normalize(DAWN.xz))*.5+.5,0.),3.);return mix(vec3(.008,.022,.070),vec3(.040,.105,.235),s);}
vec3 veil(vec3 d){return air(d)*(1.+.9*(1.-exp(-alt/THIN)));}
float haze(float far){float x=alt/THIN;return 1.-exp(-far*(1.-exp(-x))/x/520.);}
vec3 land(vec3 p,float far){float n=fbm(p*.0011+vec3(4.,0.,9.)),m=fbm(p*.013+2.),e=fbm(p*.0042+31.);vec3 N=normalize(p);
float near=step(0.,p.y)*exp(-dot(p.xz,p.xz)/160000.),dry=smoothstep(.47,.52,n+.16*(e-.5)+.06*(m-.5)+.2*near);
vec3 g=mix(vec3(.008,.024,.034),vec3(.020,.052,.058),m);g=mix(vec3(.003,.012,.040),mix(g,vec3(.012,.040,.058),near),dry);
vec3 q=p/30.;float h=hash(floor(q)+.5),town=smoothstep(.50,.66,fbm(p*.0034+70.))*dry;float lamp=step(.80,h)*smoothstep(.16,.04,length(fract(q.xz)-.5))*smoothstep(1500.,500.,far);
g*=.75+1.7*smoothstep(-.2,.75,dot(N,normalize(DAWN)));g+=vec3(1.,.55,.20)*town*(lamp*1.3+.035*smoothstep(500.,1800.,far)*smoothstep(.45,.75,m+.12*h));
vec3 w=p*.0019+vec3(0.,5.,0.);float c=smoothstep(.48,.78,fbm(w+1.3*fbm(w*1.7+3.)))*smoothstep(260.,700.,alt);
return mix(g,vec3(.050,.085,.165)*(.6+1.5*smoothstep(-.2,.8,dot(N,normalize(DAWN)))),c*.8);}`;
const sky = program(FULL, `in vec2 uv;out vec4 o;uniform vec3 F,R,U,N;uniform float show,warm,time;${NOISE}${EARTH}
// Northern lights: thin folded curtains, added up along the line of sight. Green below, violet above.
vec3 aurora(vec3 d){vec3 s=vec3(0);if(d.y<.02)return s;float j=hash(vec3(gl_FragCoord.xy*.37,fract(time*61.)));
for(int i=0;i<30;i++){float k=(float(i)+j)/30.;vec2 p=d.xz/(d.y+.10)*(1.+.62*k);float w=noise(vec3(p*.42,time*.05))*2.4,r=noise(vec3(p.x*.50+w,p.y*.85-w*.6,time*.06+3.));
float a=pow(1.-abs(r*2.-1.),16.)*(.25+.75*noise(vec3(p*5.+w*4.,time*.35)));s+=mix(vec3(.04,.90,.48),vec3(.42,.16,.95),smoothstep(.08,.70,k))*a*exp(-k*2.4)*smoothstep(0.,.05,k);}
return s/30.*smoothstep(.03,.17,d.y)*smoothstep(.95,.40,d.y);}
const vec3 MOON=vec3(${MOON.join(",")});
void main(){vec2 q=uv*2.-1.;vec3 d=normalize(F+R*q.x+U*q.y);float h=d.y;
vec3 c=mix(vec3(.0024,.0070,.034),vec3(.0008,.0022,.0135),smoothstep(-.02,.8,h));c=mix(c,vec3(.0009,.0024,.0125),smoothstep(0.,-.45,h));
float k=dot(d,normalize(vec3(.80,-.42,.16)))+.16*(fbm(d*1.7+40.)-.5);float band=exp(-k*k*7.),core=exp(-k*k*42.);float n=fbm(d*3.2+3.),m=fbm(d*7.+9.),dust=smoothstep(.40,.66,fbm(d*5.3+vec3(m*.8)+60.));
// The Milky Way, with dark lanes in the middle, violet and teal clouds, and stars too fine to count.
vec3 milk=band*smoothstep(.22,.80,n)*mix(vec3(.006,.016,.060),vec3(.046,.012,.074),smoothstep(.40,.62,fbm(d*2.3+80.)))*(.5+1.5*m);
milk+=core*(.35+1.1*m)*vec3(.036,.031,.062);milk+=band*smoothstep(.55,.80,fbm(d*4.1+120.))*vec3(.004,.050,.066);
c+=milk*(1.-.86*dust*exp(-k*k*26.));vec3 g3=d*210.,cell=floor(g3);float h3=hash(cell+.5);c+=band*step(.93,h3)*exp(-dot(fract(g3)-.5,fract(g3)-.5)*22.)*vec3(.16,.19,.27)*(h3-.93)*11.*(1.-.8*dust);
c+=vec3(.0010,.0016,.0070)*smoothstep(.3,.85,fbm(d*2.1+20.));
// A moon beside the path, once the sky is dark enough. Its light and dark follow small blocks.
float up=smoothstep(500.,2200.,alt),mc=dot(d,MOON);if(up>0.){vec3 x=(d-MOON*mc)/${Math.sin(MOON_R).toFixed(4)};float r2=dot(x,x);c+=up*vec3(.020,.030,.062)*exp(-max(sqrt(r2)-1.,0.)*2.6)*step(0.,mc);
if(mc>0.&&r2<1.){vec3 s=x-MOON*sqrt(1.-r2),q=floor(s*17.)/17.;float cr=fbm(q*2.6+5.),pit=smoothstep(.62,.70,noise(q*6.+3.));float l=max(dot(s,normalize(vec3(.62,.42,.60))),0.);c=mix(c,mix(vec3(.12,.145,.23),vec3(.40,.44,.56),smoothstep(.36,.60,cr))*(1.-.35*pit)*(l*1.1+.012),up*smoothstep(1.,.985,r2));}}
float north=1.-smoothstep(160.,620.,alt);if(north>0.)c+=aurora(d)*north*1.5;
float g=max(dot(d,N),0.);c+=warm*vec3(.10,.052,.015)*pow(g,26.)+warm*vec3(.012,.009,.010)*pow(g,5.);
// Earth, or the air above its edge
float b=dot(from,d),cc=alt*(2.*RAD+alt),disc=b*b-cc,e=exp(-alt/THIN);vec3 a=veil(d);
if(b<0.&&disc>0.){float far=-b-sqrt(disc);c=mix(land(from+d*far,far),a,haze(far));}
else{float mu=b/length(from),tau=mu>=0.?e/(mu+.1):20.*exp(-max(sqrt(max(dot(from,from)-b*b,0.))-RAD,0.)/THIN)-e/(.1-mu);c=c*exp(-tau*.05)+a*(1.-exp(-tau*.085));
// Behind the edge of Earth the sun is about to rise
float hgt=sqrt(max(dot(from,from)-b*b,0.))-RAD,sun=max(dot(normalize(d.xz+1e-5),normalize(vec2(.12,-1.))),0.);if(mu<0.)c+=smoothstep(260.,900.,alt)*(vec3(1.,.42,.13)*exp(-max(hgt,0.)/55.)*pow(sun,22.)*.95+vec3(.55,.20,.38)*exp(-max(hgt,0.)/150.)*pow(sun,8.)*.20);}
o=vec4(c*show,1);}`);
const solid = program(`layout(location=0)in vec3 p;layout(location=1)in vec3 n;layout(location=2)in vec2 t;layout(location=3)in vec4 c;uniform mat4 VP,M;out vec3 wp,wn,lp,ln;out vec2 tc;out vec4 vc;void main(){vec4 w=M*vec4(p,1);wp=w.xyz;lp=p;ln=n;wn=mat3(M)*n;tc=t;vc=c;gl_Position=VP*w;}`,
`in vec3 wp,wn,lp,ln;in vec2 tc;in vec4 vc;out vec4 o;uniform int mode;uniform vec3 part;uniform float time;uniform vec3 eye,gold,goldAt,under,tint;uniform float glow,show,away;uniform sampler2D skin,lit;${NOISE}${EARTH}
// Pixels of half a block pixel, so that the galaxy stays blocky. Midnight blue, with violet clouds, pale edges and small stars.
vec3 galaxy(out float star){vec3 c=(floor((lp-ln*.2)*2.)+.5)*.5+part;vec3 q=c*.085+vec3(0,time*.035,time*.02);float w=fbm(q*1.3+4.),w2=fbm(q*1.3+11.);
float n=fbm(q*1.9+vec3(w,w2,w)*2.6),m=fbm(q*2.4+vec3(w2,w,w2)*2.+21.);
vec3 g=mix(vec3(.005,.010,.050),vec3(.018,.038,.215),smoothstep(.32,.54,n));g=mix(g,vec3(.062,.060,.43),smoothstep(.52,.70,n)*.75);g+=vec3(.010,.120,.40)*smoothstep(.52,.72,m)*(1.-.6*smoothstep(.5,.65,n));g+=vec3(.20,.27,.62)*smoothstep(.67,.80,n)*.6;
float h=hash(c*1.731+3.7),k=hash(c*2.17+9.1);star=step(.974,h)*(.35+.65*k)*(.7+.3*sin(time*(1.5+3.*k)+h*900.));return g;}
void main(){vec3 n=normalize(wn),v=normalize(eye-wp);vec3 moon=normalize(vec3(.55,.75,.45));float rim=pow(1.-max(dot(n,v),0.),3.);
vec3 gd=goldAt-wp;float gl=max(dot(n,normalize(gd))*.75+.25,0.);vec3 warm=gold*gl;
vec3 amb=mix(vec3(.10,.14,.26),vec3(.26,.36,.62),n.y*.5+.5);vec3 c;float alpha=1.;
if(mode==0||mode==5){float far=length(wp-eye),r=length(lp.xz);vec3 d=-v;
if(mode==0){float k=hash(floor(lp*8.+.001*n)+.5),j=hash(floor(lp*2.+.001*n)+9.5);c=vc.rgb*(.62+.45*k+.30*j)*(amb*.46+vec3(.015,.11,.075)*max(n.y,0.)+max(dot(n,moon),0.)*vec3(.26,.36,.58)+max(dot(n,-normalize(vec3(-DAWN.x,-.3,-DAWN.z))),0.)*vec3(.10,.22,.42));c*=.56;c+=under*vc.rgb*exp(-r*r*.06)*2.;
const vec3 LAMPS[4]=vec3[4](vec3(9.,1.7,-12.2),vec3(3.4,1.75,-7.),vec3(5.0,1.75,-11.5),vec3(4.4,1.7,-17.));for(int i=0;i<4;i++){vec3 L=LAMPS[i]-lp;float q=dot(L,L);c+=vc.rgb*vec3(1.,.47,.15)*(i==0?2.1:1.7)*exp(-q*(i==0?.050:.16))*(.35+.65*max(dot(n,normalize(L)),0.))*(.72+.4*k);}}
else{vec3 f=reflect(d,vec3(0,1,0));float z=noise(vec3(lp.x*.9,time*.7,lp.z*2.6));c=vec3(.002,.008,.026)+air(f)*(.30+.55*pow(1.-max(v.y,0.),4.))*(.75+.5*z);c+=vec3(.5,.7,1.)*smoothstep(.86,.97,z)*.10+vec3(.03,.34,.22)*pow(max(-f.z,0.),3.)*(.12+.5*z*z)*exp(-abs(f.x+.1)*2.);}
c=mix(c,land(vec3(lp.x,RAD,lp.z),far),max(smoothstep(170.,310.,r),max(away,.80*smoothstep(25.,120.,alt))));c=mix(c,veil(d),haze(far));}
else if(mode==1){vec4 s=texture(skin,tc);float e=texture(lit,tc).r,st;vec3 g=galaxy(st);bool mark=s.a>.5;vec3 a=mark?pow(s.rgb,vec3(2.2)):g;
vec3 sun=amb*.66+max(dot(n,moon),0.)*vec3(.80,.90,1.05)+warm*1.1+under*max(.35-n.y*.65,0.);
c=a*(sun*.82+(mark?e*1.7:.38))+(mark?0.:st)*vec3(1.6,1.8,2.2)+rim*vec3(.16,.42,1.05)*.85+rim*warm*.7;}
else if(mode==2){float f=n.y>.5?1.:.42;vec2 b=abs(fract(tc)-.5);float edge=smoothstep(.5,.40,max(b.x,b.y));c=vc.rgb*f*(.72+.28*edge)*glow;}
else if(mode==3){vec3 s=normalize(vec3(-.5,.62,.62));float l=dot(n,s)*.5+.5;vec3 rf=reflect(-v,n);float hi=max(dot(rf,normalize(vec3(-.35,.75,.55))),0.),env=smoothstep(-.55,.85,rf.y+.25*sin(rf.x*5.));
c=vc.rgb*tint*(.10+.72*l*l+.70*env*env)*glow+tint*vec3(1.,.86,.60)*(pow(hi,40.)*1.1+pow(hi,7.)*.22)*glow+vc.rgb*tint*rim*.7*glow;}
else if(mode==6){float far=length(wp-eye),r=length(lp.xz);c=mix(vec3(.030,.052,.110),vec3(.085,.130,.235),n.y*.5+.5)+air(-v)*.35;alpha=.46*smoothstep(620.,330.,r)*(1.-away)*smoothstep(2.,14.,far);}
else{c=vc.rgb*(amb*.9+max(dot(n,moon),0.)*vec3(.5,.55,.65)+warm*1.2)+vc.rgb*.07+rim*vec3(.2,.36,.7)*.4;}
o=vec4(c*show,alpha);}`);
// Light that is added on top: 0 point, 1 halo, 2 star with rays, 3 flat ring, 4 broad rays, 5 square spark, 6 line
const light = program(`layout(location=0)in vec4 a;layout(location=1)in vec4 c;layout(location=2)in vec4 b;uniform mat4 VP;uniform vec3 R,U,eye;uniform float px;out vec2 q;out vec3 col;flat out float ty;
void main(){q=vec2(gl_VertexID&1,gl_VertexID>>1)*2.-1.;ty=c.w;col=c.rgb;vec3 p;float s=a.w;if(s<0.)s=-s*px*length(a.xyz-eye);
if(ty>5.5){vec3 m=q.y<0.?a.xyz:b.xyz;vec3 w=normalize(cross(b.xyz-a.xyz,eye-m));p=m+w*q.x*a.w*px*length(m-eye);}
else if(ty>2.5&&ty<3.5)p=a.xyz+vec3(q.x,0,q.y)*s;
else{float k=cos(b.w),n=sin(b.w);vec2 r=vec2(q.x*k-q.y*n,q.x*n+q.y*k);p=a.xyz+(R*r.x+U*r.y)*s;}
gl_Position=VP*vec4(p,1);}`,
`in vec2 q;in vec3 col;flat in float ty;out vec4 o;uniform float time;${NOISE}
void main(){float r=length(q),k=0.;
if(ty<.5)k=exp(-r*r*5.)*smoothstep(1.,.7,r);
else if(ty<1.5)k=(.018/(r*r+.018)-.0177)*smoothstep(1.,.2,r)+.06*pow(max(1.-r,0.),3.);
else if(ty<2.5){vec2 a=abs(q);float s=.0035/(a.x+.006)*exp(-a.y*4.5)+.0035/(a.y+.006)*exp(-a.x*4.5);k=s*smoothstep(1.,.5,r)+exp(-r*r*120.)*1.4+.05*exp(-r*r*14.)*smoothstep(1.,.6,r);}
else if(ty<3.5){float w=.04;k=exp(-pow((r-.82)/w,2.))*.75+smoothstep(.82,.2,r)*.06;}
else if(ty<4.5){float a=atan(q.y,q.x);float n=noise(vec3(cos(a)*3.1,sin(a)*3.1,time*.18))*noise(vec3(cos(a)*7.,sin(a)*7.,4.-time*.13));k=smoothstep(.10,.55,n)*pow(max(1.-r,0.),2.2)*smoothstep(.05,.3,r);}
else if(ty<5.5)k=1.;
else k=smoothstep(1.,.2,abs(q.x));
o=vec4(col*k,1);}`);
const add = program(FULL, "in vec2 uv;out vec4 o;uniform sampler2D a;uniform float k;void main(){o=texture(a,uv)*k;}");
const down = program(FULL, "in vec2 uv;out vec4 o;uniform sampler2D a;uniform vec2 d;void main(){vec4 s=texture(a,uv)*4.;for(int x=-1;x<2;x+=2)for(int y=-1;y<2;y+=2)s+=texture(a,uv+d*vec2(x,y))*1.+texture(a,uv+d*vec2(x,y)*2.)*.5+texture(a,uv+d*2.*(x>0?vec2(y,0):vec2(0,y)))*.5;o=min(s/12.,vec4(60));}");
const up = program(FULL, "in vec2 uv;out vec4 o;uniform sampler2D a;uniform vec2 d;uniform float k;void main(){vec4 s=texture(a,uv)*4.;for(int x=-1;x<2;x++)for(int y=-1;y<2;y++)if(x!=0||y!=0)s+=texture(a,uv+d*vec2(x,y))*(x==0||y==0?2.:1.);o=s/16.*k;}");
const finish = program(FULL, `in vec2 uv;out vec4 o;uniform sampler2D a,b,ui;uniform float flash,shown,seed,morph,spin,bright;uniform vec2 size;uniform vec4 box;
float box2(vec2 p,vec2 h,float r){vec2 q=abs(p)-h+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
float rnd(vec2 p){return fract(sin(dot(p,vec2(12.9898,78.233))+seed)*43758.5453);}
void main(){vec2 q=uv-.5;vec3 c=texture(a,uv).rgb*.90+texture(b,uv).rgb*.13;
c*=1.-dot(q,q)*.95;c=1.-exp(-c*1.75);c=pow(c,vec3(1./2.2));
// Deep blacks, clear lights, a little more colour
c=mix(c,c*c*(3.-2.*c),.62);float lum=dot(c,vec3(.24,.66,.10));c=max(mix(vec3(lum),c,1.17),0.);c+=vec3(.012,.004,-.012)*smoothstep(.35,.9,lum);
if(shown>0.){vec2 p=uv*size-box.xy,h=box.zw;float r=14.*h.x/590.,cs=cos(spin),sn=sin(spin);vec2 s=abs(vec2(p.x*cs-p.y*sn,p.x*sn+p.y*cs))/h.x;
float star=(pow(pow(s.x,.6)+pow(s.y,.6),1./.6)-1.)*h.x*.3,rect=box2(p,h,r),d=mix(star,rect,morph),w=max(fwidth(d),.7);
float halo=exp(-max(d,0.)/(h.x*.16+4.));c=mix(c,c*.55,shown*morph*exp(-max(box2(p+vec2(0,h.y*.05),h,r),0.)/(h.x*.07))*.7);c+=shown*halo*mix(vec3(.105,.070,.032),vec3(.34,.30,.26),bright);
vec3 t=texture(ui,p/h*.5+.5).rgb;t=mix(t,mix(vec3(1.,.97,.90),vec3(.46,.64,.98),clamp(length(p/h)*.9,0.,1.)),bright*.94);float m=smoothstep(.8,-.8,d/w);float e=smoothstep(1.8,.4,abs(d/w+1.));c=mix(c,mix(t,vec3(.30,.42,.48),e*.8),m*shown);}
vec3 f=mix(vec3(1.,.80,.46),vec3(1.,.975,.90),smoothstep(.75,.0,length(q*vec2(size.x/size.y,1))*1.2));c=mix(c,f,flash);
c+=(rnd(uv*size)+rnd(uv*size+7.)-1.)*.008;o=vec4(c,1);}`);

const target = (w, h, depth) => { const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, w, h, 0, gl.RGBA, gl.HALF_FLOAT, null); for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v); const f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0); if (depth) { const r = gl.createRenderbuffer(); gl.bindRenderbuffer(gl.RENDERBUFFER, r); gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, r); } return { t, f, w, h }; };
const scene = target(W, H, true), sum = target(W, H), chain = []; for (let w = W >> 1, h = H >> 1; chain.length < 7; w >>= 1, h >>= 1) chain.push(target(w, h));
const picture = (src, nearest) => { const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, !nearest); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false); if (!nearest) { gl.generateMipmap(gl.TEXTURE_2D); const x = gl.getExtension("EXT_texture_filter_anisotropic"); if (x) gl.texParameterf(gl.TEXTURE_2D, x.TEXTURE_MAX_ANISOTROPY_EXT, 8); } gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, nearest ? gl.NEAREST : gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, nearest ? gl.NEAREST : gl.LINEAR); for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE); return t; };

// ---------------------------------------------------------------- shapes
class Shape { // position, normal, texture place, colour and light
  constructor() { this.d = []; }
  quad(a, b, c, d, n, uv, col) { for (const i of [0, 1, 2, 0, 2, 3]) this.d.push(...[a, b, c, d][i], ...n, ...(uv ? uv[i] : [0, 0]), ...col, 1); }
  tri(a, b, c, col, n = V.norm(V.cross(V.sub(b, a), V.sub(c, a)))) { for (const p of [a, b, c]) this.d.push(...p, ...n, 0, 0, ...col, 1); }
  box(x0, y0, z0, x1, y1, z1, col, side = col, skip = "") {
    const U = [[0, 0], [1, 0], [1, 1], [0, 1]];
    if (!skip.includes("t")) this.quad([x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0], [0, 1, 0], U, col);
    if (!skip.includes("b")) this.quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1], [0, -1, 0], U, side);
    if (!skip.includes("s")) this.quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1], [0, 0, 1], U, side);
    if (!skip.includes("n")) this.quad([x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [0, 0, -1], U, side);
    if (!skip.includes("e")) this.quad([x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [1, 0, 0], U, side);
    if (!skip.includes("w")) this.quad([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0], [-1, 0, 0], U, side);
  }
  done() { const v = gl.createVertexArray(); gl.bindVertexArray(v); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(this.d), gl.STATIC_DRAW); [[0, 3, 0], [1, 3, 12], [2, 2, 24], [3, 4, 32]].forEach(([i, n, o]) => { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, n, gl.FLOAT, false, 48, o); }); return { v, n: this.d.length / 12 }; }
}
// The emblem on the skin: 128 by 128, twice the detail of a normal one.
const PX = 2, SKIN = 64 * PX;
function paintSkin() {
  const make = () => { const c = document.createElement("canvas"); c.width = c.height = SKIN; return c; }, c = make(), e = make(), g = c.getContext("2d"), l = e.getContext("2d");
  l.fillStyle = "#000"; l.fillRect(0, 0, SKIN, SKIN);
  const dot = (x, y, col, glow = 0) => { g.fillStyle = col; g.fillRect(x, y, 1, 1); const v = Math.round(glow * 255); l.fillStyle = `rgb(${v},${v},${v})`; l.fillRect(x, y, 1, 1); };
  const part = (u, v, w, h, d, paint) => { [u, v, w, h, d] = [u, v, w, h, d].map(x => x * PX); paint("top", u + d, v, w, d); paint("bottom", u + d + w, v, w, d); paint("right", u, v + d, d, h); paint("front", u + d, v + d, w, h); paint("left", u + d + w, v + d, d, h); paint("back", u + 2 * d + w, v + d, w, h); };
  const emblem = (x, y, s) => { for (let j = -s; j < s; j++) for (let i = -s; i < s; i++) { const a = Math.abs(i + 0.5) / s, b = Math.abs(j + 0.5) / s, k = Math.pow(a, 0.62) + Math.pow(b, 0.62); if (k < 1.17) dot(x + i, y + j, k < 0.72 ? "#fff3cf" : "#f7c064", k < 0.72 ? 1 : 0.8); } };
  // Everything else stays clear, and the shader fills it with the galaxy. There is no face.
  part(16, 16, 8, 12, 4, (f, x, y) => { if (f === "front" || f === "back") emblem(x + 8, y + 10, 7); });
  return { c, e };
}
function joint(r, w) { // closes the gap at a bent knee or elbow
  const s = new Shape(), n = 12, p = (i, x) => [x, Math.cos(i / n * 2 * Math.PI) * r, Math.sin(i / n * 2 * Math.PI) * r], U = [[0, 0], [0, 0], [0, 0], [0, 0]], C = [1, 1, 1];
  for (let i = 0; i < n; i++) { const a = (i + 0.5) / n * 2 * Math.PI; s.quad(p(i, -w / 2), p(i + 1, -w / 2), p(i + 1, w / 2), p(i, w / 2), [0, Math.cos(a), Math.sin(a)], U, C); for (const e of [-1, 1]) s.tri([e * w / 2, 0, 0], p(i, e * w / 2), p(i + 1, e * w / 2), C, [e, 0, 0]); }
  return s.done();
}
function skinBox(w, h, d, u, v, o) { // its front looks towards -z; o is the middle of the top, seen from the joint
  const s = new Shape(), k = 1 / 64, [x, y, z] = o, x0 = x - w / 2, x1 = x + w / 2, y0 = y - h, z0 = z - d / 2, z1 = z + d / 2;
  const r = (a, b, p, q) => [[a * k, (b + q) * k], [(a + p) * k, (b + q) * k], [(a + p) * k, b * k], [a * k, b * k]], C = [1, 1, 1];
  s.quad([x1, y0, z0], [x0, y0, z0], [x0, y, z0], [x1, y, z0], [0, 0, -1], r(u + d, v + d, w, h), C);
  s.quad([x0, y0, z1], [x1, y0, z1], [x1, y, z1], [x0, y, z1], [0, 0, 1], r(u + 2 * d + w, v + d, w, h), C);
  s.quad([x1, y0, z1], [x1, y0, z0], [x1, y, z0], [x1, y, z1], [1, 0, 0], r(u, v + d, d, h), C);
  s.quad([x0, y0, z0], [x0, y0, z1], [x0, y, z1], [x0, y, z0], [-1, 0, 0], r(u + d + w, v + d, d, h), C);
  s.quad([x1, y, z0], [x0, y, z0], [x0, y, z1], [x1, y, z1], [0, 1, 0], r(u + d, v, w, d), C);
  s.quad([x1, y0, z1], [x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [0, -1, 0], r(u + d + w, v, w, d), C);
  return s.done();
}
const BODY = { head: skinBox(8, 8, 8, 0, 0, [0, 8, 0]), body: skinBox(8, 12, 4, 16, 16, [0, 12, 0]), armR: skinBox(4, 6, 4, 40, 16, [0, 2, 0]), armL: skinBox(4, 6, 4, 32, 48, [0, 2, 0]), legR: skinBox(3.98, 6, 3.98, 0, 16, [0, 0, 0]), legL: skinBox(3.98, 6, 3.98, 16, 48, [0, 0, 0]) };
for (const k of ["armR", "armL", "legR", "legL"]) { BODY[k + "Low"] = skinBox(3.97, 6, 3.97, 0, 16, [0, 0, 0]); BODY[k + "Joint"] = joint(1.95, 3.9); }
const PLACE = { head: [0, 24, 0], body: [0, 12, 0], armR: [6, 22, 0], armL: [-6, 22, 0], legR: [2, 12, 0], legL: [-2, 12, 0] }; for (const [k, y] of [["armR", 18], ["armL", 18], ["legR", 6], ["legL", 6]]) PLACE[k + "Low"] = PLACE[k + "Joint"] = [PLACE[k][0], y, 0]; // so that the galaxy runs on from part to part
const scarfBox = (() => { const s = new Shape(); s.box(-0.5, -0.5, 0, 0.5, 0.5, 1, hex("#c3d4ff"), hex("#7f97ee")); return s.done(); })();
const plate = (() => { // a star of cubes
  const s = new Shape(), n = 4, a = 0.31, on = (x, y) => Math.abs(x) <= n && Math.abs(y) <= n && Math.pow(Math.abs(x) / 4.4, 0.66) + Math.pow(Math.abs(y) / 4.4, 0.66) <= 1.06;
  for (let x = -n; x <= n; x++) for (let z = -n; z <= n; z++) if (on(x, z)) { const r = Math.hypot(x, z) / n, c = V.mix(hex("#ffffff"), hex("#8fc8ff"), clamp(r * 1.1)), k = lerp(1, 0.62, r), h = DECK * lerp(1, 0.75, r); s.box((x - 0.5) * a, -h, (z - 0.5) * a, (x + 0.5) * a, h, (z + 0.5) * a, V.mul(c, k), V.mul(hex("#6fb0f5"), k), (on(x + 1, z) ? "e" : "") + (on(x - 1, z) ? "w" : "") + (on(x, z + 1) ? "s" : "") + (on(x, z - 1) ? "n" : "")); }
  return s.done();
})();
const bigStar = (() => { // the launcher's own logo, with bevels and an opening
  const s = new Shape(), n = 18, hole = 0.25, deep = 0.085, col = hex("#f4bc5e"), outer = [], inner = [], slope = [];
  for (let q = 0; q < 4; q++) for (let i = 0; i < n; i++) { const t = i / n, turn = (x, y) => [[x, y], [y, -x], [-x, -y], [-y, x]][q]; outer.push(turn(2 * t * (1 - t) * 0.1 + t * t, (1 - t) * (1 - t) + 2 * t * (1 - t) * 0.1)); inner.push(turn(hole * t, hole * (1 - t))); slope.push(i < n / 2 ? turn(0.85, 0.2) : turn(0.2, 0.85)); } // two flat faces for each point, as on a compass
  const m = outer.length;
  for (let i = 0; i < m; i++) { const j = (i + 1) % m, O = outer[i], P = outer[j], I = inner[i], J = inner[j];
    for (const z of [deep, -deep]) { const a = [...O, 0], b = [...P, 0], c = [...J, z], d = [...I, z], f = V.norm([...slope[i], Math.sign(z) * 0.75]); s.tri(a, d, c, col, f); s.tri(a, c, b, col, f); }
    s.tri([...I, deep], [...I, -deep], [...J, -deep], hex("#ffe7b0")); s.tri([...I, deep], [...J, -deep], [...J, deep], hex("#ffe7b0")); }
  return s.done();
})();
// ---------------------------------------------------------------- the land, its water and the clouds
const grain = (() => { const h = (x, z) => { const s = Math.sin(x * 127.1 + z * 311.7) * 43758.5453; return s - Math.floor(s); }; return (x, z) => { const a = Math.floor(x), b = Math.floor(z), u = x - a, v = z - b, p = u * u * (3 - 2 * u), q = v * v * (3 - 2 * v); return lerp(lerp(h(a, b), h(a + 1, b), p), lerp(h(a, b + 1), h(a + 1, b + 1), p), q); }; })();
const CABIN = [9, -17];
const ground = (x, z) => { // height of a column of blocks; flat around the avatar, low towards the horizon
  const r = Math.hypot(x, z), hill = (grain(x * 0.045 + 7, z * 0.045 + 3) * 0.65 + grain(x * 0.12, z * 0.12 + 40) * 0.35 - 0.36) * 17;
  const lake = 8 * Math.exp(-(Math.pow(x + 9, 2) / 620 + Math.pow(z + 40, 2) / 230)) + 6 * Math.exp(-(Math.pow(x - 70, 2) + Math.pow(z + 95, 2)) / 900);
  const near = r > 6 ? (grain(x * 0.23 + 90, z * 0.23) - 0.5) * 2.2 * step(6, 14, r) : 0;
  const yard = 1 - step(12, 5.5, Math.hypot(x - CABIN[0], z - CABIN[1])); // level ground for the cabin
  return Math.round(yard * (hill * step(12, 62, r) * (1 - step(170, 300, r)) * (z < 0 ? 0.72 : 1) + near * (1 - step(60, 170, r))) - lake);
};
const [country, lakes, VILLAGES] = (() => {
  const s = new Shape(), w = new Shape(), r = rng(99), top = hex("#24505a"), side = hex("#2a3350"), curve = (x, z) => (x * x + z * z) / (2 * RADIUS), WET = -2;
  const column = (x, z, n, steps) => { const y = ground(x, z), e = curve(x, z), t = V.mul(top, 0.78 + 0.4 * r()), d = V.mul(side, 0.8 + 0.35 * r()), h = n / 2;
    if (y < WET) { w.quad([x - h, WET + 0.75 - e, z + h], [x + h, WET + 0.75 - e, z + h], [x + h, WET + 0.75 - e, z - h], [x - h, WET + 0.75 - e, z - h], [0, 1, 0], null, [1, 1, 1]); return; }
    const a = y - e; s.quad([x - h, a, z + h], [x + h, a, z + h], [x + h, a, z - h], [x - h, a, z - h], [0, 1, 0], null, t);
    for (const [i, j] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) { const o = ground(x + i * n, z + j * n), b = Math.max(o, WET - 1) - curve(x + i * n, z + j * n) - (steps ? 1.5 : 0); if (b >= a - 0.02) continue; const p = [x + i * h - j * h, z + j * h + i * h], q = [x + i * h + j * h, z + j * h - i * h]; s.quad([p[0], b, p[1]], [q[0], b, q[1]], [q[0], a, q[1]], [p[0], a, p[1]], [i, 0, j], null, d); } };
  const NEAR = 70; for (let x = -NEAR; x <= NEAR; x++) for (let z = -NEAR; z <= NEAR; z++) column(x, z, 1, false);
  for (let x = -318; x <= 318; x += 4) for (let z = -318; z <= 318; z += 4) if (Math.max(Math.abs(x), Math.abs(z)) > NEAR) column(x, z, 4, true);
  let n = 0; for (let i = 0; i < 1500 && n < 190; i++) { // trees
    const a = r() * 2 * Math.PI, d = 13 + 110 * Math.sqrt(r()), x = Math.round(Math.cos(a) * d), z = Math.round(Math.sin(a) * d), y = ground(x, z), b = 3 + Math.floor(r() * 3);
    if (y < WET + 1 || (z < 0 && Math.abs(x + 2) < 5 + 0.12 * -z) || (z > 2 && d < 24 && x > -8) || Math.hypot(x - CABIN[0], z - CABIN[1]) < 9 || (z < 0 && x > 0 && x < 13 && z > -16)) continue; n++;
    const e = curve(x, z), trunk = hex("#171b33"), g = V.mul(hex("#1c4650"), 0.75 + 0.5 * r()), m = V.mul(g, 0.62), q = (c, u) => { const k = 0.5 + c; s.box(x - k, u - e, z - k, x + k, u + 1 - e, z + k, g, m); };
    s.box(x - 0.5, y - e, z - 0.5, x + 0.5, y + b - e, z + 0.5, trunk); q(2, y + b - 2); q(2, y + b - 1); q(1, y + b); q(0.5, y + b + 0.9);
  }
  // A cabin with light in its windows, two lanterns on the way to it, grass and a few flowers
  const [hx, hz] = CABIN, plank = [hex("#4a3a40"), hex("#54424a"), hex("#40333c")], tile = hex("#2a2f4d"), beam = hex("#2b2230"), pick = a => a[Math.floor(r() * a.length)], shade = c => V.mul(c, 0.85 + 0.3 * r());
  for (let y = 0; y < 4; y++) for (let i = 0; i < 7; i++) for (let j = 0; j < 6; j++) if (i === 0 || i === 6 || j === 0 || j === 5) { const c = (i === 0 || i === 6) && (j === 0 || j === 5) ? beam : shade(pick(plank)); s.box(hx - 3.5 + i, y, hz - 3 + j, hx - 2.5 + i, y + 1, hz - 2 + j, c, c); }
  for (let i = 0; i < 5; i++) for (let q = -4.5; q < 4.5; q++) { const c = shade(tile), y = 4 + i * 0.75, a = hz - 3.8 + i * 0.8, b = hz + 3.8 - i * 0.8; s.box(hx + q, y, a, hx + q + 1, y + 0.75, b, c, V.mul(c, 0.8)); }
  s.box(hx + 1.6, 5, hz - 2, hx + 2.6, 9, hz - 1, hex("#474b60"), hex("#3a3e54")); s.box(hx - 0.55, 0, hz + 3, hx + 0.55, 2.1, hz + 3.06, hex("#33262c"), hex("#33262c"));
  for (const [x, z] of [[3.4, -7], [5.0, -11.5]]) { s.box(x - 0.07, 0, z - 0.07, x + 0.07, 1.55, z + 0.07, beam); s.box(x - 0.2, 1.93, z - 0.2, x + 0.2, 2.0, z + 0.2, beam); }
  for (let i = 0; i < 6500; i++) { const a = r() * 2 * Math.PI, d = 1.5 + 27 * Math.sqrt(r()), x = Math.cos(a) * d, z = Math.sin(a) * d - 3, y = ground(Math.round(x), Math.round(z)); if (y < WET + 1 || Math.hypot(x, z) < 0.9 || (Math.abs(x - hx) < 4.2 && Math.abs(z - hz) < 4)) continue; const h = 0.12 + 0.24 * r(), c = V.mul(V.mix(hex("#2b6a62"), hex("#3f8a6e"), r()), 0.7 + 0.6 * r()); for (let q = 0; q < 4; q++) { const w = 0.009 + 0.008 * r(), u = x + 0.13 * (r() - 0.5), v = z + 0.13 * (r() - 0.5), g = h * (0.5 + 0.5 * r()); s.box(u - w, y, v - w, u + w, y + g, v + w, V.mul(c, 1.3), V.mul(c, 0.8), "b"); }
    if (r() < 0.045) { const f = r() < 0.6 ? hex("#cfe0ff") : hex("#ffd27a"); s.box(x - 0.04, y + h, z - 0.04, x + 0.04, y + h + 0.07, z + 0.04, V.mul(f, 1.6), V.mul(f, 1.2)); } }
  const v = []; for (const [cx, cz, k] of [[-58, -72, 16], [44, -128, 20], [-120, -150, 18], [92, 40, 14], [-84, 66, 14], [150, -60, 20], [-190, -30, 18], [30, 150, 16]]) for (let i = 0; i < k; i++) { const x = Math.round(cx + (r() + r() - 1) * 22), z = Math.round(cz + (r() + r() - 1) * 22), y = ground(x, z); if (y >= WET) v.push({ p: [x + 0.5, y + 1.2 - curve(x, z), z + 0.5], s: 0.6 + 0.8 * r(), q: r() * 7 }); }
  return [s.done(), w.done(), v];
})();
const glass = (() => { // what shines by itself: windows and lanterns
  const s = new Shape(), [x, z] = CABIN, c = hex("#ffb45a"), pane = (a, b, w, h, side) => { for (let i = 0; i < 2; i++) for (let j = 0; j < 2; j++) { const p = a + i * w / 2, q = b + j * h / 2, U = [[0, 0], [1, 0], [1, 1], [0, 1]]; side ? s.quad([x - 3.54, q, p], [x - 3.54, q, p + w / 2], [x - 3.54, q + h / 2, p + w / 2], [x - 3.54, q + h / 2, p], [-1, 0, 0], U, c) : s.quad([p, q, z + 3.04], [p + w / 2, q, z + 3.04], [p + w / 2, q + h / 2, z + 3.04], [p, q + h / 2, z + 3.04], [0, 0, 1], U, c); } };
  pane(x - 2.7, 1.2, 1.4, 1.4); pane(x + 1.3, 1.2, 1.4, 1.4); pane(z - 0.7, 1.2, 1.4, 1.4, true);
  for (const [a, b] of [[3.4, -7], [5.0, -11.5]]) s.box(a - 0.15, 1.55, b - 0.15, a + 0.15, 1.93, b + 0.15, c); return s.done();
})();
const SKYLINE = 150, clouds = (() => { // flat blocks of cloud, as high as the avatar is after a second and a half
  const s = new Shape(), n = 13, on = (i, j) => grain(i * 0.21 + 5, j * 0.30 + 8) * 0.7 + grain(i * 0.55 + 50, j * 0.7) * 0.3 > 0.70;
  for (let i = -48; i <= 48; i++) for (let j = -48; j <= 48; j++) if (on(i, j)) s.box((i - 0.5) * n, 0, (j - 0.5) * n, (i + 0.5) * n, 5, (j + 0.5) * n, [1, 1, 1], [1, 1, 1], (on(i + 1, j) ? "e" : "") + (on(i - 1, j) ? "w" : "") + (on(i, j + 1) ? "s" : "") + (on(i, j - 1) ? "n" : ""));
  return s.done();
})();
const starFrame = (() => { // the outline of the logo, for the tunnel behind it
  const s = new Shape(), n = 16, deep = 0.05, line = [], turn = (x, y, q) => [[x, y], [y, -x], [-x, -y], [-y, x]][q];
  for (let q = 0; q < 4; q++) for (let i = 0; i < n; i++) { const t = i / n, c = 0.2; line.push(turn(2 * t * (1 - t) * c + t * t, (1 - t) * (1 - t) + 2 * t * (1 - t) * c, q)); }
  for (let i = 0; i < line.length; i++) { const a = line[i], b = line[(i + 1) % line.length], k = 0.9, c = [b[0] * k, b[1] * k], d = [a[0] * k, a[1] * k], mid = [(a[0] + d[0]) / 2, (a[1] + d[1]) / 2], m2 = [(b[0] + c[0]) / 2, (b[1] + c[1]) / 2], o = V.norm([a[0] + b[0], a[1] + b[1], 0]);
    for (const z of [deep, -deep]) { const f = Math.sign(z); s.quad([...a, 0], [...b, 0], [...m2, z], [...mid, z], V.norm([o[0], o[1], f]), null, [1, 1, 1]); s.quad([...mid, z], [...m2, z], [...c, 0], [...d, 0], V.norm([-o[0], -o[1], f]), null, [1, 1, 1]); } }
  return s.done();
})();

// ---------------------------------------------------------------- lights that move
const FAR = (() => { const r = rng(2024), v = []; for (let i = 0; i < 4200; i++) { const a = r() * 2 * Math.PI, y = r() * 2 - 1, k = Math.sqrt(1 - y * y), m = Math.pow(r(), 7); v.push({ d: [Math.sin(a) * k, y, -Math.cos(a) * k], m, p: r() * 7, s: 0.7 + r() * 2, w: r() }); } return v; })();
const DUST = (() => { const r = rng(77), v = []; for (let i = 0; i < 800; i++) { const z = 12 - r() * 96, a = r() * 2 * Math.PI, k = 4.5 + 19 * Math.sqrt(r()); v.push({ p: [Math.cos(a) * k, 12 + 0.5 * (-10 - z) + Math.sin(a) * k * 0.75, z], s: 0.4 + r(), q: r() * 7 }); } return v; })();
const SPARKS = LAND.map((_, n) => { const r = rng(500 + n * 13); return Array.from({ length: n === LAST ? 30 : 20 }, () => { const a = r() * 2 * Math.PI, s = 1.1 + 2.1 * r(); return { v: [Math.cos(a) * s, 1.0 + 2.2 * r(), Math.sin(a) * s], life: 0.4 + 0.45 * r(), size: 0.028 + 0.035 * r() }; }); });
const KICK = (() => { const r = rng(313); return Array.from({ length: 70 }, () => { const a = r() * 2 * Math.PI, s = 2 + 7 * r(); return { v: [Math.cos(a) * s, 0.6 + 3.6 * r(), Math.sin(a) * s], life: 0.6 + 0.9 * r(), size: 0.03 + 0.05 * r() }; }); })();
const FLIES = (() => { const r = rng(41); return Array.from({ length: 34 }, () => { const a = r() * 2 * Math.PI, d = 2.5 + 13 * r(); return { p: [Math.cos(a) * d, 0.35 + 1.9 * r(), Math.sin(a) * d - 2], q: r() * 7, s: 0.4 + 0.7 * r() }; }); })();
const MIST = (() => { const r = rng(17); return Array.from({ length: 26 }, () => ({ p: [-34 + 68 * r(), -1 + 0.8 * r(), -14 - 40 * r()], s: 5 + 7 * r(), v: 0.25 + 0.4 * r() })); })();
const PUFFS = (() => { const r = rng(29); return Array.from({ length: 90 }, () => { const a = r() * 2 * Math.PI, d = 3 + 46 * r() * r(); return { p: [Math.cos(a) * d, SKYLINE - 14 + 34 * r(), Math.sin(a) * d], s: 5 + 10 * r() }; }); })();
const WIND = (() => { const r = rng(61); return Array.from({ length: 420 }, () => { const a = r() * 2 * Math.PI, d = 2.6 + 20 * r(); return { p: [Math.cos(a) * d, 14 + 720 * r(), Math.sin(a) * d - 1], l: 3 + 8 * r(), k: 0.4 + 0.6 * r() }; }); })();
const INFALL = (() => { const r = rng(808); return Array.from({ length: 90 }, () => ({ at: 21.2 + 4.2 * Math.pow(r(), 0.7), a: r() * 2 * Math.PI, d: 6 + 8 * r(), life: 1.1 + 0.7 * r(), z: r() * 5 })); })();
const ANCHORS = (() => { const r = rng(1234); return Array.from({ length: 20 }, (_, i) => { const a = (i + 0.7 * r()) / 20 * 2 * Math.PI, d = 24 + 34 * r(); return { p: V.add(NORTH, [Math.cos(a) * d, Math.sin(a) * d * 0.8, -14 + 22 * r()]), at: 20.9 + 1.3 * r(), q: r() * 7 }; }); })();
const TUNNEL = (() => { const r = rng(4321); return Array.from({ length: 420 }, () => { const a = r() * 2 * Math.PI; return { a, d: 3.2 + 7.5 * Math.pow(r(), 0.8), z: -3 - 92 * r(), s: 0.05 + 0.07 * r(), q: r() * 7, l: 0.8 + 3.2 * r(), line: r() < 0.45 }; }); })();
const METEORS = [[1.0, 0.75, [-0.9, 0.62, -1], [-0.25, 0.40, -1]], [2.75, 0.6, [0.75, 0.75, -1], [0.30, 0.46, -1]], [9.4, 0.8, [0.9, 0.7, -1], [0.3, 0.42, -1]], [14.2, 0.7, [-0.8, 0.8, -1], [-0.3, 0.45, -1]], [17.0, 0.8, [-1, 0.75, -0.9], [-1, 0.45, -0.25]], [22.4, 0.9, [-0.2, 0.3, -1], [-0.8, 0.05, -1]]].map(([at, long, from, to]) => ({ at, long, from, to }));
const VIOLET = hex("#9a8bff"), BLUE = hex("#6fb6ff"), ICE = hex("#b5dcff"), WHITE = [1, 1, 1], GOLD = hex("#f7bd5c"), CREAM = hex("#ffe9bd"), LAMP = hex("#ffb765"), MISTY = hex("#7fa6e0");
const MAX = 9000, inst = new Float32Array(MAX * 12); let count = 0;
const put = (p, size, col, k, type, rot = 0, b = p) => { if (count >= MAX || k <= 0.0004) return; inst.set([p[0], p[1], p[2], size, col[0] * k, col[1] * k, col[2] * k, type, b[0], b[1], b[2], rot], count++ * 12); };
const glowVao = gl.createVertexArray(), glowBuf = gl.createBuffer(); gl.bindVertexArray(glowVao); gl.bindBuffer(gl.ARRAY_BUFFER, glowBuf); gl.bufferData(gl.ARRAY_BUFFER, inst.byteLength, gl.DYNAMIC_DRAW); for (let i = 0; i < 3; i++) { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, 4, gl.FLOAT, false, 48, i * 16); gl.vertexAttribDivisor(i, 1); }
const starGlow = (i, t) => step(LIT[i], LIT[i] + 0.45, t) * lerp(0.7, 1.2, i / LAST) * (1 + 0.1 * Math.sin(t * 2.3 + i * 1.7)) + 0.9 * pulse(t, LIT[i], 0.3) + 1.4 * pulse(t, LAND[i], 0.28) + 0.35 * pulse(t, LAND[i], 1.4);
const flat = (i, t) => i === LAST ? step(19.3, 20.3, t) : step(LAND[i] - 0.85, LAND[i] - 0.25, t);
const RINGS = Array.from({ length: 15 }, (_, i) => ({ z: -5 - 6 * i, k: i / 14, turn: i % 2 ? -1 : 1 }));
const hue = k => k < 0.5 ? V.mix(GOLD, VIOLET, step(0.05, 0.5, k)) : V.mix(VIOLET, BLUE, step(0.5, 1, k)); // gold near the Northstar, blue at the far end
// Where the avatar was "ago" seconds before, with the land it left behind. The wind of the climb is capped so that trails stay short.
const was = (t, ago) => { const p = place(t - ago); if (t < JUMP || t > 9.5) return p; const since = Math.min(ago, t - JUMP); p[1] -= Math.min(26, (climb(t) - climb(t - since)) / Math.max(since, 1e-4)) * since * (1 - step(7.4, 9.2, t)); return p; };

function lights(t, c, me) {
  count = 0;
  const fell = climb(t), space = step(120, 700, c.alt), down = p => [p[0], p[1] - fell, p[2]];
  // Stars at no distance, without those that stand behind Earth or drown in its air
  const size = V.len(c.from), cc = c.alt * (2 * RADIUS + c.alt), edge = -Math.sqrt(cc) / size, soft = lerp(0.16, 0.03, space), see = lerp(0.6, 1, space);
  for (const s of FAR) { if (V.dot(s.d, c.f) < 0.25 || (c.alt > 700 && V.dot(s.d, MOON) > Math.cos(MOON_R))) continue; const over = V.dot(c.from, s.d) / size - edge; if (over <= 0) continue; const tw = 0.82 + 0.18 * Math.sin(t * s.s + s.p), k = see * step(0, soft, over) * tw * (0.16 + 1.9 * s.m), p = V.add(c.eye, V.mul(s.d, 900)); put(p, -(1.15 + 1.9 * s.m), s.w < 0.12 ? CREAM : s.w < 0.6 ? ICE : WHITE, k * 1.5, 0); if (s.m > 0.55) put(p, -(17 + 16 * s.m), ICE, k * 0.28, 2); }
  for (const m of METEORS) { const a = (t - m.at) / m.long; if (a <= 0 || a >= 1) continue; const p = k => V.add(c.eye, V.mul(V.norm(V.mix(m.from, m.to, k)), 850)), k = Math.sin(Math.PI * Math.pow(a, 0.7)); put(p(a), 1.6, WHITE, 0.55 * k, 6, 0, p(Math.max(0, a - 0.16))); put(p(a), 1.2, ICE, 0.30 * k, 6, 0, p(Math.max(0, a - 0.42))); put(p(a), -9, ICE, 0.5 * k, 2); }
  if (t < 7) for (const [x, y, z, s, k] of [[7, 1.9, -13.8, 2.6, 0.30], [11, 1.9, -13.8, 2.6, 0.30], [3.4, 1.74, -7, 1.5, 0.42], [5.0, 1.74, -11.5, 1.5, 0.42]]) put(down([x, y, z]), s, LAMP, k * (0.95 + 0.05 * Math.sin(t * 6 + x)), 1);
  if (t < 7) for (let i = 0; i < 14; i++) { const a = (t * 0.16 + i / 14) % 1; put(down([11.1 + 1.9 * a * a + 0.25 * Math.sin(i * 2.4 + t * 0.5), 9.1 + 4.6 * a, -18.5]), 0.45 + 1.5 * a, MISTY, 0.05 * Math.sin(Math.PI * Math.pow(a, 0.6)), 0); }
  if (t < 11) {
    const high = 1 - step(400, 900, c.alt);
    for (const v of VILLAGES) put(down(v.p), -1.5 - 14 / Math.max(6, V.len(V.sub(down(v.p), c.eye)) * 0.15), LAMP, 0.75 * v.s * high * (0.9 + 0.1 * Math.sin(t * 5 + v.q)), 0);
    if (c.alt < 60) { for (const f of FLIES) put(down([f.p[0] + 0.7 * Math.sin(t * 0.5 * f.s + f.q), f.p[1] + 0.3 * Math.sin(t * 0.9 * f.s + 2 * f.q), f.p[2] + 0.6 * Math.cos(t * 0.4 * f.s + f.q)]), 0.05, ICE, 1.3 * Math.pow(0.5 + 0.5 * Math.sin(t * 1.3 * f.s + f.q * 3), 2), 0);
      for (const m of MIST) put(down([m.p[0] + m.v * t, m.p[1], m.p[2]]), m.s, MISTY, 0.020, 0); }
    if (t > JUMP - 0.1) {
      for (const p of PUFFS) { const q = down(p.p), d = V.len(V.sub(q, c.eye)); put(q, p.s, MISTY, 0.060 * step(1.5, 8, d) * (1 - step(60, 110, d)), 0); }
      const blow = step(JUMP, JUMP + 0.5, t) * (1 - step(330, 640, fell)); if (blow) for (const w of WIND) { const a = down(w.p), d = Math.abs(a[1] - c.eye[1]); if (d < 60) put(a, 0.9, ICE, 0.10 * w.k * blow * (1 - d / 60), 6, 0, [a[0], a[1] + w.l, a[2]]); }
      // The push off the ground
      const w = t - JUMP; for (const [late, big] of [[0, 10], [0.12, 6]]) { const u = (w - late) / 1.0; if (u > 0 && u < 1) put(down([0, 0.1, 0]), 0.6 + big * out(u), ICE, 0.9 * (1 - u) * (1 - u), 3); }
      if (w > 0 && w < 1.6) { put(down([0, 0.3, 0]), 5, BLUE, 0.7 * Math.exp(-w * 4), 1); for (const p of KICK) { if (w > p.life) continue; const k = 1 - w / p.life, g = (1 - Math.exp(-2 * w)) / 2; put(down([p.v[0] * g, 0.1 + Math.max(0, p.v[1] * g - 2.4 * w * w), p.v[2] * g]), p.size * (0.5 + 0.5 * k), ICE, 1.3 * k, 5, w * 3 + p.life * 9); } }
    }
    const charge = step(CROUCH + 0.1, JUMP, t) * (t < JUMP ? 1 : 0); if (charge) { put([0, 0.06, 0], 2.6 - 1.9 * charge, ICE, 0.45 * charge, 3); put([0, 0.2, 0], 1.6, BLUE, 0.4 * charge, 1); }
  }
  const dust = step(8.5, 11, t) * (1 - step(25.9, 26.4, t)); if (dust) for (const s of DUST) { const d = V.len(V.sub(s.p, c.eye)); put(s.p, -1.1 * s.s - 0.9 / Math.max(d * 0.2, 0.5), ICE, dust * 0.34 * step(1.2, 3.5, d) * (1 - step(40, 90, d)) * (0.7 + 0.3 * Math.sin(t * 1.7 + s.q)), 0); }
  // The path: a thin line first, and a bright one that runs ahead from each landing
  const gone = 1 - step(25.9, 26.5, t);
  if (t > LIT[0] && gone) {
    for (let i = 0; i <= LAST; i++) { const a = STARS[i], b = i === LAST ? NORTH : STARS[i + 1], k = step(LIT[i] + 0.1, LIT[i] + (i === LAST ? 0.7 : 0.4), t), hot = step(LAND[i] + 0.02, (i < LAST ? LEAVE[i] : LAND[i] + 0.9) + 0.05, t); if (!k) continue;
      put(a, 1.0, ICE, (0.13 + 0.25 * pulse(t, LIT[i], 0.7)) * gone, 6, 0, V.mix(a, b, k)); if (hot) { const d = V.mix(a, b, hot), e = 0.34 + 0.8 * pulse(t, LAND[i] + 0.2, 0.6); put(a, 1.6, WHITE, e * gone, 6, 0, d); put(a, 9, BLUE, 0.22 * e * gone, 6, 0, d); } }
    put(STARS[0], 1.2, ICE, 0.16 * step(20.8, 22, t) * gone, 6, 0, V.add(STARS[0], V.mul(BELOW, 900))); // and back to Earth
    for (const a of ANCHORS) { const k = step(a.at, a.at + 1.1, t); if (!k) continue; put(a.p, 1.3, ICE, 0.22 * k * gone, 6, 0, V.mix(a.p, NORTH, k)); put(a.p, 1.5, ICE, 0.8 * step(a.at - 0.3, a.at + 0.1, t) * gone * (0.85 + 0.15 * Math.sin(t * 3 + a.q)), 2); }
  }
  STARS.forEach((s, i) => { const g = starGlow(i, t) * gone; if (t < LIT[i] || g <= 0) return; const lie = flat(i, t), d = V.len(V.sub(s, c.eye)); put(s, lerp(2.5, 2.2, lie) * (i === LAST ? 1.25 : 1), ICE, g * 0.5, 1); put(s, Math.max(3.1 * (1 - 0.5 * lie), d * 0.04), ICE, g * lerp(1.0, 0.18, lie), 2);
    for (const [late, big, k] of [[0, 2.6, 0.8], [0.14, 1.7, 0.5]]) { const w = (t - LAND[i] - late) / 0.8; if (w > 0 && w < 1) put(V.add(s, [0, 0.2, 0]), 0.7 + big * out(w), ICE, k * (1 - w) * (1 - w), 3); }
    for (const p of SPARKS[i]) { const a = t - LAND[i]; if (a < 0 || a > p.life) continue; const k = 1 - a / p.life, drag = (1 - Math.exp(-2.4 * a)) / 2.4; put([s[0] + p.v[0] * drag, s[1] + 0.2 + p.v[1] * drag - 1.6 * a * a, s[2] + p.v[2] * drag], p.size * (0.4 + 0.6 * k), ICE, 2.6 * k, 5, a * 3 + p.life * 9); } });
  // The Northstar
  const n = north(t), g = n.glow * (1 - step(26.2, 26.9, t)) * lerp(0.05, 1, step(3, 17, V.len(V.sub(NORTH, c.eye)))), e = step(21.5, 25.8, t); if (g > 0) { const low = t < 10 ? lerp(1.7, 1, step(6, 10, t)) : 1;
    put(NORTH, n.scale * 2.5, GOLD, g * lerp(0.4, 0.56, e), 1); put(NORTH, n.scale * 2.9 * low, GOLD, g * 0.34 * low, 2); put(NORTH, n.scale * (2.2 + e), GOLD, g * (0.05 * step(14, 20, t) + 0.40 * e), 4, t * 0.05); put(NORTH, n.scale * 0.5, CREAM, g * (0.8 + 0.7 * e), 0); put(NORTH, n.scale * 0.95, CREAM, g * (0.35 + 0.6 * e), 1);
    for (const p of INFALL) { const a = (t - p.at) / p.life; if (a < 0 || a > 1) continue; const r = p.d * (1 - a * a), th = p.a + a * 1.6; put([NORTH[0] + Math.cos(th) * r, NORTH[1] + Math.sin(th) * r, NORTH[2] + 1 + p.z * (1 - a)], 0.075, CREAM, 2.0 * Math.sin(Math.PI * Math.min(1, a * 1.05)), 5, th * 2); } }
  // The short tunnel behind it
  const tube = step(25.7, 26.3, t) * (1 - step(27.9, 28.7, t)); if (tube) for (const p of TUNNEL) { const z = NORTH[2] + p.z, d = c.eye[2] - z; if (d < 0.5 || d > 70) continue; const a = p.a + 0.35 * t + p.z * 0.02, x = NORTH[0] + Math.cos(a) * p.d, y = NORTH[1] + Math.sin(a) * p.d, col = hue(clamp(-p.z / 92)), k = tube * step(0.5, 4, d) * (1 - step(40, 70, d)); if (p.line) put([x, y, z], 1.4, col, 0.55 * k, 6, 0, [x, y, z - p.l]); else put([x, y, z], p.s, V.mix(col, WHITE, 0.35), 1.7 * k, 5, t * 2 + p.q); }
  // A push of light at every start, the trail, a quiet light behind the avatar, and sparks in its wake
  LEAVE.forEach((at, i) => { const w = (t - at) / 0.4; if (w > 0 && w < 1) put(V.add(STARS[i], [0, 0.25, 0]), 0.4 + 1.5 * out(w), VIOLET, 0.8 * (1 - w) * (1 - w), 3); });
  const here = BARE ? 0 : 1 - step(27.45, 27.75, t);
  if (t > JUMP && here) { const N = 32, gap = 0.0115, at = k => V.add(was(t, k * gap), [0, 0.95, 0]); let a = at(0); for (let k = 1; k <= N; k++) { const b = at(k), v = V.len(V.sub(a, b)) / gap, f = 1 - k / N, m = step(5, 15, v) * f * step(0, 4, k) * here; if (m > 0.003) { const col = V.mix(BLUE, VIOLET, k / N); put(b, 40 * f + 6, col, 0.50 * m * f, 6, 0, a); put(b, 11 * f + 1.5, V.mix(WHITE, col, 0.4), 0.85 * m * f, 6, 0, a); } a = b; } }
  const mid = V.add(me.pos, [0, 1, 0]), behind = V.norm(V.sub(mid, c.eye)); put(V.add(mid, V.mul(behind, 0.8)), 1.9, hex("#4f7cf2"), 0.085 * here * (1 + 0.4 * step(8, 10, t)), 0);
  if (t > JUMP && t < 27 && !BARE) for (let i = 1; i < 16; i++) { const at = Math.floor((t - i * 0.05) / 0.05) * 0.05, age = t - at; if (at < JUMP || age > 0.8) continue; const p = was(t, age), q = was(t, age - 0.05), move = V.len(V.sub(q, p)) * 20, r = rng(Math.round(at * 20) * 31 + 7), j = [r() - 0.5, r(), r() - 0.5]; put(V.add(p, [j[0] * 0.6, 0.2 + j[1] * 1.2 - age * 0.5, j[2] * 0.6]), 0.024, ICE, 1.5 * Math.pow(1 - age / 0.8, 1.5) * step(3, 7, move), 5, age * 4 + i); }
  const last = Math.sin(Math.PI * clamp((t - 27.35) / 0.75)); if (last > 0) { put(mid, 2.2, CREAM, 0.9 * last, 0); put(mid, 12 * last, ICE, 0.8 * last, 2); } // it turns into a star, and the star opens
}

// ---------------------------------------------------------------- one picture
function avatar(t) {
  const pos = place(t), p = pose(t), s = 1.9 / 32, sq = 1 - 0.13 * p.low, hips = Math.max(reachOf(p.legR, p.kneeR), reachOf(p.legL, p.kneeL)) + p.hop;
  const root = M.mul(M.move(pos[0], pos[1], pos[2]), M.ry(bearing(t)), M.size(s * (1 + 0.05 * p.low), s * sq, s * (1 + 0.05 * p.low)), M.move(0, 17, 0), M.rx(tip(t)), M.move(0, -17, 0));
  const hip = M.mul(root, M.move(0, hips, 0)), torso = M.mul(hip, M.rx(-p.lean), M.ry(p.twist));
  const limb = (name, m, y, bend) => ({ [name]: m, [name + "Joint"]: M.mul(m, M.move(0, y, 0), M.rx(bend / 2)), [name + "Low"]: M.mul(m, M.move(0, y, 0), M.rx(bend)) });
  return { pos, yaw: bearing(t), parts: { ...limb("legR", M.mul(hip, M.move(2, 0, 0), M.rx(p.legR)), -6, p.kneeR), ...limb("legL", M.mul(hip, M.move(-2, 0, 0), M.rx(p.legL)), -6, p.kneeL), body: torso, ...limb("armR", M.mul(torso, M.move(6, 10 + 3.6 * step(2.5, 3.0, p.armR), 0), M.rz(p.outR), M.rx(p.armR)), -4, p.elbowR), ...limb("armL", M.mul(torso, M.move(-6, 10, 0), M.rz(-p.outL), M.rx(p.armL)), -4, p.elbowL), head: M.mul(torso, M.move(0, 12, 0), M.ry(p.headYaw), M.rx(p.headUp + p.lean * 0.6)) }, neck: M.at(torso, [3.1, 11.2, 2.3]), torso };
}
function scarf(t, me) { // follows where the neck has been
  const v = [me.neck], now = place(t), fast = clamp(V.len(V.sub(now, was(t, 0.1))) / 0.45); for (let k = 1; k <= 7; k++) { const ago = k * 0.011, a = avatar(t - ago), q = was(t, ago), p = place(t - ago), b = [Math.sin(a.yaw), 0, Math.cos(a.yaw)], w = Math.sin(t * 6.5 - k * 0.9) * 0.022 * k + (t < JUMP ? 0.03 * k * Math.sin(t * 1.3 - k * 0.4) : 0); v.push([a.neck[0] + b[0] * lerp(0.035, 0.11, fast) * k + w * Math.cos(a.yaw), a.neck[1] + q[1] - p[1] - lerp(0.12, 0.065, fast) * k + Math.sin(t * 5 - k * 0.8) * 0.014 * k, a.neck[2] + b[2] * lerp(0.035, 0.11, fast) * k]); } return v;
}
const SKINS = paintSkin(), skinTex = picture(SKINS.c, true), litTex = picture(SKINS.e, true); let uiTex = null;
const use = s => (gl.useProgram(s.p), s.u);
const bind = (i, t) => { gl.activeTexture(gl.TEXTURE0 + i); gl.bindTexture(gl.TEXTURE_2D, t); };
const empty = gl.createVertexArray();
const cover = () => { gl.bindVertexArray(empty); gl.drawArrays(gl.TRIANGLES, 0, 3); };
function drawScene(t, jx, jy) {
  const c = camera(t), me = avatar(t), n = north(t), vp = matrix(c, jx, jy), fell = climb(t);
  gl.bindFramebuffer(gl.FRAMEBUFFER, scene.f); gl.viewport(0, 0, W, H); gl.depthMask(true); gl.clear(gl.DEPTH_BUFFER_BIT | gl.COLOR_BUFFER_BIT); gl.disable(gl.BLEND); gl.disable(gl.DEPTH_TEST);
  let u = use(sky); gl.uniform3fv(u.F, c.f); gl.uniform3fv(u.R, V.mul(c.r, c.tan * W / H)); gl.uniform3fv(u.U, V.mul(c.u, c.tan)); gl.uniform3fv(u.N, V.norm(V.sub(NORTH, c.eye))); gl.uniform3fv(u.from, c.from); gl.uniform1f(u.alt, c.alt); gl.uniform1f(u.time, t); gl.uniform1f(u.show, step(-0.6, 0.5, t)); gl.uniform1f(u.warm, n.glow * (0.12 + 0.68 * step(10, 23, t)) * (1 - step(25.9, 26.6, t))); cover();
  gl.enable(gl.DEPTH_TEST);
  u = use(solid); gl.uniformMatrix4fv(u.VP, false, vp); gl.uniform3fv(u.eye, c.eye); gl.uniform3fv(u.from, c.from); gl.uniform1f(u.alt, c.alt); gl.uniform1f(u.time, t); gl.uniform3fv(u.goldAt, t > THROUGH ? V.add(me.pos, [0, 2, 12]) : NORTH); gl.uniform3fv(u.tint, WHITE); bind(0, skinTex); bind(1, litTex); gl.uniform1i(u.skin, 0); gl.uniform1i(u.lit, 1);
  const draw = (m, mode, at) => { gl.uniform1i(u.mode, mode); gl.uniformMatrix4fv(u.M, false, at); gl.bindVertexArray(m.v); gl.drawArrays(gl.TRIANGLES, 0, m.n); };
  gl.uniform1f(u.show, step(-0.6, 0.5, t)); gl.uniform1f(u.glow, 1);
  // The land sinks away. High above it, only the round planet is left.
  const away = step(330, 800, c.alt); gl.uniform1f(u.away, away);
  if (away < 1 && t < 12) { const charge = step(CROUCH + 0.1, JUMP, t), w = t - JUMP; gl.uniform3fv(u.under, V.mul(ICE, w < 0 ? 0.5 * charge : 3.5 * Math.exp(-w * 4))); const at = M.move(0, -fell, 0); draw(country, 0, at); draw(lakes, 5, at); if (t < 7) { gl.uniform1f(u.glow, 5.5 + 0.35 * Math.sin(t * 7) * Math.sin(t * 3.1)); draw(glass, 2, at); gl.uniform1f(u.glow, 1); } }
  const near = 0.05 + 0.80 * step(60, 16, V.len(V.sub(me.pos, NORTH))); gl.uniform3fv(u.gold, V.mul(t > THROUGH ? hue(clamp((t - THROUGH) / 1.4)) : hex("#ffc46a"), n.glow * near));
  let lit = 0.28 + 0.5 * step(CROUCH + 0.1, JUMP, t) * (1 - step(JUMP, 7, t)); for (let i = 0; i <= LAST; i++) if (t > LIT[i]) lit += starGlow(i, t) * Math.exp(-V.len(V.sub(me.pos, STARS[i])) * 0.8) * 1.2; gl.uniform3fv(u.under, V.mul(ICE, lit));
  if (t < 27.75 && !BARE) { for (const k in BODY) { gl.uniform3fv(u.part, PLACE[k]); draw(BODY[k], 1, me.parts[k]); } const s = scarf(t, me); draw(scarfBox, 4, M.mul(me.torso, M.move(0, 11.6, -2.9), M.size(9, 2.1, 5.8))); for (let i = 0; i < s.length - 1; i++) { const d = V.sub(s[i + 1], s[i]), l = V.len(d) || 0.001, z = V.mul(d, 1 / l), x = V.norm(V.cross(Math.abs(z[1]) > 0.98 ? [1, 0, 0] : [0, 1, 0], z)), y = V.cross(z, x), w = 0.17 - 0.008 * i, h = 0.07; draw(scarfBox, 4, [x[0] * w, x[1] * w, x[2] * w, 0, y[0] * h, y[1] * h, y[2] * h, 0, z[0] * l * 1.06, z[1] * l * 1.06, z[2] * l * 1.06, 0, ...s[i], 1]); } }
  gl.uniform1f(u.show, 1);
  if (t < 26.7) STARS.forEach((s, i) => { const g = starGlow(i, t), grow = out((t - LIT[i]) / 0.5); if (grow <= 0.01) return; const f = flat(i, t), since = Math.max(0, t - LAND[i]), dip = t > LAND[i] ? -0.16 * Math.exp(-since * 5) * Math.sin(since * 14) : 0, k = grow * (i === LAST ? 1.5 : 1); gl.uniform1f(u.glow, 0.75 + g * 1.1); draw(plate, 2, M.mul(M.move(s[0], s[1] + dip - (i === LAST ? DECK * 0.5 : 0), s[2]), M.rx(1.32 * (1 - f)), M.ry((1 - f) * 0.12 * Math.sin(t * 0.9 + i)), M.size(k, i === LAST ? 1.5 : k, k))); });
  // The Northstar turns slowly and faces the avatar when it jumps. Two outlines turn around it, and more follow behind.
  if (t < 27) { gl.uniform1f(u.glow, (0.5 + n.glow * 0.34) * lerp(0.3, 1, step(2, 15, V.len(V.sub(NORTH, c.eye))))); draw(bigStar, 3, M.mul(M.move(...NORTH), M.ry(0.62 * Math.sin((t - 25.4) * 0.5) * (1 - step(23.8, 25.2, t))), M.rz(0.05 * (t - 25)), M.size(n.scale))); }
  const halo = step(21.2, 23, t) * (1 - step(26.4, 27, t)); if (halo) for (const [k, v, z] of [[1.32, 0.22, -1.5], [1.75, -0.16, -3]]) { gl.uniform3fv(u.tint, V.mul(GOLD, halo)); gl.uniform1f(u.glow, 0.55); draw(starFrame, 3, M.mul(M.move(NORTH[0], NORTH[1], NORTH[2] + z), M.rz(Math.PI / 4 + v * (t - 25)), M.size(n.scale * k * lerp(0.7, 1, halo)))); }
  const tube = step(25.6, 26.1, t) * (1 - step(27.8, 28.5, t)); if (tube) for (const r of RINGS) { const z = NORTH[2] + r.z, d = c.eye[2] - z; if (d < 0.3 || d > 64) continue; const k = tube * step(0.3, 5, d) * (1 - step(30, 64, d)); gl.uniform3fv(u.tint, V.mul(hue(r.k), k)); gl.uniform1f(u.glow, 0.85); draw(starFrame, 3, M.mul(M.move(NORTH[0], NORTH[1], z), M.rz(r.turn * (0.5 * (t - 26) + 0.5) + r.k * 2.2), M.size(lerp(13, 10, r.k)))); }
  gl.uniform3fv(u.tint, WHITE);
  if (away < 1 && t < 12) { gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); gl.enable(gl.CULL_FACE); gl.uniform1f(u.show, step(-0.6, 0.5, t)); draw(clouds, 6, M.move(40 + 1.5 * t, SKYLINE - fell, 12)); gl.disable(gl.CULL_FACE); }
  lights(t, c, me); gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE);
  u = use(light); gl.uniformMatrix4fv(u.VP, false, vp); gl.uniform3fv(u.R, c.r); gl.uniform3fv(u.U, c.u); gl.uniform3fv(u.eye, c.eye); gl.uniform1f(u.px, 2 * c.tan / H * (H / 1080)); gl.uniform1f(u.time, t);
  gl.bindVertexArray(glowVao); gl.bindBuffer(gl.ARRAY_BUFFER, glowBuf); gl.bufferSubData(gl.ARRAY_BUFFER, 0, inst, 0, count * 12); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
}
function draw(t) {
  // Several moments and positions inside one picture give soft edges and motion blur.
  const r = (i, b) => { let f = 1, v = 0; for (i++; i; i = Math.floor(i / b)) { f /= b; v += f * (i % b); } return v; }, open = 0.55 / FPS;
  for (let i = 0; i < SUB; i++) {
    const at = t + open * ((i + 0.5) / SUB - 0.5);
    drawScene(Math.max(0, at), (r(i, 2) - 0.5) * 2 / W, (r(i, 3) - 0.5) * 2 / H);
    gl.bindFramebuffer(gl.FRAMEBUFFER, sum.f); if (i === 0) { gl.disable(gl.BLEND); } else { gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE); } gl.disable(gl.DEPTH_TEST); const u = use(add); bind(0, scene.t); gl.uniform1i(u.a, 0); gl.uniform1f(u.k, 1 / SUB); cover();
  }
  gl.disable(gl.BLEND); let u = use(down), from = sum; for (const m of chain) { gl.bindFramebuffer(gl.FRAMEBUFFER, m.f); gl.viewport(0, 0, m.w, m.h); bind(0, from.t); gl.uniform1i(u.a, 0); gl.uniform2f(u.d, 1 / from.w, 1 / from.h); cover(); from = m; }
  gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE); u = use(up); for (let i = chain.length - 1; i > 0; i--) { const a = chain[i], b = chain[i - 1]; gl.bindFramebuffer(gl.FRAMEBUFFER, b.f); gl.viewport(0, 0, b.w, b.h); bind(0, a.t); gl.uniform1i(u.a, 0); gl.uniform2f(u.d, 1 / a.w, 1 / a.h); gl.uniform1f(u.k, 0.85); cover(); }
  gl.disable(gl.BLEND); gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, W, H); u = use(finish); bind(0, sum.t); bind(1, chain[0].t); bind(2, uiTex); gl.uniform1i(u.a, 0); gl.uniform1i(u.b, 1); gl.uniform1i(u.ui, 2);
  // A star opens at the end of the tunnel, its points become the corners of the launcher, and the launcher moves beside the place for the name.
  const born = 1 - Math.pow(1 - clamp((t - OPENS) / 0.75), 3), k = step(28.2, RESTS, t), q = W / 1920, ratio = 720 / 1180, end = PHONE ? [960 * q, 540 * q, 800 * q] : [1298 * q, 548 * q, 566 * q], hw = lerp(760 * q * born, end[2], k);
  gl.uniform4f(u.box, lerp(W / 2, end[0], k), lerp(H / 2, end[1], k), Math.max(hw, 1), Math.max(hw * ratio, 1)); gl.uniform1f(u.shown, BARE ? 0 : step(OPENS, OPENS + 0.12, t)); gl.uniform1f(u.morph, step(OPENS + 0.3, OPENS + 0.85, t)); gl.uniform1f(u.spin, 0.9 * (1 - step(OPENS, OPENS + 0.7, t))); gl.uniform1f(u.bright, 1 - step(OPENS + 0.12, OPENS + 0.62, t));
  gl.uniform1f(u.flash, 0.10 * Math.exp(-Math.pow((t - 26.2) / 0.3, 2))); gl.uniform2f(u.size, W, H); gl.uniform1f(u.seed, Math.round(t * FPS) % 97 * 0.37); cover();
}

// ---------------------------------------------------------------- sound: every note and noise is made here
async function sound() {
  const rate = 48000, ctx = new OfflineAudioContext(2, rate * LENGTH, rate), master = ctx.createGain(), dry = ctx.createGain(), wet = ctx.createConvolver(), room = ctx.createGain(), r = rng(5);
  const ir = ctx.createBuffer(2, rate * 4, rate); for (let c = 0; c < 2; c++) { const d = ir.getChannelData(c); let lp = 0; for (let i = 0; i < d.length; i++) { const t = i / rate; lp += ((r() * 2 - 1) - lp) * lerp(0.6, 0.12, t / 4); d[i] = lp * Math.exp(-t * 1.75) * Math.min(1, t * 90); } }
  wet.buffer = ir; room.gain.value = 1.0; dry.connect(master); room.connect(wet); wet.connect(master); master.connect(ctx.destination);
  const hush = ctx.createBuffer(1, rate * 4, rate); { const d = hush.getChannelData(0); for (let i = 0; i < d.length; i++) d[i] = r() * 2 - 1; }
  const f = n => 440 * Math.pow(2, (n - 69) / 12);
  const line = (p, v) => { p.setValueAtTime(v[0][1], Math.max(0, v[0][0])); for (const [t, x] of v.slice(1)) p.linearRampToValueAtTime(x, t); };
  const route = (n, level, send, pan = 0) => { const g = ctx.createGain(), p = ctx.createStereoPanner(), s = ctx.createGain(); g.gain.value = level; p.pan.value = pan; s.gain.value = send; n.connect(g); g.connect(p); p.connect(dry); p.connect(s); s.connect(room); };
  const bell = (t, n, level, pan = 0, long = 1.9, send = 0.55) => { const o = ctx.createGain(); for (const [k, a, d] of [[1, 1, 1], [2.0, 0.32, 0.6], [3.01, 0.16, 0.35], [5.4, 0.07, 0.15]]) { const x = ctx.createOscillator(), g = ctx.createGain(); x.frequency.value = f(n) * k; g.gain.setValueAtTime(0, t); g.gain.linearRampToValueAtTime(a, t + 0.006); g.gain.exponentialRampToValueAtTime(0.0001, t + long * d); x.connect(g); g.connect(o); x.start(t); x.stop(t + long * d + 0.05); } route(o, level, send, pan); };
  const pad = (a, b, notes, level, open = 900, rise = 1.2, fall = 1.6) => { const o = ctx.createGain(), lp = ctx.createBiquadFilter(); lp.type = "lowpass"; lp.Q.value = 0.4; line(lp.frequency, [[a, open * 0.5], [b, open]]); for (const n of notes) for (const [w, c, g] of [["sawtooth", -7, 0.10], ["sawtooth", 6, 0.10], ["triangle", 0, 0.32]]) { const x = ctx.createOscillator(), v = ctx.createGain(); x.type = w; x.frequency.value = f(n); x.detune.value = c; v.gain.value = g; x.connect(v); v.connect(lp); x.start(a); x.stop(Math.min(LENGTH, b + fall)); } lp.connect(o); line(o.gain, [[a, 0], [a + rise, 1], [b, 1], [Math.min(LENGTH, b + fall), 0]]); route(o, level, 0.5); };
  const air = (t, len, a, b, level, shape = 0.4, q = 1.2, pan = 0, send = 0.3) => { const s = ctx.createBufferSource(), bp = ctx.createBiquadFilter(), g = ctx.createGain(); s.buffer = hush; s.loop = true; bp.type = "bandpass"; bp.Q.value = q; bp.frequency.setValueAtTime(a, t); bp.frequency.exponentialRampToValueAtTime(b, t + len); line(g.gain, [[t, 0], [t + len * shape, 1], [t + len, 0]]); s.connect(bp); bp.connect(g); s.start(t, r() * 2); s.stop(t + len + 0.02); route(g, level, send, pan); };
  const thump = (t, from, to, len, level, send = 0.1) => { const x = ctx.createOscillator(), g = ctx.createGain(); x.frequency.setValueAtTime(from, t); x.frequency.exponentialRampToValueAtTime(to, t + len * 0.6); line(g.gain, [[t, 0], [t + 0.004, 1], [t + len, 0]]); x.connect(g); x.start(t); x.stop(t + len); route(g, level, send); };
  // On Earth: night air, a low chord, and one bell for the Northstar
  for (let t = 0; t < 8; t += 2) air(t, 3.6, 300 + 110 * (t % 3), 230, 0.05 * (t > 5 ? 0.6 : 1), 0.5, 0.7, t % 4 ? 0.45 : -0.45);
  for (const [t, p] of [[0.5, -0.6], [1.9, 0.5], [3.1, -0.3]]) for (let k = 0; k < 4; k++) air(t + k * 0.075, 0.045, 4300, 4500, 0.006, 0.4, 14, p, 0.25); // something small in the grass
  pad(0.2, 5.0, [38, 45, 50, 57], 0.075, 420, 2.2, 0.9); bell(1.3, 86, 0.085, 0.1, 3.2, 0.9); bell(1.33, 93, 0.03, -0.1, 2.6, 0.9); bell(2.9, 81, 0.04, -0.3, 2.6, 0.9);
  // Into the knees, and up through the clouds
  air(CROUCH, 0.8, 130, 620, 0.10, 0.96, 0.9, 0, 0.2); thump(CROUCH + 0.45, 70, 46, 0.35, 0.10);
  thump(JUMP, 165, 38, 0.75, 0.46, 0.2); air(JUMP, 0.5, 2600, 420, 0.13, 0.04, 0.7, 0, 0.3); air(JUMP, 3.4, 420, 2600, 0.19, 0.16, 0.6, 0, 0.35); air(6.1, 1.2, 900, 300, 0.12, 0.45, 0.5, 0.2, 0.4);
  pad(JUMP, 8.2, [43, 50, 55, 59, 62], 0.075, 1700, 0.25, 1.6); [62, 67, 71, 74].forEach((n, i) => bell(JUMP + 0.02 + i * 0.09, n, 0.05, (i - 1.5) * 0.3, 1.6, 0.6));
  // Space is quiet and wide, and the path rings as it appears
  pad(7.8, 12.0, [40, 47, 54, 59, 64, 66], 0.085, 1300, 1.6, 1.2); pad(8.4, 12.0, [78, 83], 0.012, 4200, 2, 1); bell(8.3, 78, 0.05, 0.3, 3, 0.9);
  LIT.forEach((t, i) => bell(t, [66, 69, 71, 74, 76, 78, 81, 83, 86, 88][i], 0.045, i % 2 ? 0.45 : -0.45, 1.5, 0.85)); bell(LIT[LAST] + 0.55, 93, 0.06, 0, 3, 0.9); air(10.9, 1.1, 2600, 500, 0.05, 0.6, 0.8, 0, 0.4);
  // One note for each star, higher every time
  const tune = [62, 66, 69, 71, 74, 78, 81, 83, 86, 90];
  LAND.forEach((t, i) => { const p = i === LAST ? 0 : i % 2 ? 0.3 : -0.3, k = 1 + i * 0.04; bell(t, tune[i], 0.16 * k, p, 1.8); bell(t + 0.015, tune[i] + 12, 0.05 * k, p, 1.5); thump(t, 130, 56, 0.22, 0.22); air(t, 0.35, 3000, 7000, 0.022 * k, 0.1, 0.8, p, 0.6); if (i < LAST) { const far = GAPS[i] / 3; air(LEAVE[i] - 0.02, 0.55 * far, 620, 3000 + i * 160, 0.085, 0.22, 0.9, -p, 0.35); thump(LEAVE[i], 210, 70, 0.14, 0.1); } });
  const bars = [[12.0, [47, 54, 59, 62, 66]], [14.8, [43, 50, 59, 62, 67]], [17.6, [50, 57, 62, 66, 69]], [20.4, [45, 52, 57, 64, 69]], [22.9, [47, 54, 62, 66, 71, 74]]];
  bars.forEach(([t, n], i) => { const b = i === 4 ? 25.9 : bars[i + 1][0]; pad(t - 0.15, b - 0.1, n, 0.054 + 0.009 * i, 850 + 380 * i, 0.8, i === 4 ? 0.4 : 1.1); pad(t, b - 0.2, [n[0] - 12], 0.06 + 0.012 * i, 300, 0.3, 0.6);
    for (let k = 0; t + k * UNIT < b - 0.1; k++) { const m = n[1 + (k * 2) % (n.length - 1)] + (k % 4 === 3 ? 24 : 12); bell(t + k * UNIT, m, (0.016 + 0.0065 * i) * (k % 2 ? 0.7 : 1), k % 2 ? 0.55 : -0.55, 0.9, 0.7); } });
  for (let k = 0, t = 17.6; t < 20.7; t += 2 * UNIT, k++) thump(t, 74, 44, 0.3, 0.08 + 0.01 * k);
  // The Northstar: lines come together, then the last jump
  bell(21.1, 74, 0.08, 0, 3, 0.9); bell(21.12, 86, 0.08, 0, 3, 0.9); ANCHORS.slice(0, 9).forEach((a, i) => bell(a.at, [69, 71, 74, 76, 78, 81, 83, 86, 88][i], 0.028, i % 2 ? 0.6 : -0.6, 1.4, 0.9));
  for (let t = 22.9; t < 24.9; t += t < 24.2 ? 0.7 : 0.35) thump(t, 80, 44, 0.28, 0.13 + 0.04 * (t - 22.9));
  air(22.2, 3.9, 260, 4600, 0.085, 0.985, 0.7, 0, 0.4); pad(23.0, 26.0, [69, 74, 78, 81], 0.035, 3400, 2.8, 0.3); air(24.3, 0.65, 160, 700, 0.07, 0.95, 0.9, 0, 0.2); thump(GO, 165, 46, 0.4, 0.32); air(GO, 1.1, 500, 3400, 0.12, 0.5, 1.0, 0, 0.5);
  // Through the centre, along the tunnel, and into the launcher
  thump(THROUGH, 95, 34, 1.5, 0.40, 0.3); air(THROUGH, 1.9, 3800, 420, 0.085, 0.08, 0.6, 0, 0.7); air(THROUGH + 0.2, 1.6, 700, 1900, 0.05, 0.5, 2.2, 0.5, 0.6); air(THROUGH + 0.2, 1.6, 900, 1500, 0.05, 0.6, 2.2, -0.5, 0.6);
  pad(THROUGH - 0.05, 27.7, [43, 50, 55, 59, 62, 66, 71], 0.070, 2200, 0.1, 0.5); for (let k = 0; k < 9; k++) bell(26.2 + k * 0.175, [62, 66, 71, 74, 78, 83, 86, 90, 95][k], 0.05, k % 2 ? 0.5 : -0.5, 1.2, 0.75);
  pad(27.75, 28.7, [38, 50, 57, 62, 66, 69, 74], 0.080, 2400, 0.12, 1.25); [74, 78, 81, 86].forEach((n, i) => bell(27.8 + i * 0.06, n, 0.075, (i - 1.5) * 0.3, 2.1, 0.7));
  bell(28.75, 81, 0.06, -0.2, 1.2); bell(28.9, 86, 0.07, 0.2, 1.1); // the launcher settles
  line(master.gain, [[0, 0], [0.5, 1], [28.8, 1], [29.95, 0]]);
  const b = await ctx.startRendering(), [x, y] = [b.getChannelData(0), b.getChannelData(1)], o = new Float32Array(x.length * 2); for (let i = 0; i < x.length; i++) { o[i * 2] = x[i]; o[i * 2 + 1] = y[i]; } return o;
}

// ---------------------------------------------------------------- what film.py asked for
const send = (path, body) => fetch(path, { method: "POST", body });
(async () => {
  try {
    if (Q.has("sound")) { await send("/sound", await sound()); await send("/done"); return; }
    const i = new Image(); i.src = "/ui.png"; await i.decode(); uiTex = picture(i, false);
    const px = new Uint8Array(W * H * 4), grab = () => { gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.readPixels(0, 0, W, H, gl.RGBA, gl.UNSIGNED_BYTE, px); return px; };
    if (Q.has("skin")) { await send("/file?name=skin.png", await new Promise(r => SKINS.c.toBlob(r))); }
    if (Q.has("at")) for (const t of Q.get("at").split(",")) { draw(+t); await send(`/still?name=${t}`, grab()); }
    else for (let n = 0; n < LENGTH * FPS; n++) { draw(n / FPS); const r = await send("/frame", grab()); if (!r.ok) throw new Error("frame refused"); }
    const e = gl.getError(); if (e) await send("/log", "GL error " + e);
    await send("/done");
  } catch (e) { await send("/log", String(e && e.stack || e)); await send("/done?failed=1"); }
})();
