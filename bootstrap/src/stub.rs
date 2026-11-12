//! The Win32 half: reads this file, writes the program beside it, swaps the two and starts the program.

use crate::unpack;
use core::ffi::c_void;
use core::ptr::{null, null_mut};

type Handle = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleFileNameW(module: Handle, name: *mut u16, size: u32) -> u32;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *const c_void,
        disposition: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    fn GetFileSize(file: Handle, high: *mut u32) -> u32;
    fn ReadFile(file: Handle, buffer: *mut u8, size: u32, done: *mut u32, overlapped: *mut c_void) -> i32;
    fn WriteFile(file: Handle, buffer: *const u8, size: u32, done: *mut u32, overlapped: *mut c_void) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn VirtualAlloc(address: *mut c_void, size: usize, kind: u32, protection: u32) -> *mut u8;
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    fn DeleteFileW(name: *const u16) -> i32;
    fn GetCommandLineW() -> *mut u16;
    fn CreateProcessW(
        application: *const u16,
        command: *mut u16,
        process_security: *const c_void,
        thread_security: *const c_void,
        inherit: i32,
        flags: u32,
        environment: *const c_void,
        directory: *const u16,
        startup: *const c_void,
        process: *mut c_void,
    ) -> i32;
    fn ExitProcess(code: u32) -> !;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(owner: Handle, text: *const u16, caption: *const u16, kind: u32) -> i32;
}

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ_DELETE: u32 = 1 | 4;
const CREATE_ALWAYS: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const MEM_COMMIT_RESERVE: u32 = 0x3000;
const PAGE_READWRITE: u32 = 4;
const MOVEFILE_REPLACE_EXISTING: u32 = 1;
const MB_ICONERROR: u32 = 0x10;
/// The longest path Windows has, in UTF-16 units.
const PATH: usize = 32768;

/// `text` as NUL-terminated UTF-16, worked out by the compiler. `N` is at least its length in
/// characters plus one, and no character is outside the basic plane.
const fn wide<const N: usize>(text: &str) -> [u16; N] {
    let bytes = text.as_bytes();
    let mut out = [0; N];
    let (mut at, mut length) = (0, 0);
    while at < bytes.len() {
        let lead = bytes[at] as u16;
        let (unit, size) = if lead < 0x80 {
            (lead, 1)
        } else if lead < 0xE0 {
            ((lead & 0x1F) << 6 | (bytes[at + 1] as u16 & 0x3F), 2)
        } else {
            (
                (lead & 0x0F) << 12 | (bytes[at + 1] as u16 & 0x3F) << 6 | (bytes[at + 2] as u16 & 0x3F),
                3,
            )
        };
        out[length] = unit;
        length += 1;
        at += size;
    }
    out
}

static CAPTION: [u16; 6] = wide("牛马鼓励器");
static MESSAGE: [u16; 104] = wide(
    "首次启动失败：程序所在的文件夹无法写入，或文件已损坏。\n\
     First start failed: the folder is not writable, or the file is damaged.",
);

fn alloc(length: usize) -> *mut u8 {
    // SAFETY: asks for fresh zeroed memory at an address of the system's choosing. It refuses a size of zero.
    unsafe { VirtualAlloc(null_mut(), length.max(1), MEM_COMMIT_RESERVE, PAGE_READWRITE) }
}

/// This file's path with `suffix` (ASCII) added.
fn own_path(suffix: &[u8]) -> Option<*mut u16> {
    let path = alloc(2 * PATH).cast::<u16>();
    let room = PATH - suffix.len() - 1;
    if path.is_null() {
        return None;
    }
    // SAFETY: `path` has room for PATH units, zeroed, and the suffix stays inside what was left of them.
    unsafe {
        let length = GetModuleFileNameW(null_mut(), path, room as u32) as usize;
        // Zero is a failure, and all the room is a path that did not fit.
        if length == 0 || length >= room {
            return None;
        }
        for (index, &byte) in suffix.iter().enumerate() {
            *path.add(length + index) = u16::from(byte);
        }
    }
    Some(path)
}

