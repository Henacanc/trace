//! Offline license-key check. A key is `TRACE-` + base32 of
//! [version 1 | 16-byte id | plan | 8-byte issue time | Ed25519 signature of the first 26 bytes],
//! made by the server (server/models/license.go). The app only needs the public key.

use crate::settings::AppConfig;

/// The license public key from `make keygen` (base64). Set it here, or at build time with
/// `TRACE_LICENSE_PUBLIC_KEY=... cargo build`. It is public: committing it is fine.
pub const PUBLIC_KEY: &str = match option_env!("TRACE_LICENSE_PUBLIC_KEY") {
    Some(k) => k,
    None => "",
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicensePlan { Pro, Enterprise }

impl LicensePlan {
    /// The value written to `plan` in ~/.trace/config.json (read by trace-mcp too).
    pub fn as_str(self) -> &'static str {
        match self { LicensePlan::Pro => "pro", LicensePlan::Enterprise => "enterprise" }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct License {
    /// The key as issued: upper case, `TRACE-XXXXXXXX-…`.
    pub key: String,
    pub plan: LicensePlan,
    pub id: [u8; 16],
    /// Unix seconds.
    pub issued_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseError {
    /// This build has no public key, so it can't check keys.
    NotConfigured,
    /// Not a key, mistyped, or not signed by Trace.
    Invalid,
}

impl std::fmt::Display for LicenseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            LicenseError::NotConfigured => "This build of Trace can't check license keys. Get the latest version from usetrace.dev.",
            LicenseError::Invalid => "That license key isn't valid. Copy it again from the email.",
        })
    }
}

/// Checks `key` against `public_key_b64`. Accepts keys as people paste them: any case,
/// with or without dashes, spaces and line breaks.
pub fn verify_with(key: &str, public_key_b64: &str) -> Result<License, LicenseError> {
    use base64::Engine as _;
    use ed25519_dalek::{Signature, VerifyingKey};

    let pub_bytes: [u8; 32] = base64::engine::general_purpose::STANDARD
        .decode(public_key_b64.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(LicenseError::NotConfigured)?;
    let public = VerifyingKey::from_bytes(&pub_bytes).map_err(|_| LicenseError::NotConfigured)?;

    let compact: String = key.chars()
        .filter(|c| !matches!(c, '-' | ' ' | '\t' | '\n' | '\r'))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let body = compact.strip_prefix("TRACE").ok_or(LicenseError::Invalid)?;
    let raw = base32_decode(body).ok_or(LicenseError::Invalid)?;
    if raw.len() != KEY_LEN || raw[0] != KEY_VERSION { return Err(LicenseError::Invalid); }

    let sig = Signature::from_slice(&raw[PAYLOAD_LEN..]).map_err(|_| LicenseError::Invalid)?;
    public.verify_strict(&raw[..PAYLOAD_LEN], &sig).map_err(|_| LicenseError::Invalid)?;

    let plan = match raw[17] {
        1 => LicensePlan::Pro,
        2 => LicensePlan::Enterprise,
        _ => return Err(LicenseError::Invalid),
    };
    let mut id = [0u8; 16];
    id.copy_from_slice(&raw[1..17]);
    let mut issued = [0u8; 8];
    issued.copy_from_slice(&raw[18..26]);
    Ok(License { key: canonical(body), plan, id, issued_at: u64::from_be_bytes(issued) as i64 })
}

const KEY_VERSION: u8 = 1;
const PAYLOAD_LEN: usize = 26;
const KEY_LEN: usize = PAYLOAD_LEN + 64;

/// `TRACE-` and the body in groups of 8, as the server prints it.
fn canonical(body: &str) -> String {
    let groups: Vec<&str> = body.as_bytes().chunks(8)
        .map(|c| std::str::from_utf8(c).unwrap_or_default())
        .collect();
    format!("TRACE-{}", groups.join("-"))
}

/// RFC 4648 base32 without padding. None on any character outside A-Z2-7, on a length no
/// encoder produces, or on non-zero leftover bits.
fn base32_decode(s: &str) -> Option<Vec<u8>> {
    if matches!(s.len() % 8, 1 | 3 | 6) { return None; }
    let mut out = Vec::with_capacity(s.len() * 5 / 8);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            _ => return None,
        };
        acc = (acc << 5) | u32::from(v);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (acc == 0).then_some(out)
}

/// Checks `key` and, if it is good, turns the plan on in `config` (`plan` and `license_key`).
pub fn activate_with(config: &mut AppConfig, key: &str, public_key_b64: &str) -> Result<License, LicenseError> {
    let lic = verify_with(key, public_key_b64)?;
    config.extra.insert("plan".into(), lic.plan.as_str().into());
    config.extra.insert("license_key".into(), lic.key.clone().into());
    Ok(lic)
}

/// Removes the key and goes back to Free.
pub fn deactivate(config: &mut AppConfig) {
    config.extra.remove("license_key");
    config.extra.insert("plan".into(), "free".into());
}

