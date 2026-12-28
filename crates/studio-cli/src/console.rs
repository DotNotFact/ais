//! Windows GUI applications inherit redirected handles but not a parent console.
//! Attach only on command-line invocations. Never allocate a new console.
pub(super) fn attach_parent() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: the documented sentinel selects the parent. There are no pointers.
        // Already attached or no parent console are both normal (pipes, MCP, services).
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
