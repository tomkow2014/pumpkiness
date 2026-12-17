"""Join an offline Java 26.4 server or start a disposable PumpkinEss server."""

import argparse
import hmac
import queue
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import uuid
import zlib
from io import BytesIO
from pathlib import Path
from urllib.parse import urlsplit


ROOT = Path(__file__).resolve().parents[3]
HOST = "127.0.0.1"
PROTOCOL = 778
CONFIG = """
default_gamemode = "Creative"
default_difficulty = "Peaceful"
spawn_protection = 0
allow_flight = true

[logging]
color = false
[commands]
use_console = true
use_tty = false
[networking.java]
address = "127.0.0.1:{port}"
online_mode = false
encryption = false
view_distance = 5
simulation_distance = 4
[networking.java.compression]
enabled = false
[networking.bedrock]
enabled = false
[networking.proxy]
enabled = false
[networking.lan_broadcast]
enabled = false
[telemetry]
enabled = false
[update_checker]
enabled = false
[plugins]
enabled = true
allow_unsigned = true
ask_permission_confirmation = false
allowed_permissions = ["fs.write.data"]
"""


def varint(n):
    if n < 0:
        raise ValueError("Expected an unsigned value")
    data = bytearray()
    while n >= 128:
        data.append((n & 127) | 128)
        n >>= 7
    data.append(n)
    return bytes(data)


def read_varint(stream):
    value = 0
    for shift in range(0, 35, 7):
        byte = stream.read(1)
        if not byte:
            raise EOFError("Connection closed")
        value |= (byte[0] & 127) << shift
        if byte[0] < 128:
            return value
    raise ValueError("Invalid VarInt")


def string(text):
    data = text.encode()
    return varint(len(data)) + data


def component(data):
    # Network NBT compound fields can arrive in any order. Render the parent
    # text before its children and skip styles, hover text and click events.
    stream = BytesIO(data)

    def number(size):
        return int.from_bytes(stream.read(size), "big")

    def value(tag):
        if tag == 8:
            return stream.read(number(2)).decode(errors="replace")
        if tag == 9:
            child = number(1)
            return "".join(value(child) for _ in range(number(4)))
        if tag == 10:
            fields = {}
            while child := number(1):
                key = value(8)
                fields[key] = value(child)
            return fields.get("text", "") + fields.get("extra", "")
        if tag in (7, 11, 12):
            stream.seek(number(4) * {7: 1, 11: 4, 12: 8}[tag], 1)
        elif 1 <= tag <= 6:
            stream.seek((1, 2, 4, 8, 4, 8)[tag - 1], 1)
        else:
            raise ValueError(f"Unknown NBT tag {tag}")
        return ""

    return value(number(1))


def key_exchange(data, name):
    """Pumpkin protocol 778 offline key exchange (session_key_exchange.rs)."""
    packet = BytesIO(data)
    salt = packet.read(8)
    server = packet.read(read_varint(packet))
    public = packet.read(read_varint(packet))
    if packet.read(1) != b"\0":
        raise RuntimeError("This server requires a Mojang session. TestBot is offline-only.")
    try:
        from cryptography.hazmat.primitives import hashes, serialization
        from cryptography.hazmat.primitives.asymmetric import x25519
        from cryptography.hazmat.primitives.ciphers import Cipher, algorithms
        from cryptography.hazmat.primitives.kdf.hkdf import HKDF
        from cryptography.hazmat.decrepit.ciphers.modes import CFB8
    except ImportError:
        raise RuntimeError("Encrypted offline servers require cryptography>=49") from None

    peer = serialization.load_der_public_key(public)
    if not isinstance(peer, x25519.X25519PublicKey):
        raise ValueError("Expected an X25519 server key")
    private = x25519.X25519PrivateKey.generate()
    client = private.public_key().public_bytes(
        serialization.Encoding.DER, serialization.PublicFormat.SubjectPublicKeyInfo
    )
    secret = private.exchange(peer)
    params = b";a=" + server + b";b=" + name.encode()
    hkdf_salt = salt + struct.pack(">3Q", 3195254534265565831, 8302438179253405948,
                                   6794457759077931664)

    def derive(info, size):
        return HKDF(hashes.SHA256(), size, hkdf_salt, info).derive(secret)

    transcript = b"+".join([struct.pack(">I", PROTOCOL), salt, b"\x02", server,
                             public, name.encode(), client])
    signature = hmac.digest(derive(b"verify" + params, 32), transcript, "sha256")

    # Java Arrays.hashCode(byte[]) seeds Random.nextBytes for the two IVs.
    seed = 1
    for byte in struct.unpack("32b", signature):
        seed = (31 * seed + byte) & 0xffffffff
    if seed >= 2**31:
        seed -= 2**32
    seed ^= 0x5DEECE66D
    ivs = bytearray()
    for _ in range(8):
        seed = (seed * 0x5DEECE66D + 11) & ((1 << 48) - 1)
        ivs.extend(struct.pack("<I", seed >> 16))

    def cipher(direction, iv):
        key = derive(direction + params + f";protocol={PROTOCOL}".encode(), 16)
        return Cipher(algorithms.AES(key), CFB8(bytes(iv)))

    return (varint(len(client)) + client + signature,
            cipher(b"a_to_b", ivs[:16]).decryptor(),
            cipher(b"b_to_a", ivs[16:]).encryptor())


