cfg_if::cfg_if! {
    if #[cfg(windows)] {
        #[derive(Clone, Copy)]
        enum BorrowedContainerInner<'a> {
            #[cfg(feature = "win32")]
            Win32(windows_sys::Win32::Foundation::HWND, std::marker::PhantomData<&'a ()>),
            #[cfg(feature = "winui")]
            WinUI(&'a winui3::Microsoft::UI::Xaml::Controls::Canvas),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
            #[cfg(not(any(feature = "win32", feature = "winui", feature = "stub")))]
            Dummy(std::convert::Infallible, std::marker::PhantomData<&'a ()>),
        }
    } else if #[cfg(target_os = "macos")] {
        use objc2::rc::Retained;

        #[derive(Clone, Copy)]
        enum BorrowedContainerInner<'a> {
            AppKit(&'a Retained<objc2_app_kit::NSView>),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
        }
    } else if #[cfg(target_os = "ios")] {
        use objc2::rc::Retained;

        #[derive(Clone, Copy)]
        enum BorrowedContainerInner<'a> {
            UIKit(&'a Retained<objc2_ui_kit::UIView>),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
        }
    } else if #[cfg(target_vendor = "apple")] {
        compile_error!("Other Apple platforms (like watchOS and tvOS) are not supported yet.");
    } else if #[cfg(target_os = "android")] {
        use jni::objects::JObject;

        #[derive(Clone, Copy)]
        enum BorrowedContainerInner<'a> {
            Android(&'a JObject<'static>),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
        }
    } else {
        #[derive(Clone, Copy)]
        enum BorrowedContainerInner<'a> {
            #[cfg(feature = "qt")]
            Qt(*mut core::ffi::c_void, std::marker::PhantomData<&'a ()>),
            #[cfg(feature = "gtk")]
            Gtk(&'a gtk4::Fixed),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
            #[cfg(not(any(feature = "qt", feature = "gtk", feature = "stub")))]
            Dummy(std::convert::Infallible, std::marker::PhantomData<&'a ()>),
        }
    }
}

/// Raw container handle.
#[derive(Clone, Copy)]
pub struct BorrowedContainer<'a>(BorrowedContainerInner<'a>);

#[allow(unreachable_patterns)]
#[cfg(windows)]
impl<'a> BorrowedContainer<'a> {
    /// Create from Win32 `HWND`.
    ///
    /// # Safety
    ///
    /// * The caller must ensure that `hwnd` is a valid handle for the lifetime
    ///   `'a`.
    /// * `hwnd` must not be null.
    #[cfg(feature = "win32")]
    pub unsafe fn win32(hwnd: windows_sys::Win32::Foundation::HWND) -> Self {
        Self(BorrowedContainerInner::Win32(
            hwnd,
            std::marker::PhantomData,
        ))
    }

    /// Create from WinUI `Canvas`.
    #[cfg(feature = "winui")]
    pub fn winui(container: &'a winui3::Microsoft::UI::Xaml::Controls::Canvas) -> Self {
        Self(BorrowedContainerInner::WinUI(container))
    }

    /// Get Win32 `HWND`.
    #[cfg(feature = "win32")]
    pub fn as_win32(&self) -> windows_sys::Win32::Foundation::HWND {
        match &self.0 {
            BorrowedContainerInner::Win32(hwnd, ..) => *hwnd,
            _ => panic!("unsupported handle type"),
        }
    }

