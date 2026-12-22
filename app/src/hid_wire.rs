//! `recipe::Wire` over a real HID collection.

use crate::recipe::Wire;
use hidapi::HidDevice;
use std::cell::OnceCell;
use std::ffi::CString;
use std::ptr::null;
use std::time::Duration;
use windows_sys::Win32::Devices::HumanInterfaceDevice::HidD_GetInputReport;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileA, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};

pub struct HidWire<'a> {
    dev: &'a HidDevice,
    path: &'a CString,
    /// Opened when an input report is fetched, which hidapi can't do on Windows.
    own: OnceCell<Handle>,
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl<'a> HidWire<'a> {
    pub fn new(dev: &'a HidDevice, path: &'a CString) -> Self {
        HidWire { dev, path, own: OnceCell::new() }
    }

    fn own(&self) -> Result<HANDLE, String> {
        if let Some(h) = self.own.get() {
            return Ok(h.0);
        }
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let access = GENERIC_READ | GENERIC_WRITE;
        let h = unsafe { CreateFileA(self.path.as_ptr().cast(), access, share, null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
        if h == INVALID_HANDLE_VALUE {
            return Err(format!("open: {}", std::io::Error::last_os_error()));
        }
        Ok(self.own.get_or_init(|| Handle(h)).0)
    }
}

impl Wire for HidWire<'_> {
    fn clear(&self) {
        let mut buf = [0u8; 128];
        for _ in 0..32 {
            if !matches!(self.dev.read_timeout(&mut buf, 0), Ok(n) if n > 0) {
                break;
            }
        }
    }

    fn send(&self, report: &[u8]) -> Result<(), String> {
        // Some receivers only take their reports over the control pipe.
        let sent = self.dev.write(report).map(|_| ());
        sent.or_else(|_| self.dev.send_output_report(report)).map_err(|e| format!("write: {e}"))
    }

    fn read(&self, ms: u64) -> Result<Option<Vec<u8>>, String> {
        let mut buf = [0u8; 256];
        match self.dev.read_timeout(&mut buf, ms.min(5000) as i32) {
            Ok(0) => Ok(None),
            Ok(n) => Ok(Some(buf[..n].to_vec())),
            Err(e) => Err(format!("read: {e}")),
        }
    }

    fn set_feature(&self, report: &[u8]) -> Result<(), String> {
        self.dev.send_feature_report(report).map_err(|e| format!("set feature: {e}"))
    }

    fn get_feature(&self, id: u8, len: usize) -> Result<Vec<u8>, String> {
        let get = |len: usize| {
            let mut buf = vec![0u8; len];
            buf[0] = id;
            self.dev.get_feature_report(&mut buf).map(|n| buf[..n.min(len)].to_vec())
        };
        // Windows refuses a buffer shorter than the device's report.
        get(len).or_else(|e| if len < 65 { get(65) } else { Err(e) }).map_err(|e| format!("get feature: {e}"))
    }

    fn get_input(&self, id: u8, len: usize) -> Result<Vec<u8>, String> {
        let h = self.own()?;
        let mut buf = vec![0u8; len];
        buf[0] = id;
        if !unsafe { HidD_GetInputReport(h, buf.as_mut_ptr().cast(), len as u32) } {
            return Err(format!("get input: {}", std::io::Error::last_os_error()));
        }
        Ok(buf)
    }

    fn pause(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
