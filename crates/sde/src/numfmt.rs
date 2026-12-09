//! Whole numbers with the platform's thousands separator, for progress displays.

use std::sync::OnceLock;

/// `n` grouped by thousands with the user's separator (`17’000`, `17,000`, `17.000`);
/// plain digits where the platform names none.
pub fn thousands(n: u64) -> String {
    static SEP: OnceLock<String> = OnceLock::new();
    group(
        n,
        SEP.get_or_init(|| platform_separator().unwrap_or_default()),
    )
}

fn group(n: u64, sep: &str) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 * sep.len());
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

/// macOS: the grouping separator of the region set in System Settings (the shell's
/// `LANG` rarely follows it).
#[cfg(target_os = "macos")]
fn platform_separator() -> Option<String> {
    use std::ffi::{c_char, c_void, CStr};
    type CFTypeRef = *const c_void;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFLocaleGroupingSeparator: CFTypeRef;
        fn CFLocaleCopyCurrent() -> CFTypeRef;
        fn CFLocaleGetValue(locale: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn CFStringGetCString(s: CFTypeRef, buf: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(cf: CFTypeRef);
    }
    const UTF8: u32 = 0x0800_0100;
    // SAFETY: Core Foundation calls on objects it returns; the locale is released after
    // its value (owned by the locale) has been copied out.
    unsafe {
        let locale = CFLocaleCopyCurrent();
        if locale.is_null() {
            return None;
        }
        let value = CFLocaleGetValue(locale, kCFLocaleGroupingSeparator);
        let mut buf = [0 as c_char; 16];
        let ok = !value.is_null()
            && CFStringGetCString(value, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0;
        CFRelease(locale);
        ok.then(|| CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
    }
}

/// Other Unix: `LC_NUMERIC` (from `LC_ALL` / `LC_NUMERIC` / `LANG`).
#[cfg(all(unix, not(target_os = "macos")))]
fn platform_separator() -> Option<String> {
    // SAFETY: `newlocale` / `nl_langinfo_l` read the environment's locale without
    // touching the process-wide one; the string is copied before the locale is freed.
    unsafe {
        let loc = libc::newlocale(libc::LC_NUMERIC_MASK, c"".as_ptr(), std::ptr::null_mut());
        if loc.is_null() {
            return None;
        }
        let p = libc::nl_langinfo_l(libc::THOUSEP, loc);
        let sep =
            (!p.is_null()).then(|| std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned());
        libc::freelocale(loc);
        sep
    }
}

/// Windows: the user's "digit grouping symbol" (Region settings).
#[cfg(windows)]
fn platform_separator() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocaleInfoEx(name: *const u16, lctype: u32, data: *mut u16, len: i32) -> i32;
    }
    const LOCALE_STHOUSAND: u32 = 0x0F;
    let mut buf = [0u16; 8];
    // SAFETY: a null name is LOCALE_NAME_USER_DEFAULT; the buffer length is passed.
    let n = unsafe {
        GetLocaleInfoEx(
            std::ptr::null(),
            LOCALE_STHOUSAND,
            buf.as_mut_ptr(),
            buf.len() as i32,
        )
    };
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}

#[cfg(not(any(unix, windows)))]
fn platform_separator() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouping() {
        assert_eq!(group(0, "'"), "0");
        assert_eq!(group(999, "'"), "999");
        assert_eq!(group(1000, "'"), "1'000");
        assert_eq!(group(17000, "’"), "17’000");
        assert_eq!(group(1234567, ","), "1,234,567");
        assert_eq!(group(32768, ""), "32768");
    }

    #[test]
    fn platform_does_not_panic() {
        let s = thousands(12345);
        assert!(s.starts_with("12") && s.ends_with("345"), "{s}");
    }
}