class Bot:
    def __init__(self, sock, name, host):
        self.sock = sock
        self.host = host
        self.name = name
        self.loaded = False
        self.threshold = None
        self.encrypt = self.decrypt = None
        self.send_lock = threading.Lock()

    def send(self, packet_id, payload=b""):
        packet = varint(packet_id) + payload
        if self.threshold is not None:
            if len(packet) >= self.threshold:
                packet = varint(len(packet)) + zlib.compress(packet)
            else:
                packet = b"\0" + packet
        frame = varint(len(packet)) + packet
        with self.send_lock:
            self.sock.sendall(self.encrypt.update(frame) if self.encrypt else frame)

    def read(self, size):
        data = self.stream.read(size)
        if len(data) != size:
            raise EOFError("Connection closed")
        return self.decrypt.update(data) if self.decrypt else data

    def packet(self):
        size = read_varint(self)
        if not 0 < size < 2**21:
            raise ValueError(f"Invalid packet length: {size}")
        packet = BytesIO(self.read(size))
        if self.threshold is not None:
            length = read_varint(packet)
            if length:
                if not self.threshold <= length <= 2**23:
                    raise ValueError("Invalid uncompressed packet size")
                decoder = zlib.decompressobj()
                raw = decoder.decompress(packet.read(), length + 1)
                if not decoder.eof or len(raw) != length:
                    raise ValueError("Invalid compressed packet")
                packet = BytesIO(raw)
        return read_varint(packet), packet.read()

    def command(self, command):
        self.send(7, string(command))

    def run(self, events):
        port = self.sock.getpeername()[1]
        self.send(0, varint(PROTOCOL) + string(self.host) + struct.pack(">HB", port, 2))
        self.send(0, string(self.name) + uuid.uuid4().bytes)
        state = "login"
        threshold = None
        pending = None
        with self.sock.makefile("rb") as self.stream:
            while True:
                kind, data = self.packet()
                if state == "login":
                    if kind == 0:
                        reason = BytesIO(data)
                        raise RuntimeError(reason.read(read_varint(reason)).decode(errors="replace"))
                    if kind == 1:
                        reply, *pending = key_exchange(data, self.name)
                        self.send(1, reply)
                        continue
                    if kind == 6 and pending and data == b"\x01":
                        self.send(5)
                        self.decrypt, self.encrypt = pending
                        pending = None
                        continue
                    if kind == 3:
                        threshold = read_varint(BytesIO(data))
                        continue
                    if kind != 2:
                        raise RuntimeError(f"Unexpected login packet {kind}: {data[:200]!r}")
                    # Protocol 778 switches compression after login acknowledgement.
                    self.send(3)
                    self.threshold = threshold
                    state = "config"
                    self.send(0, string("en_us") + bytes([4, 0, 1, 127, 1, 0, 1]))
                elif state == "config":
                    if kind == 15:  # No known packs
                        self.send(7, b"\0")
                    elif kind == 3:
                        self.send(3)
                        state = "play"
                    elif kind in (4, 5):
                        self.send(kind, data)
                    elif kind == 2:
                        raise RuntimeError(component(data) or repr(data[:200]))
                else:
                    self.play(kind, data, events)

    def play(self, kind, data, events):
        if kind == 74:
            # Echo teleport ID, XYZ and rotation, skipping the velocity vector.
            packet = BytesIO(data)
            read_varint(packet)
            end = packet.tell() + 24
            self.send(0, data[:end] + data[end + 24:end + 32])
            if not self.loaded:
                self.send(44)  # Player loaded
                self.loaded = True
                events.put(True)
        elif kind == 46:
            self.send(28, data)  # Keep alive
        elif kind == 63:
            self.send(45, data)  # Pong
        elif kind == 12:
            self.send(11, struct.pack(">f", 10))  # Desired chunks per tick
        elif kind == 33:
            raise RuntimeError(component(data) or repr(data[:200]))
        elif kind in (90, 125):
            label = " action bar" if kind == 90 or data[-1] else ""
            text = component(data)
            if text:
                print(f"[{self.name}{label}] {text}", flush=True)


