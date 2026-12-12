"""Compare Android frame pacing from a fixed save in the dedicated FPS test APK."""

import argparse
import hashlib
import io
import json
import math
import re
import shlex
import statistics
import subprocess
import tarfile
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
from pathlib import Path, PurePosixPath
from uuid import uuid4


SOURCE = "rust.survivalcraft_bevy"
PACKAGE = "rust.survivalcraft_bevy_fps_test"
ACTIVITY = f"{PACKAGE}/android.app.NativeActivity"
SC_PACKAGE = re.compile(r"rust\.survivalcraft_bevy(?:_\w+)?|com\.candyrufusgames\.survivalcraft2")
VARIANTS = {
    "fifo1": (1, "fifo", "diagnostics"),
    "fifo2": (2, "fifo", "diagnostics"),
    "fifo3": (3, "fifo", "diagnostics"),
    "fifo4": (4, "fifo", "diagnostics"),
    "mailbox2": (2, "mailbox", "diagnostics"),
    "mailbox3": (3, "mailbox", "diagnostics"),
    "fifo2-plain": (2, "fifo", "plain"),
    "fifo2-skip": (2, "fifo", "diagnostics", "skip"),
    "fifo2-skip-plain": (2, "fifo", "plain", "skip"),
    "fifo2-aa2": (2, "fifo", "diagnostics", "keep", 2),
    "fifo2-aa1": (2, "fifo", "diagnostics", "keep", 1),
    "fifo1-aa1": (1, "fifo", "diagnostics", "keep", 1),
    "fifo2-aa1-skip": (2, "fifo", "diagnostics", "skip", 1),
    "fifo2-aa1-fast": (2, "fifo", "plain", "skip", 1),
    "fifo2-aa1-square-terrain": (2, "fifo", "plain", "skip", 1, "square-terrain"),
    "fifo2-aa1-scene80": (2, "fifo", "plain", "skip", 1, "scene-80"),
    "fifo2-aa1-scene90": (2, "fifo", "plain", "skip", 1, "scene-90"),
    "fifo2-aa1-android-default": (
        2, "fifo", "diagnostics", "skip", 1, "sampled-diagnostics", "scene-auto",
    ),
    "fifo2-aa1-android-pbr-terrain": (
        2, "fifo", "diagnostics", "skip", 1, "sampled-diagnostics", "scene-auto",
        "pbr-terrain-shader", "uncached-corner-light",
    ),
    "fifo2-aa1-android-uncached-light": (
        2, "fifo", "diagnostics", "skip", 1, "sampled-diagnostics", "scene-auto", "uncached-corner-light",
    ),
    "fifo2-aa1-android-reference": (
        2, "fifo", "diagnostics", "skip", 1, "sampled-diagnostics", "square-terrain",
        "pbr-terrain-shader", "uncached-corner-light",
    ),
    "fifo2-aa1-gpu-full": (2, "fifo", "diagnostics", "skip", 1, "full-diagnostics"),
    "fifo2-aa1-gpu-sampled": (2, "fifo", "diagnostics", "skip", 1, "sampled-diagnostics"),
    "fifo2-aa1-120hz": (2, "fifo", "diagnostics", "skip", 1, "vulkan", "120hz"),
    "gl-aa1": (2, "fifo", "diagnostics", "skip", 1, "gl"),
    "fifo2-aa1-defer": (2, "fifo", "diagnostics", "skip", 1, "defer"),
    "fifo2-aa1-defer-fast": (2, "fifo", "plain", "skip", 1, "defer"),
    "fifo2-aa1-worker-fast": (2, "fifo", "plain", "skip", 1, "worker"),
    "fifo2-aa1-surface90": (2, "fifo", "plain", "skip", 1, "surface90"),
    "fifo2-aa1-worker90": (2, "fifo", "plain", "skip", 1, "worker90"),
    "fifo2-aa1-old-terrain": (2, "fifo", "plain", "skip", 1, "normal", "old-terrain"),
    "fifo2-aa1-buried": (2, "fifo", "plain", "skip", 1, "normal", "new-terrain"),
    "fifo2-aa1-full-diag": (2, "fifo", "diagnostics", "skip", 1, "normal", "new-terrain", "full-diag"),
    "fifo2-aa1-sparse-diag": (2, "fifo", "diagnostics", "skip", 1, "normal", "new-terrain", "sparse-diag"),
    "fifo2-aa1-adpf": (2, "fifo", "plain", "skip", 1, "normal", "new-terrain", "adpf"),
}


