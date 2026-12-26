// GNU ranlib shim: ranlib <archive> == ar rs <archive>
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let status = std::process::Command::new(r"E:/gitee/MyWorkBuddy/_zhiban_build/zig/zig-x86_64-windows-0.17.1/zig.exe")
        .args(["ar", "rs"])
        .args(&args)
        .status();
    match status {
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("ranlib shim: {e}");
            std::process::exit(1);
        }
    }
}
