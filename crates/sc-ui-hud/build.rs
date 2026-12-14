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
        if let Some(resolved) = git_output(&["rev-parse", "--git-path", path])
            && std::path::Path::new(&resolved).exists()
        {
            println!("cargo:rerun-if-changed={resolved}");
        }
    }
}

fn parse_version_tag(tag: &str) -> Option<&str> {
    let v = tag.strip_prefix('v').unwrap_or(tag);
    let mut count = 0;
    let valid = v.split('.').all(|p| {
        count += 1;
        !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())
    });
    (valid && matches!(count, 3 | 4)).then_some(v)
}

fn parse_git_describe(desc: &str) -> Option<(String, String, String)> {
    let mut parts = desc.rsplitn(3, '-');
    let g_hash = parts.next()?;
    let count = parts.next()?;
    let tag = parts.next()?;
    let version = parse_version_tag(tag)?;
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
    let Some((base, count, hash)) = git_output(&[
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
    .and_then(|desc| parse_git_describe(&desc)) else {
        return "unknown".to_string();
    };

    if is_release {
        if base.bytes().filter(|&b| b == b'.').count() == 2 {
            format!("{base}.{count}")
        } else {
            base
        }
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