class Device:
    def __init__(self, executable, serial):
        self.adb = [executable, *(["-s", serial] if serial else ["-d"])]

    def run(self, *args, data=None, timeout=40):
        result = subprocess.run(
            [*self.adb, *args], input=data, capture_output=True, timeout=timeout,
        )
        if result.returncode:
            raise RuntimeError(result.stderr.decode(errors="replace").strip()
                               or result.stdout.decode(errors="replace").strip())
        return result.stdout

    def shell(self, *args, data=None):
        return self.run("shell", shlex.join(args), data=data).decode(errors="replace")

    def app(self, *args):
        return self.shell("run-as", PACKAGE, *args)

    def foreground(self):
        return any("topResumedActivity" in line and ACTIVITY in line
                   for line in self.shell("dumpsys", "activity", "activities").splitlines())

    def test_pid(self):
        return next(iter(self.run("shell", f"pidof {PACKAGE} || true").decode().split()), None)

    def log(self):
        pid = self.test_pid()
        if pid is None:
            raise RuntimeError("The benchmark process exited before its settings could be checked")
        return self.shell("logcat", "-d", "--pid", pid).splitlines()


def validate_snapshot(contents, world):
    target = ("Worlds", world)
    paths = {}
    with tarfile.open(fileobj=io.BytesIO(contents), mode="r:") as archive:
        for item in archive:
            path = PurePosixPath(item.name)
            allowed = path.parts[:2] == target or path.parts[:1] == ("config",)
            if (not allowed or ".." in path.parts or path in paths
                    or not (item.isfile() or item.isdir())):
                raise ValueError(f"Unexpected snapshot entry {item.name!r}")
            paths[path] = item.isfile()
    if not paths.get(PurePosixPath(*target, "world.server.json")):
        raise ValueError("Snapshot is missing world.server.json")


def snapshot(device, path, world):
    if path.exists():
        contents = path.read_bytes()
    else:
        contents = device.run("exec-out", "run-as", SOURCE, "tar", "-cf", "-",
                              "-C", "files", f"Worlds/{world}", "config")
    validate_snapshot(contents, world)
    if not path.exists():
        path.write_bytes(contents)
    return hashlib.sha256(contents).hexdigest()


def prepare_snapshot(device, path, digest):
    remote = f"/data/local/tmp/scb-fps-{uuid4().hex}.tar"
    cache = "cache/fps-bench.tar"
    device.app("mkdir", "-p", "files", "cache")
    device.run("push", str(path), remote)
    try:
        copy = shlex.join(["run-as", PACKAGE, "sh", "-c", f"cat > {cache}"])
        device.run("shell", f"cat {shlex.quote(remote)} | {copy}")
        if device.app("sha256sum", cache).split()[0] != digest:
            raise RuntimeError("On-device snapshot checksum mismatch")
    finally:
        device.shell("rm", "-f", remote)


def stop_games(device):
    installed = device.shell("pm", "list", "packages").splitlines()
    packages = [line.removeprefix("package:") for line in installed]
    games = {package for package in packages if SC_PACKAGE.fullmatch(package)}
    for package in sorted(games):
        device.shell("am", "force-stop", package)
    processes = device.shell("ps", "-A", "-o", "NAME").splitlines()
    alive = {name.strip().partition(":")[0] for name in processes} & games
    if alive:
        raise RuntimeError(f"Survivalcraft processes still running: {', '.join(sorted(alive))}")


