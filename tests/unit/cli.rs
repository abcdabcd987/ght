use super::*;

#[test]
fn host_is_explicit_normalized_and_safe_as_a_state_component() {
    assert_eq!(validated_host(None).unwrap(), "github.com");
    assert_eq!(
        validated_host(Some("GIT-Proxy.example.com")).unwrap(),
        "git-proxy.example.com"
    );
    for invalid in [
        "",
        ".",
        "..",
        "github.com/../../other",
        "/tmp",
        "https://github.com",
        "a:443",
        "a..b",
        "-a.com",
    ] {
        assert!(validated_host(Some(invalid)).is_err(), "{invalid}");
    }
    assert!(validated_host(Some(&"a".repeat(254))).is_err());
}
