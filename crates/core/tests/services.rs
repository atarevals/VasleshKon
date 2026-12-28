use std::collections::HashSet;

use vk_core::services::Service;

#[test]
fn connect_adds_streaming_and_fivem_once_without_changing_other_choices() {
    use Service::*;
    let routes = Service::connected(&[Discord, Kick]);
    assert_eq!(routes, [Discord, YouTube, Kick, Twitch, FiveM]);
    assert_eq!(Service::connected(&routes), routes);
    assert_eq!(
        Service::connected(&[Roblox]),
        [Roblox, YouTube, Kick, Twitch, FiveM]
    );
}
#[test]
fn service_domain_counts() {
    let counts = Service::ALL.map(|service| (service.name(), service.domains().len()));
    assert_eq!(
        counts,
        [
            ("Discord", 31),
            ("Roblox", 74),
            ("Wattpad", 8),
            ("YouTube", 12),
            ("Kick", 7),
            ("Twitch", 10),
            ("FiveM", 10)
        ]
    );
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
                service.exact_names().contains(domain)
                    || service.zones().iter().any(|zone| {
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
