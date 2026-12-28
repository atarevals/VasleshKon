/// Only Discord's attachment bucket belongs to the service, not all of Google Storage.
pub const DISCORD_UPLOAD: &str = "discord-attachments-uploads-prd.storage.googleapis.com";

/// Declaration order is the canonical order used by config files and the CLI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Service {
    Discord,
    Roblox,
    Wattpad,
    YouTube,
    Kick,
    Twitch,
    FiveM,
}

impl Service {
    pub const ALL: [Self; 7] = [
        Self::Discord,
        Self::Roblox,
        Self::Wattpad,
        Self::YouTube,
        Self::Kick,
        Self::Twitch,
        Self::FiveM,
    ];

    /// Runtime coverage shared by the proxy and both Windows routing mechanisms.
    pub fn connected(selected: &[Service]) -> Vec<Service> {
        Self::ALL
            .into_iter()
            .filter(|s| {
                selected.contains(s)
                    || matches!(s, Self::YouTube | Self::Kick | Self::Twitch | Self::FiveM)
            })
            .collect()
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Discord => "Discord",
            Self::Roblox => "Roblox",
            Self::Wattpad => "Wattpad",
            Self::YouTube => "YouTube",
            Self::Kick => "Kick",
            Self::Twitch => "Twitch",
            Self::FiveM => "FiveM",
        }
    }

    pub const fn domains(self) -> &'static [&'static str] {
        match self {
            Self::Discord => &[
                "discord.com",
                "www.discord.com",
                "canary.discord.com",
                "ptb.discord.com",
                "status.discord.com",
                "support.discord.com",
                "updates.discord.com",
                "click.discord.com",
                "discord.gg",
                "gateway.discord.gg",
                "remote-auth-gateway.discord.gg",
                "discord.media",
                "latency.discord.media",
                DISCORD_UPLOAD,
                "discord.co",
                "discord.new",
                "discord.gift",
                "discord.dev",
                "discordapp.com",
                "www.discordapp.com",
                "cdn.discordapp.com",
                "dl.discordapp.net",
                "dl2.discordapp.net",
                "stable.dl2.discordapp.net",
                "canary.dl2.discordapp.net",
                "ptb.dl2.discordapp.net",
                "media.discordapp.net",
                "router.discordapp.net",
                "images-ext-1.discordapp.net",
                "images-ext-2.discordapp.net",
                "discordcdn.com",
            ],
            // rbxcdn.com and IP-based UDP game traffic stay direct.
            Self::Roblox => &[
                "roblox.com",
                "ro.blox.com",
                "www.roblox.com",
                "web.roblox.com",
                "apis.roblox.com",
                "apis.rcs.roblox.com",
                "auth.roblox.com",
                "users.roblox.com",
                "accountsettings.roblox.com",
                "accountinformation.roblox.com",
                "avatar.roblox.com",
                "badges.roblox.com",
                "catalog.roblox.com",
                "chat.roblox.com",
                "clientsettings.roblox.com",
                "clientsettingscdn.roblox.com",
                "contacts.roblox.com",
                "develop.roblox.com",
                "economy.roblox.com",
                "ecsv2.roblox.com",
                "ephemeralcounters.api.roblox.com",
                "friends.roblox.com",
                "gamejoin.roblox.com",
                "games.roblox.com",
                "groups.roblox.com",
                "inventory.roblox.com",
                "itemconfiguration.roblox.com",
                "locale.roblox.com",
                "notifications.roblox.com",
                "premiumfeatures.roblox.com",
                "presence.roblox.com",
                "privatemessages.roblox.com",
                "realtime.roblox.com",
                "realtime-signalr.roblox.com",
                "thumbnails.roblox.com",
                "trades.roblox.com",
                "translations.roblox.com",
                "twostepverification.roblox.com",
                "assetdelivery.roblox.com",
                "assetgame.roblox.com",
                "data.roblox.com",
                "search.roblox.com",
                "followings.roblox.com",
                "publish.roblox.com",
                "metrics.roblox.com",
                "lms.roblox.com",
                "client-telemetry.roblox.com",
                "abtesting.roblox.com",
                "adconfiguration.roblox.com",
                "billing.roblox.com",
                "setup.roblox.com",
                "create.roblox.com",
                "devforum.roblox.com",
                "en.help.roblox.com",
                "voice.roblox.com",
                "captcha.roblox.com",
                "usermoderation.roblox.com",
                "gamepersistence.roblox.com",
                "share.roblox.com",
                "talent.roblox.com",
                "corp.roblox.com",
                "blog.roblox.com",
                "pulsar.roblox.com",
                "silver.roblox.com",
                "contentstore.roblox.com",
                "chatmoderation.roblox.com",
                "groupsmoderation.roblox.com",
                "textfilter.roblox.com",
                "gameinternationalization.roblox.com",
                "engagementpayouts.roblox.com",
                "economycreatorstats.roblox.com",
                "midas.roblox.com",
                "edge.roblox.com",
                "events.roblox.com",
            ],
            Self::YouTube => &[
                "www.youtube.com",
                "i.ytimg.com",
                "youtubei.googleapis.com",
                "youtube.com",
                "m.youtube.com",
                "music.youtube.com",
                "youtu.be",
                "www.youtube-nocookie.com",
                "s.ytimg.com",
                "yt3.ggpht.com",
                "youtube.googleapis.com",
                "yt3.googleusercontent.com",
            ],
            Self::Kick => &[
                "kick.com",
                "api.kick.com",
                "files.kick.com",
                "www.kick.com",
                "images.kick.com",
                "stream.kick.com",
                "clips.kick.com",
            ],
            Self::Twitch => &[
                "www.twitch.tv",
                "gql.twitch.tv",
                "usher.ttvnw.net",
                "twitch.tv",
                "api.twitch.tv",
                "id.twitch.tv",
                "static.twitchcdn.net",
                "static-cdn.jtvnw.net",
                "player.twitch.tv",
                "clips.twitch.tv",
            ],
            Self::FiveM => &[
                "fivem.net",
                "servers-frontend.fivem.net",
                "runtime.fivem.net",
                "www.fivem.net",
                "servers.fivem.net",
                "cfx.re",
                "forum.cfx.re",
                "keymaster.fivem.net",
                "portal.cfx.re",
                "changelogs-live.fivem.net",
            ],
            Self::Wattpad => &[
                "wattpad.com",
                "www.wattpad.com",
                "api.wattpad.com",
                "img.wattpad.com",
                "a.wattpad.com",
                "assets.wattpad.com",
                "static.wattpad.com",
                "covers.wattpad.com",
            ],
        }
    }

    /// Additional exact names that do not grant access to subdomains.
    pub const fn exact_names(self) -> &'static [&'static str] {
        match self {
            Self::Discord => &[DISCORD_UPLOAD],
            Self::YouTube => &[
                "youtubei.googleapis.com",
                "youtube.googleapis.com",
                "yt3.ggpht.com",
                "yt3.googleusercontent.com",
            ],
            Self::FiveM => &["cfx.re", "forum.cfx.re", "portal.cfx.re"],
            _ => &[],
        }
    }

    /// Each zone covers its own name and all subdomains.
    pub const fn zones(self) -> &'static [&'static str] {
        match self {
            Self::Discord => &[
                "discord.com",
                "discord.gg",
                "discord.media",
                "discord.co",
                "discord.new",
                "discord.gift",
                "discord.dev",
                "discordapp.com",
                "discordapp.net",
                "discordcdn.com",
            ],
            Self::Roblox => &["roblox.com", "ro.blox.com"],
            Self::YouTube => &[
                "youtube.com",
                "youtu.be",
                "ytimg.com",
                "googlevideo.com",
                "youtube-nocookie.com",
            ],
            Self::Kick => &["kick.com"],
            Self::Twitch => &[
                "twitch.tv",
                "ttvnw.net",
                "jtvnw.net",
                "twitchcdn.net",
                "twitchsvc.net",
            ],
            Self::FiveM => &["fivem.net"],
            Self::Wattpad => &["wattpad.com"],
        }
    }
}
