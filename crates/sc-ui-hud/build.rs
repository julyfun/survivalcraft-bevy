use std::process::Command;

fn git_output(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?;
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn emit_git_rerun_hints() {
    if let Some(head_path) = git_output(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head_path}");
        if let Ok(head_contents) = std::fs::read_to_string(&head_path)
            && let Some(sym_ref) = head_contents.trim().strip_prefix("ref: ")
            && let Some(ref_path) = git_output(&["rev-parse", "--git-path", sym_ref.trim()])
        {
            println!("cargo:rerun-if-changed={ref_path}");
        }
    }
    for path in ["refs/tags", "packed-refs"] {
        if let Some(resolved) = git_output(&["rev-parse", "--git-path", path]) {
            println!("cargo:rerun-if-changed={resolved}");
        }
    }
}

fn parse_semver_tag(tag: &str) -> Option<&str> {
    let v = tag.strip_prefix('v').unwrap_or(tag);
    let mut parts = v.split('.');
    let valid = (0..3).all(|_| {
        parts
            .next()
            .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    }) && parts.next().is_none();
    valid.then_some(v)
}

fn parse_git_describe(desc: &str) -> Option<(String, String, String)> {
    let mut parts = desc.rsplitn(3, '-');
    let g_hash = parts.next()?;
    let count = parts.next()?;
    let tag = parts.next()?;
    let version = parse_semver_tag(tag)?;
    if count.is_empty() || !count.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let hash: String = g_hash.strip_prefix('g')?.chars().take(9).collect();
    if hash.is_empty() {
        return None;
    }
    Some((version.to_string(), count.to_string(), hash))
}

fn compute_app_version(is_release: bool) -> String {
    let (base, count, hash) = git_output(&[
        "describe",
        "--tags",
        "--long",
        "--abbrev=9",
        "--match",
        "[0-9]*.[0-9]*.[0-9]*",
        "--match",
        "v[0-9]*.[0-9]*.[0-9]*",
        "--exclude",
        "*-*",
    ])
    .and_then(|desc| parse_git_describe(&desc))
    .unwrap_or_else(|| {
        let head_hash = git_output(&["rev-parse", "--verify", "HEAD"])
            .map(|h| h.chars().take(9).collect())
            .unwrap_or_else(|| "unknown".to_string());
        (env!("CARGO_PKG_VERSION").to_string(), "0".to_string(), head_hash)
    });

    if is_release {
        base
    } else {
        format!("{base}-dev.{count}+{hash}")
    }
}

fn main() {
    emit_git_rerun_hints();
    let is_release = std::env::var("PROFILE").as_deref() == Ok("release");
    let version = compute_app_version(is_release);
    println!("cargo:rustc-env=SC_APP_VERSION={version}");
}
