//! The pipe of the Discord app, and a safe place for what it lets us in with.
use crate::util::thread;
use smooth_core::discord as say;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

struct Owned(isize);
impl Owned {
    fn event() -> Result<Owned> {
        unsafe { CreateEventW(None, true, false, None) }.map(|h| Owned(h.0 as isize))
    }
    fn get(&self) -> HANDLE {
        HANDLE(self.0 as _)
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.get());
        }
    }
}

/// Ends a conversation from another thread, even while it waits.
#[derive(Clone)]
pub struct Stop(Arc<Owned>);
impl Stop {
    pub fn new() -> Result<Stop> {
        Ok(Stop(Arc::new(Owned::event()?)))
    }
    pub fn set(&self) {
        unsafe {
            let _ = SetEvent(self.0.get());
        }
    }
    /// Waits, and says whether it is over.
    pub fn wait(&self, time: Duration) -> bool {
        unsafe { WaitForSingleObject(self.0.get(), time.as_millis() as u32) != WAIT_TIMEOUT }
    }
}

/// One direction of it. Each has an event of its own, so that one can talk while the other listens.
struct End {
    file: Arc<Owned>,
    done: Owned,
    stop: Stop,
}
impl End {
    /// Starts something and waits until it is done, or until we are told to stop.
    fn wait(&self, start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> Result<()>) -> Result<usize> {
        unsafe {
            let mut o = OVERLAPPED { hEvent: self.done.get(), ..Default::default() };
            ResetEvent(self.done.get())?;
            if let Err(e) = start(self.file.get(), &mut o) {
                if e.code() != ERROR_IO_PENDING.to_hresult() {
                    return Err(e);
                }
                if WaitForMultipleObjects(&[self.stop.0.get(), self.done.get()], false, INFINITE) != WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
                    let _ = CancelIoEx(self.file.get(), Some(&o));
                }
            }
            // Also after stopping: Windows writes to `o` and the buffer until this returns.
            let mut n = 0;
            GetOverlappedResult(self.file.get(), &o, &mut n, true)?;
            Ok(n as usize)
        }
    }
}
/// Says something from any thread, while another one listens.
#[derive(Clone)]
pub struct Mouth(Arc<Mutex<End>>);
impl Mouth {
    pub fn send(&self, kind: u32, text: &str) -> Result<()> {
        let b = say::frame(kind, text);
        // One message after the other, never mixed.
        let end = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut at = 0;
        while at < b.len() {
            match end.wait(|h, o| unsafe { WriteFile(h, Some(&b[at..]), None, Some(o)) })? {
                0 => return Err(ERROR_BROKEN_PIPE.into()),
                n => at += n,
            }
        }
        Ok(())
    }
}
pub struct Pipe {
    ear: End,
    pub mouth: Mouth,
}
impl Pipe {
    fn new(file: HANDLE, stop: &Stop) -> Option<Pipe> {
        let file = Arc::new(Owned(file.0 as isize));
        let end = || Some(End { file: file.clone(), done: Owned::event().ok()?, stop: stop.clone() });
        Some(Pipe { ear: end()?, mouth: Mouth(Arc::new(Mutex::new(end()?))) })
    }
    /// Nothing if Discord is not running.
    pub fn open(stop: &Stop) -> Option<Pipe> {
        let file = (0..10).find_map(|n| {
            let name = HSTRING::from(format!(r"\\.\pipe\discord-ipc-{n}"));
            // Whoever is on the other end may know who we are, but not act as us.
            let flags = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
            unsafe { CreateFileW(&name, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, flags, None) }.ok()
        })?;
        Pipe::new(file, stop)
    }
    fn fill(&self, b: &mut [u8]) -> Result<()> {
        let mut at = 0;
        while at < b.len() {
            match self.ear.wait(|h, o| unsafe { ReadFile(h, Some(&mut b[at..]), None, Some(o)) })? {
                0 => return Err(ERROR_BROKEN_PIPE.into()),
                n => at += n,
            }
        }
        Ok(())
    }
    pub fn send(&self, kind: u32, text: &str) -> Result<()> {
        self.mouth.send(kind, text)
    }
    /// The next message; its kind is `FRAME` or `CLOSE`.
    pub fn next(&self) -> Result<(u32, String)> {
        loop {
            let mut b = [0; 8];
            self.fill(&mut b)?;
            let (kind, n) = say::head(b).ok_or(ERROR_INVALID_DATA)?;
            let mut text = vec![0; n as usize];
            self.fill(&mut text)?;
            let text = String::from_utf8_lossy(&text).into_owned();
            match kind {
                say::PING => self.send(say::PONG, &text)?,
                say::FRAME | say::CLOSE => return Ok((kind, text)),
                _ => {}
            }
        }
    }
}

