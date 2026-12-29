use vk_core::wmi::{STILL_RUNNING, WmiError};

fn error(code: u32) -> WmiError {
    WmiError {
        code,
        operation: "read the class",
        ..WmiError::default()
    }
}

/// The message of the reports was "WMI 0x80041002: " and nothing after it.
#[test]
fn a_failure_names_its_code_meaning_and_place() {
    let error = error(0x8004_1002).at(r"ROOT\Microsoft\Windows\DNS", "PS_DnsClientNrptRule", "Get");
    assert_eq!(
        error.to_string(),
        "WMI 0x80041002 (WBEM_E_NOT_FOUND): WMI has no such object \
         [read the class: PS_DnsClientNrptRule.Get]"
    );
    let fields = error.fields();
    assert!(fields.contains(&("Namespace", r"ROOT\Microsoft\Windows\DNS".into())));
    assert!(fields.contains(&("HRESULT", "0x80041002".into())));
}

#[test]
fn an_unknown_code_still_gets_a_sentence() {
    let error = error(0x8004_1FFF);
    assert_eq!(error.symbol(), "");
    assert_eq!(error.to_string(), "WMI 0x80041FFF: WMI gave no explanation");
}

#[test]
fn the_first_place_stays() {
    let error = error(1).at("", "", "Name").at("namespace", "class", "Get");
    assert_eq!((&*error.class, &*error.member), ("class", "Name"));
}

/// Refused, broken or slow is not the same as missing.
#[test]
fn only_what_windows_does_not_have_is_missing() {
    for code in [0x8004_1002, 0x8004_100E, 0x8004_1010, 0x8004_102E] {
        assert!(error(code).is_missing(), "{code:x}");
    }
    for code in [0x8004_1003, 0x8004_1004, 0x8007_0422, STILL_RUNNING] {
        assert!(!error(code).is_missing(), "{code:x}");
    }
}
