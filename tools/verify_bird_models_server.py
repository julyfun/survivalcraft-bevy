"""Reload private native bird courses in dedicated servers with two ordinary TCP peers."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time

from server_probe_client import Peer
from protocol_version import VERSION

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--binary", type=Path, required=True)
parser.add_argument("--native-dir", type=Path, required=True)
parser.add_argument("--save-dir", type=Path, required=True)
args = parser.parse_args()
binary, native, directory = args.binary.resolve(), args.native_dir.resolve(), args.save_dir.resolve()
assert directory.is_relative_to(ROOT / "target") and not directory.exists()
assert native.is_relative_to(ROOT / "target")
directory.mkdir(parents=True)
env = os.environ.copy()
runtime = subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip()
env["PATH"] = os.pathsep.join([str(binary.parent / "deps"), runtime, env["PATH"]])
digest = hashlib.sha256(binary.read_bytes()).hexdigest()
reports = []


def persistent_creatures(rows):
    # Original model phases/poses are rebuilt on load; preserve every other field.
    return [{**row, "view": {key: value for key, value in row["view"].items()
                            if key not in {"pose", "phase"}}} for row in rows]


for template in ["Raven", "Sparrow", "Duck", "Pigeon", "Seagull"]:
    source = next((native / template / "world").glob("*.server.json"))
    original = hashlib.sha256(source.read_bytes()).hexdigest()
    case = directory / template
    case.mkdir()
    save = case / source.name
    shutil.copy2(source, save)
    initial = json.loads(save.read_bytes())
    tokens = [next(iter(initial["players"].values()))["token"], None]
    before = None
    runs = []
    for stage in ["initial", "restart"]:
        peers, process, active, last_input = [], None, False, 0.
        path = case / f"{stage}.log"
        with path.open("w", encoding="utf8") as log:
            try:
                command = [str(binary), "--server", "127.0.0.1:0", "--server-ticks", "450",
                           "--no-natural-spawns", "--load-save", str(save), "--save-dir", str(case)]
                process = subprocess.Popen(command, cwd=ROOT, env=env, stdout=log,
                                           stderr=subprocess.STDOUT,
                                           creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
                end = time.monotonic() + 25
                while time.monotonic() < end:
                    text = path.read_text(encoding="utf8")
                    assert process.poll() is None, text
                    match = re.search(r"Authoritative server listening on 127\.0\.0\.1:(\d+)", text)
                    if match:
                        break
                    time.sleep(.02)
                else:
                    raise AssertionError("Bird dedicated server startup timeout")
                peers = [Peer(("127.0.0.1", int(match[1])), token) for token in tokens]

                def pump(predicate, timeout=8):
                    global last_input
                    end = time.monotonic() + timeout
                    while time.monotonic() < end:
                        for peer in peers:
                            peer.read()
                        if time.monotonic() - last_input > .1:
                            for index, peer in enumerate(peers):
                                if peer.welcome:
                                    peer.input(active=active and index == 0)
                            last_input = time.monotonic()
                        if predicate():
                            return
                        time.sleep(.005)
                    raise AssertionError(f"Bird TCP timeout: {template}/{stage}")

                def command(peer, intent):
                    sequence = peer.command(intent)
                    pump(lambda: sequence in peer.results and peer.you["acknowledged"] >= sequence)
                    assert peer.results[sequence], peer.result_reasons.get(sequence)

                pump(lambda: all(peer.welcome for peer in peers))
                tokens = [peer.welcome["token"] for peer in peers]
                for peer in peers:
                    sequence = peer.input(active=False)
                    pump(lambda: sequence in peer.results)
                    assert peer.results[sequence]
                if before is not None:
                    loaded = json.loads(save.read_bytes())
                    assert loaded["elapsed"] == before["elapsed"]
                    assert persistent_creatures(loaded["creatures"]) == persistent_creatures(before["creatures"])
                stage_elapsed = json.loads(save.read_bytes())["elapsed"]
                active = True
                sequence = peers[0].input(active=True)
                pump(lambda: sequence in peers[0].results and peers[0].you["acknowledged"] >= sequence
                     and peers[0].view["elapsed"] > stage_elapsed)
                assert peers[0].results[sequence]
                pump(lambda: all(peer.view.get("creatures") and
                                 peer.view["creatures"][0].get("pose", {}).get("rig", {}).get("model") == "bird"
                                 for peer in peers))
                first = peers[0].view["creatures"][0]["pose"]["rig"]["pose"]["wing"]
                pump(lambda: abs(peers[0].view["creatures"][0]["pose"]["rig"]["pose"]["wing"] - first) > .04)
                active = False
                for peer in peers:
                    sequence = peer.input(active=False)
                    pump(lambda: sequence in peer.results and peer.you["acknowledged"] >= sequence)
                    assert peer.results[sequence]
                saved_count = len(peers[0].saved_ticks)
                command(peers[0], "Save")
                pump(lambda: len(peers[0].saved_ticks) > saved_count)
                before = json.loads(save.read_bytes())
                assert "bird" not in before["creatures"][0]["model_state"]
                baseline = peers[0].tick
                frozen = peers[0].view["creatures"][0]["pose"]
                pump(lambda: all(peer.tick >= baseline + 3 for peer in peers))
                assert peers[0].view["creatures"][0]["pose"] == frozen
                histories = [{snapshot["tick"]: snapshot["creatures"] for snapshot in peer.snapshots}
                             for peer in peers]
                common = set(histories[0]) & set(histories[1])
                common = [tick for tick in common if tick >= baseline]
                assert common and all(histories[0][tick] == histories[1][tick] for tick in common)
                runs.append(dict(stage=stage, matching_snapshot_ticks=len(common), paused_pose_fixed=True,
                                 model_transients_not_saved=True, only_input_and_save=True))
                for peer in peers:
                    peer.close()
                peers.clear()
                process.wait(timeout=25)
                assert process.returncode == 0, path.read_text(encoding="utf8")
            finally:
                for peer in peers:
                    peer.close()
                if process and process.poll() is None:
                    process.terminate()
                    process.wait(timeout=10)
    assert hashlib.sha256(source.read_bytes()).hexdigest() == original
    reports.append(dict(template=template, runs=runs, private_source_unchanged=True))
    print(f"{template}: dedicated server, two TCP clients, pause and actual restart passed", flush=True)
assert hashlib.sha256(binary.read_bytes()).hexdigest() == digest
(directory / "report.json").write_text(json.dumps(dict(protocol=VERSION, binary_sha256=digest,
    independent_server_processes=10, tcp_clients_per_process=2, cases=reports,
    post_runtime_state_injection=False), indent=2) + "\n", encoding="utf8")
