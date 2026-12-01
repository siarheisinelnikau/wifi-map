//! Win32 ownership and local launch forwarding, independent of the UI.
use sha2::{Digest, Sha256};
use std::{
    ffi::{OsString, c_void},
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_NO_DATA, ERROR_PIPE_BUSY,
        ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
        SECURITY_SQOS_PRESENT,
    },
    System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
        PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_WAIT,
        PeekNamedPipe,
    },
    UI::WindowsAndMessaging::AllowSetForegroundWindow,
};

// The maximum Windows command line is 32,767 UTF-16 code units.
const PACKET_LIMIT: usize = 65_536;
const RETRY_FOR: Duration = Duration::from_secs(8);
const CONNECTED_WAIT: Duration = Duration::from_secs(2);
const ACCEPTED: u8 = 1;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub open: Option<PathBuf>,
    pub update_failed: Option<PathBuf>,
}

impl Launch {
    fn encode(&self) -> io::Result<Vec<u8>> {
        let fields = [self.open.as_deref(), self.update_failed.as_deref()];
        let packet: Vec<u8> = fields
            .into_iter()
            .flat_map(|path| {
                path.into_iter()
                    .flat_map(|path| path.as_os_str().encode_wide())
                    .chain([0])
            })
            .flat_map(u16::to_le_bytes)
            .collect();
        if packet.len() > PACKET_LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Launch path is too long",
            ));
        }
        Ok(packet)
    }

    fn decode(packet: &[u8]) -> Option<Self> {
        if !packet.len().is_multiple_of(2) {
            return None;
        }
        let units: Vec<u16> = packet
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let mut fields = units.strip_suffix(&[0])?.split(|unit| *unit == 0);
        let path =
            |units: &[u16]| (!units.is_empty()).then(|| PathBuf::from(OsString::from_wide(units)));
        let launch = Self {
            open: path(fields.next()?),
            update_failed: path(fields.next()?),
        };
        fields.next().is_none().then_some(launch)
    }
}

pub struct Incoming {
    pub launch: Launch,
    pub accepted: mpsc::SyncSender<bool>,
}

// Retain the first pipe handle until the GUI event loop has finished.
pub struct Primary(OwnedHandle);

fn endpoint(prefs: &Path) -> PathBuf {
    let bytes: Vec<u8> = prefs
        .as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect();
    PathBuf::from(format!(
        r"\\.\pipe\WifiMap.OriginalLaunch.{:x}",
        Sha256::digest(bytes)
    ))
}

fn claim(name: &Path) -> io::Result<Primary> {
    let wide: Vec<u16> = name.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the string is NUL terminated. Null attributes use the default pipe
    // security descriptor and make the handle non-inheritable.
    let handle = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            16,
            PACKET_LIMIT as u32,
            0,
            ptr::null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateNamedPipeW returned a new, owned handle.
    Ok(Primary(unsafe { OwnedHandle::from_raw_handle(handle) }))
}

fn has_code(error: &io::Error, code: u32) -> bool {
    error.raw_os_error() == Some(code as i32)
}

fn disconnected(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::UnexpectedEof | io::ErrorKind::BrokenPipe
    ) || has_code(error, ERROR_NO_DATA)
        || has_code(error, ERROR_PIPE_NOT_CONNECTED)
}

