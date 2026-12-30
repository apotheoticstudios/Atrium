//! What only WebView2 knows. About the downloads of a window, that is how large a file will be and
//! how to stop one. About its page, it is where that can go and whether it could be reached. The
//! framework passes none of it on. All of this runs on the thread of the windows.
use super::{
    bar::{self, Press},
    downloads, progress,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    mem,
    path::Path,
    ptr,
    rc::Rc,
    thread,
};
use tauri::{AppHandle, Manager, Url, WebviewWindow};
use webview2_com::{
    take_pwstr, BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
    HistoryChangedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2DownloadOperation, ICoreWebView2_4,
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT as CANNOT_CONNECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED as ABORTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET as RESET,
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED as DISCONNECTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED as NO_HOST,
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED as CANCELLED,
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE as UNREACHABLE,
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT as TIMEOUT,
    },
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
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

/// Tells the bar of a window what its page does.
pub fn follow(window: &WebviewWindow) {
    let (app, label) = (window.app_handle().clone(), window.label().to_owned());
    let _ = window.with_webview(move |webview| {
        // SAFETY: These are calls to the webview of this window, on its own thread.
        let Ok(webview) = (unsafe { webview.controller().CoreWebView2() }) else {
            return;
        };
        // The page that loads. It can take the place of one that is not done, which then ends too.
        let newest = Rc::new(Cell::new(None));
        let latest = newest.clone();
        let (handle, name) = (app.clone(), label.clone());
        let starting = NavigationStartingEventHandler::create(Box::new(move |_, event| {
            let Some(event) = event else { return Ok(()) };
            let (mut is_refused, mut id) = (Default::default(), 0);
            // SAFETY: Each call only writes to the variable that it gets.
            unsafe {
                event.Cancel(&mut is_refused)?;
                event.NavigationId(&mut id)?;
            }
            // The rules for addresses were asked first. What they refuse never loads.
            if !is_refused.as_bool() {
                newest.set(Some(id));
                bar::tell(&handle, &name, |one| one.loading = true);
            }
            Ok(())
        }));
        let (handle, name) = (app.clone(), label.clone());
        let changed = HistoryChangedEventHandler::create(Box::new(move |webview, _| {
            if let Some(webview) = webview {
                bar::tell(&handle, &name, look(&webview));
            }
            Ok(())
        }));
        let completed = NavigationCompletedEventHandler::create(Box::new(move |webview, event| {
            let Some((webview, event)) = webview.zip(event) else {
                return Ok(());
            };
            let (mut status, mut id) = (Default::default(), 0);
            // SAFETY: As above.
            unsafe {
                event.WebErrorStatus(&mut status)?;
                event.NavigationId(&mut id)?;
            }
            // The first page can begin before anybody listens.
            if latest.get().is_some_and(|latest| latest != id) {
                return Ok(());
            }
            let place = look(&webview);
            bar::tell(&app, &label, |one| {
                place(one);
                one.loading = false;
                match status {
                    UNREACHABLE | TIMEOUT | RESET | DISCONNECTED | CANNOT_CONNECT | NO_HOST => {
                        one.failed = true
                    }
                    // Stopped, or a download. What was there before still is.
                    ABORTED | CANCELLED => (),
                    // For everything else, such as a bad certificate, the browser has a page.
                    _ => one.failed = false,
                }
            });
            Ok(())
        }));
        // SAFETY: As above. The handlers live as long as the webview.
        unsafe {
            let _ = webview.add_NavigationStarting(&starting, &mut 0);
            let _ = webview.add_HistoryChanged(&changed, &mut 0);
            let _ = webview.add_NavigationCompleted(&completed, &mut 0);
        }
    });
}
/// Where a page is, and where it can go from there.
fn look(webview: &ICoreWebView2) -> impl FnOnce(&mut bar::Shown) {
    let mut address = Default::default();
    let (mut back, mut forward) = (Default::default(), Default::default());
    // SAFETY: Each call only writes to the variable that it gets.
    let all = unsafe {
        webview
            .Source(&mut address)
            .and_then(|()| webview.CanGoBack(&mut back))
            .and_then(|()| webview.CanGoForward(&mut forward))
    };
    let host = bar::host(&take_pwstr(address));
    let (back, forward) = (back.as_bool(), forward.as_bool());
    move |one| {
        if all.is_ok() {
            (one.back, one.forward) = (back, forward);
            one.host = host.unwrap_or_else(|| mem::take(&mut one.host));
        }
    }
}
/// Does what a button of the bar says.
pub fn press(window: &WebviewWindow, what: Press) {
    let _ = window.with_webview(move |webview| {
        // SAFETY: These are calls to the webview of this window, on its own thread.
        let _ = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|webview| match what {
                    Press::Back => webview.GoBack(),
                    Press::Forward => webview.GoForward(),
                    Press::Reload => webview.Reload(),
                    Press::Stop => webview.Stop(),
                })
        };
    });
}
/// Goes back, or opens this page if there is nothing before.
pub fn back(window: &WebviewWindow, page: Url) {
    let own = window.clone();
    let _ = window.with_webview(move |webview| {
        let mut can = Default::default();
        // SAFETY: As above.
        let went = unsafe {
            webview.controller().CoreWebView2().and_then(|webview| {
                webview.CanGoBack(&mut can)?;
                webview.GoBack()
            })
        };
        if went.is_err() || !can.as_bool() {
            thread::spawn(move || own.navigate(page));
        }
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
