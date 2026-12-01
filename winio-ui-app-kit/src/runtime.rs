use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    future::Future,
    ptr::null_mut,
    rc::Rc,
    sync::Arc,
    task::{RawWaker, RawWakerVTable, Waker},
    time::Duration,
};

use objc2::{
    MainThreadOnly, available, define_class, msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
    NSApplicationTerminateReply, NSEventMask, NSModalSession, NSWindow,
};
use objc2_core_foundation::{
    CFRetained, CFRunLoop, CFRunLoopSource, CFRunLoopSourceContext, CFString,
    kCFRunLoopCommonModes, kCFRunLoopDefaultMode,
};
use objc2_foundation::{
    MainThreadMarker, NSDate, NSDefaultRunLoopMode, NSObject, NSObjectProtocol,
};
use winio_callback::Callback;

#[cfg(feature = "compio-compat")]
use crate::get_context;
use crate::{Error, Result, catch};

#[cfg(not(feature = "compio-compat"))]
fn get_context() -> (Option<Duration>, Option<Waker>) {
    (None, None)
}

thread_local! {
    static QUIT_CALLBACK: Rc<Callback<()>> = Rc::new(Callback::new());
    static QUIT_LISTENER_COUNT: Cell<usize> = const { Cell::new(0) };
    static PENDING_OS_TERMINATE: Cell<bool> = const { Cell::new(false) };
    static IN_SHOULD_TERMINATE: Cell<bool> = const { Cell::new(false) };
    static SYNC_TERMINATE_REPLY: Cell<Option<bool>> = const { Cell::new(None) };
    static ACTIVE_MODAL_SESSIONS: RefCell<Vec<NSModalSession>> = const { RefCell::new(Vec::new()) };
    static IN_RUN_MODAL_SESSION: Cell<bool> = const { Cell::new(false) };
    static DEFERRED_END_MODAL_SESSIONS: RefCell<Vec<NSModalSession>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn begin_modal_session(ns_app: &NSApplication, window: &NSWindow) -> NSModalSession {
    let session = ns_app.beginModalSessionForWindow(window);
    ACTIVE_MODAL_SESSIONS.with_borrow_mut(|sessions| sessions.push(session));
    session
}

pub(crate) fn end_modal_session(ns_app: &NSApplication, session: NSModalSession) {
    ACTIVE_MODAL_SESSIONS.with_borrow_mut(|sessions| {
        if let Some(idx) = sessions.iter().rposition(|&s| s == session) {
            sessions.remove(idx);
        }
    });
    // Ending a modal session while inside `runModalSession:` is unsafe; abort
    // the active pass and finish `endModalSession:` once `runModalSession:`
    // returns.
    if IN_RUN_MODAL_SESSION.with(Cell::get) {
        ns_app.abortModal();
        DEFERRED_END_MODAL_SESSIONS.with_borrow_mut(|deferred| deferred.push(session));
    } else {
        unsafe {
            ns_app.endModalSession(session);
        }
    }
}

#[derive(Debug, Default)]
struct AppDelegateIvars {}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioAppDelegate"]
    #[ivars = AppDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct WinioAppDelegate;

    #[allow(non_snake_case)]
    impl WinioAppDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(AppDelegateIvars::default());
            unsafe { msg_send![super(this), init] }
        }
    }

    unsafe impl NSObjectProtocol for WinioAppDelegate {}

    #[allow(non_snake_case)]
    unsafe impl NSApplicationDelegate for WinioAppDelegate {
        #[unsafe(method(applicationShouldTerminate:))]
        fn applicationShouldTerminate(
            &self,
            _sender: &NSApplication,
        ) -> NSApplicationTerminateReply {
            if QUIT_LISTENER_COUNT.with(|c| c.get()) == 0 {
                return NSApplicationTerminateReply::TerminateNow;
            }
            IN_SHOULD_TERMINATE.with(|f| f.set(true));
            SYNC_TERMINATE_REPLY.with(|r| r.set(None));
            PENDING_OS_TERMINATE.with(|p| p.set(true));
            QUIT_CALLBACK.with(|cb| cb.signal::<crate::GlobalRuntime>(()));
            IN_SHOULD_TERMINATE.with(|f| f.set(false));
            match SYNC_TERMINATE_REPLY.with(|r| r.take()) {
                Some(true) => {
                    PENDING_OS_TERMINATE.with(|p| p.set(false));
                    NSApplicationTerminateReply::TerminateNow
                }
                Some(false) => {
                    PENDING_OS_TERMINATE.with(|p| p.set(false));
                    NSApplicationTerminateReply::TerminateCancel
                }
                None => NSApplicationTerminateReply::TerminateLater,
            }
        }
    }
}

