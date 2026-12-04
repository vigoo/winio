use std::future::Future;

use compio_log::{error, warn};
use futures_util::StreamExt;
use winio_elm::{Component, Root, RunEvent};

use crate::{sys, sys::App as SysApp};

#[cfg(feature = "compio-compat")]
type WinioRuntimeCompat = compio::compat::RuntimeCompat<sys::CompioAdapter>;
#[cfg(feature = "compio-compat")]
use compio::runtime::Runtime;

#[cfg(not(feature = "compio-compat"))]
mod compat_stub {
    use std::io;

    pub struct Runtime(());

    impl Runtime {
        #[inline]
        pub fn new() -> io::Result<Self> {
            Ok(Self(()))
        }
    }

    pub struct WinioRuntimeCompat(());

    impl WinioRuntimeCompat {
        #[inline]
        pub fn new(_runtime: Runtime) -> io::Result<Self> {
            Ok(Self(()))
        }

        #[inline]
        pub fn execute<F: Future>(&self, f: F) -> F {
            f
        }
    }
}

#[cfg(not(feature = "compio-compat"))]
use compat_stub::*;
#[cfg(target_os = "android")]
#[doc(no_inline)]
pub use sys::AndroidApp;

/// The root application of the winio program. It owns the async runtime and the
/// event loop of the GUI.
///
/// # Example
///
/// Create the app with [`App::builder`], and block on the main future with
/// `App::block_on`:
///
/// ```ignore
/// use winio::prelude::*;
///
/// fn main() -> Result<()> {
///     let app = App::builder()
///         .name("My app")
///         .build()?;
///     app.block_on(MainModel::run_until_event(()))
/// }
/// ```
///
/// On Android, the entry point is `android_main`, which receives the
/// `AndroidApp` object. Pass it to the builder with
/// `AppBuilder::android_app`, and spawn the main future with
/// `App::spawn` instead of blocking:
///
/// ```ignore
/// use winio::prelude::*;
///
/// #[unsafe(no_mangle)]
/// fn android_main(app: AndroidApp) {
///     let app = App::builder()
///         .android_app(app)
///         .build()
///         .expect("cannot create app");
///     app.spawn(|| async {
///         if let Err(e) = MainModel::run_until_event(()).await {
///             error!("App error: {e:?}");
///         }
///     })
/// }
/// ```
pub struct App {
    app: SysApp,
    name: String,
}

impl App {
    /// Create [`AppBuilder`] to build the application.
    pub fn builder() -> AppBuilder {
        AppBuilder::default()
    }

    /// The application name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Wait for an application-level quit request (such as macOS `Cmd+Q` / Dock
    /// Quit, Qt session shutdown `commitDataRequest`, a
    /// [`StandardMenuItem::Quit`](winio_primitive::StandardMenuItem::Quit)
    /// menu action, or an explicit [`App::request_quit`] call).
    ///
    /// After resolving any unsaved-work or active-job checks, call
    /// [`App::reply_quit`] with `true` to allow termination or `false` to veto
    /// it.
    ///
    /// ## Platform specific
    /// * AppKit: Intercepts
    ///   `NSApplicationDelegate::applicationShouldTerminate:` with
    ///   `TerminateLater` while at least one caller is awaiting this future,
    ///   and resolves it via `replyToApplicationShouldTerminate:` when
    ///   [`App::reply_quit`] is called. If no caller is awaiting this future,
    ///   AppKit terminates immediately without hanging.
    /// * Qt: Signals on `QGuiApplication::commitDataRequest` and
    ///   [`App::request_quit`].
    /// * Other backends: Signals on [`App::request_quit`] and
    ///   [`StandardMenuItem::Quit`](winio_primitive::StandardMenuItem::Quit).
    pub async fn wait_quit_requested() {
        sys::wait_quit_requested().await
    }

