//! Release manifest checks. A placeholder checksum is a hard failure.

use serde::Deserialize;
use std::collections::BTreeSet;

const PLACEHOLDER: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Deserialize, PartialEq)]
pub struct Manifest {
    pub project: String,
    pub version: String,
    pub git_commit: String,
    pub git_repository: String,
    pub platform: String,
    pub package_architecture: String,
    pub executable_architecture: String,
    pub deployment_profile: String,
    pub experimental: bool,
    pub artifact: Artifact,
    pub source_provenance: Provenance,
}

#[derive(Debug, Deserialize, PartialEq)]
pub struct Artifact {
    pub basename: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Deserialize, PartialEq)]
pub struct Provenance {
    pub entries: Vec<ProvenanceEntry>,
}

#[derive(Debug, Deserialize, PartialEq)]
pub struct ProvenanceEntry {
    pub repository: String,
    pub commit: String,
    pub role: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ManifestError {
    WrongProject,
    NotExperimental,
    EmptyVersion,
    BadCommit,
    PlaceholderChecksum,
    BadChecksum,
    EmptyBasename,
    ZeroSize,
    EmptyArchitectures,
    SameFieldMisuse,
    MissingIomfbPin,
    BadRepo,
}

fn hex40(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn hex64(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// `package_architecture` is the package index label (`iphoneos-arm64`, `macos-arm64`).
/// `executable_architecture` is the Mach-O CPU (`arm64`, `arm64e`, `x86_64`).
pub fn validate(raw: &str) -> Result<Manifest, ManifestError> {
    let m: Manifest = serde_json::from_str(raw).map_err(|_| ManifestError::BadRepo)?;
    if m.project != "framebuffer-replace" {
        return Err(ManifestError::WrongProject);
    }
    if m.git_repository != "https://github.com/Wawona/framebuffer-replace" {
        return Err(ManifestError::BadRepo);
    }
    if !m.experimental {
        return Err(ManifestError::NotExperimental);
    }
    if m.version.is_empty() {
        return Err(ManifestError::EmptyVersion);
    }
    if !hex40(&m.git_commit) {
        return Err(ManifestError::BadCommit);
    }
    if m.artifact.sha256 == PLACEHOLDER || m.artifact.sha256.chars().all(|c| c == '0') {
        return Err(ManifestError::PlaceholderChecksum);
    }
    if !hex64(&m.artifact.sha256) {
        return Err(ManifestError::BadChecksum);
    }
    if m.artifact.basename.is_empty() {
        return Err(ManifestError::EmptyBasename);
    }
    if m.artifact.size_bytes == 0 {
        return Err(ManifestError::ZeroSize);
    }
    if m.package_architecture.is_empty() || m.executable_architecture.is_empty() {
        return Err(ManifestError::EmptyArchitectures);
    }
    if m.package_architecture == m.executable_architecture
        && m.package_architecture.starts_with("iphoneos-")
    {
        return Err(ManifestError::SameFieldMisuse);
    }
    let pins: BTreeSet<_> = m
        .source_provenance
        .entries
        .iter()
        .map(|e| e.repository.as_str())
        .collect();
    if m.platform == "iOS" && !pins.iter().any(|r| r.contains("iomfb-rs")) {
        return Err(ManifestError::MissingIomfbPin);
    }
    for e in &m.source_provenance.entries {
        if !hex40(&e.commit) {
            return Err(ManifestError::BadCommit);
        }
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> String {
        r#"{
          "project": "framebuffer-replace",
          "version": "0.1.0",
          "git_commit": "cb434e42835fef80413b12a3ab7f6d91a13756ec",
          "git_repository": "https://github.com/Wawona/framebuffer-replace",
          "platform": "macOS",
          "package_architecture": "macos-arm64",
          "executable_architecture": "arm64",
          "deployment_profile": "macos-experimental-tarball",
          "experimental": true,
          "artifact": {
            "basename": "FramebufferReplace-0.1.0-macOS-arm64.tar.gz",
            "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "size_bytes": 12
          },
          "source_provenance": {"entries": []}
        }"#
        .to_string()
    }

    #[test]
    fn accepts_distinct_architectures() {
        assert!(validate(&base()).is_ok());
    }

    #[test]
    fn rejects_placeholder_checksum() {
        let raw = base().replace(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            PLACEHOLDER,
        );
        assert_eq!(validate(&raw), Err(ManifestError::PlaceholderChecksum));
    }

    #[test]
    fn rejects_collapsed_deb_architectures() {
        let raw = base()
            .replace("macos-arm64", "iphoneos-arm64")
            .replace("\"arm64\"", "\"iphoneos-arm64\"");
        assert_eq!(validate(&raw), Err(ManifestError::SameFieldMisuse));
    }
}
