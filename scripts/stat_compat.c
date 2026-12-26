/* stat_compat.c - provide the stat64i32 symbol that zig cc's mingw
 * headers redirect stat() calls to, but which is missing from rust's
 * self-contained mingw CRT libs.
 *
 * Self-contained WinAPI implementation (no CRT calls), so link order
 * does not matter: rustc places extra native libs before all rlibs, and
 * kernel32 resolves our GetFileAttributesExA reference afterwards.
 *
 * Field layout mirrors zig's non-underscored `struct stat` from
 * <sys/stat.h> (64-bit time_t). st_size is stored in the header's off_t
 * field, so it truncates >4GiB sizes - acceptable for the consumers
 * here (raylib only reads st_mode and st_mtime). */
#include <windows.h>
#include <sys/stat.h>
#include <time.h>

static void filetime_to_timespec(const FILETIME *ft, time_t *out) {
    ULARGE_INTEGER u;
    u.LowPart = ft->dwLowDateTime;
    u.HighPart = ft->dwHighDateTime;
    if (u.QuadPart == 0) {
        *out = 0;
        return;
    }
    *out = (time_t)(u.QuadPart / 10000000ULL - 11644473600ULL);
}

int stat64i32(const char *path, struct stat *buf) {
    WIN32_FILE_ATTRIBUTE_DATA fad;
    if (buf == NULL || path == NULL) {
        SetLastError(ERROR_INVALID_PARAMETER);
        return -1;
    }
    if (!GetFileAttributesExA(path, GetFileExInfoStandard, &fad)) {
        return -1;
    }
    buf->st_dev = 0;
    buf->st_ino = 0;
    buf->st_mode = (fad.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)
                       ? (S_IFDIR | S_IREAD)
                       : (S_IFREG | S_IREAD);
    if (!(fad.dwFileAttributes & FILE_ATTRIBUTE_READONLY)) {
        buf->st_mode |= S_IWRITE;
    }
    buf->st_nlink = 1;
    buf->st_uid = 0;
    buf->st_gid = 0;
    buf->st_rdev = 0;
    buf->st_size = (off_t)((((unsigned long long)fad.nFileSizeHigh) << 32)
                           | fad.nFileSizeLow);
    filetime_to_timespec(&fad.ftLastAccessTime, &buf->st_atime);
    filetime_to_timespec(&fad.ftLastWriteTime, &buf->st_mtime);
    filetime_to_timespec(&fad.ftLastWriteTime, &buf->st_ctime);
    return 0;
}
