//! Plain HTTP to speakers, for what `sonos-sdk` does not expose: album
//! artwork, the raw group topology, listings of the library and queue, and a
//! handful of UPnP actions it has no call for.

use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context as _, Result};

/// Artwork is a few hundred kilobytes at most; anything larger is not artwork.
const MAX_BODY_BYTES: u64 = 8 * 1024 * 1024;

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            // Speakers are on the local network: one that has not answered in
            // a few seconds is not going to.
            .timeout_global(Some(Duration::from_secs(4)))
            .build()
            .into()
    })
}

/// Downloads a URL's body. Blocks; call from a background thread.
pub fn get(url: &str) -> Result<Vec<u8>> {
    agent()
        .get(url)
        .call()
        .with_context(|| format!("GET {url} failed"))?
        .body_mut()
        .with_config()
        .limit(MAX_BODY_BYTES)
        .read_to_vec()
        .with_context(|| format!("reading {url} failed"))
}

/// The UPnP services called directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    AvTransport,
    RenderingControl,
    ContentDirectory,
    ZoneGroupTopology,
    AlarmClock,
}

impl Service {
    /// Where on the speaker the service takes its calls.
    fn path(self) -> &'static str {
        match self {
            Self::AvTransport => "MediaRenderer/AVTransport/Control",
            Self::RenderingControl => "MediaRenderer/RenderingControl/Control",
            Self::ContentDirectory => "MediaServer/ContentDirectory/Control",
            Self::ZoneGroupTopology => "ZoneGroupTopology/Control",
            Self::AlarmClock => "AlarmClock/Control",
        }
    }

    fn urn(self) -> &'static str {
        match self {
            Self::AvTransport => "urn:schemas-upnp-org:service:AVTransport:1",
            Self::RenderingControl => "urn:schemas-upnp-org:service:RenderingControl:1",
            Self::ContentDirectory => "urn:schemas-upnp-org:service:ContentDirectory:1",
            Self::ZoneGroupTopology => "urn:schemas-upnp-org:service:ZoneGroupTopology:1",
            Self::AlarmClock => "urn:schemas-upnp-org:service:AlarmClock:1",
        }
    }
}

/// Calls one UPnP action on a speaker, returning the SOAP response body.
/// `arguments` is the action's argument elements, already XML; anything that
/// came from elsewhere must be escaped first. A speaker that refuses the
/// action is an error. Blocks; call from a background thread.
pub fn call(speaker_ip: &str, service: Service, action: &str, arguments: &str) -> Result<String> {
    soap(speaker_ip, service.path(), service.urn(), action, arguments)
}

/// Asks a speaker for the household's group topology, returning the SOAP
/// response body. Blocks; call from a background thread.
pub fn zone_group_state(speaker_ip: &str) -> Result<String> {
    call(
        speaker_ip,
        Service::ZoneGroupTopology,
        "GetZoneGroupState",
        "",
    )
}

/// Lists the children of a ContentDirectory object, such as the household's
/// favourites, returning the SOAP response body. Blocks; call from a
/// background thread.
pub fn browse(speaker_ip: &str, object_id: &str) -> Result<String> {
    browse_up_to(speaker_ip, object_id, 200)
}

/// As [`browse`], for listings that can run long, such as a queue.
pub fn browse_up_to(speaker_ip: &str, object_id: &str, count: u32) -> Result<String> {
    let arguments = format!(
        "<ObjectID>{}</ObjectID><BrowseFlag>BrowseDirectChildren</BrowseFlag>\
         <Filter>*</Filter><StartingIndex>0</StartingIndex>\
         <RequestedCount>{count}</RequestedCount><SortCriteria></SortCriteria>",
        crate::xml::escape(object_id)
    );
    call(speaker_ip, Service::ContentDirectory, "Browse", &arguments)
}

/// Wraps one UPnP action call in its SOAP envelope.
fn envelope(service: &str, action: &str, arguments: &str) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="utf-8"?>"#,
            r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" "#,
            r#"s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body>"#,
            r#"<u:{action} xmlns:u="{service}">{arguments}</u:{action}>"#,
            r#"</s:Body></s:Envelope>"#,
        ),
        action = action,
        service = service,
        arguments = arguments,
    )
}

/// Calls one UPnP action on a speaker. `arguments` is the action's argument
/// elements, already XML.
fn soap(
    speaker_ip: &str,
    path: &str,
    service: &str,
    action: &str,
    arguments: &str,
) -> Result<String> {
    let body = envelope(service, action, arguments);

    let url = format!("http://{speaker_ip}:1400/{path}");
    agent()
        .post(&url)
        .header("Content-Type", r#"text/xml; charset="utf-8""#)
        .header("SOAPACTION", format!("\"{service}#{action}\""))
        .send(body)
        .with_context(|| format!("{action} on {url} failed"))?
        .body_mut()
        .read_to_string()
        .with_context(|| format!("reading {action} from {url} failed"))
}

#[cfg(test)]
mod tests {
    use super::envelope;

    #[test]
    fn envelope_is_one_well_formed_line() {
        let body = envelope(
            "urn:schemas-upnp-org:service:ContentDirectory:1",
            "Browse",
            "<ObjectID>FV:2</ObjectID>",
        );
        assert_eq!(
            body,
            concat!(
                r#"<?xml version="1.0" encoding="utf-8"?>"#,
                r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" "#,
                r#"s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body>"#,
                r#"<u:Browse xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1">"#,
                "<ObjectID>FV:2</ObjectID></u:Browse></s:Body></s:Envelope>",
            )
        );
        // A stray backslash or line break would make speakers reject it.
        assert!(!body.contains('\\') && !body.contains('\n'));
    }
}
