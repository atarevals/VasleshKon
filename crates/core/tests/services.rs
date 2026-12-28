use std::collections::HashSet;

use vk_core::services::Service;

#[test]
fn domain_counts_match_the_reference() {
    let counts = Service::ALL.map(|service| (service.name(), service.domains().len()));
    assert_eq!(counts, [("Discord", 30), ("Roblox", 74), ("Wattpad", 8)]);
}

#[test]
fn names_are_unique_and_lowercase() {
    for names in [Service::domains, Service::zones] {
        let all: Vec<_> = Service::ALL.into_iter().flat_map(names).collect();
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        for name in all {
            assert_eq!(*name, name.to_lowercase());
        }
    }
}

#[test]
fn every_domain_is_inside_its_service_zones() {
    for service in Service::ALL {
        for domain in service.domains() {
            assert!(
                service.zones().iter().any(|zone| {
                    domain
                        .strip_suffix(zone)
                        .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('.'))
                }),
                "{domain} is outside the {} zones",
                service.name()
            );
        }
    }
}
