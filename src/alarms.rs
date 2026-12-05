//! The household's alarms: reading them, changing them, and making and
//! removing them.
//!
//! Sonos has no call to change one field of an alarm. `UpdateAlarm` takes
//! the whole alarm, so everything a speaker said about it is kept and sent
//! back as it was, with only what was changed here different. What an alarm
//! plays is one of the things kept: that is still chosen in the Sonos app.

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

/// The days of the week as Sonos numbers them, from Sunday as 0.
pub const DAYS: usize = 7;

impl Alarm {
    /// An alarm not yet saved: seven in the morning, every day, with the
    /// Sonos chime. It has no ID until a speaker gives it one.
    pub fn new(room: SpeakerId) -> Self {
        Self {
            id: String::new(),
            start_time: "07:00:00".to_owned(),
            duration: "01:00:00".to_owned(),
            recurrence: "DAILY".to_owned(),
            enabled: true,
            room,
            program_uri: "x-rincon-buzzer:0".to_owned(),
            program_metadata: String::new(),
            play_mode: "SHUFFLE".to_owned(),
            volume: "20".to_owned(),
            include_linked_zones: "0".to_owned(),
        }
    }

    /// Whether this has yet to be saved to the household.
    pub fn is_new(&self) -> bool {
        self.id.is_empty()
    }

    /// The arguments for `CreateAlarm`: everything but an ID, which the
    /// speaker gives.
    pub fn create_arguments(&self) -> String {
        let all = self.update_arguments(self.enabled);
        // The ID leads the list.
        match all.find("</ID>") {
            Some(end) => all[end + "</ID>".len()..].to_owned(),
            None => all,
        }
    }

    /// Moves the alarm earlier or later by a number of minutes, round the
    /// clock. A time that cannot be read is left alone.
    pub fn shift(&mut self, minutes: i32) {
        let mut parts = self.start_time.split(':').map(str::parse::<i32>);
        let (Some(Ok(hour)), Some(Ok(minute))) = (parts.next(), parts.next()) else {
            return;
        };
        let moved = (hour * 60 + minute + minutes).rem_euclid(24 * 60);
        self.start_time = format!("{:02}:{:02}:00", moved / 60, moved % 60);
    }

    /// Which days the alarm goes off, from Sunday. None for one that goes
    /// off once.
    pub fn day_set(&self) -> [bool; DAYS] {
        let on = |days: &[usize]| std::array::from_fn(|day| days.contains(&day));
        match self.recurrence.as_str() {
            "DAILY" => [true; DAYS],
            "WEEKDAYS" => on(&[1, 2, 3, 4, 5]),
            "WEEKENDS" => on(&[0, 6]),
            other => {
                let named: Vec<usize> = other
                    .strip_prefix("ON_")
                    .unwrap_or("")
                    .chars()
                    .filter_map(|day| day.to_digit(10).map(|day| day as usize))
                    .collect();
                on(&named)
            }
        }
    }

    /// Sets which days the alarm goes off, written the way Sonos writes
    /// them. With no day chosen it goes off once.
    pub fn set_days(&mut self, days: [bool; DAYS]) {
        let chosen: String = (0..DAYS)
            .filter(|day| days[*day])
            .map(|day| day.to_string())
            .collect();
        self.recurrence = match chosen.as_str() {
            "" => "ONCE".to_owned(),
            "0123456" => "DAILY".to_owned(),
            "12345" => "WEEKDAYS".to_owned(),
            "06" => "WEEKENDS".to_owned(),
            days => format!("ON_{days}"),
        };
    }

    /// How loud the alarm plays.
    pub fn level(&self) -> u8 {
        self.volume.parse().unwrap_or(20)
    }

    /// Turns the alarm up or down, within what a speaker accepts. It cannot
    /// be turned all the way off: an alarm nobody hears is not one.
    pub fn nudge_level(&mut self, by: i16) {
        let level = (i16::from(self.level()) + by).clamp(5, 100);
        self.volume = level.to_string();
    }

    /// The arguments for `UpdateAlarm` that send this alarm back as it is,
    /// switched on or off as asked.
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
    fn the_time_moves_round_the_clock() {
        let mut alarm = Alarm::new(SpeakerId("RINCON_A".into()));
        assert!(alarm.is_new());
        alarm.shift(-60 * 8);
        assert_eq!(alarm.time(), "23:00");
        alarm.shift(65);
        assert_eq!(alarm.start_time, "00:05:00");
        alarm.shift(-5);
        assert_eq!(alarm.time(), "00:00");

        // One a speaker wrote oddly is left as it was.
        alarm.start_time = "soon".to_owned();
        alarm.shift(60);
        assert_eq!(alarm.start_time, "soon");
    }

    #[test]
    fn days_are_written_the_way_sonos_writes_them() {
        let mut alarm = Alarm::new(SpeakerId("RINCON_A".into()));
        assert_eq!(alarm.day_set(), [true; DAYS]);

        let mut days = alarm.day_set();
        days[0] = false;
        days[6] = false;
        alarm.set_days(days);
        assert_eq!(alarm.recurrence, "WEEKDAYS");
        assert_eq!(alarm.day_set(), days);

        days[3] = false;
        alarm.set_days(days);
        assert_eq!(alarm.recurrence, "ON_1245");
        assert_eq!(alarm.day_set(), days);
        assert_eq!(alarm.days(), "Mon, Tue, Thu, Fri");

        alarm.set_days([true, false, false, false, false, false, true]);
        assert_eq!(alarm.recurrence, "WEEKENDS");
        alarm.set_days([false; DAYS]);
        assert_eq!(alarm.recurrence, "ONCE");
        assert_eq!(alarm.day_set(), [false; DAYS]);
        alarm.set_days([true; DAYS]);
        assert_eq!(alarm.recurrence, "DAILY");
    }

    #[test]
    fn the_volume_stays_within_reason() {
        let mut alarm = Alarm::new(SpeakerId("RINCON_A".into()));
        assert_eq!(alarm.level(), 20);
        alarm.nudge_level(-50);
        assert_eq!(alarm.volume, "5");
        alarm.nudge_level(500);
        assert_eq!(alarm.volume, "100");
    }

    #[test]
    fn a_new_alarm_is_created_without_an_id() {
        let alarm = Alarm::new(SpeakerId("RINCON_A".into()));
        assert_eq!(
            alarm.create_arguments(),
            concat!(
                "<StartLocalTime>07:00:00</StartLocalTime><Duration>01:00:00</Duration>",
                "<Recurrence>DAILY</Recurrence><Enabled>1</Enabled><RoomUUID>RINCON_A</RoomUUID>",
                "<ProgramURI>x-rincon-buzzer:0</ProgramURI><ProgramMetaData></ProgramMetaData>",
                "<PlayMode>SHUFFLE</PlayMode><Volume>20</Volume>",
                "<IncludeLinkedZones>0</IncludeLinkedZones>",
            )
        );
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
