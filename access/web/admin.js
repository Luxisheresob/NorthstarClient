"use strict";
const $ = id => document.getElementById(id);
const say = (text, bad) => { $("say").textContent = text || ""; $("say").className = bad ? "error" : ""; };
const when = t => t ? new Date(t * 1000).toLocaleString() : "";
async function call(path, body) {
  let r;
  try { r = await fetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body || {}) }); }
  catch { throw new Error("The service can't be reached."); }
  const v = await r.json().catch(() => ({}));
  if (!r.ok) { const e = new Error(v.error || "Something went wrong."); e.status = r.status; throw e; }
  return v;
}
const show = id => { for (const s of ["review", "login", "list"]) $(s).hidden = s !== id; };
let preview = false;
const outcome = v => `The request was ${v.status}. ` + (preview ? "No email was sent, because this is a development preview. The message is in the outbox folder." : v.told ? "An email with the outcome was handed to the mail provider." : "The email to the person could not be sent. You can send it again on the admin page.");

// The secret of an approval link stays in this page's memory and leaves the address bar at once.
let token = location.pathname === "/review" ? location.hash.slice(1) : "";
if (token) history.replaceState(null, "", "/review");

async function review() {
  try {
    const v = await call("/api/review", { token });
    $("review-email").textContent = v.email;
    $("review-when").textContent = when(v.requested);
    show("review");
  } catch (e) { say(e.message, true); list(); }
}
async function decide(approve) {
  $("review-yes").disabled = $("review-no").disabled = true;
  try { const v = await call("/api/decide", { token, approve }); token = ""; $("review").hidden = true; say(outcome(v), !v.told); }
  catch (e) { say(e.message, true); $("review-yes").disabled = $("review-no").disabled = false; }
}

let requests = [], ticket = "";
async function list() {
  try { const v = await call("/api/admin/list"); requests = v.requests; show("list"); draw(); }
  catch (e) { if (e.status === 401) show("login"); else say(e.message, true); }
}
function draw() {
  const want = document.querySelector("input[name=show]:checked").value;
  const rows = requests.filter(r => !want || r.status === want);
  $("none").hidden = rows.length > 0;
  $("rows").replaceChildren(...rows.map(r => {
    const tr = document.createElement("tr");
    const cell = (text, cls) => { const td = document.createElement("td"); td.textContent = text; if (cls) td.className = cls; tr.append(td); return td; };
    const button = (td, text, path, body) => {
      const b = document.createElement("button");
      b.textContent = text;
      b.setAttribute("aria-label", `${text}: ${r.email}`);
      b.onclick = async () => { b.disabled = true; try { const v = await call(path, { id: r.id, ...body }); say(outcome(v), !v.told); } catch (e) { say(e.message, true); } list(); };
      td.append(b);
    };
    cell(r.email); cell(r.status, r.status); cell(when(r.requested)); cell(when(r.decided));
    const td = cell("");
    if (r.status === "pending") { button(td, "Approve", "/api/admin/decide", { approve: true }); button(td, "Reject", "/api/admin/decide", { approve: false }); }
    else if (!r.told) button(td, "Send email again", "/api/admin/tell");
    return tr;
  }));
}

$("review-yes").onclick = () => decide(true);
$("review-no").onclick = () => decide(false);
$("send-code").onclick = async () => {
  try { ticket = (await call("/api/admin/code")).ticket; say(preview ? "No email was sent. The code is in the newest file of the outbox folder." : "The code is on its way. It is valid for 15 minutes."); $("code-form").hidden = false; $("code").focus(); }
  catch (e) { say(e.message, true); }
};
$("code-form").onsubmit = async e => {
  e.preventDefault();
  try { await call("/api/admin/login", { ticket, code: $("code").value.trim() }); $("code").value = ""; say(""); list(); }
  catch (x) { say(x.message, true); }
};
$("refresh").onclick = () => { say(""); list(); };
$("logout").onclick = async () => { await call("/api/admin/logout").catch(() => {}); requests = []; $("rows").replaceChildren(); $("code-form").hidden = true; show("login"); };
for (const r of document.querySelectorAll("input[name=show]")) r.onchange = draw;
fetch("/api/info").then(r => r.json()).then(v => { preview = v.delivery === "preview"; $("preview").hidden = !preview; if (v.delivery === "unavailable") say("Email delivery is not set up, so nobody can sign in or ask for access yet.", true); }).catch(() => {});
if (token) review(); else list();
