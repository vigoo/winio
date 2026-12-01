cfg_if::cfg_if! {
    if #[cfg(windows)] {
        #[derive(Clone, Copy)]
        enum BorrowedMenuItemInner<'a> {
            #[cfg(feature = "win32")]
            Win32(windows_sys::Win32::UI::WindowsAndMessaging::HMENU, u32, std::marker::PhantomData<&'a ()>),
            #[cfg(feature = "winui")]
            WinUI(&'a winui3::Microsoft::UI::Xaml::Controls::MenuFlyoutItemBase),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
            #[cfg(not(any(feature = "win32", feature = "winui", feature = "stub")))]
            Dummy(std::marker::PhantomData<&'a ()>),
        }
    } else if #[cfg(target_os = "macos")] {
        use objc2::rc::Retained;

        #[derive(Clone, Copy)]
        enum BorrowedMenuItemInner<'a> {
            AppKit(&'a Retained<objc2_app_kit::NSMenuItem>),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
        }
    } else if #[cfg(target_os = "ios")] {
        #[derive(Clone, Copy)]
        enum BorrowedMenuItemInner<'a> {
            UIKit(usize, std::marker::PhantomData<&'a ()>),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
        }
    } else if #[cfg(target_os = "android")] {
        use jni::objects::JObject;

        #[derive(Clone, Copy)]
        enum BorrowedMenuItemInner<'a> {
            Android(&'a JObject<'static>),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
        }
    } else {
        #[derive(Clone, Copy)]
        enum BorrowedMenuItemInner<'a> {
            #[cfg(feature = "qt")]
            Qt(*mut core::ffi::c_void, std::marker::PhantomData<&'a ()>),
            #[cfg(feature = "gtk")]
            Gtk(&'a gtk4::gio::MenuItem),
            #[cfg(feature = "stub")]
            Stub(usize, std::marker::PhantomData<&'a ()>),
            #[cfg(not(any(feature = "qt", feature = "gtk", feature = "stub")))]
            Dummy(std::marker::PhantomData<&'a ()>),
        }
    }
}

/// Raw menu item handle.
#[derive(Clone, Copy)]
pub struct BorrowedMenuItem<'a>(BorrowedMenuItemInner<'a>);

#[allow(unreachable_patterns)]
#[cfg(windows)]
impl<'a> BorrowedMenuItem<'a> {
    /// Create from Win32 `HMENU`.
    ///
    /// # Safety
    ///
    /// * The caller must ensure that `hmenu` is a valid handle for the lifetime
    ///   `'a`.
    /// * `hmenu` must not be null.
    #[cfg(feature = "win32")]
    pub unsafe fn win32(
        hmenu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
        id: u32,
    ) -> Self {
        Self(BorrowedMenuItemInner::Win32(
            hmenu,
            id,
            std::marker::PhantomData,
        ))
    }

    /// Create from WinUI `MenuFlyoutItemBase`.
    #[cfg(feature = "winui")]
    pub fn winui(menu_item: &'a winui3::Microsoft::UI::Xaml::Controls::MenuFlyoutItemBase) -> Self {
        Self(BorrowedMenuItemInner::WinUI(menu_item))
    }

    /// Get the Win32 `HMENU` handle. Panic if the handle is not Win32.
    #[cfg(feature = "win32")]
    pub fn as_win32(&self) -> (windows_sys::Win32::UI::WindowsAndMessaging::HMENU, u32) {
        match self.0 {
            BorrowedMenuItemInner::Win32(hmenu, id, ..) => (hmenu, id),
            _ => panic!("unsupported handle type"),
        }
    }

    /// Get the WinUI `MenuFlyoutItemBase`. Panic if the handle is not WinUI.
    #[cfg(feature = "winui")]
    pub fn as_winui(&self) -> &'a winui3::Microsoft::UI::Xaml::Controls::MenuFlyoutItemBase {
        match self.0 {
            BorrowedMenuItemInner::WinUI(menu_item) => menu_item,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(target_os = "macos")]
impl<'a> BorrowedMenuItem<'a> {
    /// Create from `NSMenuItem`.
    pub fn app_kit(menu_item: &'a Retained<objc2_app_kit::NSMenuItem>) -> Self {
        Self(BorrowedMenuItemInner::AppKit(menu_item))
    }

    /// Get `NSMenuItem`.
    pub fn as_app_kit(&self) -> &'a Retained<objc2_app_kit::NSMenuItem> {
        match self.0 {
            BorrowedMenuItemInner::AppKit(menu_item) => menu_item,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(target_os = "ios")]
impl<'a> BorrowedMenuItem<'a> {
    /// Create from the key of a node of the UIKit menu tree.
    pub fn ui_kit(key: usize) -> Self {
        Self(BorrowedMenuItemInner::UIKit(key, std::marker::PhantomData))
    }

    /// Get the key of the node of the UIKit menu tree.
    pub fn as_ui_kit(&self) -> usize {
        match self.0 {
            BorrowedMenuItemInner::UIKit(key, ..) => key,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(target_os = "android")]
impl<'a> BorrowedMenuItem<'a> {
    /// Create from Android `MenuItem`.
    ///
    /// # Safety
    ///
    /// `j_obj` must be a valid `android.view.MenuItem`.
    pub unsafe fn android(j_obj: &'a JObject<'static>) -> Self {
        Self(BorrowedMenuItemInner::Android(j_obj))
    }

    /// Get Android `MenuItem`.
    pub fn to_android(&self) -> &'a JObject<'static> {
        match self.0 {
            BorrowedMenuItemInner::Android(j_obj) => j_obj,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(feature = "stub")]
impl<'a> BorrowedMenuItem<'a> {
    /// Create from a headless stub menu item handle ID.
    pub fn stub(id: usize) -> Self {
        Self(BorrowedMenuItemInner::Stub(id, std::marker::PhantomData))
    }

    /// Get the headless stub menu item handle ID. Panics if the handle is not a
    /// stub handle.
    pub fn as_stub(&self) -> usize {
        match self.0 {
            BorrowedMenuItemInner::Stub(id, ..) => id,
            _ => panic!("unsupported handle type"),
        }
    }
}

#[allow(unreachable_patterns)]
#[cfg(not(any(windows, target_vendor = "apple", target_os = "android")))]
impl<'a> BorrowedMenuItem<'a> {
    /// Create from Qt `QAction`.
    ///
    /// # Safety
    /// The caller must ensure that `action` is a valid pointer for the lifetime
    /// `'a`.
    #[cfg(feature = "qt")]
    pub unsafe fn qt<T>(action: *mut T) -> Self {
        Self(BorrowedMenuItemInner::Qt(
            action.cast(),
            std::marker::PhantomData,
        ))
    }

    /// Create from Gtk `gio::MenuItem`.
    #[cfg(feature = "gtk")]
    pub fn gtk(menu_item: &'a gtk4::gio::MenuItem) -> Self {
        Self(BorrowedMenuItemInner::Gtk(menu_item))
    }

    /// Get Qt `QAction`.
    #[cfg(feature = "qt")]
    pub fn as_qt<T>(&self) -> *mut T {
        match &self.0 {
            BorrowedMenuItemInner::Qt(a, ..) => (*a).cast(),
            _ => panic!("unsupported handle type"),
        }
    }

    /// Get Gtk `gio::MenuItem`.
    #[cfg(feature = "gtk")]
    pub fn to_gtk(&self) -> &'a gtk4::gio::MenuItem {
        match &self.0 {
            BorrowedMenuItemInner::Gtk(w) => w,
            _ => panic!("unsupported handle type"),
        }
    }
}

/// Trait to borrow the menu item handle.
pub trait AsMenuItem {
    /// Get the menu item handle.
    fn as_menu_item(&self) -> BorrowedMenuItem<'_>;
}

impl AsMenuItem for BorrowedMenuItem<'_> {
    fn as_menu_item(&self) -> BorrowedMenuItem<'_> {
        *self
    }
}

impl<T: AsMenuItem + ?Sized> AsMenuItem for &T {
    fn as_menu_item(&self) -> BorrowedMenuItem<'_> {
        (*self).as_menu_item()
    }
}

impl<'a, T: AsMenuItem + ?Sized> From<&'a T> for BorrowedMenuItem<'a> {
    fn from(value: &'a T) -> Self {
        value.as_menu_item()
    }
}

#[doc(hidden)]
#[macro_export]
macro_rules! impl_as_menu_item {
    ($t:ty, $inner:ident) => {
        impl $crate::AsMenuItem for $t {
            fn as_menu_item(&self) -> $crate::BorrowedMenuItem<'_> {
                self.$inner.as_menu_item()
            }
        }
    };
}
