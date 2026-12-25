//! Gives pictures to the media source, which runs in a service of Windows, over a named pipe.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::Arc;
use std::time::Duration;

use deckstudio_webcam_source::link::{
    Key, NOTHING, PICTURE, PIPE_ACCESS, Request, UNCHANGED, picture_len,
};
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

use crate::screen::{Next, Screen};

/// All programs share one source, so more than one or two at a time are rare.
const MAX_CLIENTS: u32 = 8;
const BUFFER: u32 = 64 * 1024;
/// A client is answered at least this often, so that both sides notice when the other is gone.
const ANSWER: Duration = Duration::from_millis(500);

pub struct Server {
    key: Key,
    access: Access,
    first: File,
}

impl Server {
    /// Fails when the name is taken.
    pub fn new(key: Key) -> io::Result<Self> {
        let access = Access::new()?;
        let first = instance(&key, &access, true)?;
        Ok(Self { key, access, first })
    }

    /// Serves until the process ends. `looks` is told when somebody starts to look at the camera,
    /// and when they stop.
    pub fn run(self, screen: &Arc<Screen>, looks: impl Fn(bool) + Clone + Send + 'static) {
        let mut next = self.first;
        loop {
            if connect(&next).is_ok() {
                let (pipe, key) = (next, self.key.clone());
                let (screen, looks) = (screen.clone(), looks.clone());
                std::thread::spawn(move || {
                    let mut pipe = pipe;
                    let mut secret = [0; 32];
                    if pipe.read_exact(&mut secret).is_ok() && secret == key.secret() {
                        looks(true);
                        // Ends with an error: the client is gone.
                        let _ = give_pictures(&mut pipe, &screen);
                        looks(false);
                    }
                });
            } else {
                drop(next);
            }
            next = loop {
                match instance(&self.key, &self.access, false) {
                    Ok(pipe) => break pipe,
                    // As many as are allowed: one of them will end.
                    Err(_) => std::thread::sleep(ANSWER),
                }
            };
        }
    }
}

fn give_pictures(pipe: &mut File, screen: &Screen) -> io::Result<()> {
    let mut seen = None;
    let mut answer = Vec::new();
    loop {
        let mut request = [0; Request::LEN];
        pipe.read_exact(&mut request)?;
        let size = Request::from_bytes(request).ok_or(io::ErrorKind::InvalidData)?;
        match screen.next(&mut seen, ANSWER) {
            Next::Unchanged => pipe.write_all(&[UNCHANGED])?,
            Next::Nothing => pipe.write_all(&[NOTHING])?,
            Next::Picture { picture, mirror } => {
                answer.resize(1 + picture_len(size.width, size.height), 0);
                answer[0] = PICTURE;
                let (width, height) = (size.width as usize, size.height as usize);
                picture.draw(mirror, width, height, &mut answer[1..]);
                // Its memory can be used again as soon as the next one is shown.
                drop(picture);
                pipe.write_all(&answer)?;
            }
        }
    }
}

/// Who may use the pipe: this user, and Local Service, which the Frame Server runs as.
struct Access(PSECURITY_DESCRIPTOR);

impl Access {
    fn new() -> io::Result<Self> {
        let rules = format!("D:P(A;;GA;;;{})(A;;{PIPE_ACCESS:#x};;;LS)", user()?);
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the out pointer is valid; what it receives is freed once, in `drop`.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(rules),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )?;
        }
        Ok(Self(descriptor))
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion in `new`, freed only here.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

// SAFETY: a block of memory that nothing changes after `new`.
unsafe impl Send for Access {}

/// The security identifier of the user this process runs as.
fn user() -> io::Result<String> {
    // SAFETY: `buffer` is aligned for the structure Windows writes and as long as it is told; the
    // identifier in it is used before `buffer` ends; the string is freed once.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let mut buffer = [0_u64; 32];
        let mut len = 0;
        let read = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        read?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let sid = text.to_string();
        LocalFree(Some(HLOCAL(text.as_ptr().cast())));
        sid.map_err(io::Error::other)
    }
}

fn instance(key: &Key, access: &Access, first: bool) -> io::Result<File> {
    let mut mode = PIPE_ACCESS_DUPLEX;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: access.0.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: the arguments are valid for the call; the new handle gets one owner.
    unsafe {
        let pipe = CreateNamedPipeW(
            &HSTRING::from(key.pipe_name()),
            mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            MAX_CLIENTS,
            BUFFER,
            BUFFER,
            0,
            Some(&security),
        );
        if pipe.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_handle(pipe.0))
    }
}

fn connect(pipe: &File) -> io::Result<()> {
    // SAFETY: the handle is valid as long as `pipe` is.
    match unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) } {
        Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(()),
        result => Ok(result?),
    }
}
