"""Environment for directly launching Cargo dev binaries on desktop hosts."""
import os
import subprocess
import sys
from pathlib import Path


def environment(binary: Path):
    env = os.environ.copy()
    libraries = [str(binary.resolve().parent / 'deps'), subprocess.check_output(
        ['rustc', '--print', 'target-libdir'], text=True).strip()]
    env['PATH'] = os.pathsep.join([*libraries, env.get('PATH', '')])
    if sys.platform == 'darwin':
        key, backend = 'DYLD_LIBRARY_PATH', 'metal'
    elif os.name == 'nt':
        key, backend = None, 'dx12'
    else:
        key, backend = 'LD_LIBRARY_PATH', 'vulkan'
    if key:
        env[key] = os.pathsep.join([*libraries, *([env[key]] if env.get(key) else [])])
    env.setdefault('WGPU_BACKEND', backend)
    return env
