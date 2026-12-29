//! C# fixtures that store a hash of indented JSON were generated with LF line endings.

/// Verify the writer used this system's line endings before reproducing a fixture hash.
#[track_caller]
pub fn with_lf(native: &str) -> String {
    let lf = native.replace("\r\n", "\n");
    assert!(!lf.contains('\r'), "unexpected carriage return in JSON");
    assert_eq!(native, lf.replace('\n', sb_settings::json::NEWLINE));
    lf
}
