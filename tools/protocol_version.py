"""Read the protocol from the authoritative Rust declaration."""
from pathlib import Path
import re
VERSION = int(re.search(r"pub const VERSION: u32 = (\d+);", (Path(__file__).resolve().parents[1] / "src/protocol.rs").read_text(encoding="utf-8")).group(1))
