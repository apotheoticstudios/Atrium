//! What only WebView2 knows about the downloads of a window: how large a file will be, and how to
//! stop one. The framework passes neither on. All of this runs on the thread of the windows.
use super::{downloads, progress};
use std::{cell::RefCell, collections::HashMap, ffi::c_void, mem, path::Path, ptr};
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::{
    take_pwstr, BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2DownloadOperation, ICoreWebView2_4,
    },
};

thread_local! {
    /// The downloads that run, by their ID.
    static RUNNING: RefCell<HashMap<String, ICoreWebView2DownloadOperation>> = RefCell::default();
}

/// Listens to the downloads of a window. Without that, only their size is missing.
pub fn watch(window: &WebviewWindow) {
    let app = window.app_handle().clone();
    let _ = window.with_webview(move |webview| {
        // SAFETY: These are calls to the webview of this window, on its own thread.
        let webview = unsafe { webview.controller().CoreWebView2() };
        let Some(webview) = webview.ok().as_ref().and_then(newer) else {
            return;
        };
        let starting = DownloadStartingEventHandler::create(Box::new(move |_, event| {
            let Some(event) = event else { return Ok(()) };
            let app = app.clone();
            let received = BytesReceivedChangedEventHandler::create(Box::new(move |one, _| {
                if let Some(one) = one {
                    let (mut path, mut done, mut total) = (Default::default(), 0, 0);
                    // SAFETY: Each call only writes to the variable that it gets.
                    unsafe {
                        one.ResultFilePath(&mut path)?;
                        one.BytesReceived(&mut done)?;
                        one.TotalBytesToReceive(&mut total)?;
                    }
                    if let Some(id) = progress::id_of(Path::new(&take_pwstr(path))) {
                        // It is negative while nobody knows it.
                        let total = u64::try_from(total).ok();
                        downloads::received(&app, &id, u64::try_from(done).unwrap_or(0), total);
                        RUNNING.with_borrow_mut(|all| all.insert(id, one));
                    }
                }
                Ok(())
            }));
            // SAFETY: As above. The handler lives as long as the download.
            unsafe {
                event
                    .DownloadOperation()?
                    .add_BytesReceivedChanged(&received, &mut 0)
            }
        }));
        // SAFETY: As above. The handler lives as long as the webview.
        let _ = unsafe { webview.add_DownloadStarting(&starting, &mut 0) };
    });
}

/// Stops a download, which then ends like one that failed.
pub fn stop(app: &AppHandle, id: &str) {
    let id = id.to_owned();
    let _ = app.run_on_main_thread(move || {
        // It tells at once that it ended, so it has to be off the list before.
        if let Some(one) = RUNNING.with_borrow_mut(|all| all.remove(&id)) {
            // SAFETY: This is the thread that the download belongs to.
            let _ = unsafe { one.Cancel() };
        }
    });
}
/// The download is over.
pub fn forget(id: &str) {
    drop(RUNNING.with_borrow_mut(|all| all.remove(id)));
}

/// The version of a webview that tells about its downloads, which all have since 2021. The usual
/// way to ask for it is a trait of the package windows-core, and nothing else here needs that.
fn newer(webview: &ICoreWebView2) -> Option<ICoreWebView2_4> {
    #[repr(C)]
    struct Id(u32, u16, u16, [u8; 8]);
    const NEWER: Id = Id(
        0x20d0_2d59,
        0x6df2,
        0x42dc,
        [0xbd, 0x06, 0xf9, 0x8a, 0x69, 0x4b, 0x13, 0x02],
    );
    type Query = unsafe extern "system" fn(*mut c_void, *const Id, *mut *mut c_void) -> i32;
    let mut found = ptr::null_mut();
    // SAFETY: Both types are nothing but a pointer to a COM object, whose first function is always
    // QueryInterface. That one gives a reference of its own, which the result takes over.
    unsafe {
        let this: *mut c_void = mem::transmute_copy(webview);
        let query = **this.cast::<*const Query>();
        let good = query(this, &NEWER, &mut found) >= 0 && !found.is_null();
        good.then(|| mem::transmute::<*mut c_void, ICoreWebView2_4>(found))
    }
}
