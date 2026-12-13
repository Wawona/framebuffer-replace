//! Release manifest checks. JSON shape is not enough. When a path is given,
//! size and SHA-256 are read from that file.

use serde::Deserialize;
use std::fs;
use std::path::Path;
use std::process::Command;

const PLACEHOLDER: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Deserialize, PartialEq)]
pub struct Manifest {
    pub project: String,
    pub version: String,
    pub git_commit: String,
    pub git_repository: String,
    pub platform: String,
    pub package_format: String,
    pub package_architecture: String,
    pub executable_architecture: String,
    pub deployment_profile: String,
    pub os_builds: Vec<String>,
    pub experimental: bool,
    #[serde(default)]
    pub example: bool,
    pub capabilities: Vec<String>,
    pub artifact: Artifact,
    pub source_provenance: Provenance,
    pub approval: Approval,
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

#[derive(Debug, Deserialize, PartialEq)]
pub struct Approval {
    pub git_commit: String,
    pub sha256: String,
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
    MissingIomfbPin,
    BadRepo,
    ExampleManifest,
    SyntheticNotDistributable,
    UnsupportedProfile,
    UnsupportedArchitecture,
    UnsupportedCapability,
    EmptyOsBuilds,
    ApprovalMismatch,
    MissingArtifact,
    SizeMismatch,
    ChecksumMismatch,
    Parse,
}

fn hex40(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn hex64(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn profile_ok(m: &Manifest) -> Result<(), ManifestError> {
    let exec = m.executable_architecture.as_str();
    let pkg = m.package_architecture.as_str();
    let ok = match m.deployment_profile.as_str() {
        "macos-experimental-tarball" => {
            m.platform == "macOS"
                && m.package_format == "tar.gz"
                && pkg == "macos-arm64"
                && (exec == "arm64" || exec == "x86_64")
        }
        "ios-trollstore-tipa" => {
            m.platform == "iOS"
                && m.package_format == "tipa"
                && pkg == "iphoneos-arm64"
                && exec == "arm64"
        }
        "ios-rootless-deb" => {
            m.platform == "iOS"
                && m.package_format == "deb"
                && pkg == "iphoneos-arm64"
                && exec == "arm64"
        }
        "ios-rootful-deb" => {
            m.platform == "iOS"
                && m.package_format == "deb"
                && pkg == "iphoneos-arm"
                && exec == "arm64"
        }
        _ => false,
    };
    if ok {
        Ok(())
    } else if m.deployment_profile == "macos-experimental-tarball"
        || m.deployment_profile.starts_with("ios-")
    {
        Err(ManifestError::UnsupportedArchitecture)
    } else {
        Err(ManifestError::UnsupportedProfile)
    }
}

pub fn validate(raw: &str) -> Result<Manifest, ManifestError> {
    let m: Manifest = serde_json::from_str(raw).map_err(|_| ManifestError::Parse)?;
    if m.example || m.artifact.basename.to_ascii_lowercase().contains("example") {
        return Err(ManifestError::ExampleManifest);
    }
    if m.artifact.basename.to_ascii_lowercase().contains("synthetic") {
        return Err(ManifestError::SyntheticNotDistributable);
    }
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
    if m.os_builds.is_empty() || m.os_builds.iter().any(|s| s.is_empty()) {
        return Err(ManifestError::EmptyOsBuilds);
    }
    profile_ok(&m)?;
    if m.capabilities.iter().any(|c| {
        let c = c.to_ascii_lowercase();
        c.contains("physical") || c.contains("jailbreak-bypass")
    }) {
        return Err(ManifestError::UnsupportedCapability);
    }
    if m.approval.git_commit != m.git_commit || m.approval.sha256 != m.artifact.sha256 {
        return Err(ManifestError::ApprovalMismatch);
    }
    if m.platform == "iOS" {
        let pinned = m.source_provenance.entries.iter().any(|e| {
            e.repository.contains("iomfb-rs") && hex40(&e.commit) && e.role == "ios-framebuffer"
        });
        if !pinned {
            return Err(ManifestError::MissingIomfbPin);
        }
    }
    for e in &m.source_provenance.entries {
        if !hex40(&e.commit) {
            return Err(ManifestError::BadCommit);
        }
    }
    Ok(m)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Reads the file at `artifact`. Rejects a missing file, a size that does not
/// match, and a digest that does not match. Does not approve distribution.
pub fn validate_artifact(raw: &str, artifact: &Path) -> Result<Manifest, ManifestError> {
    let m = validate(raw)?;
    let meta = fs::metadata(artifact).map_err(|_| ManifestError::MissingArtifact)?;
    if meta.len() != m.artifact.size_bytes {
        return Err(ManifestError::SizeMismatch);
    }
    let bytes = fs::read(artifact).map_err(|_| ManifestError::MissingArtifact)?;
    if sha256_hex(&bytes) != m.artifact.sha256 {
        return Err(ManifestError::ChecksumMismatch);
    }
    Ok(m)
}

pub fn file_kind(path: &Path) -> Option<String> {
    let out = Command::new("file").arg(path).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn base() -> String {
        r#"{
          "project": "framebuffer-replace",
          "version": "0.1.0",
          "git_commit": "cb434e42835fef80413b12a3ab7f6d91a13756ec",
          "git_repository": "https://github.com/Wawona/framebuffer-replace",
          "platform": "macOS",
          "package_format": "tar.gz",
          "package_architecture": "macos-arm64",
          "executable_architecture": "arm64",
          "deployment_profile": "macos-experimental-tarball",
          "os_builds": ["25F80"],
          "experimental": true,
          "example": false,
          "capabilities": ["offscreen-iosurface"],
          "artifact": {
            "basename": "FramebufferReplace-0.1.0-macOS-arm64.tar.gz",
            "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "size_bytes": 12
          },
          "source_provenance": {"entries": []},
          "approval": {
            "git_commit": "cb434e42835fef80413b12a3ab7f6d91a13756ec",
            "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
          }
        }"#
        .to_string()
    }

    #[test]
    fn accepts_macos_profile() {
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
    fn rejects_exec_arch_on_ios_profile() {
        let raw = base()
            .replace("macOS", "iOS")
            .replace("tar.gz", "tipa")
            .replace("macos-arm64", "iphoneos-arm64")
            .replace("macos-experimental-tarball", "ios-trollstore-tipa")
            .replace("\"arm64\"", "\"x86_64\"")
            .replace(
                "\"source_provenance\": {\"entries\": []}",
                r#""source_provenance": {"entries": [{"repository": "https://github.com/Wawona/iomfb-rs", "commit": "7d952c5bfd2ee791a5abc6a9be40f8d6951fa339", "role": "ios-framebuffer"}]}"#,
            );
        assert_eq!(validate(&raw), Err(ManifestError::UnsupportedArchitecture));
    }

    #[test]
    fn rejects_example_and_physical_and_approval() {
        let example = base().replace("\"example\": false", "\"example\": true");
        assert_eq!(validate(&example), Err(ManifestError::ExampleManifest));
        let phys = base().replace("offscreen-iosurface", "physical-display");
        assert_eq!(validate(&phys), Err(ManifestError::UnsupportedCapability));
        let approval = base().replace(
            "\"sha256\": \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n          }",
            "\"sha256\": \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"\n          }",
        );
        assert_eq!(validate(&approval), Err(ManifestError::ApprovalMismatch));
    }

    #[test]
    fn synthetic_fixture_is_not_a_package() {
        let dir = std::env::temp_dir().join("fb-manifest-synthetic");
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("SYNTHETIC-NOT-A-PACKAGE.bin");
        let bytes = b"not a framebuffer-replace package";
        let mut f = fs::File::create(&path).unwrap();
        f.write_all(bytes).unwrap();
        let digest = sha256_hex(bytes);
        let raw = base()
            .replace(
                "FramebufferReplace-0.1.0-macOS-arm64.tar.gz",
                "SYNTHETIC-NOT-A-PACKAGE.bin",
            )
            .replace(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                &digest,
            )
            .replace("\"size_bytes\": 12", &format!("\"size_bytes\": {}", bytes.len()));
        assert_eq!(
            validate(&raw),
            Err(ManifestError::SyntheticNotDistributable)
        );
        assert!(file_kind(&path).unwrap().contains("SYNTHETIC"));
        let missing = dir.join("no-such-artifact.bin");
        let named = raw.replace("SYNTHETIC-NOT-A-PACKAGE.bin", "FramebufferReplace-real.tar.gz");
        assert_eq!(
            validate_artifact(&named, &missing),
            Err(ManifestError::MissingArtifact)
        );
        let wrong = named.replace(
            &format!("\"size_bytes\": {}", bytes.len()),
            "\"size_bytes\": 99",
        );
        // wrong size is still a valid manifest shape, then the file disagrees
        let real = dir.join("FramebufferReplace-real.tar.gz");
        fs::copy(&path, &real).unwrap();
        assert_eq!(
            validate_artifact(&wrong, &real),
            Err(ManifestError::SizeMismatch)
        );
        let bad_hash = named.replace(&digest, &"ab".repeat(32));
        assert_eq!(
            validate_artifact(&bad_hash, &real),
            Err(ManifestError::ChecksumMismatch)
        );
        assert!(validate_artifact(&named, &real).is_ok());
    }
}