/// So that only this user on this computer can read it.
pub fn seal(b: &[u8]) -> Option<Vec<u8>> {
    crypt(b, true)
}
pub fn unseal(b: &[u8]) -> Option<Vec<u8>> {
    crypt(b, false)
}
fn crypt(b: &[u8], seal: bool) -> Option<Vec<u8>> {
    unsafe {
        let from = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as _ };
        let mut to = CRYPT_INTEGER_BLOB::default();
        if seal {
            CryptProtectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        } else {
            CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(to.pbData as _)));
        Some(out)
    }
}

/// A secret for one time, and what may be known of it.
pub fn challenge() -> Option<(String, String)> {
    let (mut b, mut sum) = ([0u8; 32], [0u8; 32]);
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().ok()?;
    let secret = say::base64url(&b);
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, secret.as_bytes(), &mut sum) }.ok().ok()?;
    Some((secret, say::base64url(&sum)))
}

/// Tell Discord that we do not need it any more.
pub fn revoke(keys: say::Keys) {
    thread("discord-bye", move || drop(crate::web::post(say::Keys::REVOKE, &keys.give_up())));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_sealed_can_be_read_again() {
        let s = seal(b"secret").unwrap();
        assert!(!s.windows(6).any(|w| w == b"secret"));
        assert_eq!(unseal(&s).unwrap(), b"secret");
        assert_eq!(unseal(b"nonsense"), None);
    }
    #[test]
    fn a_challenge_belongs_to_its_secret() {
        let (a, b) = (challenge().unwrap(), challenge().unwrap());
        assert!(a.0.len() == 43 && a.1.len() == 43 && a != b);
    }
    /// The other end of a pipe that behaves like Discord's.
    #[test]
    fn messages_go_both_ways_and_waiting_can_be_stopped() {
        use windows::Win32::System::Pipes::*;
        let name = HSTRING::from(format!(r"\\.\pipe\clearpane-test-{}", std::process::id()));
        let server = unsafe { CreateNamedPipeW(&name, PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, 1, 4096, 4096, 0, None) };
        assert!(!server.is_invalid());
        let stop = Stop::new().unwrap();
        let file = unsafe { CreateFileW(&name, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None) }.unwrap();
        let pipe = Pipe::new(file, &stop).unwrap();
        let mouth = pipe.mouth.clone();
        let long = "x".repeat(3000);
        let all = [say::frame(say::PING, "p"), say::frame(say::FRAME, &long)].concat();
        unsafe { WriteFile(server, Some(&all), None, None) }.unwrap();
        assert_eq!(pipe.next().unwrap(), (say::FRAME, long));
        let mut b = [0; 9];
        unsafe { ReadFile(server, Some(&mut b), None, None) }.unwrap();
        assert_eq!(b[..], say::frame(say::PONG, "p"));
        let waiting = std::thread::spawn(move || pipe.next().is_err());
        std::thread::sleep(Duration::from_millis(50));
        // While the other one listens.
        mouth.send(say::FRAME, "hi").unwrap();
        let mut b = [0; 10];
        unsafe { ReadFile(server, Some(&mut b), None, None) }.unwrap();
        assert_eq!(b[..], say::frame(say::FRAME, "hi"));
        stop.set();
        assert!(waiting.join().unwrap());
        unsafe { CloseHandle(server) }.unwrap();
    }
}