fn wait_for_data(pipe: &File, deadline: Instant) -> io::Result<()> {
    loop {
        let mut available = 0;
        // SAFETY: the connected pipe is open, and available is a valid out parameter.
        if unsafe {
            PeekNamedPipe(
                pipe.as_raw_handle(),
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                &mut available,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if available > 0 {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        // Only connected launches use this deadline. The idle listener blocks
        // in ConnectNamedPipe and never wakes the renderer.
        thread::sleep(Duration::from_millis(10));
    }
}

fn forward(name: &Path, packet: &[u8], deadline: Instant) -> io::Result<Option<bool>> {
    let mut pipe = match OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
        .open(name)
    {
        Ok(pipe) => pipe,
        Err(error)
            if has_code(&error, ERROR_PIPE_BUSY) || has_code(&error, ERROR_FILE_NOT_FOUND) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let mut pid = 0;
    // SAFETY: pipe remains open, and pid is a valid out parameter.
    unsafe {
        if GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) != 0 {
            AllowSetForegroundWindow(pid);
        }
    }
    let written = match pipe.write(packet) {
        Ok(written) => written,
        Err(error) if disconnected(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    if written != packet.len() {
        return Err(io::Error::from(io::ErrorKind::WriteZero));
    }
    let mut response = [0];
    match wait_for_data(&pipe, deadline).and_then(|()| pipe.read_exact(&mut response)) {
        Ok(()) => Ok(Some(response[0] == ACCEPTED)),
        Err(error) if disconnected(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn acquire(prefs: &Path, launch: &Launch) -> io::Result<Option<Primary>> {
    let name = endpoint(prefs);
    let packet = launch.encode()?;
    let deadline = Instant::now() + RETRY_FOR;
    loop {
        match claim(&name) {
            Ok(primary) => return Ok(Some(primary)),
            Err(error)
                if has_code(&error, ERROR_ACCESS_DENIED) || has_code(&error, ERROR_PIPE_BUSY) => {}
            Err(error) => return Err(error),
        }
        if forward(&name, &packet, deadline)? == Some(true) {
            return Ok(None);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "WifiMap did not accept the launch request",
            ));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

impl Primary {
    pub fn listen(&self, dispatch: impl Fn(Incoming) -> bool + Send + 'static) -> io::Result<()> {
        let pipe = File::from(self.0.try_clone()?);
        thread::Builder::new()
            .name("wifimap-launch".into())
            .spawn(move || {
                let mut pipe = pipe;
                let handle: *mut c_void = pipe.as_raw_handle();
                let mut packet = vec![0; PACKET_LIMIT];
                loop {
                    // SAFETY: the owned handle is live and synchronous. A launcher may
                    // connect before the worker calls ConnectNamedPipe.
                    if unsafe { ConnectNamedPipe(handle, ptr::null_mut()) } == 0 {
                        let error = io::Error::last_os_error();
                        if has_code(&error, ERROR_NO_DATA) {
                            // The client closed before we started waiting.
                            // SAFETY: reset this owned instance for the next local launcher.
                            unsafe { DisconnectNamedPipe(handle) };
                            continue;
                        }
                        if !has_code(&error, ERROR_PIPE_CONNECTED) {
                            break;
                        }
                    }
                    let mut keep_listening = true;
                    let accepted = wait_for_data(&pipe, Instant::now() + CONNECTED_WAIT)
                        .and_then(|()| pipe.read(&mut packet))
                        .ok()
                        .and_then(|length| Launch::decode(&packet[..length]))
                        .is_some_and(|launch| {
                            let (accepted, result) = mpsc::sync_channel(1);
                            keep_listening = dispatch(Incoming { launch, accepted });
                            keep_listening
                                && result
                                    .recv_timeout(RETRY_FOR - CONNECTED_WAIT)
                                    .unwrap_or(false)
                        });
                    if pipe.write_all(&[u8::from(accepted)]).is_ok() {
                        // The launcher closes after reading the reply. Bound the
                        // wait so a stalled client cannot block the next launch.
                        let _ = wait_for_data(&pipe, Instant::now() + CONNECTED_WAIT);
                    }
                    // SAFETY: reset this owned instance for the next local launcher.
                    unsafe { DisconnectNamedPipe(handle) };
                    if !keep_listening {
                        break;
                    }
                }
            })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_preserves_native_path_units_and_rejects_malformed_packets() {
        let launch = Launch {
            open: Some(PathBuf::from(OsString::from_wide(&[0xd800, b'x' as u16]))),
            update_failed: Some("復元.txt".into()),
        };
        let packet = launch.encode().unwrap();
        assert_eq!(Launch::decode(&packet), Some(launch));
        assert_eq!(Launch::decode(&packet[..packet.len() - 1]), None);
        assert_eq!(Launch::decode(&[0, 0, 0, 0, 0, 0]), None);
        assert_eq!(Launch::decode(&[0, 0, 0, 0]), Some(Launch::default()));
    }
}