impl WinioAppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}

pub struct App {
    ns_app: Retained<NSApplication>,
    #[allow(dead_code)]
    delegate: Retained<WinioAppDelegate>,
    run_loop: CFRetained<CFRunLoop>,
    wake_source: CFRetained<CFRunLoopSource>,
    modal_run_loop_mode: CFRetained<CFString>,
    waker: Waker,
}

impl App {
    pub fn new() -> Result<Self> {
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let (ns_app, delegate) = catch(|| {
            let ns_app = NSApplication::sharedApplication(mtm);
            let delegate = WinioAppDelegate::new(mtm);
            let del_obj = ProtocolObject::from_ref(&*delegate);
            ns_app.setDelegate(Some(del_obj));
            ns_app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
            #[allow(deprecated)]
            if available!(macos = 14.0) {
                ns_app.activate();
            } else {
                ns_app.activateIgnoringOtherApps(true);
            }
            (ns_app, delegate)
        })?;
        let run_loop = CFRunLoop::current().ok_or(Error::NullPointer)?;
        let mut ctx = CFRunLoopSourceContext {
            version: 0,
            info: null_mut(),
            retain: None,
            release: None,
            copyDescription: None,
            equal: None,
            hash: None,
            schedule: None,
            cancel: None,
            perform: Some(wake_perform),
        };
        let wake_source =
            unsafe { CFRunLoopSource::new(None, 0, &mut ctx) }.ok_or(Error::NullPointer)?;
        run_loop.add_source(Some(&wake_source), unsafe { kCFRunLoopCommonModes });
        let modal_run_loop_mode = CFString::from_static_str("NSModalPanelRunLoopMode");
        let waker = run_loop_waker(run_loop.clone(), wake_source.clone());
        Ok(Self {
            ns_app,
            delegate,
            run_loop,
            wake_source,
            modal_run_loop_mode,
            waker,
        })
    }

    pub fn block_on<F: Future>(&self, future: F) -> F::Output {
        let mut future = std::pin::pin!(future);
        let future = std::future::poll_fn(move |cx| autoreleasepool(|_| future.as_mut().poll(cx)));

        winio_pollable::block_on(future, self.waker.clone(), || {
            autoreleasepool(|_| {
                let (timeout, waker) = get_context();
                let has_modal = ACTIVE_MODAL_SESSIONS.with_borrow(|s| !s.is_empty());
                let cf_mode = if has_modal {
                    Some(&*self.modal_run_loop_mode)
                } else {
                    unsafe { kCFRunLoopDefaultMode }
                };
                CFRunLoop::run_in_mode(
                    cf_mode,
                    timeout.unwrap_or(Duration::MAX).as_secs_f64(),
                    true,
                );
                if let Some(waker) = waker {
                    waker.wake();
                }
                let modal_session = ACTIVE_MODAL_SESSIONS.with_borrow(|s| s.last().copied());
                if let Some(session) = modal_session {
                    IN_RUN_MODAL_SESSION.with(|f| f.set(true));
                    unsafe {
                        let _ = self.ns_app.runModalSession(session);
                    }
                    IN_RUN_MODAL_SESSION.with(|f| f.set(false));
                    let deferred: Vec<_> =
                        DEFERRED_END_MODAL_SESSIONS.with_borrow_mut(std::mem::take);
                    for ended in deferred {
                        unsafe {
                            self.ns_app.endModalSession(ended);
                        }
                    }
                } else {
                    unsafe {
                        while let Some(event) =
                            self.ns_app.nextEventMatchingMask_untilDate_inMode_dequeue(
                                NSEventMask::Any,
                                Some(&NSDate::distantPast()),
                                NSDefaultRunLoopMode,
                                true,
                            )
                        {
                            self.ns_app.sendEvent(&event);
                        }
                    }
                }
            });
        })
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.run_loop
            .remove_source(Some(&self.wake_source), unsafe { kCFRunLoopCommonModes });
        let _ = catch(|| {
            self.ns_app.setDelegate(None);
        });
    }
}