    /// Reply to a pending application quit request received from
    /// [`App::wait_quit_requested`].
    ///
    /// Pass `true` to allow quitting or `false` to cancel/veto termination.
    pub fn reply_quit(allow: bool) {
        sys::reply_quit(allow);
    }

    /// Programmatically initiate an application quit request that flows through
    /// the same quit-guard path as OS-initiated quit requests.
    pub fn request_quit() {
        sys::request_quit();
    }
}

/// Builder for [`App`].
#[derive(Default)]
pub struct AppBuilder {
    name: String,
    #[cfg(target_os = "android")]
    app: Option<android_activity::AndroidApp>,
}

impl AppBuilder {
    /// Set the application name. The name is used for application
    /// identification and might be used for notification or icon display on
    /// some platforms.
    pub fn name(mut self, name: impl AsRef<str>) -> Self {
        self.name = name.as_ref().to_string();
        self
    }

    /// Set the Android application. This is required on Android platform.
    #[cfg(target_os = "android")]
    pub fn android_app(mut self, app: android_activity::AndroidApp) -> Self {
        self.app = Some(app);
        self
    }

    /// Build the application. This will consume the builder and return the
    /// application instance.
    pub fn build(self) -> sys::Result<App> {
        #[allow(unused_mut)]
        let mut app = SysApp::new(
            #[cfg(target_os = "android")]
            self.app.ok_or(sys::Error::NoApp)?,
        )?;
        #[cfg(not(any(windows, target_vendor = "apple", target_os = "android")))]
        app.set_app_id(&self.name)?;
        Ok(App {
            app,
            name: self.name,
        })
    }
}

#[cfg(not(target_os = "android"))]
impl App {
    /// Block on the future till it completes.
    ///
    /// The inner runtime might exits the inner application loop after the
    /// execution of the future.
    pub fn block_on<F: Future>(&self, future: F) -> F::Output {
        self.block_on_with_runtime_impl(Runtime::new().unwrap(), future)
    }

    fn block_on_with_runtime_impl<F: Future>(&self, runtime: Runtime, future: F) -> F::Output {
        let compat = WinioRuntimeCompat::new(runtime).unwrap();
        let future = compat.execute(future);
        if size_of_val(&future) >= 2048 {
            self.app.block_on(Box::pin(future))
        } else {
            self.app.block_on(future)
        }
    }

    /// Block on the future with a custom runtime.
    ///
    /// The inner runtime might exits the inner application loop after the
    /// execution of the future.
    #[cfg(feature = "compio-compat")]
    pub fn block_on_with_runtime<F: Future>(&self, runtime: Runtime, future: F) -> F::Output {
        self.block_on_with_runtime_impl(runtime, future)
    }

    /// Render the currently active/visible modal dialog directly to a PNG file.
    ///
    /// Returns `Ok(true)` if an active visible dialog was found and captured to
    /// `path`, or `Ok(false)` if no dialog is visible or capture is
    /// unavailable.
    ///
    /// ## Platform specific
    ///
    /// * Qt: Captures `QApplication::activeModalWidget()` or the topmost
    ///   visible `QDialog`.
    /// * GTK: Captures the topmost visible modal or transient `GtkWindow`.
    /// * Win32 / WinUI: Captures the topmost visible dialog `HWND`.
    /// * AppKit: Captures `NSApplication.modalWindow` or the topmost visible
    ///   `Dialog` window.
    /// * UIKit / Android / Stub: Returns `Ok(false)`.
    pub fn grab_active_dialog_png(path: impl AsRef<std::path::Path>) -> sys::Result<bool> {
        crate::sys::app_grab_active_dialog_png(path.as_ref())
    }

    /// Enables opt-in off-screen capture backing on backends that need it
    /// (currently Win32 hardware Direct2D `Canvas` widgets) so the very first
    /// [`Window::grab_png`](crate::widgets::Window::grab_png) /
    /// [`App::grab_active_dialog_png`] call includes rendered canvas contents.
    ///
    /// No-op on backends whose native capture APIs already include canvases.
    pub fn enable_window_capture() {
        #[cfg(windows)]
        winio_ui_windows_common::enable_canvas_capture();
    }

