"""Makes the film on the home page. Needs Python 3, ffmpeg and Microsoft Edge or Chrome. See README.md.

  film.py stills OUT 1.0,9.6,16.4 [--phone] [--size 960x540]   single pictures
  film.py sound OUT.wav                                        the sound, 30 seconds
  film.py video OUT.mkv [--phone] [--fps 60] [--size 1920x1080] lossless pictures, 30 seconds

The browser runs without a window, with a new profile folder. The server answers this computer only.
"""
import argparse, http.server, os, pathlib, re, shutil, subprocess, sys, tempfile, threading, time, urllib.parse

HERE = pathlib.Path(__file__).resolve().parent
UI = HERE.parents[1] / "target" / "ui" / "film-library.png"  # drawn by the launcher itself
BROWSERS = [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe"]

p = argparse.ArgumentParser()
p.add_argument("what", choices=["stills", "sound", "video"]); p.add_argument("out"); p.add_argument("at", nargs="?", default="")
p.add_argument("--phone", action="store_true"); p.add_argument("--side", action="store_true"); p.add_argument("--fps", type=int, default=60); p.add_argument("--size", default="1920x1080"); p.add_argument("--sub", type=int, default=20); p.add_argument("--skin", action="store_true"); p.add_argument("--bare", action="store_true")
a = p.parse_args()
w, h = map(int, a.size.split("x")); out = pathlib.Path(a.out)
done, failed, frames = threading.Event(), [], 0
raw = ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", f"{w}x{h}"]
video = None
if a.what == "video":
    video = subprocess.Popen(raw + ["-r", str(a.fps), "-i", "-", "-vf", "vflip", "-c:v", "libx264rgb", "-qp", "0", "-preset", "ultrafast", str(out)], stdin=subprocess.PIPE)
elif a.what == "stills": out.mkdir(parents=True, exist_ok=True)


class Server(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *_): pass
    def answer(self, code=200, body=b"", kind="text/plain"):
        self.send_response(code); self.send_header("Content-Type", kind); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        path = self.path.split("?")[0]
        files = {"/": (HERE / "film.html", "text/html; charset=utf-8"), "/film.js": (HERE / "film.js", "text/javascript; charset=utf-8"), "/ui.png": (UI, "image/png")}
        if path not in files: return self.answer(404)
        self.answer(200, files[path][0].read_bytes(), files[path][1])
    def do_POST(self):
        global frames
        u = urllib.parse.urlparse(self.path); q = urllib.parse.parse_qs(u.query); body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        name = pathlib.Path(q.get("name", ["x"])[0]).name
        if u.path == "/frame":
            video.stdin.write(body); frames += 1
            if frames % (a.fps * 5) == 0: print(f"{frames // a.fps} s", flush=True)
        elif u.path == "/still": subprocess.run(raw + ["-i", "-", "-vf", "vflip", "-frames:v", "1", str(out / f"{name}.png")], input=body, check=True)
        elif u.path == "/file": (out / name).write_bytes(body)
        elif u.path == "/sound":
            # One gain for the whole film, so that the quiet opening stays quieter than the end. Exactly 30 seconds.
            pcm = ["-f", "f32le", "-ar", "48000", "-ac", "2", "-i", "-"]
            text = subprocess.run(["ffmpeg", "-hide_banner", "-nostats", *pcm, "-af", "highpass=f=32,ebur128", "-f", "null", "-"], input=body, capture_output=True, check=True).stderr.decode()
            gain = -17 - float(re.findall(r"I:\s+(-?[\d.]+) LUFS", text)[-1])
            subprocess.run(["ffmpeg", "-v", "error", "-y", *pcm, "-af", f"highpass=f=32,volume={gain}dB,alimiter=limit=0.82:level=false:attack=4:release=80,atrim=0:30,apad=whole_dur=30", "-c:a", "pcm_s16le", str(out)], input=body, check=True)
        elif u.path == "/log": print(body.decode("utf-8", "replace"), flush=True)
        elif u.path == "/done":
            if "failed" in q: failed.append(1)
            done.set()
        self.answer()


class Quiet(http.server.ThreadingHTTPServer):
    def handle_error(self, *_): pass  # the browser closes its connections when it ends
server = Quiet(("127.0.0.1", 0), Server); threading.Thread(target=server.serve_forever, daemon=True).start()
query = {"w": w, "h": h, "fps": a.fps, "sub": a.sub}
if a.phone: query["end"] = "phone"
if a.skin: query["skin"] = 1
if a.side: query["side"] = 1
if a.bare: query["bare"] = 1
if a.what == "stills": query["at"] = a.at
if a.what == "sound": query["sound"] = 1
folder = tempfile.mkdtemp(prefix="northstar-film-")
browser = subprocess.Popen([next(b for b in BROWSERS if os.path.exists(b)), "--headless=new", f"--user-data-dir={folder}", "--no-first-run", "--disable-extensions", "--disable-background-timer-throttling", "--force_high_performance_gpu", "--mute-audio", f"http://127.0.0.1:{server.server_port}/?{urllib.parse.urlencode(query)}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
start = time.time()
ok = done.wait(1500) and not failed
browser.terminate(); browser.wait(20)
if video: video.stdin.close(); ok = video.wait() == 0 and ok and frames == 30 * a.fps
server.shutdown(); time.sleep(1); shutil.rmtree(folder, ignore_errors=True)
print(("done" if ok else "FAILED") + f" in {time.time() - start:.0f} s" + (f", {frames} pictures" if video else "")); sys.exit(0 if ok else 1)
