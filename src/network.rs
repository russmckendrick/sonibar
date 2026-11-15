//! How each speaker is connected, read from the household's topology.

use std::collections::HashMap;

use crate::model::SpeakerId;
use crate::xml;

/// One physical speaker and its place on the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkNode {
    pub id: SpeakerId,
    /// The room the speaker belongs to. Bonded speakers share their room's name.
    pub room: String,
    /// The model name, such as "Sonos Arc", where it is known.
    pub model: Option<String>,
    pub ip: Option<String>,
    /// The speaker's firmware build, as it reports it.
    pub software: Option<String>,
    /// Whether an Ethernet cable is plugged in and carrying a link.
    pub wired: bool,
    /// The radio frequency the speaker is tuned to, in MHz.
    pub frequency_mhz: Option<u32>,
    /// Whether the speaker is bonded into another speaker's room (the second
    /// of a stereo pair, or a surround or sub) rather than being a room itself.
    pub bonded: bool,
    /// The part the speaker plays in a stereo pair or home theatre.
    pub role: Option<Role>,
    /// For portable speakers, how much charge is left.
    pub battery: Option<Battery>,
    /// The Sonos system generation the speaker runs: "S1" or "S2".
    pub generation: Option<String>,
    /// Whether the speaker's microphone is switched on.
    pub microphone: bool,
    /// Whether the speaker can be played to over AirPlay.
    pub airplay: bool,
}

/// Which channel a bonded speaker carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Left,
    Right,
    Sub,
    SurroundLeft,
    SurroundRight,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Sub => "Subwoofer",
            Self::SurroundLeft => "Left surround",
            Self::SurroundRight => "Right surround",
        }
    }

    /// Reads a role from a speaker's channels in a channel map, such as
    /// `LF,LF` for the left of a stereo pair. A speaker carrying both front
    /// channels (`LF,RF`) is the whole front stage, which is not a role.
    fn from_channels(channels: &str) -> Option<Self> {
        let mut channels = channels.split(',');
        let role = match channels.next()? {
            "SW" => Self::Sub,
            "LR" => Self::SurroundLeft,
            "RR" => Self::SurroundRight,
            "LF" => Self::Left,
            "RF" => Self::Right,
            _ => return None,
        };
        // "LF,RF" names two different channels; "LF,LF" and "SW" name one.
        let single = channels.all(|other| match role {
            Self::Left => other == "LF",
            Self::Right => other == "RF",
            _ => true,
        });
        single.then_some(role)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

impl Battery {
    /// Reads the battery out of a `MoreInfo` attribute such as
    /// `RawBattPct:100,BattPct:100,BattChg:CHARGING,BattTmp:18`.
    fn parse(more_info: &str) -> Option<Self> {
        let field = |name: &str| {
            more_info
                .split(',')
                .filter_map(|pair| pair.split_once(':'))
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value)
        };
        Some(Self {
            percent: field("BattPct")?.parse::<u8>().ok()?.min(100),
            charging: field("BattChg") == Some("CHARGING"),
        })
    }

    /// "80%", or "80% · charging".
    pub fn describe(self) -> String {
        if self.charging {
            format!("{}% · charging", self.percent)
        } else {
            format!("{}%", self.percent)
        }
    }
}

impl NetworkNode {
    /// "Ethernet" or "Wireless".
    pub fn connection(&self) -> &'static str {
        if self.wired { "Ethernet" } else { "Wireless" }
    }

    /// The radio band and channel, such as "2.4 GHz · channel 6".
    ///
    /// Wired speakers report one too: they keep a radio running to relay to
    /// wireless ones.
    pub fn band(&self) -> Option<String> {
        let frequency = self.frequency_mhz?;
        let (band, channel) = match frequency {
            2412..=2472 => ("2.4 GHz", (frequency - 2407) / 5),
            2484 => ("2.4 GHz", 14),
            5000..=5895 => ("5 GHz", (frequency - 5000) / 5),
            5955..=7115 => ("6 GHz", (frequency - 5950) / 5),
            _ => return None,
        };
        Some(format!("{band} · channel {channel}"))
    }
}

