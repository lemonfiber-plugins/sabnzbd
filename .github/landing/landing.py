"""landing.py <adapter image>: a download added with no category lands below the data folder and is there after the container is made anew."""
import binascii, json, os, pathlib, secrets, socketserver, subprocess, sys, tempfile, threading, time, tomllib, urllib.parse, urllib.request

ADAPTER = sys.argv[1]
HERE = pathlib.Path(tempfile.mkdtemp())
SERVICE = next(one for one in tomllib.loads(pathlib.Path("plugin.toml").read_text())["service"] if one["id"] == "sabnzbd")
IMAGE = f"{SERVICE['image']}@{SERVICE['digest']}"
STARTING = pathlib.Path("config/sabnzbd/sabnzbd.ini")
LOOKS_WITHIN = 150
NAME, WORD = "landing", secrets.token_hex(16)
FIRST, SECOND = "First.Download.2026.mkv", "Second.Download.2026.mkv"
NET = "landing"
wrong = []


def docker(*what): return subprocess.run(["docker", *what], capture_output=True, text=True)


def verdict(what, good, seen=""):
    print("ok  " if good else "FAIL", what, seen, flush=True)
    if not good: wrong.append(what)


def until(what, seconds):
    """What `what` answers once it answers anything, asked for `seconds`."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            if came := what(): return came
        except (OSError, ValueError, KeyError): pass
        time.sleep(2)
    return None


def ask(url, data=None, headers=None, opener=urllib.request.build_opener()):
    with opener.open(urllib.request.Request(url, data=data, headers=headers or {}), timeout=20) as answer: return answer.read().decode("utf-8", "replace")


def gateway():
    """Where a container of the network finds this machine."""
    docker("network", "create", NET)
    return docker("network", "inspect", "-f", "{{(index .IPAM.Config 0).Gateway}}", NET).stdout.strip()


HOST = gateway()


class Threads(socketserver.ThreadingMixIn, socketserver.TCPServer): allow_reuse_address = daemon_threads = True


PART = 400_000


class News(socketserver.StreamRequestHandler):
    """A news server holding every article asked for, in yEnc."""
    SAID = {"MODE": "200 reader", "GROUP": "211 1 1 1 alt.landing", "QUIT": "205 bye"}
    CODES = {"ARTICLE": 220, "HEAD": 221, "BODY": 222, "STAT": 223}

    def tell(self, line): self.wfile.write(line.encode() + b"\r\n")

    def handle(self):
        self.tell("200 ready")
        while line := self.rfile.readline():
            words = line.decode("latin1").split() or [""]
            verb = words[0].upper()
            if verb in self.CODES: self.held(verb, words[-1])
            elif verb == "AUTHINFO": self.tell("381 more" if words[1].upper() == "USER" else "281 welcome")
            else: self.tell(self.SAID.get(verb, "500 not here"))
            if verb == "QUIT": return

    def held(self, verb, named):
        title, _, number = named.strip("<>").partition("@")[0].rpartition("-")
        if title not in PAYLOADS: return self.tell("430 no such article")
        self.tell(f"{self.CODES[verb]} 0 {named}")
        if verb == "STAT": return None
        head = f"Subject: landing\r\nMessage-ID: {named}\r\n".encode() if verb in ("ARTICLE", "HEAD") else b""
        body = article(title, int(number)) if verb in ("ARTICLE", "BODY") else b""
        self.wfile.write(head + (b"\r\n" if head and body else b"") + body + b".\r\n")
        return None


def article(title, number):
    body = PAYLOADS[title]; begin = (number - 1) * PART; data = body[begin:begin + PART]; lines = bytearray()
    for at in range(0, len(data), 128):
        for byte in data[at:at + 128]:
            code = (byte + 42) & 255
            lines += bytes((61, (code + 64) & 255)) if code in (0, 9, 10, 13, 32, 46, 61) else bytes((code,))
        lines += b"\r\n"
    parts = -(-len(body) // PART)
    return (f"=ybegin part={number} total={parts} line=128 size={len(body)} name={title}\r\n=ypart begin={begin + 1} end={begin + len(data)}\r\n".encode()
            + bytes(lines) + f"=yend size={len(data)} part={number} pcrc32={binascii.crc32(data):08x}\r\n".encode())


def nzb(title):
    parts = -(-len(PAYLOADS[title]) // PART)
    held = "".join(f'<segment bytes="{PART}" number="{one}">{title}-{one}@landing</segment>' for one in range(1, parts + 1))
    return (f'<?xml version="1.0" encoding="UTF-8"?><nzb xmlns="http://www.newzbin.com/DTD/2003/nzb"><file poster="landing" date="1798600000" subject="&quot;{title}&quot; yEnc (1/{parts})">'
            f'<groups><group>alt.landing</group></groups><segments>{held}</segments></file></nzb>').encode()


PAYLOADS = {title: os.urandom(2_000_000) for title in (FIRST, SECOND)}
SERVED = News, 18119


BELOW = {"completedir": "/data/downloads/complete", "downloaddir": "/data/downloads/incomplete"}
WAS = {"completedir": "/config/Downloads/complete", "downloaddir": "/config/Downloads/incomplete"}
OLD = [("complete_dir = /data/downloads/complete\n", ""), ("download_dir = /data/downloads/incomplete\n", "")]
CHOSEN = [("complete_dir = /data/downloads/complete", "complete_dir = /data/mine"), ("download_dir = /data/downloads/incomplete", "download_dir = /data/unfinished")]


def filled(text):
    server = {"name": HOST, "displayname": HOST, "host": HOST, "port": 18119, "connections": 2, "enable": 1, "ssl": 0, "username": NAME, "password": WORD}
    return text.replace("{{secret:upstream-key}}", WORD) + f"\n[servers]\n[[{HOST}]]\n" + "".join(f"{key} = {value}\n" for key, value in server.items())


class Stand:
    """One service started as lemonfiber starts it, over its starting file with `changed` replaced in it."""
    def __init__(self, name, port, changed=()):
        self.name, self.port = name, port
        self.config, self.data, self.keys = (HERE / name / one for one in ("config", "data", "adapter"))
        for one in (self.config, self.data, self.keys): one.mkdir(parents=True)
        text = filled(STARTING.read_text())
        for old, new in changed:
            if old not in text: raise SystemExit(f"the starting file holds no {old!r}")
            text = text.replace(old, new)
        at = self.config / "sabnzbd.ini"; at.parent.mkdir(parents=True, exist_ok=True); at.write_text(text)
        self.start()

    def start(self):
        docker("rm", "-f", self.name)
        done = docker("run", "-d", "--name", self.name, "--network", NET, "-p", f"127.0.0.1:{self.port}:8080", "-e", f"PUID={os.getuid()}", "-e", f"PGID={os.getgid()}", "-v", f"{self.config}:/config", "-v", f"{self.data}:/data", IMAGE)
        if done.returncode: raise SystemExit(done.stderr)
        if not until(self.folders, 120): raise SystemExit(f"{self.name} did not answer")

    def adapted(self):
        """The adapter in front of it, as lemonfiber runs it."""
        (self.keys / "lemonfiber.key").write_text(secrets.token_hex(16)); (self.keys / "upstream.json").write_text(json.dumps({"api_key": WORD}))
        docker("run", "-d", "--name", f"{self.name}-adapter", "--network", NET, "--add-host", f"sabnzbd:{self.address()}", "--user", f"{os.getuid()}:{os.getgid()}", "--read-only", "--cap-drop", "ALL", "-v", f"{self.keys}:/config:ro", ADAPTER)

    def holds(self, title):
        """Every place below the service's mounts that holds `title` whole."""
        return sorted(str(one.relative_to(HERE / self.name)) for one in (HERE / self.name).rglob("*") if one.is_file() and one.stat().st_size == len(PAYLOADS[title]) and one.read_bytes() == PAYLOADS[title])

    def address(self): return docker("inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", self.name).stdout.strip()

    def asked(self, mode, data=None, headers=None, **fields):
        return json.loads(ask(f"http://127.0.0.1:{self.port}/api?" + urllib.parse.urlencode({"mode": mode, "output": "json", "apikey": WORD, **fields}), data, headers))

    def folders(self):
        held = self.asked("fullstatus", skip_dashboard=1)["status"]; return {one: held[one].rstrip("/") for one in BELOW}

    def add(self, title):
        body = f'--landing\r\nContent-Disposition: form-data; name="name"; filename="{title}.nzb"\r\nContent-Type: application/x-nzb\r\n\r\n'.encode() + nzb(title) + b"\r\n--landing--\r\n"
        self.asked("addfile", body, {"Content-Type": "multipart/form-data; boundary=landing"})

    def finished(self, title): return any(one["name"].startswith(title.split(".")[0]) and one["status"] == "Completed" for one in self.asked("history")["history"]["slots"])


