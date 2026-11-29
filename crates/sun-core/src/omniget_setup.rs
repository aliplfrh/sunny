//! Verified, user-requested OmniGet CLI setup. No subprocess execution.

use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Cursor, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

/// Pinned Windows x64 archive and digest published on getomniget.com/download.
/// Updating this pair requires reviewing the upstream CLI contract again.
pub const PACKAGE_URL: &str =
    "https://getomniget.com/dl/v1.0.2/omniget-cli-1.0.2-x86_64-pc-windows-msvc.zip";
pub const PACKAGE_SHA256: &str = "e6757ba744692d2fd9ac17e3fb7680fe89a5df5c665cbfd5d2799f49c7f278ab";
pub const MAX_PACKAGE_BYTES: usize = 64 * 1024 * 1024;
const MAX_CLI_BYTES: u64 = 256 * 1024 * 1024;
static NEXT_STAGING_FILE: AtomicU64 = AtomicU64::new(0);

pub fn allowed_package_url(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.port().unwrap_or(443) == 443
        && url.username().is_empty()
        && url.password().is_none()
        && url
            .host_str()
            .map(|host| {
                matches!(
                    host,
                    "getomniget.com"
                        | "github.com"
                        | "release-assets.githubusercontent.com"
                        | "objects.githubusercontent.com"
                ) || host.ends_with(".getomniget.com")
            })
            .unwrap_or(false)
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn install_cli_package(bytes: &[u8], target: &Path) -> Result<(), String> {
    install_verified(bytes, target, PACKAGE_SHA256)
}

fn install_verified(bytes: &[u8], target: &Path, expected: &str) -> Result<(), String> {
    if bytes.len() > MAX_PACKAGE_BYTES || digest(bytes) != expected {
        return Err("OmniGet checksum mismatch or oversized package. Nothing was installed. Try again later or use the official download site.".into());
    }
    if target.file_name().and_then(|s| s.to_str()) != Some("omniget-cli.exe") {
        return Err("Invalid OmniGet installation target.".into());
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| "The OmniGet package is not a valid ZIP archive.")?;
    if zip.len() > 100 {
        return Err("Unexpected OmniGet package layout.".into());
    }
    let mut cli = None;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|_| "Could not read the OmniGet package.")?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        if name.file_name().and_then(|s| s.to_str()) != Some("omniget-cli.exe") {
            continue;
        }
        if cli.is_some()
            || entry.is_dir()
            || entry.size() > MAX_CLI_BYTES
            || entry
                .unix_mode()
                .map(|mode| mode & 0o170000 == 0o120000)
                .unwrap_or(false)
        {
            return Err("Unexpected or oversized OmniGet CLI entry.".into());
        }
        let mut data = Vec::new();
        entry
            .by_ref()
            .take(MAX_CLI_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|_| "Could not extract the OmniGet CLI.")?;
        if data.len() as u64 > MAX_CLI_BYTES || !data.starts_with(b"MZ") {
            return Err("The package does not contain a Windows executable.".into());
        }
        cli = Some(data);
    }
    let data = cli.ok_or("omniget-cli.exe is missing from the official package.")?;
    let parent = target
        .parent()
        .ok_or("OmniGet installation folder is unavailable.")?;
    fs::create_dir_all(parent).map_err(|_| "Could not create the Sunny tools folder.")?;
    let stage = parent.join(format!(
        "omniget-cli.{}.{}.tmp",
        std::process::id(),
        NEXT_STAGING_FILE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&stage)
        .map_err(|_| "Could not stage the OmniGet CLI.")?;
    let result = file.write_all(&data).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| crate::fsutil::replace(&stage, target));
    if result.is_err() {
        let _ = fs::remove_file(&stage);
        return Err("Could not install OmniGet. Cancel active downloads and try again; the previous CLI was kept.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    #[test]
    fn package_redirects_are_limited_to_trusted_https_hosts() {
        assert_eq!(
            PACKAGE_URL,
            "https://getomniget.com/dl/v1.0.2/omniget-cli-1.0.2-x86_64-pc-windows-msvc.zip"
        );
        assert_eq!(
            PACKAGE_SHA256,
            "e6757ba744692d2fd9ac17e3fb7680fe89a5df5c665cbfd5d2799f49c7f278ab"
        );
        assert!(allowed_package_url(&url::Url::parse(PACKAGE_URL).unwrap()));
        assert!(allowed_package_url(
            &url::Url::parse("https://release-assets.githubusercontent.com/file").unwrap()
        ));
        assert_eq!(PACKAGE_SHA256.len(), 64);
        assert!(PACKAGE_SHA256.chars().all(|c| c.is_ascii_hexdigit()));
        for value in [
            "http://getomniget.com/file",
            "https://getomniget.com.evil.test/file",
            "https://127.0.0.1/file",
            "https://getomniget.com:8443/file",
            "https://user:password@getomniget.com/file",
        ] {
            assert!(
                !allowed_package_url(&url::Url::parse(value).unwrap()),
                "{value}"
            );
        }
    }

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    /// Temp folder that removes itself, so a failed assertion leaves nothing behind.
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("sunny-setup-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn target(&self) -> std::path::PathBuf {
            self.0.join("omniget-cli.exe")
        }

        fn entries(&self) -> usize {
            std::fs::read_dir(&self.0).unwrap().count()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn bad_digest_writes_nothing_and_keeps_existing_cli() {
        let scratch = Scratch::new("digest");
        let path = scratch.target();
        std::fs::write(&path, b"previous").unwrap();
        let bytes = archive(&[("omniget-cli.exe", b"MZfake")]);
        assert!(install_verified(&bytes, &path, &"0".repeat(64)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"previous");
    }

    #[test]
    fn verified_archive_installs_only_cli_not_other_omniget_tools() {
        let scratch = Scratch::new("allowlist");
        let path = scratch.target();
        let bytes = archive(&[
            ("omniget-cli.exe", b"MZfake"),
            ("omniget-mcp.exe", b"never install"),
            ("../escape.exe", b"never install"),
        ]);
        install_verified(&bytes, &path, &digest(&bytes)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"MZfake");
        assert_eq!(scratch.entries(), 1);
    }

    #[test]
    fn missing_duplicate_traversal_and_invalid_executables_are_rejected() {
        for (name, entries) in [
            ("missing", vec![("README.txt", &b"text"[..])]),
            (
                "duplicate",
                vec![
                    ("a/omniget-cli.exe", &b"MZa"[..]),
                    ("b/omniget-cli.exe", &b"MZb"[..]),
                ],
            ),
            ("traversal", vec![("../omniget-cli.exe", &b"MZbad"[..])]),
            (
                "not-pe",
                vec![("omniget-cli.exe", &b"not an executable"[..])],
            ),
        ] {
            let scratch = Scratch::new(name);
            let path = scratch.target();
            let bytes = archive(&entries);
            assert!(
                install_verified(&bytes, &path, &digest(&bytes)).is_err(),
                "{name}"
            );
            assert_eq!(scratch.entries(), 0, "{name} left files behind");
        }
    }

    #[test]
    fn replacement_is_complete_and_failed_rename_cleans_only_its_own_staging_file() {
        let scratch = Scratch::new("replace");
        let path = scratch.target();
        let bytes = archive(&[("omniget-cli.exe", b"MZnew")]);
        std::fs::write(&path, b"MZold").unwrap();
        install_verified(&bytes, &path, &digest(&bytes)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"MZnew");

        // A directory at the target makes the final rename fail.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let unrelated = scratch.0.join("unrelated.tmp");
        std::fs::write(&unrelated, b"keep").unwrap();
        assert!(install_verified(&bytes, &path, &digest(&bytes)).is_err());
        assert!(path.is_dir());
        assert_eq!(scratch.entries(), 2);
        assert_eq!(std::fs::read(&unrelated).unwrap(), b"keep");
    }
}
