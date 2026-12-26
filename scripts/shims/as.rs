// Minimal gas-compatible shim: forwards `as` invocations to zig cc's
// integrated assembler. Drops long options (--64, --no-leading-underscore)
// that the GNU as accepts but clang/zig does not.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let filtered: Vec<String> = args
        .into_iter()
        .filter(|a| !(a.starts_with("--") && a != "--target"))
        .collect();
    let status = std::process::Command::new(r"E:/gitee/MyWorkBuddy/_zhiban_build/zig/zig-x86_64-windows-0.17.1/zig.exe")
        .args(["cc", "-target", "x86_64-windows-gnu", "-c"])
        .args(&filtered)
        .status();
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("as-shim: failed to run zig: {e}");
            std::process::exit(1);
        }
    }
}
