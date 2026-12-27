//! Says where the graphics system's own exception (0x87A) came from. Windows
//! ends the shell with it and keeps no dump, so the log gets the modules on
//! the stack while the process is still there.

use std::fmt::Write;

use windows::{
    Win32::{
        Foundation::HMODULE,
        System::{
            Diagnostics::Debug::{
                AddVectoredExceptionHandler, EXCEPTION_POINTERS, RtlCaptureStackBackTrace,
            },
            LibraryLoader::{
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
                GetModuleHandleExW,
            },
        },
    },
    core::PCWSTR,
};

/// What DXGI raises by itself.
const DXGI: u32 = 0x87A;
/// Leave the exception to whoever was going to handle it.
const CONTINUE_SEARCH: i32 = 0;

pub fn watch() {
    // SAFETY: The handler lives as long as the program and changes nothing.
    unsafe {
        AddVectoredExceptionHandler(0, Some(seen));
    }
}

unsafe extern "system" fn seen(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows hands the handler a valid record.
    let code = unsafe {
        info.as_ref()
            .and_then(|info| info.ExceptionRecord.as_ref())
            .map(|record| record.ExceptionCode.0 as u32)
    };
    if code == Some(DXGI) {
        norbanner_shell::log::line_now(&format!("graphics exception 0x{DXGI:X}: {}", stack()));
    }
    CONTINUE_SEARCH
}

/// The calling stack as `module+offset`, innermost first.
fn stack() -> String {
    let mut frames = [std::ptr::null_mut(); 32];
    // SAFETY: Fills at most the array's length.
    let count = unsafe { RtlCaptureStackBackTrace(0, &mut frames, None) };
    let mut text = String::new();
    for &frame in frames.iter().take(usize::from(count)) {
        let mut module = HMODULE::default();
        // SAFETY: The address is only looked up, never read; the module's
        // count is left alone.
        let found = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                    | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                PCWSTR(frame.cast()),
                &mut module,
            )
        };
        if found.is_err() {
            let _ = write!(text, "? ");
            continue;
        }
        let mut name = [0u16; 260];
        // SAFETY: Writes into the buffer only.
        let length = unsafe { GetModuleFileNameW(Some(module), &mut name) } as usize;
        let name = String::from_utf16_lossy(&name[..length.min(260)]);
        let name = name.rsplit('\\').next().unwrap_or_default();
        let _ = write!(text, "{name}+0x{:X} ", frame as usize - module.0 as usize);
    }
    text
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_stack_names_its_modules() {
        assert!(super::stack().contains(".exe+0x"));
    }
}
