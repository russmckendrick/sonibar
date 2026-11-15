//! The household's alarms: reading them, and switching one on or off.
//!
//! Sonos has no call to change one field of an alarm. `UpdateAlarm` takes
//! the whole alarm, so everything a speaker said about it is kept and sent
//! back as it was, with only the switch changed.

use crate::model::SpeakerId;
use crate::xml;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alarm {
    pub id: String,
    /// `07:00:00`, in the household's own time zone.
    pub start_time: String,
    pub duration: String,
    /// `DAILY`, `WEEKDAYS`, `WEEKENDS`, `ONCE`, or `ON_` and day numbers.
    pub recurrence: String,
    pub enabled: bool,
    pub room: SpeakerId,
    pub program_uri: String,
    pub program_metadata: String,
    pub play_mode: String,
    pub volume: String,
    pub include_linked_zones: String,
}

/// Reads the alarms from the response to AlarmClock's `ListAlarms`.
pub fn alarms(response: &str) -> Vec<Alarm> {
    // The list is a document of its own, escaped inside the SOAP response.
    let Some(list) = xml::element(response, "CurrentAlarmList") else {
        return Vec::new();
    };
    let list = xml::unescape(list);

    let mut alarms: Vec<Alarm> = list
        .split("<Alarm ")
        .skip(1)
        .filter_map(|rest| {
            // The attribute scan wants the leading space the split removed.
            let tag = format!(" {}", &rest[..rest.find('>')?]);
            let value = |name: &str| xml::attribute(&tag, name).map(xml::unescape);
            Some(Alarm {
                id: value("ID")?,
                start_time: value("StartTime")?,
                duration: value("Duration").unwrap_or_default(),
                recurrence: value("Recurrence").unwrap_or_default(),
                enabled: value("Enabled").as_deref() == Some("1"),
                room: SpeakerId(value("RoomUUID")?),
                program_uri: value("ProgramURI").unwrap_or_default(),
                program_metadata: value("ProgramMetaData").unwrap_or_default(),
                play_mode: value("PlayMode").unwrap_or_default(),
                volume: value("Volume").unwrap_or_default(),
                include_linked_zones: value("IncludeLinkedZones").unwrap_or_default(),
            })
        })
        .collect();
    alarms.sort_by(|a, b| (&a.start_time, &a.id).cmp(&(&b.start_time, &b.id)));
    alarms
}

impl Alarm {
    /// The arguments for `UpdateAlarm` that leave this alarm as it is, apart
    /// from being switched on or off.
    pub fn update_arguments(&self, enabled: bool) -> String {
        let field = |name: &str, value: &str| format!("<{name}>{}</{name}>", xml::escape(value));
        [
            field("ID", &self.id),
            field("StartLocalTime", &self.start_time),
            field("Duration", &self.duration),
            field("Recurrence", &self.recurrence),
            field("Enabled", if enabled { "1" } else { "0" }),
            field("RoomUUID", &self.room.0),
            field("ProgramURI", &self.program_uri),
            field("ProgramMetaData", &self.program_metadata),
            field("PlayMode", &self.play_mode),
            field("Volume", &self.volume),
            field("IncludeLinkedZones", &self.include_linked_zones),
        ]
        .concat()
    }

    /// `07:00`: the time without its seconds.
    pub fn time(&self) -> &str {
        match self.start_time.rmatch_indices(':').next() {
            Some((index, _)) if self.start_time.matches(':').count() == 2 => {
                &self.start_time[..index]
            }
            _ => &self.start_time,
        }
    }

    /// The days the alarm goes off, in words.
    pub fn days(&self) -> String {
        const NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        match self.recurrence.as_str() {
            "DAILY" => "Every day".to_owned(),
            "WEEKDAYS" => "Weekdays".to_owned(),
            "WEEKENDS" => "Weekends".to_owned(),
            "ONCE" => "Once".to_owned(),
            other => match other.strip_prefix("ON_") {
                Some(days) if !days.is_empty() => days
                    .chars()
                    .filter_map(|day| NAMES.get(day.to_digit(10)? as usize).copied())
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => other.to_owned(),
            },
        }
    }

    /// What the alarm plays, as far as its address says.
    pub fn plays(&self) -> &'static str {
        if self.program_uri.starts_with("x-rincon-buzzer") || self.program_uri.is_empty() {
            "Sonos chime"
        } else {
            "Music"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response() -> String {
        let list = concat!(
            r#"<Alarms><Alarm ID="12" StartTime="07:30:00" Duration="01:00:00" Recurrence="WEEKDAYS" "#,
            r#"Enabled="1" RoomUUID="RINCON_A" ProgramURI="x-rincon-buzzer:0" ProgramMetaData="" "#,
            r#"PlayMode="SHUFFLE" Volume="18" IncludeLinkedZones="0"/>"#,
            r#"<Alarm ID="3" StartTime="06:00:00" Duration="00:30:00" Recurrence="ON_06" "#,
            r#"Enabled="0" RoomUUID="RINCON_B" ProgramURI="x-sonosapi-radio:a?b=1&amp;c=2" "#,
            r#"ProgramMetaData="&lt;DIDL-Lite&gt;&lt;/DIDL-Lite&gt;" PlayMode="NORMAL" Volume="25" "#,
            r#"IncludeLinkedZones="1"/></Alarms>"#,
        );
        format!(
            "<CurrentAlarmList>{}</CurrentAlarmList><CurrentAlarmListVersion>RINCON_A:7</CurrentAlarmListVersion>",
            xml::escape(list)
        )
    }

    #[test]
    fn alarms_are_read_in_time_order() {
        let alarms = alarms(&response());
        assert_eq!(alarms.len(), 2);

        let early = &alarms[0];
        assert_eq!(early.id, "3");
        assert!(!early.enabled);
        assert_eq!(early.room, SpeakerId("RINCON_B".into()));
        assert_eq!(early.program_uri, "x-sonosapi-radio:a?b=1&c=2");
        assert_eq!(early.program_metadata, "<DIDL-Lite></DIDL-Lite>");
        assert_eq!(early.time(), "06:00");
        assert_eq!(early.days(), "Sun, Sat");
        assert_eq!(early.plays(), "Music");

        assert_eq!(alarms[1].days(), "Weekdays");
        assert_eq!(alarms[1].plays(), "Sonos chime");
        assert!(super::alarms("<s:Fault/>").is_empty());
    }

    #[test]
    fn an_update_sends_everything_back_with_one_change() {
        let alarm = alarms(&response()).remove(0);
        let arguments = alarm.update_arguments(true);
        assert_eq!(
            arguments,
            concat!(
                "<ID>3</ID><StartLocalTime>06:00:00</StartLocalTime><Duration>00:30:00</Duration>",
                "<Recurrence>ON_06</Recurrence><Enabled>1</Enabled><RoomUUID>RINCON_B</RoomUUID>",
                "<ProgramURI>x-sonosapi-radio:a?b=1&amp;c=2</ProgramURI>",
                "<ProgramMetaData>&lt;DIDL-Lite&gt;&lt;/DIDL-Lite&gt;</ProgramMetaData>",
                "<PlayMode>NORMAL</PlayMode><Volume>25</Volume>",
                "<IncludeLinkedZones>1</IncludeLinkedZones>",
            )
        );
    }
}
