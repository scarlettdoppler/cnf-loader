//! Gets VISE from its latest release on GitHub.

use std::fs;
use std::path::PathBuf;

use crate::github::{get, hashes, sha256};

const RELEASE: &str = "/letilav0/VISE/releases/latest/download/";
/// The names of the release's files with their hashes.
const SUMS: &str = "SHA256SUMS.txt";
const BUNDLE: [&str; 2] = ["VISE-Runner-Bundle-", "-windows-x64.zip"];

/// The archive, deleted when it is no longer needed.
pub struct Download {
    pub path: PathBuf,
    pub version: String,
}

impl Drop for Download {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// `tell` is given how much is there, in percent.
pub fn download(mut tell: impl FnMut(u32)) -> Result<Download, String> {
    let sums = get(&format!("{RELEASE}{SUMS}"), "VISE", &mut |_| {})?;
    let (name, version, hash) = bundle_in(&String::from_utf8_lossy(&sums)).ok_or("VISE's latest release has no bundle for Windows.")?;
    let file = get(&format!("{RELEASE}{name}"), "VISE", &mut tell)?;
    if sha256(&file) != hash {
        return Err("The download of VISE was damaged on the way. Try again.".into());
    }
    let path = std::env::temp_dir().join(format!("cnf-mods-{}-{name}", std::process::id()));
    let download = Download { path, version };
    fs::write(&download.path, file).map_err(|error| error.to_string())?;
    Ok(download)
}

/// The bundle's name, version and hash.
fn bundle_in(sums: &str) -> Option<(String, String, String)> {
    hashes(sums).find_map(|(name, hash)| {
        let version = name.strip_prefix(BUNDLE[0])?.strip_suffix(BUNDLE[1])?;
        let good = !version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.');
        good.then(|| (name.to_owned(), version.to_owned(), hash))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundle_is_found_among_the_files_of_a_release() {
        let hash = "AB".repeat(32);
        let sums = format!("{hash}  VISE-Manager-1.2.6-windows-x64.zip\n{hash} *VISE-Runner-Bundle-1.2.6-windows-x64.zip\n");
        let found = ("VISE-Runner-Bundle-1.2.6-windows-x64.zip".to_owned(), "1.2.6".to_owned(), hash.to_lowercase());
        assert_eq!(bundle_in(&sums), Some(found));
        assert_eq!(bundle_in(&format!("{hash}  VISE-Runner-Bundle-../1-windows-x64.zip")), None);
        assert_eq!(bundle_in("12  VISE-Runner-Bundle-1.2.6-windows-x64.zip"), None);
    }
}
