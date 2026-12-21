"""Build and launch the local WebGPU client and its game transport."""

import argparse
import asyncio
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import tempfile
import tomllib
import webbrowser
import zlib
from aiohttp import WSMsgType, web
from build_assets import stage_assets

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / 'target' / 'wasm'
PREVIEW = ROOT / 'target' / 'web-preview'
PRESETS = ROOT / 'assets' / 'config' / 'multiplayer-servers.json'
MAX_FRAME = 2 * 1024 * 1024
COMPRESSED_FRAME = 1 << 31
BUNDLE_FILES = ('game.js', 'game_bg.wasm', 'web_world_worker.js', 'web_mesh_worker.js',
                'web_shader_worker.js', 'web_storage.js', 'web_socket_worker.js')


def parse_endpoint(address):
    host, _, port = address.rpartition(':')
    return host.strip('[]'), int(port)


def format_endpoint(host, port):
    return f'[{host}]:{port}' if ':' in host else f'{host}:{port}'


def resolve_play_target(by_label, server_key):
    direct = by_label.get(server_key)
    if direct is not None and 'address' in direct:
        return parse_endpoint(direct['address'])
    if ':' not in server_key:
        return None
    label, _, port_text = server_key.rpartition(':')
    preset = by_label.get(label)
    if (
        preset is None
        or 'directory' not in preset
        or not (port_text.isascii() and port_text.isdigit() and len(port_text) <= 5)
    ):
        return None
    port = int(port_text)
    start, end = preset['ports']
    if not (start <= port <= end):
        return None
    host, _ = parse_endpoint(preset['directory'])
    return host, port


async def query_directory(preset):
    host, dir_port = parse_endpoint(preset['directory'])
    start, end = preset['ports']
    writer = None
    try:
        reader, writer = await asyncio.wait_for(asyncio.open_connection(host, dir_port), timeout=2)
        request = b'{"list":true}'
        writer.write(struct.pack('<I', len(request)) + request)
        await asyncio.wait_for(writer.drain(), timeout=2)
        payload = await asyncio.wait_for(read_server_frame(reader), timeout=2)
        reply = json.loads(payload)
        ports = reply.get('ports') if isinstance(reply, dict) else None
        if not isinstance(ports, list):
            return None
        valid = sorted({
            port for port in ports
            if isinstance(port, int) and not isinstance(port, bool) and start <= port <= end
        })
        return [format_endpoint(host, port) for port in valid]
    except (OSError, TimeoutError, ValueError, zlib.error, asyncio.IncompleteReadError):
        return None
    finally:
        if writer is not None:
            writer.close()


def probe(preset):
    # The server rejects version zero before creating a player.
    hello = b'{"Hello":{"version":0,"name":"Server list","token":null}}'
    try:
        with socket.create_connection(parse_endpoint(preset['address']), timeout=2.5) as peer:
            peer.sendall(struct.pack('<I', len(hello)) + hello)
            with peer.makefile('rb') as reply:
                length = reply.read(4)
                if len(length) != 4:
                    return False
                size, = struct.unpack('<I', length)
                return 0 < size <= 256 and json.loads(reply.read(size)) == {
                    'Error': 'Protocol version mismatch'
                }
    except (OSError, ValueError):
        return False


async def from_browser(ws, writer):
    first = True
    async for message in ws:
        if message.type != WSMsgType.TEXT:
            await ws.close(code=1003)
            return
        payload = message.data.encode()
        if not 0 < len(payload) <= MAX_FRAME:
            await ws.close(code=1009)
            return
        writer.write(struct.pack('<I', len(payload)) + payload)
        await writer.drain()


async def read_wire_frame(reader):
    header, = struct.unpack('<I', await reader.readexactly(4))
    size = header & ~COMPRESSED_FRAME
    if not 0 < size <= MAX_FRAME:
        raise ValueError('Invalid game frame size')
    return await reader.readexactly(size), bool(header & COMPRESSED_FRAME)


def decompress_frame(payload):
    decoded_size = int.from_bytes(payload[:4], 'little')
    if len(payload) <= 4 or not 0 < decoded_size <= MAX_FRAME:
        raise ValueError('Invalid compressed game frame size')
    decoder = zlib.decompressobj()
    decoded = decoder.decompress(payload[4:], decoded_size + 1)
    if len(decoded) != decoded_size or not decoder.eof or decoder.unused_data:
        raise ValueError('Invalid compressed game frame')
    return decoded


async def read_server_frame(reader):
    payload, compressed = await read_wire_frame(reader)
    return decompress_frame(payload) if compressed else payload


async def from_server(reader, ws, forward_compressed):
    while True:
        try:
            payload, compressed = await read_wire_frame(reader)
            if compressed and forward_compressed:
                # Keep the wire's size prefix. Decode and validate it on the browser worker.
                await ws.send_bytes(payload)
                continue
            raw = decompress_frame(payload) if compressed else payload
            if raw and raw[0] >= 0xfb:
                await ws.send_bytes(bytes(4) + raw)
                continue
            packet = raw.decode()
        except (ValueError, zlib.error):
            await ws.close(code=1002)
            return
        await ws.send_str(packet)