/// # Safety
/// `path` is NUL-terminated.
unsafe fn read(path: *const u16) -> Option<&'static [u8]> {
    // SAFETY: the buffer is as long as the size asked for, and is never freed.
    unsafe {
        let file = CreateFileW(
            path,
            GENERIC_READ,
            FILE_SHARE_READ_DELETE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if file as isize == -1 {
            return None;
        }
        let size = GetFileSize(file, null_mut());
        let memory = alloc(size as usize);
        let mut done = 0;
        let read = !memory.is_null() && ReadFile(file, memory, size, &mut done, null_mut()) != 0 && done == size;
        CloseHandle(file);
        read.then(|| core::slice::from_raw_parts(memory, size as usize))
    }
}

/// # Safety
/// `path` is NUL-terminated.
unsafe fn write(path: *const u16, data: &[u8]) -> bool {
    // SAFETY: `data` is a live slice; the program is far below WriteFile's 4 GB.
    unsafe {
        let file = CreateFileW(path, GENERIC_WRITE, 0, null(), CREATE_ALWAYS, 0, null_mut());
        if file as isize == -1 {
            return false;
        }
        let mut done = 0;
        let written = WriteFile(file, data.as_ptr(), data.len() as u32, &mut done, null_mut()) != 0;
        CloseHandle(file);
        written && done as usize == data.len()
    }
}

fn start() -> Option<()> {
    let (path, new, old) = (own_path(b"")?, own_path(b".new")?, own_path(b".old")?);
    // SAFETY: the three paths are NUL-terminated; the structures are sized as CreateProcessW expects.
    unsafe {
        let program = unpack::unpack(read(path)?, alloc)?;
        // A running program's file can be renamed but not overwritten, so this file steps aside as
        // `.old`; the program deletes it when it starts.
        if !write(new, program) || MoveFileExW(path, old, MOVEFILE_REPLACE_EXISTING) == 0 {
            DeleteFileW(new);
            return None;
        }
        if MoveFileExW(new, path, 0) == 0 {
            MoveFileExW(old, path, 0);
            DeleteFileW(new);
            return None;
        }
        // STARTUPINFOW, 104 bytes that begin with their own size, and PROCESS_INFORMATION.
        let mut startup = [0u64; 13];
        startup[0] = 104;
        let mut process = [0usize; 3];
        let started = CreateProcessW(
            path,
            GetCommandLineW(),
            null(),
            null(),
            0,
            0,
            null(),
            null(),
            startup.as_ptr().cast(),
            process.as_mut_ptr().cast(),
        );
        (started != 0).then_some(())
    }
}

#[unsafe(no_mangle)]
extern "C" fn mainCRTStartup() -> ! {
    let started = start().is_some();
    // SAFETY: both texts are NUL-terminated.
    unsafe {
        if !started {
            MessageBoxW(null_mut(), MESSAGE.as_ptr(), CAPTION.as_ptr(), MB_ICONERROR);
        }
        ExitProcess(u32::from(!started))
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // SAFETY: ExitProcess has no preconditions.
    unsafe { ExitProcess(2) }
}

// The compiler calls these for copies, fills and comparisons, and the C runtime that has them is not
// linked. The string instructions keep it from turning their bodies into calls to themselves.

#[unsafe(no_mangle)]
unsafe extern "C" fn memcpy(to: *mut c_void, from: *const c_void, length: usize) -> *mut c_void {
    // SAFETY: the caller's two ranges are valid for `length` bytes.
    unsafe {
        core::arch::asm!("rep movsb", inout("rcx") length => _, inout("rdi") to => _, inout("rsi") from => _,
            options(nostack, preserves_flags));
    }
    to
}

#[unsafe(no_mangle)]
unsafe extern "C" fn memset(to: *mut c_void, byte: i32, length: usize) -> *mut c_void {
    // SAFETY: the caller's range is valid for `length` bytes.
    unsafe {
        core::arch::asm!("rep stosb", inout("rcx") length => _, inout("rdi") to => _, in("al") byte as u8,
            options(nostack, preserves_flags));
    }
    to
}

#[unsafe(no_mangle)]
unsafe extern "C" fn memcmp(left: *const c_void, right: *const c_void, length: usize) -> i32 {
    for index in 0..length {
        // SAFETY: the caller's two ranges are valid for `length` bytes.
        let (a, b) = unsafe { (*left.cast::<u8>().add(index), *right.cast::<u8>().add(index)) };
        if a != b {
            return i32::from(a) - i32::from(b);
        }
    }
    0
}
