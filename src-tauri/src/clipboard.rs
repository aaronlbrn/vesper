//! What was last copied, read only when the user asks for it.

/// The text of the clipboard, if it holds some.
#[cfg(windows)]
pub fn text() -> Option<String> {
    use std::{thread, time::Duration};
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    // Another app may hold it for an instant, right after a copy
    let opened = (0..10).any(|turn| {
        if turn > 0 {
            thread::sleep(Duration::from_millis(30));
        }
        unsafe { OpenClipboard(None) }.is_ok()
    });
    if !opened {
        return None;
    }
    unsafe {
        let text = GetClipboardData(CF_UNICODETEXT.0.into()).ok().and_then(|handle| {
            let memory = HGLOBAL(handle.0);
            let start = GlobalLock(memory) as *const u16;
            if start.is_null() {
                return None;
            }
            let units = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
            let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
            let text = String::from_utf16_lossy(&units[..end]);
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

#[cfg(not(windows))]
pub fn text() -> Option<String> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    #[ignore = "reads the clipboard of this computer, without showing it; changes nothing"]
    fn real_clipboard_is_read() {
        println!("{:?} letters", super::text().map(|t| t.chars().count()));
    }
}