pub async fn wait_quit_requested() {
    struct QuitListenerGuard;
    impl Drop for QuitListenerGuard {
        fn drop(&mut self) {
            QUIT_LISTENER_COUNT.with(|c| c.set(c.get().saturating_sub(1)));
        }
    }
    QUIT_LISTENER_COUNT.with(|c| c.set(c.get() + 1));
    let _guard = QuitListenerGuard;
    let cb = QUIT_CALLBACK.with(Rc::clone);
    cb.wait().await;
}

pub fn reply_quit(allow: bool) {
    if IN_SHOULD_TERMINATE.with(|f| f.get()) {
        SYNC_TERMINATE_REPLY.with(|r| r.set(Some(allow)));
        return;
    }
    if PENDING_OS_TERMINATE.with(|p| p.replace(false))
        && let Some(mtm) = MainThreadMarker::new()
    {
        let _ = catch(|| {
            let ns_app = NSApplication::sharedApplication(mtm);
            ns_app.replyToApplicationShouldTerminate(allow);
        });
    }
}

pub fn request_quit() {
    if let Some(mtm) = MainThreadMarker::new() {
        let _ = catch(|| {
            let ns_app = NSApplication::sharedApplication(mtm);
            ns_app.terminate(None);
        });
    } else {
        QUIT_CALLBACK.with(|cb| cb.signal::<crate::GlobalRuntime>(()));
    }
}

unsafe extern "C-unwind" fn wake_perform(_info: *mut c_void) {
    if PENDING_OS_TERMINATE.with(|p| p.get()) {
        autoreleasepool(|_| {
            winio_pollable::run_current_task();
        });
    }
}

struct RunLoopWakerData {
    run_loop: CFRetained<CFRunLoop>,
    source: CFRetained<CFRunLoopSource>,
}

// SAFETY: `CFRunLoopWakeUp` and `CFRunLoopSourceSignal` are thread-safe.
unsafe impl Send for RunLoopWakerData {}
unsafe impl Sync for RunLoopWakerData {}

fn run_loop_waker(run_loop: CFRetained<CFRunLoop>, source: CFRetained<CFRunLoopSource>) -> Waker {
    let data = Arc::new(RunLoopWakerData { run_loop, source });
    unsafe { Waker::from_raw(run_loop_raw_waker(data)) }
}

fn run_loop_raw_waker(data: Arc<RunLoopWakerData>) -> RawWaker {
    let ptr = Arc::into_raw(data);
    RawWaker::new(
        ptr.cast(),
        &RawWakerVTable::new(
            run_loop_clone,
            run_loop_wake,
            run_loop_wake_by_ref,
            run_loop_drop,
        ),
    )
}

unsafe fn run_loop_clone(data: *const ()) -> RawWaker {
    let ptr = data.cast::<RunLoopWakerData>();
    unsafe { Arc::increment_strong_count(ptr) };
    let cloned = unsafe { Arc::from_raw(ptr) };
    run_loop_raw_waker(cloned)
}

unsafe fn run_loop_wake(data: *const ()) {
    let data = unsafe { Arc::from_raw(data.cast::<RunLoopWakerData>()) };
    data.source.signal();
    data.run_loop.wake_up();
}

unsafe fn run_loop_wake_by_ref(data: *const ()) {
    let data = unsafe { &*data.cast::<RunLoopWakerData>() };
    data.source.signal();
    data.run_loop.wake_up();
}

unsafe fn run_loop_drop(data: *const ()) {
    let _ = unsafe { Arc::from_raw(data.cast::<RunLoopWakerData>()) };
}