/// Reads every speaker out of the response to a `GetZoneGroupState` request.
///
/// The topology is an XML document escaped inside the SOAP response, listing
/// each room's speaker as a `ZoneGroupMember` and anything bonded to it as a
/// `Satellite` or as a further member marked `Invisible="1"`.
pub fn nodes(zone_group_state: &str) -> Vec<NetworkNode> {
    let topology = xml::unescape(zone_group_state);
    let tags = || {
        topology
            .split('<')
            .filter(|tag| tag.starts_with("ZoneGroupMember ") || tag.starts_with("Satellite "))
    };

    // Stereo pairs and home theatres list every speaker's channels on each
    // of their members, as `ID:channels;ID:channels`.
    let roles: HashMap<&str, Role> = tags()
        .flat_map(|tag| {
            ["ChannelMapSet", "HTSatChanMapSet"]
                .into_iter()
                .filter_map(|name| xml::attribute(tag, name))
        })
        .flat_map(|map| map.split(';'))
        .filter_map(|entry| entry.split_once(':'))
        .filter_map(|(id, channels)| Some((id, Role::from_channels(channels)?)))
        .collect();

    tags()
        .filter_map(|tag| {
            // Attribute values were escaped a second time within the document.
            let text = |name| xml::attribute(tag, name).map(xml::unescape);
            let flag = |name| xml::attribute(tag, name) == Some("1");
            let id = text("UUID")?;
            Some(NetworkNode {
                role: roles.get(id.as_str()).copied(),
                id: SpeakerId(id),
                room: text("ZoneName").unwrap_or_default(),
                model: None,
                ip: text("Location")
                    .as_deref()
                    .and_then(host)
                    .map(str::to_owned),
                software: text("SoftwareVersion").filter(|version| !version.is_empty()),
                wired: flag("EthLink"),
                frequency_mhz: text("ChannelFreq").and_then(|frequency| frequency.parse().ok()),
                bonded: flag("Invisible"),
                battery: text("MoreInfo").as_deref().and_then(Battery::parse),
                generation: text("SWGen")
                    .filter(|generation| !generation.is_empty())
                    .map(|generation| format!("S{generation}")),
                microphone: flag("MicEnabled"),
                airplay: flag("AirPlayEnabled"),
            })
        })
        .collect()
}

/// What a speaker says about itself in its device description.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceDetails {
    /// The version the Sonos app shows, such as "16.3".
    pub version: Option<String>,
    pub hardware: Option<String>,
    /// The model's code, such as "S6".
    pub model_number: Option<String>,
    pub series: Option<String>,
    pub serial: Option<String>,
    pub mac: Option<String>,
    pub memory_mb: Option<u32>,
}

/// Where a speaker serves its device description.
pub fn device_description_url(ip: &str) -> String {
    format!("http://{ip}:1400/xml/device_description.xml")
}

/// Reads a speaker's own details from its `device_description.xml`.
pub fn device_details(description: &str) -> DeviceDetails {
    // Sub-devices repeat some of these elements; the speaker's own come first.
    let own = description
        .split_once("<deviceList>")
        .map_or(description, |(own, _)| own);
    let text = |name| {
        xml::element(own, name)
            .map(xml::unescape)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };

    DeviceDetails {
        version: text("displayVersion"),
        hardware: text("hardwareVersion"),
        model_number: text("modelNumber"),
        series: text("seriesid"),
        serial: text("serialNum"),
        mac: text("MACAddress"),
        memory_mb: text("memory").and_then(|memory| memory.parse().ok()),
    }
}

/// The host part of a URL like `http://192.168.1.20:1400/xml/…`.
fn host(url: &str) -> Option<&str> {
    let authority = url.split_once("://")?.1.split('/').next()?;
    let host = authority
        .rsplit_once(':')
        .map_or(authority, |(host, _)| host);
    (!host.is_empty()).then_some(host)
}

