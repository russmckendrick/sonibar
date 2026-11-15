//! Asking GitHub whether there is a newer Sonibar than this one.
//!
//! Nothing is sent but the request itself, and only when the user asks.

use anyhow::{Context as _, Result, anyhow};

use crate::http;

/// The latest release, as GitHub's API describes it.
const LATEST: &str = "https://api.github.com/repos/russmckendrick/sonibar/releases/latest";

/// Where a newer release can be downloaded.
pub const RELEASES: &str = "https://github.com/russmckendrick/sonibar/releases/latest";

/// Where a check for a newer release stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateCheck {
    #[default]
    NotAsked,
    Checking,
    UpToDate,
    /// The version that could be installed instead.
    Available(String),
    Failed,
}

/// The version of the latest release. Blocks; call from a background thread.
pub fn latest() -> Result<String> {
    let body = http::get(LATEST)?;
    let body = String::from_utf8_lossy(&body);
    tag(&body)
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("the answer named no release"))
        .context("could not read the latest release")
}

/// The release's tag, without its leading `v`, from the API's JSON. One
/// string is wanted from a known document, which does not need a JSON parser.
fn tag(json: &str) -> Option<&str> {
    let after = &json[json.find("\"tag_name\"")? + "\"tag_name\"".len()..];
    let after = after.trim_start().strip_prefix(':')?.trim_start();
    let value = after.strip_prefix('"')?;
    let value = &value[..value.find('"')?];
    Some(value.strip_prefix('v').unwrap_or(value))
}

/// Whether one version is later than another, comparing them number by
/// number. Anything that is not a number counts as zero.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let numbers = |version: &str| -> Vec<u64> {
        version
            .split(['.', '-', '+'])
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    let (candidate, current) = (numbers(candidate), numbers(current));
    let length = candidate.len().max(current.len());
    let padded = |version: &[u64]| {
        let mut version = version.to_vec();
        version.resize(length, 0);
        version
    };
    padded(&candidate) > padded(&current)
}

/// What a finished check means for this build.
pub fn outcome(latest: Result<String>) -> UpdateCheck {
    match latest {
        Ok(version) if is_newer(&version, env!("CARGO_PKG_VERSION")) => {
            UpdateCheck::Available(version)
        }
        Ok(_) => UpdateCheck::UpToDate,
        Err(error) => {
            tracing::debug!("update check failed: {error:#}");
            UpdateCheck::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tag_is_read_from_the_release() {
        let json = r#"{"url":"https://example","tag_name": "v1.4.0","name":"Quiet Evening"}"#;
        assert_eq!(tag(json), Some("1.4.0"));
        assert_eq!(tag(r#"{"tag_name":"2.0.0"}"#), Some("2.0.0"));
        assert_eq!(tag(r#"{"message":"Not Found"}"#), None);
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn a_failed_check_is_not_an_update() {
        assert_eq!(outcome(Err(anyhow!("offline"))), UpdateCheck::Failed);
        assert_eq!(outcome(Ok("0.0.1".into())), UpdateCheck::UpToDate);
        assert_eq!(
            outcome(Ok("999.0.0".into())),
            UpdateCheck::Available("999.0.0".into())
        );
    }
}
