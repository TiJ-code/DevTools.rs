use super::{format_matches, xpath_segments};

#[test]
fn matches_phase_formats_with_optional_snapshot() {
    let format = "{#id}-{#numeric-version}[-{!#snapshot}]";

    assert!(format_matches(format, "alpha-1.2.3"));
    assert!(format_matches(format, "alpha-1.2.3-SNAPSHOT"));
    assert!(!format_matches(format, "beta-1.2"));
}

#[test]
fn accepts_absolute_element_paths() {
    assert_eq!(
        xpath_segments("/project/version"),
        Some(vec!["project".to_owned(), "version".to_owned()])
    );
}