    /// Raises a child widget to the top of its parent's sibling Z-order on
    /// backends where newly created child windows default to the bottom of the
    /// Z-order (Win32). Use this selectively for floating overlay widgets so
    /// normal sibling Tab order is preserved.
    ///
    /// No-op on backends where later-created siblings already paint on top.
    pub fn raise_widget(widget: impl winio_handle::AsWidget) {
        #[cfg(all(windows, feature = "win32"))]
        unsafe {
            winio_ui_windows_common::raise_hwnd(widget.as_widget().as_win32());
        }
        #[cfg(not(all(windows, feature = "win32")))]
        {
            let _ = widget;
        }
    }
}

#[cfg(target_os = "android")]
impl App {
    /// Spawn the future on the main thread.
    ///
    /// The inner runtime might exits the inner application loop after the
    /// execution of the future.
    pub fn spawn<F: Future<Output = ()>>(
        &self,
        future: impl (FnOnce() -> F) + Sync + Send + 'static,
    ) {
        self.spawn_with_runtime_impl(|| Runtime::new().unwrap(), future);
    }

    fn spawn_with_runtime_impl<F: Future<Output = ()>>(
        &self,
        runtime: impl (FnOnce() -> Runtime) + Sync + Send + 'static,
        future: impl (FnOnce() -> F) + Sync + Send + 'static,
    ) {
        self.app.block_on(move || {
            let runtime = runtime();
            let compat = WinioRuntimeCompat::new(runtime).unwrap();
            async move { compat.execute(future()).await }
        })
    }

    #[cfg(feature = "compio-compat")]
    /// Spawn the future on the main thread with a custom runtime.
    pub fn spawn_with_runtime<F: Future<Output = ()>>(
        &self,
        runtime: impl (FnOnce() -> Runtime) + Sync + Send + 'static,
        future: impl (FnOnce() -> F) + Sync + Send + 'static,
    ) {
        self.spawn_with_runtime_impl(runtime, future);
    }
}

/// Extension trait for [`Component`] to run the component.
#[allow(async_fn_in_trait)]
pub trait ComponentExt: Component {
    /// Run the component till the first event is emitted. [`RunEvent`] is
    /// flattened to [`Result`].
    async fn run<'a>(init: impl Into<Self::Init<'a>>) -> Result<Self::Event, Self::Error>;

    /// Run the component utill [`RunEvent::Event`] is emitted. Other variants
    /// of [`RunEvent`] are ignored.
    async fn run_until_event<'a>(
        init: impl Into<Self::Init<'a>>,
    ) -> Result<Self::Event, Self::Error>;
}

impl<T: Component> ComponentExt for T {
    async fn run<'a>(init: impl Into<Self::Init<'a>>) -> Result<Self::Event, Self::Error> {
        let mut component = Root::<Self>::init(init).await?;
        let stream = component.run();
        let mut stream = std::pin::pin!(stream);
        stream
            .next()
            .await
            .expect("component exits unexpectedly")
            .flatten()
    }

    async fn run_until_event<'a>(
        init: impl Into<Self::Init<'a>>,
    ) -> Result<Self::Event, Self::Error> {
        let mut component = Root::<Self>::init(init).await?;
        let stream = component.run();
        let mut stream = std::pin::pin!(stream);
        while let Some(event) = stream.next().await {
            match event {
                RunEvent::Event(e) => return Ok(e),
                RunEvent::UpdateErr(_e) => {
                    error!("Component update error: {_e:?}");
                }
                RunEvent::RenderErr(_e) => {
                    error!("Component render error: {_e:?}");
                }
                _ => {
                    warn!("Unrecognized event.");
                }
            }
        }
        unreachable!("component exits unexpectedly")
    }
}
