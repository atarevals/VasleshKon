use vk_core::updates::*;

#[test]
fn only_a_later_readable_version_is_offered() {
    for tag in ["v2.7.1", "2.8", "v3.0.0", "vv2.7.1", "2.7.0.0", "2.10.0"] {
        assert_eq!(newer_release(tag, "2.7.0"), Some(tag), "{tag}");
    }
    for tag in ["v2.7.0", "2.6.9", "2.7", "1.9.9.9"] {
        assert_eq!(newer_release(tag, "2.7.0"), None, "{tag}");
    }
}

#[test]
fn unreadable_versions_are_ignored() {
    for tag in [
        "",
        "v",
        "3",
        "V3.0",
        "3.0-beta",
        "3.x",
        "3..0",
        "3.-1",
        "1.2.3.4.5",
        "99999999999.0",
        "latest",
    ] {
        assert_eq!(newer_release(tag, "2.7.0"), None, "{tag}");
    }
    assert_eq!(newer_release("3.0.0", "3.0.0-dev"), None);
}

#[test]
fn the_destinations_are_fixed() {
    assert_eq!(
        LATEST_RELEASE_API,
        "https://api.github.com/repos/atarevals/VasleshKon/releases/latest"
    );
    assert_eq!(
        RELEASES_PAGE,
        "https://github.com/atarevals/VasleshKon/releases/latest"
    );
    assert_eq!(user_agent("2.7.0"), "VasleshKon/2.7.0");
}