@contextmanager
def downscale_probe(device, percent):
    if percent is None:
        yield
        return
    overrides = device.shell("dumpsys", "platform_compat").splitlines()
    if any(PACKAGE in line and "name=DOWNSCALE" in line for line in overrides):
        raise RuntimeError("The test package already has a buffer scaling override")
    applied = []
    try:
        for change in ("DOWNSCALED", f"DOWNSCALE_{percent}"):
            device.shell("am", "compat", "enable", change, PACKAGE)
            applied.append(change)
        yield
    finally:
        for change in reversed(applied):
            device.shell("am", "compat", "reset", change, PACKAGE)


def start_variant(device, world, variant, view_distance):
    device.app("rm", "-rf", "files/Worlds", "files/config")
    device.app("tar", "-xf", "cache/fps-bench.tar", "-C", "files")
    config = " ".join(map(str, (world, *VARIANTS[variant])))
    device.app("sh", "-c", f"printf '%s\n' {shlex.quote(config)} > files/fps-bench.txt")
    if view_distance is not None:
        device.app("mkdir", "-p", "files/config")
        device.app("sh", "-c", f"printf '%s\n' {view_distance} > files/config/view-distance.json")
    device.shell("am", "start", "-W", "-n", ACTIVITY)


def verify_view_distance(log, wanted, required=False):
    if wanted is None:
        return
    prefix = "SCB benchmark effective view distance: "
    effective = next((line.partition(prefix)[2] for line in reversed(log) if prefix in line), None)
    profile_feature = any("SCB benchmark android-profile enabled" in line for line in log)
    if (required or profile_feature or effective is not None) and effective != f"{wanted} m":
        raise RuntimeError(f"Expected {wanted} m effective view distance, got {effective}")


def positions(log):
    output = {}
    for line in log:
        _, marker, payload = line.partition("SCB benchmark position: ")
        if marker:
            second, x, _, z = payload.split()
            output[int(second)] = (float(x), float(z))
    return output


def timestamps(device, layer):
    lines = device.shell("dumpsys", "SurfaceFlinger", "--latency", layer).splitlines()
    period = int(lines[0])
    presents = set()
    for line in lines[1:]:
        if len(line.split()) == 3:
            _, present, _ = map(int, line.split())
            if 0 < present < 2**63 - 1:
                presents.add(present)
    return period, presents


def wait_for_world(device, warmup):
    # The unprefixed layer holds rendered frames. The activity's hashed parent
    # can present during startup and then stop updating when the world is visible.
    pattern = r"RequestedLayerState\{(" + re.escape(ACTIVITY) + r"#\d+) parentId="
    start = time.monotonic()
    prior = {}
    state = "the test activity was not foreground"
    while time.monotonic() - start < 60:
        pid = device.test_pid()
        if not pid and time.monotonic() - start > 5:
            raise RuntimeError("The benchmark process exited during world startup")
        if not pid or not device.foreground():
            state = "the test activity was not foreground"
        else:
            layers = re.findall(pattern, device.shell("dumpsys", "SurfaceFlinger", "--list"))
            # The replicated world has its own server thread. Wait through the startup screens.
            threads = device.shell("ps", "-T", "-p", pid, "-o", "COMM")
            if not layers:
                state = "the activity had no matching SurfaceFlinger layer"
            elif "Survivalcraft S" not in threads:
                state = "the world server thread had not started"
            else:
                state = "the game's layer had no advancing timestamps"
                for layer in reversed(layers):
                    _, presents = timestamps(device, layer)
                    if len(presents) < 2:
                        continue
                    newest = max(presents)
                    if prior.get(layer, newest) < newest:
                        time.sleep(warmup)
                        return layer
                    prior[layer] = newest
        time.sleep(1)
    raise RuntimeError(f"Timed out waiting for the benchmark world: {state}")


def percentiles(values):
    quantiles = statistics.quantiles(values, n=100, method="inclusive")
    return {f"p{p}_ms": quantiles[p - 1] for p in (50, 95, 99)}