    /// Get WinUI `Canvas`.
    #[cfg(feature = "winui")]
    pub fn as_winui(&self) -> &winui3::Microsoft::UI::Xaml::Controls::Canvas {
        match &self.0 {
            BorrowedContainerInner::WinUI(container) => container,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(target_os = "macos")]
impl<'a> BorrowedContainer<'a> {
    /// Create from `NSView`.
    pub fn app_kit(view: &'a Retained<objc2_app_kit::NSView>) -> Self {
        Self(BorrowedContainerInner::AppKit(view))
    }

    /// Get `NSView`.
    pub fn as_app_kit(&self) -> &'a Retained<objc2_app_kit::NSView> {
        match self.0 {
            BorrowedContainerInner::AppKit(view) => view,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(target_os = "ios")]
impl<'a> BorrowedContainer<'a> {
    /// Create from `UIView`.
    pub fn ui_kit(view: &'a Retained<objc2_ui_kit::UIView>) -> Self {
        Self(BorrowedContainerInner::UIKit(view))
    }

    /// Get `UIView`.
    pub fn as_ui_kit(&self) -> &'a Retained<objc2_ui_kit::UIView> {
        match self.0 {
            BorrowedContainerInner::UIKit(view) => view,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(not(any(windows, target_vendor = "apple", target_os = "android")))]
impl<'a> BorrowedContainer<'a> {
    /// Create from Qt `QWidget`.
    ///
    /// # Safety
    /// The caller must ensure that `widget` is a valid pointer for the lifetime
    /// `'a`.
    #[cfg(feature = "qt")]
    pub unsafe fn qt<T>(widget: *mut T) -> Self {
        Self(BorrowedContainerInner::Qt(
            widget.cast(),
            std::marker::PhantomData,
        ))
    }

    /// Create from Gtk `Fixed`.
    #[cfg(feature = "gtk")]
    pub fn gtk(fixed: &'a gtk4::Fixed) -> Self {
        Self(BorrowedContainerInner::Gtk(fixed))
    }

    /// Get Qt `QWidget`.
    #[cfg(feature = "qt")]
    pub fn as_qt<T>(&self) -> *mut T {
        match &self.0 {
            BorrowedContainerInner::Qt(w, ..) => (*w).cast(),
            _ => panic!("unsupported handle type"),
        }
    }

    /// Get Gtk `Fixed`.
    #[cfg(feature = "gtk")]
    pub fn to_gtk(&self) -> &'a gtk4::Fixed {
        match &self.0 {
            BorrowedContainerInner::Gtk(w) => w,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(target_os = "android")]
impl<'a> BorrowedContainer<'a> {
    /// Create from Android `Container`.
    ///
    /// # Safety
    ///
    /// `j_obj` must be valid `Container`.
    pub unsafe fn android(j_obj: &'a JObject<'static>) -> Self {
        BorrowedContainer(BorrowedContainerInner::Android(j_obj))
    }

    /// Get Android `Container`.
    pub fn to_android(&self) -> &'a JObject<'static> {
        match self.0 {
            BorrowedContainerInner::Android(j_obj) => j_obj,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(feature = "stub")]
impl<'a> BorrowedContainer<'a> {
    /// Create from a headless stub container handle ID.
    pub fn stub(id: usize) -> Self {
        Self(BorrowedContainerInner::Stub(id, std::marker::PhantomData))
    }

    /// Get the headless stub container handle ID. Panics if the handle is not a
    /// stub handle.
    pub fn as_stub(&self) -> usize {
        match self.0 {
            BorrowedContainerInner::Stub(id, ..) => id,
            _ => panic!("unsupported handle type"),
        }
    }
}

/// Trait to borrow the container handle.
pub trait AsContainer {
    /// Get the container handle.
    fn as_container(&self) -> BorrowedContainer<'_>;
}

impl AsContainer for BorrowedContainer<'_> {
    fn as_container(&self) -> BorrowedContainer<'_> {
        *self
    }
}

impl<T: AsContainer + ?Sized> AsContainer for &T {
    #[inline]
    fn as_container(&self) -> BorrowedContainer<'_> {
        T::as_container(self)
    }
}

impl<'a, T: AsContainer + ?Sized> From<&'a T> for BorrowedContainer<'a> {
    fn from(value: &'a T) -> Self {
        value.as_container()
    }
}

#[doc(hidden)]
pub struct MaybeBorrowedContainer<'a>(pub Option<BorrowedContainer<'a>>);

impl<'a, T: Into<BorrowedContainer<'a>>> From<T> for MaybeBorrowedContainer<'a> {
    fn from(value: T) -> Self {
        Self(Some(value.into()))
    }
}

impl<'a, T: Into<BorrowedContainer<'a>>> From<Option<T>> for MaybeBorrowedContainer<'a> {
    fn from(value: Option<T>) -> Self {
        Self(value.map(|v| v.into()))
    }
}

impl From<()> for MaybeBorrowedContainer<'_> {
    fn from(_: ()) -> Self {
        Self(None)
    }
}

#[doc(hidden)]
#[macro_export]
macro_rules! impl_as_container {
    ($t:ty, $inner:ident) => {
        impl $crate::AsContainer for $t {
            fn as_container(&self) -> $crate::BorrowedContainer<'_> {
                self.$inner.as_container()
            }
        }
    };
}
