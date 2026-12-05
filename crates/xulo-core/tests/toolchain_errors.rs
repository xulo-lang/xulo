//! Toolchain errors render without a language diagnostic code (F8).

use xulo_core::diagnostics::render;
use xulo_core::error::XuloError;

#[test]
fn toolchain_errors_render_as_plain_error_lines() {
    let err = XuloError::toolchain("capability-unavailable: std::fs requires the fs capability")
        .with_note("this target does not provide the fs capability");

    let rendered = render(&err, None);
    assert!(
        rendered.contains("error")
            && rendered.contains("capability-unavailable: std::fs requires the fs capability"),
        "rendered: {rendered}"
    );
    assert!(
        rendered.contains("does not provide the fs capability"),
        "rendered: {rendered}"
    );
    assert!(
        !rendered.contains("error["),
        "a toolchain error has no numeric code: {rendered}"
    );
}