def capture_pacing(device, layer, duration):
    period, prior = timestamps(device, layer)
    if not prior or period <= 0:
        raise RuntimeError("The app has not presented any frames")
    first = max(prior)
    seen = {first}
    stop = time.monotonic() + duration
    while time.monotonic() < stop:
        time.sleep(min(0.55, max(0, stop - time.monotonic())))
        sample_period, presents = timestamps(device, layer)
        if sample_period != period:
            raise RuntimeError("The display period changed during measurement")
        if len(presents) >= 128 and min(presents) > max(seen):
            raise RuntimeError("SurfaceFlinger timestamps wrapped between polls")
        seen.update(t for t in presents if t > first)
    if not device.foreground() or len(seen) < 30:
        raise RuntimeError(f"Only {len(seen)} visible frames from {layer} in {duration:.1f} seconds")
    ordered = sorted(seen)
    times = [(b - a) / 1e6 for a, b in zip(ordered, ordered[1:])]
    elapsed = (ordered[-1] - ordered[0]) / 1e9
    return {
        "refresh_hz": 1e9 / period,
        "frames": len(times),
        "duration_s": elapsed,
        "fps": len(times) / elapsed,
        "missed_refresh_fraction": sum(t * 1e6 > 1.25 * period for t in times) / len(times),
        **percentiles(times),
        "present_ns": ordered,
    }