def create_app(presets, presentation_pack=None):
    by_label = {preset['label']: preset for preset in presets}
    current = PREVIEW / 'current'
    builds = PREVIEW / 'builds'
    imported = (ROOT / 'assets' / 'imported').resolve()

    async def discover_preset(preset):
        if 'directory' in preset:
            return await query_directory(preset)
        return [preset['address']] if await asyncio.to_thread(probe, preset) else []

    async def directory(request):
        groups = await asyncio.gather(*(discover_preset(preset) for preset in presets))
        directories = [(preset, group) for preset, group in zip(presets, groups)
                       if 'directory' in preset]
        addresses = [address for group in groups if group is not None for address in group]
        result = ({'addresses': addresses,
                   'succeeded': any(group is not None for _, group in directories),
                   'failed_sources': [preset['label'] for preset, group in directories if group is None]}
                  if request.query.get('include_status') == '1' else addresses)
        return web.json_response(
            result,
            headers={'Cache-Control': 'no-store'},
        )

    async def play(request):
        target = resolve_play_target(by_label, request.match_info['label'])
        if target is None:
            raise web.HTTPNotFound()
        if request.headers.get('Origin') not in (f'http://{request.host}', f'https://{request.host}'):
            raise web.HTTPForbidden()
        forward_compressed = request.query.get('frames') == 'deflate'
        ws = web.WebSocketResponse(max_msg_size=MAX_FRAME, heartbeat=15, compress=not forward_compressed)
        await ws.prepare(request)
        try:
            reader, writer = await asyncio.wait_for(asyncio.open_connection(*target), timeout=5)
        except (OSError, TimeoutError):
            await ws.send_json({'Error': '无法连接游戏服务器'})
            await ws.close()
            return ws
        tasks = (
            asyncio.create_task(from_browser(ws, writer)),
            asyncio.create_task(from_server(reader, ws, forward_compressed)),
        )
        try:
            await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
        finally:
            for task in tasks:
                task.cancel()
            await asyncio.gather(*tasks, return_exceptions=True)
            writer.close()
            await ws.close()
        return ws

    async def index(_request):
        version = current.read_text(encoding='ascii').strip()
        return web.FileResponse(builds / version / 'index.html', headers={'Cache-Control': 'no-store'})

    async def imported_asset(request):
        version = request.match_info['version']
        relative = Path(request.match_info['asset'])
        if not (builds / version).is_dir() or not relative.parts or relative.is_absolute() or '..' in relative.parts:
            raise web.HTTPNotFound()
        if presentation_pack and (
            relative.parts[0] in ('Audio', 'Music') or relative.suffix == '.png'
        ):
            override = (presentation_pack / relative).resolve()
            if override.is_relative_to(presentation_pack) and override.is_file():
                return web.FileResponse(override)
        path = (imported / relative).resolve()
        if not path.is_relative_to(imported) or not path.is_file():
            raise web.HTTPNotFound()
        return web.FileResponse(path)

    app = web.Application()
    app.router.add_get('/api/servers', directory)
    app.router.add_get('/api/play/{label}', play)
    app.router.add_get('/', index)
    app.router.add_get(r'/builds/{version:[0-9a-f]{64}}/assets/imported/{asset:.+}', imported_asset)
    app.router.add_static('/builds', builds)
    app.router.add_static('/assets', ROOT / 'assets')
    return app


def app_version(release=False):
    out = subprocess.run(
        ['git', 'describe', '--tags', '--long', '--abbrev=9',
         '--match', '[0-9]*.[0-9]*.[0-9]*', '--match', 'v[0-9]*.[0-9]*.[0-9]*', '--exclude', '*-*'],
        cwd=ROOT, capture_output=True, text=True,
    )
    if out.returncode != 0:
        return 'unknown'
    tag, count, g_hash = out.stdout.strip().rsplit('-', 2)
    base = tag.removeprefix('v')
    return base if release else f'{base}-dev.{count}+{g_hash[1:10]}'


