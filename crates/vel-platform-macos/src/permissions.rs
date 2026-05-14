use crate::ffi;

/// Returns true if this process has been granted Accessibility permission.
/// Both server (capture) and client (inject) require this.
pub fn is_trusted() -> bool {
    unsafe { ffi::AXIsProcessTrusted() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_trusted_returns_bool() {
        // Just validates the FFI call doesn't panic.
        // Actual value depends on system permission state.
        let _ = is_trusted();
    }
}
