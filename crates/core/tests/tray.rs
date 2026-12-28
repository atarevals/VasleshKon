use vk_core::config::ServiceConfig;
use vk_core::services::Service;
use vk_core::tray::*;

#[test]
fn the_menu_shows_the_state_then_the_three_choices() {
    for (state, status) in [
        (ServiceState::Running, "Service running"),
        (ServiceState::Stopped, "Service stopped"),
        (ServiceState::Unavailable, "Service status unavailable"),
    ] {
        let menu = menu(state).map(|item| (item.text, item.command));
        assert_eq!(
            menu,
            [
                (status, None),
                ("Open VasleshKon", Some(Command::Open)),
                ("Advanced settings", Some(Command::Advanced)),
                ("Exit", Some(Command::Exit)),
            ]
        );
    }
    assert_eq!(TOOLTIP, "VasleshKon");
}

#[test]
fn it_repairs_only_a_running_service_with_discord_and_the_bridge() {
    let config = ServiceConfig::default();
    assert!(repairs(ServiceState::Running, Some(&config)));
    for state in [ServiceState::Stopped, ServiceState::Unavailable] {
        assert!(!repairs(state, Some(&config)), "{state:?}");
    }
    let off = ServiceConfig {
        bridge: false,
        ..ServiceConfig::default()
    };
    let other = ServiceConfig {
        services: vec![Service::Roblox],
        ..ServiceConfig::default()
    };
    for config in [Some(&off), Some(&other), None] {
        assert!(!repairs(ServiceState::Running, config), "{config:?}");
    }
}
