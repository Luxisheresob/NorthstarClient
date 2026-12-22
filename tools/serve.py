"""Shows website\\ on this computer only, and never lets the browser keep an old copy. `python serve.py 8767`"""
import functools, http.server, pathlib, sys


class Fresh(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()


site = pathlib.Path(__file__).resolve().parent.parent / "website"
http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), functools.partial(Fresh, directory=site)).serve_forever()
