use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use riot_link_core::AppPaths;

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
#[cfg(windows)]
use windows::Win32::System::Threading::CreateMutexW;

const MUTEX_NAME: &str = "Local\\RiotLink_SingleInstance_Mutex";

pub struct SingleInstanceGuard {
    #[cfg(windows)]
    mutex_handle: Option<HANDLE>,
    port_file: PathBuf,
}

impl SingleInstanceGuard {
    /// Returns `Some(guard)` if this is the primary instance.
    /// Returns `None` if another instance is already running (after notifying it to restore).
    pub fn acquire(paths: &AppPaths) -> Option<Self> {
        let port_file = paths.app_data_dir.join("app.port");

        #[cfg(windows)]
        {
            let wide: Vec<u16> = MUTEX_NAME.encode_utf16().chain(Some(0)).collect();
            let handle = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }.ok()?;
            let err = unsafe { GetLastError() };
            if err == ERROR_ALREADY_EXISTS {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                Self::notify_running_instance(&port_file);
                return None;
            }
            Some(Self {
                mutex_handle: Some(handle),
                port_file,
            })
        }

        #[cfg(not(windows))]
        {
            Some(Self { port_file })
        }
    }

    fn notify_running_instance(port_file: &PathBuf) {
        for _ in 0..10 {
            if let Ok(content) = std::fs::read_to_string(port_file) {
                if let Ok(port) = content.trim().parse::<u16>() {
                    if let Ok(mut stream) =
                        TcpStream::connect_timeout(&format!("127.0.0.1:{port}").parse().unwrap(), Duration::from_millis(800))
                    {
                        let _ = stream.write_all(b"RESTORE\n");
                        let mut buf = [0u8; 8];
                        let _ = stream.read(&mut buf);
                        return;
                    }
                }
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Start a lightweight loopback listener that signals the UI whenever a second launch requests restore.
    pub fn start_restore_listener(&self) -> Option<Receiver<()>> {
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        if let Some(parent) = self.port_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&self.port_file, port.to_string());

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = [0u8; 32];
                if let Ok(n) = stream.read(&mut buf) {
                    if String::from_utf8_lossy(&buf[..n]).contains("RESTORE") {
                        let _ = stream.write_all(b"OK\n");
                        let _ = tx.send(());
                    }
                }
            }
        });
        Some(rx)
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.port_file);
        #[cfg(windows)]
        if let Some(h) = self.mutex_handle.take() {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}
