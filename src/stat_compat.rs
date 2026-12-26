//! Windows stat compat shim.
//!
//! zig cc's mingw headers redirect `stat()` calls to the `stat64i32`
//! symbol (see `sys/stat.h` in zig's libc), but rust's self-contained
//! mingw CRT libs do not provide it, and the linker line places native
//! libs before all rlibs - so neither an archive nor a late link-arg can
//! resolve it reliably. Defining the symbol here (main crate objects are
//! linked first) works for every case.
//!
//! The struct layout below mirrors zig's non-underscored `struct stat`
//! exactly:
//! `_dev_t`(u32) `_ino_t`(u16) mode(u16) nlink(i16) uid(i16) gid(i16)
//! `_dev_t`(u32) `off_t`(i32) time_t(i64) x3 -> 48 bytes.

use std::ffi::CStr;
use std::fs::Metadata;
use std::os::raw::{c_char, c_int};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const S_IFMT: u16 = 0xf000;
const S_IFDIR: u16 = 0x4000;
const S_IFREG: u16 = 0x8000;
const S_IREAD: u16 = 0x0100;
const S_IWRITE: u16 = 0x0080;

#[repr(C)]
struct ZigStat {
    st_dev: u32,
    st_ino: u16,
    st_mode: u16,
    st_nlink: i16,
    st_uid: i16,
    st_gid: i16,
    st_rdev: u32,
    st_size: i32,
    st_atime: i64,
    st_mtime: i64,
    st_ctime: i64,
}

/// `stat()` on zig's headers resolves to this symbol (64-bit time,
/// 32-bit size variant). Implemented on std::fs::metadata so it needs no
/// extra CRT/import-lib symbols.
#[no_mangle]
pub extern "C" fn stat64i32(path: *const c_char, buf: *mut ZigStat) -> c_int {
    if path.is_null() || buf.is_null() {
        return -1;
    }
    let cpath = unsafe { CStr::from_ptr(path) };
    let path_str = cpath.to_string_lossy();
    let md = match std::fs::metadata(Path::new(path_str.as_ref())) {
        Ok(md) => md,
        Err(_) => return -1,
    };
    fill_stat(&md, unsafe { &mut *buf });
    0
}

fn secs(t: std::io::Result<SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn fill_stat(md: &Metadata, s: &mut ZigStat) {
    s.st_dev = 0;
    s.st_ino = 0;
    s.st_mode = if md.is_dir() { S_IFDIR } else { S_IFREG }
        | S_IREAD
        | if md.permissions().readonly() { 0 } else { S_IWRITE };
    s.st_nlink = 1;
    s.st_uid = 0;
    s.st_gid = 0;
    s.st_rdev = 0;
    s.st_size = md.len().min(i32::MAX as u64) as i32;
    s.st_atime = secs(md.accessed());
    s.st_mtime = secs(md.modified());
    s.st_ctime = secs(md.created());
}
