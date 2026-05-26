use crate::ffi;

/// Returns true if this process has been granted Accessibility permission.
/// Both server (capture) and client (inject) require this.
pub fn is_trusted() -> bool {
    unsafe { ffi::AXIsProcessTrusted() }
}

/// Shows the native Accessibility permission dialog, which auto-adds this app
/// to the Accessibility list in System Settings. Returns the current trust state.
///
/// If the app is not yet trusted, the dialog appears. If already trusted, returns
/// true immediately. Either way, a process restart is required after granting for
/// CGEventTap to work — the permission takes effect for new processes only.
#[cfg(target_os = "macos")]
pub fn request_accessibility() -> bool {
    use core_foundation::base::TCFType;
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::CFString;

    let key = CFString::new("AXTrustedCheckOptionPrompt");
    let val = CFBoolean::true_value();
    let opts = CFDictionary::from_CFType_pairs(&[(key, val)]);
    unsafe { ffi::AXIsProcessTrustedWithOptions(opts.as_concrete_TypeRef() as *const _) }
}

/// Returns the pixel dimensions of the primary (main) display.
#[cfg(target_os = "macos")]
pub fn get_main_display_size() -> (f64, f64) {
    unsafe {
        let id = ffi::CGMainDisplayID();
        (ffi::CGDisplayPixelsWide(id) as f64, ffi::CGDisplayPixelsHigh(id) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_trusted_returns_bool() {
        // Validates the FFI call doesn't panic.
        // Actual value depends on system permission state.
        let _ = is_trusted();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn main_display_size_nonzero() {
        let (w, h) = get_main_display_size();
        assert!(w > 0.0, "display width should be positive");
        assert!(h > 0.0, "display height should be positive");
    }
}
