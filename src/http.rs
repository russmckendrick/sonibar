//! Plain HTTP to speakers, for the two things `sonos-sdk` does not expose:
//! album artwork and the raw group topology.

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

/// Asks a speaker for the household's group topology, returning the SOAP
/// response body. Blocks; call from a background thread.
pub fn zone_group_state(speaker_ip: &str) -> Result<String> {
    const BODY: &str = concat!(
        r#"<?xml version="1.0" encoding="utf-8"?>"#,
        r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" "#,
        r#"s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body>"#,
        r#"<u:GetZoneGroupState xmlns:u="urn:schemas-upnp-org:service:ZoneGroupTopology:1"/>"#,
        r#"</s:Body></s:Envelope>"#,
    );

    let url = format!("http://{speaker_ip}:1400/ZoneGroupTopology/Control");
    agent()
        .post(&url)
        .header("Content-Type", r#"text/xml; charset="utf-8""#)
        .header(
            "SOAPACTION",
            r#""urn:schemas-upnp-org:service:ZoneGroupTopology:1#GetZoneGroupState""#,
        )
        .send(BODY)
        .with_context(|| format!("POST {url} failed"))?
        .body_mut()
        .read_to_string()
        .with_context(|| format!("reading {url} failed"))
}
