use std::fmt;

use crate::services::Service;

const KEYS: [&str; 7] = [
    "mode",
    "services",
    "dns",
    "bridge",
    "tray",
    "log",
    "autoconnect",
];

macro_rules! named_choices {
    ($(#[$meta:meta])* $type:ident { $($variant:ident = $name:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $type { $($variant),+ }

        impl $type {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$variant => $name),+ }
            }

            /// Exact, case-sensitive match.
            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|choice| choice.name() == name)
            }
        }
    };
}

named_choices! {
    /// `Auto`, then the 19 manual methods in the original strategy order.
    Mode {
        Auto = "auto",
        SplitSni = "splitsni",
        Split2 = "split2",
        TlsRec = "tlsrec",
        TlsRecMid = "tlsrecmid",
        TlsRec2 = "tlsrec2",
        Oob2 = "oob2",
        Oob = "oob",
        OobMid = "oobmid",
        OobDis = "oobdis",
        DisOob = "disoob",
        DisOobSni = "disoobsni",
        SplitDis = "splitdis",
        OobTls = "oobtls",
        DisorderSni = "disordersni",
        DisorderTls = "disordertls",
        Disorder = "disorder",
        RecFrag = "recfrag",
        Multi = "multi",
        Frag = "frag",
    }
}

named_choices! {
    Dns {
        Auto = "auto",
        Cloudflare = "cloudflare",
        Google = "google",
        AdGuard = "adguard",
        Quad9 = "quad9",
    }
}

named_choices! {
    LogLevel {
        Normal = "normal",
        Problems = "problems",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceConfig {
    pub mode: Mode,
    /// Unique and never empty. A parsed file keeps its own order.
    pub services: Vec<Service>,
    pub dns: Dns,
    pub bridge: bool,
    pub tray: bool,
    pub manual_connect: bool,
    pub log: LogLevel,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            services: vec![Service::Discord, Service::Roblox],
            dns: Dns::Auto,
            bridge: true,
            tray: true,
            manual_connect: false,
            log: LogLevel::Normal,
        }
    }
}

impl ServiceConfig {
    /// Decodes raw file bytes the way File.ReadAllLines does, then parses them.
    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, ConfigError> {
        // shortcut: a UTF-32 BOM is rejected, add it if such a file ever turns up.
        match bytes {
            [0xff, 0xfe, ..] => Self::parse(&String::from_utf16le_lossy(bytes)),
            [0xfe, 0xff, ..] => Self::parse(&String::from_utf16be_lossy(bytes)),
            _ => Self::parse(&String::from_utf8_lossy(bytes)),
        }
    }

    /// Parses `service.conf` as strictly as the original service does.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        // File.ReadAllLines drops one BOM and ends a line at CRLF, LF or a lone CR.
        let text = text
            .strip_prefix('\u{feff}')
            .unwrap_or(text)
            .replace("\r\n", "\n")
            .replace('\r', "\n");

        let mut values = [None; KEYS.len()];
        for line in text.lines() {
            let (key, value) = line
                .split_once('=')
                .filter(|(key, _)| !key.is_empty())
                .ok_or_else(|| ConfigError::MalformedLine(line.to_owned()))?;
            let index = KEYS
                .iter()
                .position(|known| *known == key)
                .ok_or_else(|| ConfigError::UnknownKey(key.to_owned()))?;
            if values[index].replace(value).is_some() {
                return Err(ConfigError::DuplicateKey(KEYS[index]));
            }
        }

        let [mode, services, dns, bridge, tray, log, connect] = values;
        let mode = mode.ok_or(ConfigError::MissingKey("mode"))?;
        let services = services.ok_or(ConfigError::MissingKey("services"))?;
        let defaults = Self::default();
        Ok(Self {
            mode: choice("mode", Some(mode), Mode::from_name, defaults.mode)?,
            services: parse_services(services)?,
            dns: choice("dns", dns, Dns::from_name, defaults.dns)?,
            bridge: choice("bridge", bridge, parse_switch, defaults.bridge)?,
            tray: choice("tray", tray, parse_switch, defaults.tray)?,
            manual_connect: !choice("autoconnect", connect, parse_switch, true)?,
            log: choice("log", log, LogLevel::from_name, defaults.log)?,
        })
    }

    /// Preserve the old file format unless manual connection was selected.
    pub fn to_file_text(&self) -> String {
        let services: Vec<_> = self.services.iter().map(|service| service.name()).collect();
        let switch = |on| if on { "on" } else { "off" };
        format!(
            "mode={}\r\nservices={}\r\ndns={}\r\nbridge={}\r\ntray={}\r\nlog={}\r\n{}",
            self.mode.name(),
            services.join(","),
            self.dns.name(),
            switch(self.bridge),
            switch(self.tray),
            self.log.name(),
            if self.manual_connect {
                "autoconnect=off\r\n"
            } else {
                ""
            },
        )
    }
}

