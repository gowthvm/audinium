//! Device hot-plug notifications through `IMMNotificationClient`.
//!
//! The listener is implemented as a manual COM object (IUnknown + agile marker
//! + IMMNotificationClient) so no extra macro dependency is needed.

#![cfg(windows)]

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use windows::core::{Interface, GUID};
use windows::Win32::Media::Audio::{
    IMMDeviceEnumerator, IMMNotificationClient, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

use crate::backend::wasapi;
use crate::error::{Error, Result};

/// IID of `IMMNotificationClient` (public mmdeviceapi.h).
const IID_IMM_NOTIFICATION_CLIENT: GUID = GUID::from_u128(0x7991eec9_7e89_4d85_8390_6c703cec60c0);
const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const IID_IAGILE_OBJECT: GUID = GUID::from_u128(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90);

const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;
const E_POINTER: i32 = 0x8000_4003_u32 as i32;

/// Device change event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceEvent {
    /// A device was added.
    Added(String),
    /// A device was removed.
    Removed(String),
    /// A device state changed (new state passed as raw flags).
    StateChanged {
        /// Endpoint ID.
        id: String,
        /// New device state flags.
        state: i32,
    },
}

type EventSender = mpsc::Sender<DeviceEvent>;

#[repr(C)]
struct NotifyVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    on_device_state_changed: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
    on_device_added: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    on_device_removed: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    on_default_device_changed: unsafe extern "system" fn(*mut c_void, i32, i32, *const u16) -> i32,
    on_property_value_changed:
        unsafe extern "system" fn(*mut c_void, *const u16, *const c_void) -> i32,
}

#[repr(C)]
struct NotificationClient {
    vtbl: *const NotifyVtbl,
    refcount: AtomicU32,
    sender: EventSender,
}

unsafe impl Send for NotificationClient {}
unsafe impl Sync for NotificationClient {}

static NOTIFY_VTABLE: NotifyVtbl = NotifyVtbl {
    query_interface: notify_query_interface,
    add_ref: notify_add_ref,
    release: notify_release,
    on_device_state_changed: notify_state_changed,
    on_device_added: notify_added,
    on_device_removed: notify_removed,
    on_default_device_changed: notify_default_changed,
    on_property_value_changed: notify_property_changed,
};

unsafe fn pwstr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    String::from_utf16_lossy(slice)
}

unsafe extern "system" fn notify_query_interface(
    this: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    let iid = *iid;
    if iid == IID_IUNKNOWN || iid == IID_IMM_NOTIFICATION_CLIENT || iid == IID_IAGILE_OBJECT {
        notify_add_ref(this);
        *out = this;
        0
    } else {
        *out = ptr::null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn notify_add_ref(this: *mut c_void) -> u32 {
    let client = &*(this as *const NotificationClient);
    client.refcount.fetch_add(1, Ordering::SeqCst) + 1
}

unsafe extern "system" fn notify_release(this: *mut c_void) -> u32 {
    let client = &*(this as *const NotificationClient);
    let previous = client.refcount.fetch_sub(1, Ordering::SeqCst);
    if previous == 1 {
        drop(Box::from_raw(this as *mut NotificationClient));
        0
    } else {
        previous - 1
    }
}

unsafe extern "system" fn notify_state_changed(
    this: *mut c_void,
    id: *const u16,
    state: i32,
) -> i32 {
    let client = &*(this as *const NotificationClient);
    let _ = client.sender.send(DeviceEvent::StateChanged {
        id: pwstr_to_string(id),
        state,
    });
    0
}

unsafe extern "system" fn notify_added(this: *mut c_void, id: *const u16) -> i32 {
    let client = &*(this as *const NotificationClient);
    let _ = client.sender.send(DeviceEvent::Added(pwstr_to_string(id)));
    0
}

unsafe extern "system" fn notify_removed(this: *mut c_void, id: *const u16) -> i32 {
    let client = &*(this as *const NotificationClient);
    let _ = client
        .sender
        .send(DeviceEvent::Removed(pwstr_to_string(id)));
    0
}

unsafe extern "system" fn notify_default_changed(
    _this: *mut c_void,
    _flow: i32,
    _role: i32,
    _id: *const u16,
) -> i32 {
    0
}

unsafe extern "system" fn notify_property_changed(
    _this: *mut c_void,
    _id: *const u16,
    _key: *const c_void,
) -> i32 {
    0
}

/// Running device watcher. Dropping it stops the listener thread.
pub struct DeviceWatcher {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl DeviceWatcher {
    /// Start listening for endpoint changes and call `on_event` for each event.
    pub fn start<F>(on_event: F) -> Result<Self>
    where
        F: Fn(DeviceEvent) + Send + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("audinium-hotplug".into())
            .spawn(move || run_watcher(thread_stop, on_event))
            .map_err(|e| Error::Platform(format!("spawn hotplug thread: {e}")))?;
        Ok(Self {
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for DeviceWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run_watcher<F>(stop: Arc<AtomicBool>, on_event: F)
where
    F: Fn(DeviceEvent),
{
    let _ = wasapi::with_com(|| -> Result<()> {
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|e| Error::Platform(format!("MMDeviceEnumerator: {e}")))?;
        let (tx, rx) = mpsc::channel::<DeviceEvent>();
        let boxed = Box::new(NotificationClient {
            vtbl: &NOTIFY_VTABLE,
            refcount: AtomicU32::new(1),
            sender: tx,
        });
        let raw = Box::into_raw(boxed) as *mut c_void;
        // AddRef for the interface wrapper.
        unsafe { notify_add_ref(raw) };
        let client: IMMNotificationClient = unsafe { Interface::from_raw(raw) };
        unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }
            .map_err(|e| Error::Platform(format!("RegisterEndpointNotificationCallback: {e}")))?;

        while !stop.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(event) => on_event(event),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }

        let _ = unsafe { enumerator.UnregisterEndpointNotificationCallback(&client) };
        drop(client);
        unsafe { notify_release(raw) };
        Ok(())
    });
}