def publish(bundle, assets=None, release=False):
    """Keep code and project assets together for the lifetime of an open page."""
    assets = ROOT / 'assets' if assets is None else assets
    builds = PREVIEW / 'builds'
    builds.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=PREVIEW) as temporary:
        temporary = Path(temporary)
        stage = temporary / 'bundle'
        stage.mkdir()
        for name in BUNDLE_FILES:
            source = bundle / name
            if name in BUNDLE_FILES[2:] and not source.is_file():
                source = ROOT / 'tools' / name
            shutil.copyfile(source, stage / name)
        html = (ROOT / 'tools' / 'web_preview.html').read_text(encoding='utf-8').replace(
            '__WEB_WASM_BYTES__', str((stage / 'game_bg.wasm').stat().st_size), 1,
        ).replace('__WEB_APP_VERSION__', app_version(release), 1)
        (stage / 'index.html').write_text(html, encoding='utf-8')
        stage_assets(assets, stage / 'assets', imported=False)

        digest = hashlib.sha256()
        for path in sorted(p for p in stage.rglob('*') if p.is_file()):
            digest.update(path.relative_to(stage).as_posix().encode('utf-8') + b'\0')
            with path.open('rb') as file:
                digest.update(hashlib.file_digest(file, 'sha256').digest())
        version = digest.hexdigest()
        destination = builds / version
        if not destination.is_dir():
            (stage / 'index.html').write_text(
                html.replace('<!-- web-preview-base -->', f'<base href="/builds/{version}/">', 1),
                encoding='utf-8',
            )
            try:
                stage.rename(destination)
            except OSError:
                if not destination.is_dir():
                    raise
        # FileResponse negotiates this sidecar, so the tunnel can carry gzip from the origin.
        wasm = destination / 'game_bg.wasm'
        compressed = wasm.with_suffix('.wasm.gz')
        if not compressed.is_file():
            staged = temporary / compressed.name
            with wasm.open('rb') as source, staged.open('wb') as target:
                with gzip.GzipFile(filename='', mode='wb', fileobj=target, compresslevel=6, mtime=0) as stream:
                    shutil.copyfileobj(source, stream)
            staged.replace(compressed)
        # Switch the entry point only after the whole build is addressable.
        pointer = temporary / 'current'
        pointer.write_text(version, encoding='ascii')
        pointer.replace(PREVIEW / 'current')


def build(release=False):
    with (ROOT / 'Cargo.lock').open('rb') as lock:
        version = next(p['version'] for p in tomllib.load(lock)['package'] if p['name'] == 'wasm-bindgen')
    bundled = ROOT / 'target' / 'wasm-tools' / 'bin' / ('wasm-bindgen.exe' if os.name == 'nt' else 'wasm-bindgen')
    bindgen = str(bundled) if bundled.is_file() else shutil.which('wasm-bindgen')
    if not bindgen or subprocess.check_output([bindgen, '--version'], text=True).strip() != f'wasm-bindgen {version}':
        raise SystemExit(f'Install the matching CLI with cargo install wasm-bindgen-cli --locked --version {version}')
    target = 'wasm32-unknown-unknown'
    profile = 'release' if release else 'debug'
    env = os.environ.copy()
    if release:
        env.setdefault('CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS', '-C target-feature=+simd128')
        env.setdefault('CARGO_PROFILE_RELEASE_LTO', 'thin')
        env.setdefault('CARGO_PROFILE_RELEASE_STRIP', 'debuginfo')
    else:
        env['CARGO_PROFILE_DEV_OPT_LEVEL'] = '3'
    subprocess.run([
        'cargo', 'build', '--locked', '--target', target, '--features', 'web-preview',
        '--bin', 'survivalcraft-bevy', '--target-dir', str(TARGET),
        *(['--release'] if release else []),
    ], cwd=ROOT, env=env, check=True)
    PREVIEW.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=PREVIEW) as temporary:
        bundle = Path(temporary)
        subprocess.run([
            bindgen, '--target', 'web', '--remove-name-section',
            '--out-name', 'game', '--out-dir', str(bundle),
            str(TARGET / target / profile / 'survivalcraft-bevy.wasm'),
        ], check=True)
        for name in BUNDLE_FILES[2:]:
            shutil.copyfile(ROOT / 'tools' / name, bundle / name)
        publish(bundle, release=release)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--host', default='127.0.0.1')
    parser.add_argument('--port', type=int, default=43108)
    parser.add_argument('--release', action='store_true', help='Build with WebAssembly SIMD and thin LTO.')
    parser.add_argument('--serve-only', action='store_true')
    parser.add_argument('--no-open', action='store_true')
    parser.add_argument('--asset-pack', type=Path, help='Overlay audio and textures at runtime.')
    args = parser.parse_args()
    pack = args.asset_pack.resolve() if args.asset_pack else None
    if pack is not None and not pack.is_dir():
        parser.error('--asset-pack must be a directory')
    if not args.serve_only:
        build(args.release)
    elif not (PREVIEW / 'current').is_file():
        if not (PREVIEW / 'game_bg.wasm').is_file():
            raise SystemExit('Run without --serve-only to build the preview first.')
        publish(PREVIEW)
    if not (ROOT / 'assets' / 'imported' / 'BlocksData.txt').is_file():
        raise SystemExit('Import the original assets as described in the README before starting.')
    app = create_app(json.loads(PRESETS.read_text(encoding='utf-8')), pack)

    async def serve():
        runner = web.AppRunner(app)
        await runner.setup()
        try:
            await web.TCPSite(runner, args.host, args.port).start()
            display_host = '127.0.0.1' if args.host == '0.0.0.0' else args.host
            url = f'http://{display_host}:{args.port}/'
            print(f'Listening on http://{args.host}:{args.port}/', flush=True)
            if not args.no_open:
                await asyncio.to_thread(webbrowser.open, url)
            await asyncio.Future()
        finally:
            await runner.cleanup()

    try:
        asyncio.run(serve())
    except KeyboardInterrupt:
        pass


if __name__ == '__main__':
    main()
