//! Batch 6b: the pinned std manifest declares a kernel range that this
//! compiler release must satisfy, and range comparison is tuple-wise.

#[test]
fn the_pinned_std_accepts_this_kernel() {
    assert_eq!(
        xulo_std_face::kernel_range(),
        Some(">=0.1.0, <0.2.0"),
        "the std-spec submodule is not at the accepted format-2 manifest"
    );
    if let Err(message) = xupm::compat::check() {
        panic!("{message}");
    }
}

#[test]
fn range_bounds_compare_as_tuples_not_strings() {
    assert!(xupm::compat::accepts(">=0.1.0, <0.2.0", "0.1.0"));
    assert!(xupm::compat::accepts(">=0.1.0, <0.2.0", "0.1.99"));
    assert!(!xupm::compat::accepts(">=0.1.0, <0.2.0", "0.2.0"));
    assert!(!xupm::compat::accepts(">=0.1.0, <0.2.0", "0.0.9"));

    // Tuple order: 0.9.9 < 0.10.0, although the strings compare the other way.
    assert!(xupm::compat::accepts(">=0.9.0, <0.10.0", "0.9.9"));
    assert!(!xupm::compat::accepts(">=0.10.0, <0.11.0", "0.9.9"));
}

#[test]
fn malformed_ranges_do_not_accept() {
    assert!(!xupm::compat::accepts("garbage", "0.1.0"));
    assert!(!xupm::compat::accepts(">=0.1.0", "0.1.0"));
    assert!(!xupm::compat::accepts(">=0.1.0, <=0.2.0", "0.1.0"));
    assert!(!xupm::compat::accepts(">=0.1, <0.2", "0.1.0"));
}
