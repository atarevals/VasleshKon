//! The only pages the product opens. A caller names one and never supplies an address.

use crate::updates::RELEASES_PAGE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Repository,
    Question,
    ConnectionIssue,
    LatestRelease,
}

impl Link {
    pub const ALL: [Self; 4] = [
        Self::Repository,
        Self::Question,
        Self::ConnectionIssue,
        Self::LatestRelease,
    ];

    pub const fn address(self) -> &'static str {
        match self {
            Self::Repository => "https://github.com/atarevals/VasleshKon",
            Self::Question => "https://github.com/atarevals/VasleshKon/issues/new/choose",
            Self::ConnectionIssue => {
                "https://github.com/atarevals/VasleshKon/issues/new?template=connection-issue.yml"
            }
            Self::LatestRelease => RELEASES_PAGE,
        }
    }
}