fn choice<T>(
    key: &'static str,
    value: Option<&str>,
    parse: fn(&str) -> Option<T>,
    default: T,
) -> Result<T, ConfigError> {
    value.map_or(Ok(default), |value| {
        parse(value).ok_or_else(|| ConfigError::invalid(key, value))
    })
}

fn parse_switch(value: &str) -> Option<bool> {
    match value {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn parse_services(value: &str) -> Result<Vec<Service>, ConfigError> {
    let mut services = Vec::new();
    for name in value.split(',') {
        let service = Service::ALL
            .into_iter()
            .find(|service| service.name() == name)
            .ok_or_else(|| ConfigError::invalid("services", value))?;
        if services.contains(&service) {
            return Err(ConfigError::DuplicateService(service));
        }
        services.push(service);
    }
    Ok(services)
}

/// Resolves the CLI service list, ignoring case and returning canonical order.
/// An empty request keeps the installed services, or the defaults on a fresh machine.
pub fn resolve_selection(
    requested: &str,
    installed: &[Service],
) -> Result<Vec<Service>, ConfigError> {
    if requested.is_empty() {
        if installed.is_empty() {
            return Ok(ServiceConfig::default().services);
        }
        return Ok(canonical(installed));
    }

    let mut selected = Vec::new();
    let mut unknown = Vec::new();
    let last = requested.split(',').count() - 1;
    for (index, mut name) in requested.split(',').enumerate() {
        // The original trims whitespace around commas only, so " Discord" stays unknown.
        if index > 0 {
            name = name.trim_start();
        }
        if index < last {
            name = name.trim_end();
        }
        if name.is_empty() {
            continue;
        }
        match Service::ALL
            .into_iter()
            .find(|service| service.name().eq_ignore_ascii_case(name))
        {
            Some(service) => selected.push(service),
            None => unknown.push(name.to_owned()),
        }
    }
    if !unknown.is_empty() {
        return Err(ConfigError::UnknownServices(unknown));
    }
    if selected.is_empty() {
        return Err(ConfigError::EmptySelection);
    }
    Ok(canonical(&selected))
}

fn canonical(selected: &[Service]) -> Vec<Service> {
    Service::ALL
        .into_iter()
        .filter(|service| selected.contains(service))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigError {
    MalformedLine(String),
    UnknownKey(String),
    DuplicateKey(&'static str),
    MissingKey(&'static str),
    InvalidValue { key: &'static str, value: String },
    DuplicateService(Service),
    UnknownServices(Vec<String>),
    EmptySelection,
}

impl ConfigError {
    fn invalid(key: &'static str, value: &str) -> Self {
        Self::InvalidValue {
            key,
            value: value.to_owned(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedLine(line) => write!(f, "Expected key=value, found {line:?}."),
            Self::UnknownKey(key) => write!(f, "Unknown setting: {key:?}."),
            Self::DuplicateKey(key) => write!(f, "Setting appears twice: {key}."),
            Self::MissingKey(key) => write!(f, "Missing setting: {key}."),
            Self::InvalidValue { key, value } => write!(f, "Invalid value for {key}: {value:?}."),
            Self::DuplicateService(service) => {
                write!(f, "Service appears twice: {}.", service.name())
            }
            Self::UnknownServices(names) => write!(
                f,
                "Unknown service: {}. Choose from: {}",
                names.join(", "),
                Service::ALL.map(Service::name).join(", ")
            ),
            Self::EmptySelection => f.write_str("Choose at least one service."),
        }
    }
}

impl std::error::Error for ConfigError {}
