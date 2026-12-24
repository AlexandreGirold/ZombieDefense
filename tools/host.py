#!/usr/bin/env python3
"""Host a two-player game of Last Block on your own network. Standard library only.

    python3 tools/host.py                 # serves web/dist/single.html (./build-web.sh)
    python3 host.py last-block.html       # or a downloaded copy of the game

It serves the game and passes lines between the two players. It only answers machines on
a private network, and only to those who have the code in the address it prints.
"""
import http.server, ipaddress, pathlib, queue, secrets, socket, sys, threading
from urllib.parse import parse_qs, urlsplit

MAX_BODY = 2_000_000
MAX_WRONG = 20
RESERVED = ("seat ", "peer ", "full", "gone")  # only the host says these


class Lobby:
    def __init__(self):
        self.lock = threading.Lock()
        self.seats = {}  # number -> (token, outgoing queue)
        self.wrong = {}  # address -> wrong codes tried

    def join(self):
        with self.lock:
            free = next((n for n in (1, 2) if n not in self.seats), None)
            if free is None:
                return None
            token, inbox = secrets.token_hex(16), queue.Queue(maxsize=200_000)
            self.seats[free] = (token, inbox)
            inbox.put(f"seat {free} {token}")
            if len(self.seats) == 2:
                for _, box in self.seats.values():
                    box.put("peer 1")
            return free, inbox

    def leave(self, seat, inbox):
        with self.lock:
            if self.seats.get(seat, (None, None))[1] is inbox:
                del self.seats[seat]
                for _, box in self.seats.values():
                    box.put("peer 0")

    def relay(self, token, text):
        with self.lock:
            me = next((n for n, s in self.seats.items() if secrets.compare_digest(s[0], token)), None)
            if me is None:
                return False
            other = self.seats.get(3 - me)
            if other:
                for line in text.split("\n"):
                    if line and not line.startswith(RESERVED) and not other[1].full():
                        other[1].put(line.replace("\r", ""))
            return True


def make_server(page, code, port, address="0.0.0.0"):
    lobby = Lobby()

    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"
        timeout = 30

        def log_message(self, *args):
            pass

        def reply(self, status, body=b"", kind="text/plain"):
            self.send_response(status)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(body)

        def local(self):
            ip = ipaddress.ip_address(self.client_address[0])
            return ip.is_private or ip.is_loopback or ip.is_link_local

        def do_GET(self):
            url = urlsplit(self.path)
            if not self.local():
                return self.reply(403)
            if url.path == "/":
                return self.reply(200, page.read_bytes(), "text/html; charset=utf-8")
            if url.path != "/events":
                return self.reply(404)
            who = self.client_address[0]
            if lobby.wrong.get(who, 0) >= MAX_WRONG:
                return self.reply(429)
            if parse_qs(url.query).get("code", [""])[0] != code:
                lobby.wrong[who] = lobby.wrong.get(who, 0) + 1
                return self.reply(403)
            self.close_connection = True
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Connection", "close")
            self.end_headers()
            joined = lobby.join()
            if joined is None:
                self.wfile.write(b"data: full\n\n")
                return
            seat, inbox = joined
            try:
                while True:
                    try:
                        lines = [inbox.get(timeout=1)]
                        while not inbox.empty() and len(lines) < 5000:
                            lines.append(inbox.get_nowait())
                        out = "".join(f"data: {line}\n\n" for line in lines)
                    except queue.Empty:
                        out = ": still here\n\n"  # a closed tab shows up as a failed write
                    self.wfile.write(out.encode())
                    self.wfile.flush()
            except OSError:
                pass
            finally:
                lobby.leave(seat, inbox)

        def do_POST(self):
            url = urlsplit(self.path)
            size = self.headers.get("Content-Length", "")
            if not self.local() or url.path != "/send" or not size.isdigit() or int(size) > MAX_BODY:
                self.close_connection = True
                return self.reply(403)
            text = self.rfile.read(int(size)).decode("utf-8", "replace")
            token = parse_qs(url.query).get("token", [""])[0]
            self.reply(204 if token.isascii() and lobby.relay(token, text) else 403)

    server = http.server.ThreadingHTTPServer((address, port), Handler)
    server.daemon_threads = True
    return server


def lan_address():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        try:
            s.connect(("10.255.255.255", 1))  # sends nothing; picks the outgoing interface
            return s.getsockname()[0]
        except OSError:
            return None


def main():
    here = pathlib.Path(__file__).resolve().parent
    tries = [pathlib.Path(sys.argv[1])] if len(sys.argv) > 1 else [here.parent / "web/dist/single.html", here / "last-block.html"]
    page = next((p for p in tries if p.is_file()), None)
    if page is None:
        sys.exit(f"Game page not found ({', '.join(map(str, tries))}). Run ./build-web.sh, or pass the path of last-block.html.")
    code, port = f"{secrets.randbelow(10**6):06d}", 8000
    server = make_server(page, code, port)
    print(f"Last Block is being hosted. Keep this window open.\n\n  On this computer:   http://localhost:{port}/#{code}")
    ip = lan_address()
    if ip:
        print(f"  Second player:      http://{ip}:{port}/#{code}")
    print("\nBoth press TWO PLAYERS in the game. Ctrl+C stops hosting.")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
