use serde::Deserialize;

use crate::core::runner::CommandSpec;
use crate::services::models::{PendingUpdate, UpdateSource};

/// Returns the `CommandSpec` for checking firmware updates (`fwupdmgr get-updates --json`).
/// Exit code `0` = updates available, `2` = no updates available.
pub fn check_updates_spec() -> CommandSpec {
    CommandSpec::new("fwupdmgr", ["get-updates", "--json"])
}

/// Returns the `CommandSpec` for applying firmware updates via `sudo -S -p ""`
/// without triggering a reboot prompt.
pub fn update_spec(password: impl Into<String>) -> CommandSpec {
    CommandSpec::new(
        "sudo",
        ["-S", "-p", "", "fwupdmgr", "update", "-y", "--no-reboot-check"],
    )
    .with_secret(password)
}

#[derive(Debug, Deserialize)]
struct FwupdResponse {
    #[serde(rename = "Devices", default)]
    devices: Vec<FwupdDevice>,
}

#[derive(Debug, Deserialize)]
struct FwupdDevice {
    #[serde(rename = "Name")]
    name: Option<String>,
    #[serde(rename = "DeviceId")]
    device_id: Option<String>,
    #[serde(rename = "Vendor")]
    vendor: Option<String>,
    #[serde(rename = "Releases", default)]
    releases: Vec<FwupdRelease>,
}

#[derive(Debug, Deserialize)]
struct FwupdRelease {
    #[serde(rename = "Version")]
    version: Option<String>,
    #[serde(rename = "RemoteId")]
    remote_id: Option<String>,
}

/// Parses the JSON output of `fwupdmgr get-updates --json` into [`PendingUpdate`] items.
pub fn parse_fwupd_updates_json(output: &str) -> Result<Vec<PendingUpdate>, String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let resp: FwupdResponse =
        serde_json::from_str(trimmed).map_err(|e| format!("Invalid fwupdmgr JSON: {e}"))?;

    let mut updates = Vec::new();
    for dev in resp.devices {
        let Some(latest) = dev.releases.first() else {
            continue;
        };

        let name = dev
            .name
            .unwrap_or_else(|| "Unknown Firmware Device".to_string());
        let id = dev.device_id.unwrap_or_else(|| name.clone());
        let version = latest
            .version
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        let repo_or_origin = latest
            .remote_id
            .clone()
            .or(dev.vendor)
            .unwrap_or_else(|| "lvfs".to_string());

        updates.push(PendingUpdate {
            name,
            id,
            version,
            repo_or_origin,
            source: UpdateSource::Firmware,
        });
    }

    Ok(updates)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fwupdmgr_get_updates_json() {
        let sample = r#"{
  "Devices": [
    {
      "Name": "ThinkPad X1 Carbon System Firmware",
      "DeviceId": "b8c4f1d2e3a4",
      "Vendor": "LENOVO",
      "Releases": [
        {
          "Version": "0.1.48",
          "RemoteId": "lvfs"
        }
      ]
    },
    {
      "Name": "Device Without Releases",
      "DeviceId": "0000",
      "Releases": []
    }
  ]
}"#;

        let parsed = parse_fwupd_updates_json(sample).expect("valid json");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "ThinkPad X1 Carbon System Firmware");
        assert_eq!(parsed[0].id, "b8c4f1d2e3a4");
        assert_eq!(parsed[0].version, "0.1.48");
        assert_eq!(parsed[0].repo_or_origin, "lvfs");
        assert_eq!(parsed[0].source, UpdateSource::Firmware);
    }

    #[test]
    fn parses_fwupdmgr_empty_devices() {
        let sample = r#"{"Devices": []}"#;
        let parsed = parse_fwupd_updates_json(sample).expect("valid json");
        assert!(parsed.is_empty());
    }
}
