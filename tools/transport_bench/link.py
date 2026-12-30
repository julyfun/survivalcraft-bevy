"""Isolated Linux link. From the repository root, with a new output path:

cargo dev -p sc-server --example transport_trace -- target/replay.frames
cd tools/transport_bench && cargo build-dev
unshare -Urn python3 link.py ../../target/replay.frames loss 21 | python3 summary.py
"""
import argparse
import fcntl
import heapq
import json
import os
import random
import select
import socket
import struct
import subprocess
import time
from pathlib import Path

# One-way ms, packet loss, Mbit/s per direction, ticks per chunk, egress B/s.
LINKS = {
    "near": (2, 0, 20, 1, 0),
    "wan": (45, 0, 3, 1, 0),
    "loss": (45, 0.01, 3, 1, 0),
    "slow": (45, 0.01, 1, 1, 0),
    "low": (45, 0.01, 0.512, 1, 0),
    "paced": (45, 0.01, 0.512, 4, 0),
    "budget": (45, 0.01, 0.512, 1, 64000),
    "reserve": (45, 0.01, 0.512, 1, 54400),
}
MODES = ["tcp", "single", "dual", "datagram"]


def setup():
    if socket.if_nameindex() != [(1, "lo")]:
        raise RuntimeError("Use a fresh network namespace")
    fd = os.open("/dev/net/tun", os.O_RDWR | os.O_NONBLOCK)
    # TUNSETIFF, IFF_TUN | IFF_NO_PI. No offloads, one IP packet per read.
    fcntl.ioctl(fd, 0x400454CA, struct.pack("16sH", b"link0", 0x1001))
    subprocess.run(["ip", "addr", "add", "10.0.0.1/30", "dev", "link0"], check=True)
    subprocess.run(["ip", "link", "set", "link0", "mtu", "1500", "up"], check=True)
    return fd


def usage(pid):
    # The two endpoints run together on a single Tokio thread.
    root = Path(f"/proc/{pid}")
    cpu_ns = int((root / "schedstat").read_text().split()[0])
    peak_kib = int((root / "status").read_text().split("VmHWM:")[1].split()[0])
    return cpu_ns, peak_kib


def run(fd, binary, trace, mode, profile, seed):
    delay, loss, rate, stride, budget = LINKS[profile]
    rng = [random.Random(seed * 2 + i) for i in range(2)]
    available = [0., 0.]
    pending = []
    packets = dropped = overflow = wire = down_wire = 0
    started = False
    with subprocess.Popen([binary, mode, trace, str(stride), str(budget)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as child:
        try:
            deadline = time.monotonic() + 60
            while True:
                now = time.monotonic()
                if now > deadline:
                    raise TimeoutError((mode, profile, seed))
                while pending and pending[0][0] <= now:
                    packet = heapq.heappop(pending)[1]
                    if os.write(fd, packet) != len(packet):
                        raise OSError("Incomplete TUN packet")
                wait = max(0., pending[0][0] - now) if pending else 1.
                ready = select.select([fd, child.stdout], [], [], wait)[0]
                if child.stdout in ready:
                    line = child.stdout.readline()
                    if not line:
                        raise RuntimeError("Replay exited early")
                    if started:
                        cpu, peak = usage(child.pid)
                        result = json.loads(line)
                        result.update(mode=mode, profile=profile, seed=seed,
                                      packets=packets, dropped=dropped, overflow=overflow, wire=wire,
                                      down_wire=down_wire, cpu_ms=(cpu-base)/1e6, rss_kib=peak)
                        child.stdin.close()
                        if child.wait(timeout=3):
                            raise RuntimeError("Replay failed")
                        return result
                    assert line.strip() == "ready"
                    base, _ = usage(child.pid)
                    started = True
                    child.stdin.write("start\n")
                    child.stdin.flush()
                if fd not in ready:
                    continue
                packet = os.read(fd, 65535)
                if packet[0] >> 4 == 6:
                    continue  # IPv6 neighbor discovery
                assert packet[0] == 0x45 and len(packet) <= 1500
                direction = int(packet[20:22] == struct.pack("!H", 4040))
                now = time.monotonic()
                if started:
                    packets += 1
                    wire += len(packet)
                    if direction:
                        down_wire += len(packet)
                    if available[direction] - now > 0.12:
                        overflow += 1
                        continue
                available[direction] = max(now, available[direction]) + len(packet)*8/(rate*1e6)
                if started and rng[direction].random() < loss:
                    dropped += 1
                    continue
                # Exchange only IPv4 endpoints. The checksum sum is unchanged.
                reflected = packet[:12] + packet[16:20] + packet[12:16] + packet[20:]
                heapq.heappush(pending, (available[direction]+delay/1000, reflected))
        finally:
            if child.poll() is None:
                child.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("trace")
    parser.add_argument("profile", choices=LINKS)
    parser.add_argument("seed", type=int)
    parser.add_argument("--binary", default="target/dev/debug/transport-bench")
    parser.add_argument("--mode", choices=MODES)
    args = parser.parse_args()
    tun = setup()
    first = args.seed % len(MODES)
    for mode in ([args.mode] if args.mode else MODES[first:] + MODES[:first]):
        print(json.dumps(run(tun, args.binary, args.trace, mode, args.profile, args.seed)), flush=True)
        time.sleep(0.3)
        while select.select([tun], [], [], 0)[0]:
            os.read(tun, 65535)
