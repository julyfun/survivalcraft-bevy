# Local/CI gate. Run from any directory; requires Python fonttools and the pinned Rust toolchain.
$ErrorActionPreference='Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    python tools/check_i18n_assets.py
    if ($LASTEXITCODE -ne 0) { throw 'Localization asset validation failed' }
    cargo test-dev i18n::tests
    if ($LASTEXITCODE -ne 0) { throw 'Fluent contract validation failed' }
    cargo test-dev inventory_presentation_parity
    if ($LASTEXITCODE -ne 0) { throw 'Original bitmap font parity failed' }
} finally { Pop-Location }