def main():
    handler, port = SERVED
    threading.Thread(target=Threads(("0.0.0.0", port), handler).serve_forever, daemon=True).start()

    fresh = Stand("landing-fresh", 31001)
    verdict("a new install names folders below the data folder", fresh.folders() == BELOW, fresh.folders())
    fresh.add(FIRST)
    landed = until(lambda: fresh.finished(FIRST) and fresh.holds(FIRST), 120)
    verdict("a download with no category lands in the data folder", bool(landed) and all(one.startswith("data/downloads/complete/") for one in landed), landed)
    fresh.start()
    verdict("it is there after the container is made anew", bool(landed) and fresh.holds(FIRST) == landed, fresh.holds(FIRST))

    held = Stand("landing-held", 31002, OLD)
    verdict("an earlier install names the folders it was set up with", held.folders() == WAS, held.folders())
    held.add(FIRST)
    first = until(lambda: held.finished(FIRST) and held.holds(FIRST), 120)
    verdict("a download with no category lands beside its settings there", bool(first) and all(one.startswith("config/") for one in first), first)
    held.adapted()
    verdict("the adapter changes them", until(lambda: held.folders() == BELOW, LOOKS_WITHIN), held.folders())
    verdict("what was downloaded before is not moved", bool(first) and held.holds(FIRST) == first, held.holds(FIRST))
    held.add(SECOND)
    landed = until(lambda: held.finished(SECOND) and held.holds(SECOND), 120)
    verdict("what is added after that lands in the data folder", bool(landed) and all(one.startswith("data/downloads/complete/") for one in landed), landed)

    chosen = Stand("landing-chosen", 31003, CHOSEN)
    picked = chosen.folders()
    chosen.adapted(); time.sleep(LOOKS_WITHIN)
    verdict("a folder somebody chose is left alone", chosen.folders() == picked and picked != BELOW, chosen.folders())
    verdict("the adapter ran all that time", docker("inspect", "-f", "{{.State.Running}}", "landing-chosen-adapter").stdout.strip() == "true")


try: main()
finally:
    for one in ("fresh", "held", "chosen"):
        if wrong: print(docker("logs", "--tail", "40", f"landing-{one}-adapter").stderr.replace(WORD, "<withheld>"))
        docker("rm", "-f", f"landing-{one}-adapter", f"landing-{one}")
    docker("network", "rm", NET)
sys.exit(1 if wrong else 0)