@contextmanager
def movement_input(device, args, duration):
    if not args.swipe and not args.hold_key:
        yield
        return
    if not device.foreground():
        raise RuntimeError("The FPS test package must be foreground before injecting input")
    duration_ms = str(round(duration * 1000))
    if args.swipe:
        movement = ["input", "touchscreen", "swipe", *map(str, args.swipe), duration_ms]
    else:
        keys = [f"KEYCODE_{key}" for key in args.hold_key]
        event = ["keyevent", "--duration"] if len(keys) == 1 else ["keycombination", "-t"]
        movement = ["input", "keyboard", *event, duration_ms, *keys]
    command = shlex.join(movement)
    if args.jump_interval is not None:
        interval_ms = round(args.jump_interval * 1000)
        jumps = (int(duration_ms) - 1) // interval_ms
        pulse_ms = min(450, interval_ms // 3) if args.alternate_strafe else 0
        strafe = ""
        if pulse_ms:
            strafe = ('if [ "$((i % 2))" -eq 0 ]; then key=KEYCODE_D; else key=KEYCODE_A; fi; '
                      f'input keyboard keyevent --duration {pulse_ms} "$key" || {{ wait "$walk"; exit 1; }}; ')
        command = (
            f"{command} & walk=$!; i=0; "
            f'while [ "$i" -lt {jumps} ]; do sleep {(interval_ms - pulse_ms) / 1000:.3f}; '
            'kill -0 "$walk" 2>/dev/null || break; '
            'input keyboard keyevent KEYCODE_SPACE || { wait "$walk"; exit 1; }; '
            + strafe + 'i=$((i + 1)); done; wait "$walk"'
        )
    with subprocess.Popen([*device.adb, "shell", command]) as input_process:
        yield
        if input_process.wait(timeout=10):
            raise RuntimeError("The benchmark input command failed")


def capture_trace(device, path, seconds):
    remote = f"/data/misc/perfetto-traces/scb-fps-{uuid4().hex}.perfetto-trace"
    config = f"""
buffers {{ size_kb: 131072 fill_policy: RING_BUFFER }}
data_sources {{ config {{ name: "android.surfaceflinger.frame" }} }}
data_sources {{ config {{ name: "android.surfaceflinger.frametimeline" }} }}
data_sources {{ config {{ name: "linux.process_stats" process_stats_config {{ scan_all_processes_on_start: true }} }} }}
data_sources {{ config {{ name: "linux.ftrace" ftrace_config {{
    ftrace_events: "sched/sched_switch"
    ftrace_events: "sched/sched_waking"
    ftrace_events: "power/cpu_frequency"
    atrace_categories: "gfx"
    atrace_apps: "{PACKAGE}"
}} }} }}
duration_ms: {round(seconds * 1000)}
"""
    try:
        device.run("shell", "perfetto", "--txt", "-c", "-", "-o", remote,
                   data=config.encode(), timeout=seconds + 30)
        device.run("pull", remote, str(path))
    finally:
        device.shell("rm", "-f", remote)


def trace_slices(path):
    from perfetto.trace_processor import TraceProcessor

    with TraceProcessor(trace=str(path)) as processor:
        groups = {}
        query = """
        SELECT name, dur FROM slice WHERE name GLOB 'SCB *' AND dur > 0
        UNION ALL
        SELECT 'Vulkan ' || call.name, call.dur FROM slice AS call
        JOIN slice AS phase ON call.parent_id = phase.id
        WHERE (call.name = 'QueuePresentKHR' AND phase.name GLOB 'SCB present*'
            OR call.name = 'AcquireNextImageKHR' AND phase.name = 'SCB acquire') AND call.dur > 0
        UNION ALL
        SELECT 'Android queueBuffer', buffer.dur FROM slice AS buffer
        JOIN slice AS vulkan ON buffer.parent_id = vulkan.id
        JOIN slice AS present ON vulkan.parent_id = present.id
        WHERE present.name GLOB 'SCB present*' AND vulkan.name = 'QueuePresentKHR'
          AND buffer.name = 'queueBuffer' AND buffer.dur > 0
        UNION ALL
        SELECT 'SurfaceFlinger ' || track.name, frame.dur FROM frame_slice AS frame
        JOIN track ON frame.track_id = track.id
        WHERE frame.layer_name LIKE '%rust.survivalcraft_bevy_fps_test/%' AND frame.dur > 0
          AND (track.name GLOB 'APP_*' OR track.name GLOB 'GPU_*' OR track.name GLOB 'SF_*')
        """
        for row in processor.query(query):
            groups.setdefault(row.name, []).append(row.dur / 1e6)
        return {name: {"count": len(times), "mean_ms": statistics.mean(times), **percentiles(times)}
                for name, times in groups.items() if len(times) > 1}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--adb", default="adb")
    parser.add_argument("--serial")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--snapshot", type=Path, required=True)
    parser.add_argument("--world", default="World1")
    parser.add_argument("--warmup", type=float, default=15)
    parser.add_argument("--rest", type=float, default=0, help="Seconds with games stopped between runs")
    parser.add_argument("--duration", type=float, default=12)
    parser.add_argument("--view-distance", type=int, metavar="METERS",
                        choices=(32, 48, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448))
    parser.add_argument("--trace", type=float, default=0, metavar="SECONDS")
    parser.add_argument("--trace-during", action="store_true", help="Trace the pacing sample itself")
    movement = parser.add_mutually_exclusive_group()
    movement.add_argument("--swipe", type=int, nargs=4, metavar=("X0", "Y0", "X1", "Y1"),
                          help="Drag a movement pad during the pacing sample, in screen pixels")
    movement.add_argument("--hold-key", nargs="+", choices=("W", "A", "S", "D", "SPACE"),
                          help="Hold movement keys during the pacing sample")
    parser.add_argument("--jump-interval", type=float, metavar="SECONDS",
                        help="Tap jump periodically while holding a direction key")
    parser.add_argument("--alternate-strafe", action="store_true",
                        help="Alternate short left and right steps when jumping during straight travel")
    parser.add_argument("--screenshots", action="store_true", help="Save the view before and after each sample")
    parser.add_argument("--summarize-traces", action="store_true", help="Requires the perfetto Python package")
    parser.add_argument("--downscale", type=int, choices=(50, 60, 70, 80, 90), metavar="PERCENT",
                        help="Probe buffer scale in the test APK")
    parser.add_argument("--variants", nargs="+", choices=VARIANTS,
                        default=["fifo2", "fifo2-skip", "fifo2"])
    args = parser.parse_args()
    if not re.fullmatch(r"[a-zA-Z0-9_]+", args.world):
        parser.error("invalid world directory")
    if args.duration < 1 or min(args.warmup, args.trace, args.rest) < 0:
        parser.error("invalid timing")
    if args.trace_during and not 0 < args.trace <= args.duration:
        parser.error("--trace-during requires 0 < --trace <= --duration")
    if args.jump_interval is not None and (
        not math.isfinite(args.jump_interval) or args.jump_interval < 0.001
        or not args.hold_key or "SPACE" in args.hold_key
    ):
        parser.error("--jump-interval requires a positive interval and --hold-key without SPACE")
    if args.alternate_strafe and (args.jump_interval is None or args.hold_key not in (["W"], ["S"])):
        parser.error("--alternate-strafe requires --jump-interval and a held W or S key")

    device = Device(args.adb, args.serial)
    # Release benchmark builds must retain run-as access to their private save copy.
    device.app("true")
    args.output.mkdir(parents=True, exist_ok=False)
    args.snapshot.parent.mkdir(parents=True, exist_ok=True)
    digest = snapshot(device, args.snapshot, args.world)
    saved_stayon = device.shell("settings", "get", "global", "stay_on_while_plugged_in").strip()
    # Some USB-connected phones report AC charging rather than USB charging.
    device.shell("svc", "power", "stayon", "true")
    try:
        with downscale_probe(device, args.downscale):
            run_variants(device, args, digest)
    finally:
        try:
            device.shell("am", "force-stop", PACKAGE)
            device.app("rm", "-f", "cache/fps-bench.tar")
        finally:
            if saved_stayon == "null":
                device.shell("settings", "delete", "global", "stay_on_while_plugged_in")
            else:
                device.shell("settings", "put", "global", "stay_on_while_plugged_in", saved_stayon)


def run_variants(device, args, digest):
    prepare_snapshot(device, args.snapshot, digest)
    for index, variant in enumerate(args.variants, 1):
        label = f"{index:02d}-{variant}"
        options = VARIANTS[variant]
        diagnostic_comparison = "full-diagnostics" in options or "sampled-diagnostics" in options
        stop_games(device)
        if index > 1:
            time.sleep(args.rest)
        print(f"{label}: restoring {args.world}", flush=True)
        thermal_start = device.shell("dumpsys", "thermalservice")
        start_variant(device, args.world, variant, args.view_distance)
        layer = wait_for_world(device, args.warmup)
        initial_log = device.log()
        verify_view_distance(initial_log, args.view_distance, diagnostic_comparison)
        if any("failed to process shader error" in line or "failed to create shader module" in line
               for line in initial_log):
            raise RuntimeError("The renderer reported a shader error during warm-up")
        if args.screenshots:
            (args.output / f"{label}-before.png").write_bytes(device.run("exec-out", "screencap", "-p"))
            time.sleep(0.5)
        trace = args.output / f"{label}.perfetto-trace"
        with ExitStack() as running:
            running.enter_context(movement_input(device, args, args.duration))
            if args.trace_during:
                worker = running.enter_context(ThreadPoolExecutor(max_workers=1))
                pending_trace = worker.submit(capture_trace, device, trace, args.trace)
            result = capture_pacing(device, layer, args.duration)
            if args.trace_during:
                pending_trace.result()
        if args.screenshots:
            (args.output / f"{label}-after.png").write_bytes(device.run("exec-out", "screencap", "-p"))
        result["snapshot_sha256"] = digest
        result["movement_swipe"] = args.swipe
        result["movement_keys"] = args.hold_key
        result["jump_interval_s"] = args.jump_interval
        result["alternate_strafe"] = args.alternate_strafe
        result["view_distance"] = args.view_distance
        result["buffer_scale_probe"] = args.downscale
        result["trace_during_sample"] = args.trace_during
        result["temperature_before_launch"] = thermal_start
        result["device_temperature"] = device.shell("dumpsys", "thermalservice")
        log = device.log()
        start_second = max(positions(initial_log), default=0)
        path = [xz for second, xz in sorted(positions(log).items()) if second >= start_second]
        if len(path) > 1:
            steps = [math.dist(a, b) for a, b in zip(path, path[1:])]
            result["movement_progress"] = {
                "samples": len(path), "horizontal_path_m": sum(steps),
                "stationary_intervals": sum(distance < 0.15 for distance in steps),
            }
        result["adapter"] = next((line.partition("AdapterInfo")[2]
                                   for line in log if "AdapterInfo {" in line), None)
        result["renderer"] = list(dict.fromkeys(line.partition("SCB benchmark ")[2]
                                               for line in log if "SCB benchmark " in line))
        verify_view_distance(log, args.view_distance, diagnostic_comparison)
        depth, present, *_ = options
        expected = [f"swapchain: {present.title()}, depth {depth}"]
        if len(options) > 4:
            expected.append("player MSAA: Off" if options[4] == 1 else "player MSAA: Sample2")
        if "defer" in options:
            expected.append("deferred present: true")
        if "worker" in options or "worker90" in options:
            expected.append("worker present: true")
        if "old-terrain" in options or "new-terrain" in options:
            expected.append(f"buried mesh culling: {str('new-terrain' in options).lower()}")
        if "square-terrain" in options:
            expected.append("radial terrain: false")
        if "scene-auto" in options:
            expected.append("radial terrain: true")
        if "scene-auto" in options or "pbr-terrain-shader" in options:
            expected.append(f"unlit terrain shader: {str('pbr-terrain-shader' not in options).lower()}")
            expected.append(f"cache corner light: {str('uncached-corner-light' not in options).lower()}")
        scene_scale = next((scale for scale in (80, 90) if f"scene-{scale}" in options), None)
        if "scene-auto" in options and args.view_distance == 128:
            scene_scale = 80
        if scene_scale and not any(
            line.startswith(f"scene scale: {scene_scale}%") for line in result["renderer"]
        ):
            raise RuntimeError(f"The test APK did not report {scene_scale}% scene resolution")
        if diagnostic_comparison:
            expected.append(f"sampled GPU diagnostics: {str('sampled-diagnostics' in options).lower()}")
        legacy_diagnostics = "full-diag" in options or "sparse-diag" in options
        if legacy_diagnostics:
            expected.append(f"sparse diagnostics: {str('sparse-diag' in options).lower()}")
        if diagnostic_comparison or legacy_diagnostics:
            if not any(line.startswith("GPU: total Some(") for line in result["renderer"]):
                raise RuntimeError("The test APK did not report GPU timings")
        if ("surface90" in options or "worker90" in options) and not any(
                line.startswith("surface: ") for line in result["renderer"]):
            raise RuntimeError("The test APK did not report the swapchain size")
        if "120hz" in options:
            expected.append("Android 120 Hz request: Some(0)")
        if "adpf" in options:
            expected.append("ADPF: active")
        if "gl" in options and "backend: Gl" not in (result["adapter"] or ""):
            raise RuntimeError("The test APK did not report an OpenGL adapter")
        if missing := set(expected).difference(result["renderer"]):
            raise RuntimeError(f"The test APK did not confirm {', '.join(sorted(missing))}")
        report = args.output / f"{label}.json"
        report.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(f"{label}: {result['fps']:.1f} FPS, p95 {result['p95_ms']:.2f} ms, "
              f"p99 {result['p99_ms']:.2f} ms, "
              f"{result['missed_refresh_fraction']:.1%} missed refresh", flush=True)
        if args.trace:
            if not args.trace_during:
                if args.swipe or args.hold_key:
                    stop_games(device)
                    start_variant(device, args.world, variant, args.view_distance)
                    wait_for_world(device, args.warmup)
                    if args.view_distance is not None:
                        verify_view_distance(device.log(), args.view_distance, diagnostic_comparison)
                with movement_input(device, args, args.trace):
                    capture_trace(device, trace, args.trace)
            if args.summarize_traces:
                result["trace_slices"] = trace_slices(trace)
                report.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
