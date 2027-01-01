//! Gets files from releases on GitHub.

use std::ffi::c_void;
use std::ptr;

use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::core::{Error, HSTRING, PCWSTR, w};

/// More than any release has, in bytes.
const MOST: usize = 256 << 20;

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, Error> {
        if handle.is_null() { Err(Error::from_thread()) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle of this program, closed once.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// What GitHub answers. The request is closed before what it belongs to.
struct Answer {
    request: Handle,
    _server: Handle,
    _session: Handle,
}

impl Answer {
    /// `follow`: go on to where the answer leads.
    fn new(path: &str, follow: bool) -> Result<Self, Error> {
        // SAFETY: handles that live until the end, and texts that end with a zero.
        unsafe {
            let session = Handle::new(WinHttpOpen(w!("cnf-mods"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
            WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000)?;
            let server = Handle::new(WinHttpConnect(session.0, w!("github.com"), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
            let path = HSTRING::from(path);
            let request = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), &path, PCWSTR::null(), PCWSTR::null(), ptr::null(), WINHTTP_FLAG_SECURE))?;
            if !follow {
                WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()))?;
            }
            WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
            WinHttpReceiveResponse(request.0, ptr::null_mut())?;
            Ok(Self { request, _server: server, _session: session })
        }
    }

    fn number(&self, what: u32) -> u32 {
        let (mut number, mut size) = (0u32, 4);
        let to = Some((&raw mut number).cast());
        // SAFETY: a buffer of the size given.
        let found = unsafe { WinHttpQueryHeaders(self.request.0, what | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), to, &mut size, ptr::null_mut()) };
        found.map_or(0, |()| number)
    }

    fn text(&self, what: u32) -> Option<String> {
        let mut text = vec![0u16; 2048];
        let mut size = 2 * text.len() as u32;
        // SAFETY: a buffer of the size given.
        unsafe { WinHttpQueryHeaders(self.request.0, what, PCWSTR::null(), Some(text.as_mut_ptr().cast()), &mut size, ptr::null_mut()) }.ok()?;
        Some(String::from_utf16_lossy(&text[..size as usize / 2]))
    }
}

/// The file at `path`. `what` is its name in messages, `tell` is given how much is there, in percent.
pub fn get(path: &str, what: &str, tell: &mut dyn FnMut(u32)) -> Result<Vec<u8>, String> {
    let failed = |error: Error| format!("{what} could not be downloaded from GitHub (error {}). Check the internet connection.", error.code().0 & 0xFFFF);
    let answer = Answer::new(path, true).map_err(failed)?;
    let status = answer.number(WINHTTP_QUERY_STATUS_CODE);
    if status != 200 {
        return Err(format!("GitHub did not give out {what} (answer {status}). Try again later."));
    }
    let size = answer.number(WINHTTP_QUERY_CONTENT_LENGTH) as usize;
    let (mut file, mut part) = (Vec::with_capacity(size.min(MOST)), vec![0u8; 1 << 16]);
    loop {
        let mut length = 0;
        // SAFETY: a buffer of the size given.
        unsafe { WinHttpReadData(answer.request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut length) }.map_err(failed)?;
        if length == 0 {
            return Ok(file);
        }
        file.extend_from_slice(&part[..length as usize]);
        if file.len() > MOST {
            return Err(format!("{what}'s download is larger than it can be."));
        }
        tell((file.len() * 100).checked_div(size).unwrap_or_default().min(100) as u32);
    }
}

/// The address `path` leads to.
pub fn target(path: &str) -> Result<String, String> {
    let failed = |error: Error| format!("GitHub could not be reached (error {}). Check the internet connection.", error.code().0 & 0xFFFF);
    let answer = Answer::new(path, false).map_err(failed)?;
    let status = answer.number(WINHTTP_QUERY_STATUS_CODE);
    answer.text(WINHTTP_QUERY_LOCATION).ok_or_else(|| format!("GitHub did not say what the newest version is (answer {status}). Try again later."))
}

/// The files in a list of SHA-256 hashes, each with its hash.
pub fn hashes(sums: &str) -> impl Iterator<Item = (&str, String)> {
    sums.lines().filter_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        (hash.len() == 64).then(|| (name.trim().trim_start_matches('*'), hash.to_lowercase()))
    })
}

pub fn sha256(file: &[u8]) -> String {
    let mut hash = [0; 32];
    // SAFETY: a handle that is always there, and a buffer of the size this hash has.
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, file, &mut hash) };
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_the_one_others_give() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn the_files_of_a_list_are_found_with_their_hashes() {
        let (one, other) = ("AB".repeat(32), "cd".repeat(32));
        let sums = format!("{one} *avrt.dll\n{other}  cnf-mods.exe\r\n\n12 *short.dll\nnothing\n");
        assert_eq!(hashes(&sums).collect::<Vec<_>>(), [("avrt.dll", one.to_lowercase()), ("cnf-mods.exe", other)]);
    }
}
