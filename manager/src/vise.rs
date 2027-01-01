//! Gets VISE from its latest release on GitHub.

use std::ffi::c_void;
use std::path::PathBuf;
use std::{fs, ptr};

use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::core::{Error, HSTRING, PCWSTR, w};

const RELEASE: &str = "/letilav0/VISE/releases/latest/download/";
/// The names of the release's files with their hashes.
const SUMS: &str = "SHA256SUMS.txt";
const BUNDLE: [&str; 2] = ["VISE-Runner-Bundle-", "-windows-x64.zip"];
/// More than any release has, in bytes.
const MOST: usize = 256 << 20;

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
    let sums = get(SUMS, &mut |_| {})?;
    let (name, version, hash) = bundle_in(&String::from_utf8_lossy(&sums)).ok_or("VISE's latest release has no bundle for Windows.")?;
    let file = get(&name, &mut tell)?;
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
    sums.lines().find_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        let name = name.trim().trim_start_matches('*');
        let version = name.strip_prefix(BUNDLE[0])?.strip_suffix(BUNDLE[1])?;
        let good = hash.len() == 64 && !version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.');
        good.then(|| (name.to_owned(), version.to_owned(), hash.to_lowercase()))
    })
}

pub fn sha256(file: &[u8]) -> String {
    let mut hash = [0; 32];
    // SAFETY: a handle that is always there, and a buffer of the size this hash has.
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, file, &mut hash) };
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, String> {
        if handle.is_null() { Err(unreachable(&Error::from_thread())) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle of this program, closed once.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn unreachable(error: &Error) -> String {
    format!("VISE could not be downloaded from GitHub (error {}). Check the internet connection.", error.code().0 & 0xFFFF)
}

fn get(name: &str, tell: &mut dyn FnMut(u32)) -> Result<Vec<u8>, String> {
    let failed = |error: Error| unreachable(&error);
    // SAFETY: handles that live until the end, texts that end with a zero, and buffers of the sizes given.
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("cnf-mods"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000).map_err(failed)?;
        let server = Handle::new(WinHttpConnect(session.0, w!("github.com"), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let path = HSTRING::from(format!("{RELEASE}{name}"));
        let request = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), &path, PCWSTR::null(), PCWSTR::null(), ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(failed)?;
        WinHttpReceiveResponse(request.0, ptr::null_mut()).map_err(failed)?;
        let number = |what: u32| {
            let (mut number, mut size) = (0u32, 4);
            let to = Some((&raw mut number).cast());
            WinHttpQueryHeaders(request.0, what | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), to, &mut size, ptr::null_mut()).ok().map(|()| number)
        };
        let status = number(WINHTTP_QUERY_STATUS_CODE).unwrap_or_default();
        if status != 200 {
            return Err(format!("GitHub did not give out VISE (answer {status}). Try again later."));
        }
        let size = number(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or_default() as usize;
        let (mut file, mut part) = (Vec::with_capacity(size.min(MOST)), vec![0u8; 1 << 16]);
        loop {
            let mut length = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut length).map_err(failed)?;
            if length == 0 {
                return Ok(file);
            }
            file.extend_from_slice(&part[..length as usize]);
            if file.len() > MOST {
                return Err("VISE's download is larger than it can be.".into());
            }
            tell((file.len() * 100).checked_div(size).unwrap_or_default().min(100) as u32);
        }
    }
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

    #[test]
    fn the_hash_is_the_one_others_give() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
