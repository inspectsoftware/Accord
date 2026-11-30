#[cfg(windows)]
pub fn has_working_handler(scheme: &str) -> bool {
    use windows::Win32::UI::Shell::{
        ASSOCF_INIT_IGNOREUNKNOWN, ASSOCF_IS_PROTOCOL, ASSOCSTR, ASSOCSTR_APPID, ASSOCSTR_EXECUTABLE, AssocQueryStringW,
    };
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    let scheme = HSTRING::from(scheme);
    let query = |what: ASSOCSTR| -> Option<String> {
        let flags = ASSOCF_IS_PROTOCOL | ASSOCF_INIT_IGNOREUNKNOWN;
        let mut len = 0u32;
        unsafe { AssocQueryStringW(flags, what, &scheme, PCWSTR::null(), None, &mut len) }.ok().ok()?;
        let mut buf = vec![0u16; len as usize];
        unsafe { AssocQueryStringW(flags, what, &scheme, PCWSTR::null(), Some(PWSTR(buf.as_mut_ptr())), &mut len) }
            .ok()
            .ok()?;
        Some(String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize]))
    };
    match query(ASSOCSTR_EXECUTABLE) {
        Some(exe) => std::path::Path::new(&exe).is_file(),
        None => query(ASSOCSTR_APPID).is_some_and(|id| !id.is_empty()),
    }
}

#[cfg(not(windows))]
pub fn has_working_handler(_: &str) -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::has_working_handler;

    #[test]
    fn reports_missing_and_present_handlers() {
        assert!(!has_working_handler("accord-unregistered-test-scheme"));
        assert!(has_working_handler("https"));
    }
}
