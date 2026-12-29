//! What a failed WMI call says about itself. Windows has no text for most of these codes, so
//! without this a report would end after the number.

use std::error::Error;
use std::fmt;

/// WBEM_S_TIMEDOUT, a success code that means "still running".
pub const STILL_RUNNING: u32 = 0x0004_0004;

const CODES: [(u32, &str, &str); 28] = [
    (0x8004_1001, "WBEM_E_FAILED", "WMI failed without a reason"),
    (0x8004_1002, "WBEM_E_NOT_FOUND", "WMI has no such object"),
    (
        0x8004_1003,
        "WBEM_E_ACCESS_DENIED",
        "WMI did not allow this",
    ),
    (
        0x8004_1004,
        "WBEM_E_PROVIDER_FAILURE",
        "the WMI provider failed",
    ),
    (
        0x8004_1006,
        "WBEM_E_OUT_OF_MEMORY",
        "WMI has not enough memory",
    ),
    (
        0x8004_1008,
        "WBEM_E_INVALID_PARAMETER",
        "WMI did not accept a value",
    ),
    (
        0x8004_1009,
        "WBEM_E_NOT_AVAILABLE",
        "the WMI resource is not available",
    ),
    (
        0x8004_100A,
        "WBEM_E_CRITICAL_ERROR",
        "WMI had a serious internal error",
    ),
    (
        0x8004_100C,
        "WBEM_E_NOT_SUPPORTED",
        "WMI does not support this here",
    ),
    (
        0x8004_100E,
        "WBEM_E_INVALID_NAMESPACE",
        "WMI has no such namespace",
    ),
    (
        0x8004_1010,
        "WBEM_E_INVALID_CLASS",
        "WMI has no such class",
    ),
    (
        0x8004_1011,
        "WBEM_E_PROVIDER_NOT_FOUND",
        "the WMI provider is missing",
    ),
    (
        0x8004_1012,
        "WBEM_E_INVALID_PROVIDER_REGISTRATION",
        "the WMI provider is not registered correctly",
    ),
    (
        0x8004_1013,
        "WBEM_E_PROVIDER_LOAD_FAILURE",
        "the WMI provider could not be loaded",
    ),
    (
        0x8004_1014,
        "WBEM_E_INITIALIZATION_FAILURE",
        "WMI could not start a component",
    ),
    (
        0x8004_1015,
        "WBEM_E_TRANSPORT_FAILURE",
        "WMI could not be reached",
    ),
    (
        0x8004_1016,
        "WBEM_E_INVALID_OPERATION",
        "WMI does not allow this operation",
    ),
    (
        0x8004_102E,
        "WBEM_E_INVALID_METHOD",
        "the WMI class has no such method",
    ),
    (
        0x8004_102F,
        "WBEM_E_INVALID_METHOD_PARAMETERS",
        "the WMI method did not accept its parameters",
    ),
    (
        0x8004_1033,
        "WBEM_E_SHUTTING_DOWN",
        "WMI is shutting down",
    ),
    (
        0x8004_1069,
        "WBEM_E_TIMED_OUT",
        "WMI did not answer in time",
    ),
    (
        STILL_RUNNING,
        "WBEM_S_TIMEDOUT",
        "WMI did not answer in time",
    ),
    (0x8000_4005, "E_FAIL", "Windows gave no reason"),
    (0x8007_0005, "E_ACCESSDENIED", "Windows did not allow this"),
    (
        0x8004_0154,
        "REGDB_E_CLASSNOTREG",
        "a Windows component is not registered",
    ),
    (
        0x8007_0422,
        "ERROR_SERVICE_DISABLED",
        "the WMI service is disabled",
    ),
    (
        0x8007_0424,
        "ERROR_SERVICE_DOES_NOT_EXIST",
        "the WMI service is missing",
    ),
    (
        0x8007_06BA,
        "RPC_S_SERVER_UNAVAILABLE",
        "the WMI service cannot be reached",
    ),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WmiError {
    /// The HRESULT, or the number a method returned.
    pub code: u32,
    /// What was tried, such as "read the class".
    pub operation: &'static str,
    pub namespace: String,
    /// These two are empty when the call was about neither.
    pub class: String,
    /// A method or a property.
    pub member: String,
}

impl WmiError {
    fn known(&self) -> Option<&'static (u32, &'static str, &'static str)> {
        CODES.iter().find(|(code, ..)| *code == self.code)
    }

    /// Empty for a code without a name here.
    pub fn symbol(&self) -> &'static str {
        self.known().map_or("", |(_, symbol, _)| symbol)
    }

    pub fn description(&self) -> &'static str {
        self.known()
            .map_or("WMI gave no explanation", |(.., text)| text)
    }

    /// This Windows does not have what was asked for, as opposed to refusing or failing.
    pub fn is_missing(&self) -> bool {
        matches!(
            self.code,
            0x8004_1002 | 0x8004_100C | 0x8004_100E | 0x8004_1010 | 0x8004_1011 | 0x8004_102E
        )
    }

    /// Says where the call was made, unless that is known already.
    pub fn at(mut self, namespace: &str, class: &str, member: &str) -> Self {
        for (place, text) in [
            (&mut self.namespace, namespace),
            (&mut self.class, class),
            (&mut self.member, member),
        ] {
            if place.is_empty() {
                *place = text.into();
            }
        }
        self
    }

    /// The fields one by one, for reports. Without the empty ones.
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let mut fields = vec![
            ("Operation", self.operation.to_owned()),
            ("Namespace", self.namespace.clone()),
            ("Class", self.class.clone()),
            ("Member", self.member.clone()),
            ("HRESULT", format!("0x{:08X}", self.code)),
            ("Symbol", self.symbol().to_owned()),
            ("Description", self.description().to_owned()),
        ];
        fields.retain(|(_, value)| !value.is_empty());
        fields
    }
}

impl fmt::Display for WmiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WMI 0x{:08X}", self.code)?;
        if !self.symbol().is_empty() {
            write!(f, " ({})", self.symbol())?;
        }
        write!(f, ": {}", self.description())?;
        let place = [&self.class, &self.member].map(String::as_str);
        let place: Vec<_> = place.into_iter().filter(|part| !part.is_empty()).collect();
        if !place.is_empty() {
            write!(f, " [{}: {}]", self.operation, place.join("."))?;
        }
        Ok(())
    }
}

impl Error for WmiError {}
