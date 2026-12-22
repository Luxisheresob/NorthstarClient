// The film at the top of the home page. Without this script the browser's own video controls are used.
"use strict";
(() => {
  const film = document.getElementById("film"), video = document.getElementById("film-video");
  if (!film || !video || !video.play) return;
  const $ = id => document.getElementById(id), play = $("film-play"), again = $("film-again"), sound = $("film-sound"), watch = $("film-watch"), words = $("film-words"), skip = $("film-skip"), line = $("film-line");
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  const OPENS_AT = 27.4, NAME_AT = 28.4; // seconds: the last star opens; the launcher has settled and the name appears beside it
  for (const b of [again, words, skip]) b.title = b.textContent.trim(); // phones show only the pictures
  let wanted = !calm.matches && !(navigator.connection && navigator.connection.saveData); // start by itself, without sound
  let visible = false, away = false, timer = 0, watching = false; // watching: somebody asked for the film, so the name steps aside

  // start: first picture and name. preview: the film plays quietly behind the name. playing: only the film.
  // name: end of the film and name. end: last picture and name.
  const state = s => { if (film.dataset.state !== s) film.dataset.state = s; show(); };
  const label = (b, icon, text) => { b.querySelector("use").setAttribute("href", "#i-" + icon); b.querySelector("span").textContent = text; b.title = text; };
  function show() {
    const on = !video.paused && !video.ended;
    label(play, on ? "pause" : "play", on ? "Pause" : "Play");
    label(sound, video.muted ? "muted" : "sound", video.muted ? "Turn sound on" : "Mute");
    skip.disabled = film.dataset.state === "end" || video.ended;
    document.dispatchEvent(new CustomEvent("film", { detail: on && visible && innerWidth > 1040 }));
  }
  function start(again) {
    clearTimeout(timer); wanted = false; away = false;
    const s = film.dataset.state;
    if (again || s === "end" || video.ended) { // from the beginning; some servers can't jump inside a file
      if (video.seekable.length && video.seekable.end(0) > 1) video.currentTime = 0; else if (video.currentTime > 0) video.load();
    }
    const p = video.play();
    if (p) p.catch(e => { if (e.name !== "AbortError") state(s === "end" ? "end" : "start"); });
  }
  function end() { clearTimeout(timer); wanted = false; away = false; video.pause(); state("end"); }
  function tick() {
    if (video.paused || video.ended) return;
    const t = video.currentTime; state(t >= NAME_AT ? "name" : watching || t >= OPENS_AT ? "playing" : "preview");
    requestAnimationFrame(tick);
  }

  video.removeAttribute("controls");
  $("film-bar").hidden = watch.hidden = false;
  film.classList.add("js");
  state("start");

  video.addEventListener("playing", tick);
  for (const e of ["pause", "volumechange"]) video.addEventListener(e, show);
  video.addEventListener("ended", () => state("name"));
  // If no source can be used, the last picture and the name are still there.
  video.addEventListener("error", end);
  const sources = video.querySelectorAll("source"); if (sources.length) sources[sources.length - 1].addEventListener("error", end);

  play.addEventListener("click", () => { if (video.paused || video.ended) { if (film.dataset.state !== "preview") watching = true; start(); } else { away = false; video.pause(); } });
  again.addEventListener("click", () => { watching = true; video.pause(); start(true); });
  // From the beginning and with sound. The focus moves on, because the button leaves with the name.
  watch.addEventListener("click", () => { watching = true; video.muted = false; video.pause(); state("playing"); start(true); play.focus({ preventScroll: true }); film.scrollIntoView({ block: "start" }); });
  sound.addEventListener("click", () => { video.muted = !video.muted; });
  // The button leaves when there is nothing left to skip, so the focus moves on.
  skip.addEventListener("click", () => { end(); again.focus({ preventScroll: true }); });

  // Captions are written by the page, so that they stay clear of the buttons.
  const track = video.textTracks[0];
  words.addEventListener("click", () => {
    const on = words.getAttribute("aria-pressed") !== "true";
    words.setAttribute("aria-pressed", on);
    if (track) track.mode = on ? "hidden" : "disabled";
    write();
  });
  function write() {
    const cue = track && track.mode === "hidden" && track.activeCues && track.activeCues[0];
    line.textContent = cue ? cue.text : "";
    line.hidden = !cue;
  }
  if (track) { track.mode = "disabled"; track.addEventListener("cuechange", write); }

  // With reduced motion: a still sky, then a simple fade to the launcher.
  function quiet() { if (!calm.matches) return; if (!video.paused) end(); else if (film.dataset.state === "start") timer = setTimeout(end, 1800); }
  calm.addEventListener("change", quiet);
  quiet();

  // It plays only while it can be seen.
  if ("IntersectionObserver" in window) new IntersectionObserver(([e]) => {
    visible = e.isIntersecting;
    if (visible && (wanted || away)) start();
    else if (!visible && !video.paused && !video.ended) { video.pause(); away = true; }
    show();
  }, { threshold: 0.2 }).observe(video);
  else { visible = true; if (wanted) start(); }
})();