/// Orders speakers for display: by room, each room's own speaker before the
/// ones bonded to it.
pub fn sort(nodes: &mut [NetworkNode]) {
    nodes.sort_by_cached_key(|node| (node.room.to_lowercase(), node.bonded, node.id.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESPONSE: &str = concat!(
        "<ZoneGroupState>&lt;ZoneGroupState&gt;&lt;ZoneGroups&gt;",
        "&lt;ZoneGroup Coordinator=&quot;RINCON_A&quot; ID=&quot;RINCON_A:1&quot;&gt;",
        "&lt;ZoneGroupMember UUID=&quot;RINCON_A&quot; ",
        "Location=&quot;http://192.168.1.20:1400/xml/device_description.xml&quot; ",
        "ZoneName=&quot;Mum &amp;amp; Dad&amp;apos;s&quot; SoftwareVersion=&quot;86.11-82170&quot; ",
        "EthLink=&quot;1&quot; ChannelFreq=&quot;2437&quot; SWGen=&quot;2&quot; MicEnabled=&quot;1&quot; ",
        "ChannelMapSet=&quot;RINCON_A:LF,LF;RINCON_B:RF,RF&quot; ",
        "MoreInfo=&quot;RawBattPct:81,BattPct:80,BattChg:NOT_CHARGING,BattTmp:18&quot;/&gt;",
        "&lt;ZoneGroupMember UUID=&quot;RINCON_B&quot; ZoneName=&quot;Kitchen&quot; ",
        "Location=&quot;http://192.168.1.21:1400/xml/device_description.xml&quot; ",
        "EthLink=&quot;0&quot; ChannelFreq=&quot;5200&quot; Invisible=&quot;1&quot;/&gt;",
        "&lt;ZoneGroupMember UUID=&quot;RINCON_C&quot; ZoneName=&quot;Lounge&quot; AirPlayEnabled=&quot;1&quot; ",
        "HTSatChanMapSet=&quot;RINCON_C:LF,RF;RINCON_D:SW;RINCON_E:LR,LTR;RINCON_F:RR,RTR&quot;&gt;",
        "&lt;Satellite UUID=&quot;RINCON_D&quot; Invisible=&quot;1&quot; ZoneName=&quot;Lounge&quot;/&gt;",
        "&lt;/ZoneGroupMember&gt;&lt;/ZoneGroup&gt;&lt;/ZoneGroups&gt;&lt;/ZoneGroupState&gt;",
        "</ZoneGroupState>",
    );

    #[test]
    fn speakers_are_read_with_their_network_details() {
        let nodes = nodes(RESPONSE);
        assert_eq!(nodes.len(), 4);

        let first = &nodes[0];
        assert_eq!(first.id, SpeakerId("RINCON_A".into()));
        assert_eq!(first.room, "Mum & Dad's");
        assert_eq!(first.ip.as_deref(), Some("192.168.1.20"));
        assert_eq!(first.software.as_deref(), Some("86.11-82170"));
        assert!(first.wired);
        assert!(!first.bonded);
        assert_eq!(first.band().as_deref(), Some("2.4 GHz · channel 6"));
        assert_eq!(first.connection(), "Ethernet");

        let second = &nodes[1];
        assert!(!second.wired && second.bonded);
        assert_eq!(second.band().as_deref(), Some("5 GHz · channel 40"));
        assert_eq!(second.connection(), "Wireless");
    }

    #[test]
    fn missing_details_are_left_out_rather_than_guessed() {
        let nodes = nodes(RESPONSE);
        let satellite = &nodes[3];
        assert_eq!(satellite.id, SpeakerId("RINCON_D".into()));
        assert!(satellite.bonded);
        assert_eq!(satellite.ip, None);
        assert_eq!(satellite.software, None);
        assert_eq!(satellite.band(), None);
        assert!(super::nodes("not xml at all").is_empty());
    }

    #[test]
    fn roles_batteries_and_features_are_read() {
        let nodes = nodes(RESPONSE);
        let [left, right, soundbar, sub] = &nodes[..] else {
            panic!("expected four speakers");
        };

        assert_eq!(left.role, Some(Role::Left));
        assert_eq!(right.role, Some(Role::Right));
        // The soundbar carries both front channels, which is not a role.
        assert_eq!(soundbar.role, None);
        assert_eq!(sub.role, Some(Role::Sub));

        assert_eq!(
            left.battery,
            Some(Battery {
                percent: 80,
                charging: false
            })
        );
        assert_eq!(left.battery.map(Battery::describe).as_deref(), Some("80%"));
        assert_eq!(right.battery, None);
        assert_eq!(left.generation.as_deref(), Some("S2"));
        assert!(left.microphone && !right.microphone);
        assert!(soundbar.airplay && !left.airplay);
    }

    #[test]
    fn channel_maps_name_surrounds_and_ignore_unknown_channels() {
        assert_eq!(Role::from_channels("LR,LTR"), Some(Role::SurroundLeft));
        assert_eq!(Role::from_channels("RR,RTR"), Some(Role::SurroundRight));
        assert_eq!(Role::from_channels("SW,SW"), Some(Role::Sub));
        assert_eq!(Role::from_channels("LF,RF"), None);
        assert_eq!(Role::from_channels("XX"), None);
        assert_eq!(
            Battery::parse("BattPct:100,BattChg:CHARGING")
                .map(Battery::describe)
                .as_deref(),
            Some("100% · charging")
        );
        assert_eq!(Battery::parse(""), None);
    }

    #[test]
    fn device_details_come_from_the_speaker_itself_not_its_sub_devices() {
        let description = concat!(
            "<root><device><modelNumber>S6</modelNumber><displayVersion>16.3</displayVersion>",
            "<hardwareVersion>1.13.1.9-2.1</hardwareVersion><serialNum>00-11-22-33-44-55:7</serialNum>",
            "<MACAddress>00:11:22:33:44:55</MACAddress><seriesid>C201</seriesid>",
            "<memory>256</memory><flash></flash>",
            "<deviceList><device><modelNumber>S6-MR</modelNumber></device></deviceList>",
            "</device></root>",
        );
        assert_eq!(
            device_details(description),
            DeviceDetails {
                version: Some("16.3".into()),
                hardware: Some("1.13.1.9-2.1".into()),
                model_number: Some("S6".into()),
                series: Some("C201".into()),
                serial: Some("00-11-22-33-44-55:7".into()),
                mac: Some("00:11:22:33:44:55".into()),
                memory_mb: Some(256),
            }
        );
        assert_eq!(device_details("not xml"), DeviceDetails::default());
        assert_eq!(
            device_description_url("192.168.1.20"),
            "http://192.168.1.20:1400/xml/device_description.xml"
        );
    }

    #[test]
    fn rooms_sort_ahead_of_what_is_bonded_to_them() {
        let mut nodes = nodes(RESPONSE);
        sort(&mut nodes);
        let order: Vec<&str> = nodes.iter().map(|node| node.id.0.as_str()).collect();
        assert_eq!(order, ["RINCON_B", "RINCON_C", "RINCON_D", "RINCON_A"]);
    }

    #[test]
    fn channels_are_worked_out_per_band() {
        let at = |frequency| NetworkNode {
            frequency_mhz: Some(frequency),
            ..nodes(RESPONSE).remove(0)
        };
        assert_eq!(at(2412).band().as_deref(), Some("2.4 GHz · channel 1"));
        assert_eq!(at(2462).band().as_deref(), Some("2.4 GHz · channel 11"));
        assert_eq!(at(5745).band().as_deref(), Some("5 GHz · channel 149"));
        assert_eq!(at(1234).band(), None);
    }
}
