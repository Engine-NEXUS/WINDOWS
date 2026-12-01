//! Laptop-exclusive hardware gate for owner-only NEXUS capabilities.
//!
//! Two independent layers must both pass before laptop-exclusive features
//! (such as the Copilot hardware key hook) activate:
//!   1. Compile-time Cargo feature `owner-laptop` (omitted from default family
//!      and contributor builds).
//!   2. Runtime hardware fingerprint check against Windows `MachineGuid` and
//!      BIOS `SystemManufacturer` / `SystemProductName` (SHA-256 matched).

use serde::Serialize;
#[cfg(any(test, all(target_os = "windows", feature = "owner-laptop")))]
use sha2::{Digest, Sha256};

/// SHA-256 digest of `"<SystemManufacturer>|<SystemProductName>|<MachineGuid>"`
/// for the owner's Samsung Galaxy Book6 Pro (`LAKSHYA-LAPTOP`).
#[cfg(all(target_os = "windows", feature = "owner-laptop"))]
pub const OWNER_LAPTOP_FINGERPRINT: &str =
    "39f492563238db325f875f66c8bc4264e47347a09a9b53dc7386cc62acbfcd5a";

/// Capabilities reported to the frontend so laptop-only UI stays hidden elsewhere.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaptopCapabilities {
    pub is_owner_laptop: bool,
    pub has_copilot_wake: bool,
}

/// Compute the lowercase hex SHA-256 hardware fingerprint. Pure.
#[cfg(any(test, all(target_os = "windows", feature = "owner-laptop")))]
pub fn compute_fingerprint(manufacturer: &str, product: &str, machine_guid: &str) -> String {
    let raw = format!(
        "{}|{}|{}",
        manufacturer.trim(),
        product.trim(),
        machine_guid.trim()
    );
    let digest = Sha256::digest(raw.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

/// Return true when all identity parts are non-empty and their SHA-256 matches `expected_sha256`. Pure.
#[cfg(any(test, all(target_os = "windows", feature = "owner-laptop")))]
pub fn matches_fingerprint(
    manufacturer: &str,
    product: &str,
    machine_guid: &str,
    expected_sha256: &str,
) -> bool {
    if manufacturer.trim().is_empty()
        || product.trim().is_empty()
        || machine_guid.trim().is_empty()
        || expected_sha256.trim().is_empty()
    {
        return false;
    }
    compute_fingerprint(manufacturer, product, machine_guid)
        .eq_ignore_ascii_case(expected_sha256.trim())
}

#[cfg(all(target_os = "windows", feature = "owner-laptop"))]
fn probe_windows_owner_laptop() -> bool {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let flags = KEY_READ | KEY_WOW64_64KEY;

    let Ok(bios) = hklm.open_subkey_with_flags(r"HARDWARE\DESCRIPTION\System\BIOS", flags) else {
        tracing::debug!("[laptop-gate] BIOS registry key unreadable");
        return false;
    };
    let mfg: String = bios.get_value("SystemManufacturer").unwrap_or_default();
    let prod: String = bios.get_value("SystemProductName").unwrap_or_default();

    let Ok(crypto) = hklm.open_subkey_with_flags(r"SOFTWARE\Microsoft\Cryptography", flags) else {
        tracing::debug!("[laptop-gate] Cryptography registry key unreadable");
        return false;
    };
    let guid: String = crypto.get_value("MachineGuid").unwrap_or_default();

    if !matches_fingerprint(&mfg, &prod, &guid, OWNER_LAPTOP_FINGERPRINT) {
        tracing::info!(
            "[laptop-gate] hardware fingerprint mismatch ({}/{}) — owner-laptop features disabled",
            mfg.trim(),
            prod.trim()
        );
        return false;
    }

    // Optional local opt-out in admin.json (`"owner_laptop": false`).
    if let Some(dir) = crate::app_dirs::nexus_data_dir() {
        let admin_path = dir.join("admin.json");
        if let Ok(raw) = std::fs::read_to_string(&admin_path) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if v.get("owner_laptop").and_then(|x| x.as_bool()) == Some(false) {
                    tracing::info!("[laptop-gate] disabled by admin.json owner_laptop=false");
                    return false;
                }
            }
        }
    }

    tracing::info!(
        "[laptop-gate] verified owner laptop ({} / {})",
        mfg.trim(),
        prod.trim()
    );
    true
}

/// Returns true only when compiled with `owner-laptop` on Windows AND running
/// on the verified owner laptop hardware. Cached for process lifetime.
pub fn is_owner_laptop() -> bool {
    #[cfg(not(all(target_os = "windows", feature = "owner-laptop")))]
    {
        false
    }
    #[cfg(all(target_os = "windows", feature = "owner-laptop"))]
    {
        static VERIFIED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *VERIFIED.get_or_init(probe_windows_owner_laptop)
    }
}

/// Describe laptop-exclusive capabilities for the current build and machine.
pub fn capabilities() -> LaptopCapabilities {
    let owner = is_owner_laptop();
    LaptopCapabilities {
        is_owner_laptop: owner,
        has_copilot_wake: owner,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_requires_all_fields_and_trims_whitespace() {
        let fp = compute_fingerprint(" Samsung ", " Galaxy Book6 Pro - PRHK\n", " abc-123 ");
        assert_eq!(fp, compute_fingerprint("Samsung", "Galaxy Book6 Pro - PRHK", "abc-123"));
        assert!(matches_fingerprint("Samsung", "Galaxy Book6 Pro - PRHK", "abc-123", &fp));
        assert!(!matches_fingerprint("", "Galaxy Book6 Pro - PRHK", "abc-123", &fp));
        assert!(!matches_fingerprint("Samsung", "", "abc-123", &fp));
        assert!(!matches_fingerprint("Samsung", "Galaxy Book6 Pro - PRHK", "", &fp));
        assert!(!matches_fingerprint("Dell", "XPS 13", "abc-123", &fp));
    }

    #[test]
    fn capabilities_reflect_owner_gate() {
        let caps = capabilities();
        assert_eq!(caps.is_owner_laptop, is_owner_laptop());
        assert_eq!(caps.has_copilot_wake, is_owner_laptop());
        #[cfg(not(feature = "owner-laptop"))]
        assert!(!caps.is_owner_laptop);
    }
}
