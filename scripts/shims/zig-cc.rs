// clang-driver shim for zig cc on cross builds.
// Drops cc-rs's `--target=...` (zig rejects 4-component triples) and
// injects a valid 3-component zig target derived from the dropped one.
// Override with env ZIG_TARGET when auto-detection misfires.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut filtered: Vec<String> = Vec::with_capacity(args.len());
    let mut dropped: Option<String> = None;
    let mut skip_next = false;
    for a in &args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if let Some(t) = a.strip_prefix("--target=") {
            dropped = Some(t.to_string());
            continue;
        }
        if a == "-target" {
            // consume the following value too
            skip_next = true;
            continue;
        }
        if let Some(t) = a.strip_prefix("-target=") {
            dropped = Some(t.to_string());
            continue;
        }
        filtered.push(a.clone());
    }
    let zig_target = std::env::var("ZIG_TARGET")
        .ok()
        .or_else(|| {
            dropped.as_ref().map(|t| {
                let aarch64 = t.contains("aarch64") || t.contains("arm64");
                let linux = t.contains("linux");
                let macos = t.contains("darwin") || t.contains("macos") || t.contains("apple");
                let windows = t.contains("windows") || t.contains("mingw");
                if aarch64 && linux {
                    "aarch64-linux-gnu".to_string()
                } else if aarch64 && macos {
                    "aarch64-macos".to_string()
                } else if aarch64 && windows {
                    "aarch64-windows-gnu".to_string()
                } else if windows {
                    "x86_64-windows-gnu".to_string()
                } else if macos {
                    "x86_64-macos".to_string()
                } else if linux {
                    "x86_64-linux-gnu".to_string()
                } else {
                    "x86_64-windows-gnu".to_string()
                }
            })
        })
        .unwrap_or_else(|| "x86_64-windows-gnu".to_string());
    let status = std::process::Command::new(
        r"E:/gitee/MyWorkBuddy/_zhiban_build/zig/zig-x86_64-windows-0.17.1/zig.exe",
    )
    .args(["cc", "-target", &zig_target])
    .args(&filtered)
    .status();
    match status {
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("zig-cc shim: failed to run zig: {e}");
            std::process::exit(1);
        }
    }
}