/// The stored key, if it still checks out.
pub fn stored_with(config: &AppConfig, public_key_b64: &str) -> Option<License> {
    let key = config.extra.get("license_key")?.as_str()?;
    verify_with(key, public_key_b64).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Same values as server/models/vector_test.go: seed of 32 sevens, id 0..15, issued 1766000000.
    const PUB: &str = "6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw=";
    const PRO: &str = "TRACE-AEAACAQD-AQCQMBYI-BEFAWDAN-BYHQCAAA-AAAGSQYF-QDH7W4IP-ZGIMEYDN-SRPE7B4I-MQQJNLHG-QSMM25UM-OCSOUZDO-ACDV23YP-F32CNOK5-5XNVGU36-G5UUFVPB-5WLIJU5S-SLVCNTWR-R7NZTGIE";
    const ENT: &str = "TRACE-AEAACAQD-AQCQMBYI-BEFAWDAN-BYHQEAAA-AAAGSQYF-QARIT5LA-RZM6OINY-QJ5HBQ2G-EAWILZ67-R3WUKBTA-J47OVA2E-FRGRQATF-CVSQACKR-2FVO53WK-KP4QNENO-47YMKCYW-FPZ7FVAJ-FOAH2LIK";
    // Another key pair's public key (seed of 32 eights).
    const OTHER_PUB: &str = "E5j2LG0aRXxRumpLXz29L2n8qTIWIY3ImX5Ba9F9k8o=";

    #[test]
    fn reads_keys_made_by_the_server() {
        let pro = verify_with(PRO, PUB).unwrap();
        assert_eq!(pro.plan, LicensePlan::Pro);
        assert_eq!(pro.key, PRO);
        assert_eq!(pro.issued_at, 1_766_000_000);
        assert_eq!(pro.id, core::array::from_fn(|i| i as u8));
        assert_eq!(verify_with(ENT, PUB).unwrap().plan, LicensePlan::Enterprise);
    }

    #[test]
    fn accepts_a_messy_paste() {
        let messy = format!("  {}\n", PRO.to_lowercase().replace('-', " - "));
        assert_eq!(verify_with(&messy, PUB).unwrap().key, PRO);
        let bare = PRO.replace('-', "");
        assert_eq!(verify_with(&bare, PUB).unwrap().key, PRO);
    }

    #[test]
    fn rejects_bad_keys() {
        let mut tampered = PRO.to_string();
        tampered.replace_range(30..31, if &PRO[30..31] == "A" { "B" } else { "A" });
        for bad in ["", "TRACE-", "hello", "TRACE-1111", &PRO[..PRO.len() - 1], &tampered, &PRO.replace("TRACE", "TRICE")] {
            assert_eq!(verify_with(bad, PUB), Err(LicenseError::Invalid), "{bad:?}");
        }
        assert_eq!(verify_with(PRO, OTHER_PUB), Err(LicenseError::Invalid), "signed by someone else");
    }

    #[test]
    fn needs_a_public_key() {
        assert_eq!(verify_with(PRO, ""), Err(LicenseError::NotConfigured));
        assert_eq!(verify_with(PRO, "not base64!"), Err(LicenseError::NotConfigured));
        assert_eq!(verify_with(PRO, "AAAA"), Err(LicenseError::NotConfigured), "wrong length");
    }

    #[test]
    fn activate_and_deactivate_set_the_plan() {
        let mut cfg: AppConfig = serde_json::from_str(r#"{"plan":"free","agent_name":"me"}"#).unwrap();
        assert_eq!(activate_with(&mut cfg, "garbage", PUB), Err(LicenseError::Invalid));
        assert_eq!(cfg.extra["plan"], "free", "a bad key changes nothing");

        let lic = activate_with(&mut cfg, &PRO.to_lowercase(), PUB).unwrap();
        assert_eq!(lic.plan, LicensePlan::Pro);
        assert_eq!(cfg.extra["plan"], "pro");
        assert_eq!(cfg.extra["license_key"], PRO, "stored as issued");
        assert_eq!(stored_with(&cfg, PUB).map(|l| l.plan), Some(LicensePlan::Pro));
        assert_eq!(cfg.agent_name, "me", "other settings untouched");

        deactivate(&mut cfg);
        assert_eq!(cfg.extra["plan"], "free");
        assert!(!cfg.extra.contains_key("license_key"));
        assert_eq!(stored_with(&cfg, PUB), None);
    }

    #[test]
    fn a_stored_key_that_no_longer_checks_out_is_ignored() {
        let mut cfg = AppConfig::default();
        cfg.extra.insert("license_key".into(), "TRACE-FORGED".into());
        assert_eq!(stored_with(&cfg, PUB), None);
        cfg.extra.insert("license_key".into(), PRO.into());
        assert_eq!(stored_with(&cfg, OTHER_PUB), None);
    }
}
