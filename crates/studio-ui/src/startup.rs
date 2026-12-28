/// Отображает ошибку запуска GUI даже при отсутствии родительской консоли.
pub fn show_startup_error(message: &str) {
    eprintln!("{message}");
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let text: Vec<_> = message.encode_utf16().chain([0]).collect();
        let title: Vec<_> = "AIS · Ошибка запуска".encode_utf16().chain([0]).collect();
        // SAFETY: strings are nul terminated and alive until this synchronous call returns.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR | MB_OK,
            );
        }
    }
}