def console(server, bot, events):
    def receive():
        try:
            bot.run(events)
        except Exception as error:
            events.put(error)

    def keyboard():
        for line in sys.stdin:
            events.put(line.strip())
        events.put("quit")

    threading.Thread(target=receive, daemon=True).start()
    try:
        status = events.get(timeout=15)
    except queue.Empty:
        raise TimeoutError("Bot login timed out") from None
    if isinstance(status, Exception):
        raise status
    if server is None:
        print(f"Connected to {bot.host}:{bot.sock.getpeername()[1]} as {bot.name}. "
              "Use /command or quit to disconnect.", flush=True)
    else:
        print(f"Join with Java 26.4 at {HOST}:{bot.sock.getpeername()[1]}. "
              f"/command as {bot.name}, !command as server, platform for safe footing, "
              "quit to stop.", flush=True)
    threading.Thread(target=keyboard, daemon=True).start()
    while True:
        line = events.get()
        if isinstance(line, Exception):
            raise line
        if line == "quit":
            return
        if line.startswith("/") and len(line) > 1:
            bot.command(line[1:])
        elif server is None and line:
            print("Only /commands and quit are available on an existing server.")
        elif line == "platform":
            prefix = f"execute at {bot.name} run "
            server.stdin.write(prefix + "fill ~-4 199 ~-4 ~4 199 ~4 stone\n")
            server.stdin.write(prefix + f"tp {bot.name} ~ 200 ~\n")
            server.stdin.flush()
        elif line.startswith("!"):
            server.stdin.write(line[1:] + "\n")
            server.stdin.flush()
        elif line:
            print("Use / for player commands, ! for console commands, or quit.")


def connect(host, port, name, events, server=None):
    with socket.create_connection((host, port), timeout=10) as sock:
        sock.settimeout(60)
        try:
            console(server, Bot(sock, name, host), events)
        finally:
            try:
                sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass


def run(args, directory):
    (directory / "pumpkin.toml").write_text(CONFIG.format(port=args.port))
    (directory / "plugins").mkdir()
    shutil.copyfile(args.plugin, directory / "plugins/pumpkin_ess.wasm")
    events = queue.Queue()
    server = subprocess.Popen(
        [args.server.resolve()], cwd=directory, stdin=subprocess.PIPE,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        errors="replace", start_new_session=True,
    )

    def logs():
        loaded = False
        for line in server.stdout:
            print(line, end="", flush=True)
            if "Loaded pumpkiness" in line:
                loaded = True
            if "Server is now running" in line:
                events.put(loaded)
        events.put(RuntimeError("Pumpkin stopped"))

    try:
        threading.Thread(target=logs, daemon=True).start()
        try:
            status = events.get(timeout=90)
        except queue.Empty:
            raise TimeoutError("Pumpkin startup timed out") from None
        if isinstance(status, Exception):
            raise status
        if not status:
            raise RuntimeError("PumpkinEss failed to load")
        connect(HOST, args.port, args.name, events, server)
    finally:
        if server.poll() is None:
            try:
                try:
                    server.stdin.write("stop\n")
                    server.stdin.flush()
                except BrokenPipeError:
                    pass
                server.wait(timeout=15)
            except subprocess.TimeoutExpired:
                server.kill()
                server.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, default=ROOT / "pumpkin-X64-v3-Linux")
    parser.add_argument("--plugin", type=Path, default=ROOT / "plugins/pumpkin_ess.wasm")
    parser.add_argument("--connect", metavar="HOST[:PORT]",
                        help="join an existing offline server (default port 25565)")
    parser.add_argument("--port", type=int)
    parser.add_argument("--name", default="TestBot")
    args = parser.parse_args()
    if args.connect is not None:
        try:
            address = urlsplit("//" + args.connect)
            host, port = address.hostname, address.port
        except ValueError as error:
            parser.error(str(error))
        if not host or address.username is not None or address.path or address.query or address.fragment:
            parser.error("Expected --connect HOST[:PORT]")
        if port is not None and args.port is not None:
            parser.error("Specify the port only once")
        if port is not None:
            args.port = port
    if args.port is None:
        args.port = 25565 if args.connect else 25567
    if not 1 <= args.port <= 65535 or not re.fullmatch(r"[a-zA-Z0-9_]{1,16}", args.name):
        parser.error("Use port 1–65535 and a valid Java username")
    try:
        if args.connect:
            connect(host, args.port, args.name, queue.Queue())
        else:
            with tempfile.TemporaryDirectory(prefix="pumpkiness-") as tmp:
                run(args, Path(tmp))
    except KeyboardInterrupt:
        pass
    except (OSError, RuntimeError, EOFError, ValueError, zlib.error) as error:
        sys.exit(str(error))
