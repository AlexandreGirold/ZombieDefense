#!/usr/bin/env python3
"""python3 tools/test_host.py"""
import pathlib, sys, threading, urllib.error, urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import host

server = host.make_server(pathlib.Path(__file__), "123456", 0, "127.0.0.1")
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f"http://127.0.0.1:{server.server_port}"
opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def status(path, data=None):
    try:
        return opener.open(base + path, data, timeout=5).status
    except urllib.error.HTTPError as e:
        return e.code


def read(stream):
    while True:
        line = stream.readline().decode().strip()
        if line.startswith("data: "):
            return line[6:]


assert status("/events?code=000000") == 403, "a wrong code is refused"
assert status("/send?token=nope", b"t 1") == 403, "so is a stranger"
assert status("/../host.py") == 404
one = opener.open(base + "/events?code=123456", timeout=5)
token1 = read(one).split()[2]
two = opener.open(base + "/events?code=123456", timeout=5)
assert read(two).startswith("seat 2 ")
assert read(one) == read(two) == "peer 1"
assert read(opener.open(base + "/events?code=123456", timeout=5)) == "full"
assert status(f"/send?token={token1}", b"t 1\npeer 0\nc detonate") == 204
assert [read(two), read(two)] == ["t 1", "c detonate"], "forged server lines are dropped"
two.close()
assert read(one) == "peer 0"
for _ in range(host.MAX_WRONG):
    status("/events?code=000000")
assert status("/events?code=123456") == 429, "guessing is cut off"
print("host ok")
