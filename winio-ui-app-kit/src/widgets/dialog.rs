use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use objc2::{
    DeclaredClass, MainThreadOnly, Message, define_class, msg_send,
    rc::{Allocated, Retained, Weak},
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSButton, NSEvent, NSEventModifierFlags, NSModalSession,
    NSScreen, NSTextView, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSDistributedNotificationCenter, NSNotification, NSObject, NSObjectProtocol,
    NSPoint, NSRect, NSSize, NSString, ns_string,
};
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWindow, BorrowedContainer, BorrowedWidget, BorrowedWindow};
use winio_primitive::{Point, Rect, Size};

use crate::{
    Error, GlobalRuntime, Result, catch, from_cgsize, from_nsstring,
    runtime::{begin_modal_session, end_modal_session},
    to_cgsize, transform_cgrect, transform_rect,
};

#[derive(Debug)]
struct DialogWindowIvars {
    on_cancel: Rc<Callback>,
    on_accept: Rc<Callback>,
    default_button: Rc<RefCell<Option<Weak<NSButton>>>>,
}

define_class! {
    #[unsafe(super(NSWindow))]
    #[name = "WinioDialogWindow"]
    #[ivars = DialogWindowIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct DialogWindow;

    #[allow(non_snake_case)]
    impl DialogWindow {
        #[unsafe(method(cancelOperation:))]
        unsafe fn cancelOperation(&self, _sender: Option<&AnyObject>) {
            let _keep_alive = self.retain();
            self.ivars().on_cancel.clone().signal::<GlobalRuntime>(());
        }

        #[unsafe(method(performKeyEquivalent:))]
        unsafe fn performKeyEquivalent(&self, event: &NSEvent) -> bool {
            let _keep_alive = self.retain();
            let mods = event.modifierFlags();
            let has_shortcut_mod = mods.intersects(
                NSEventModifierFlags::Command
                    | NSEventModifierFlags::Control
                    | NSEventModifierFlags::Option,
            );
            let mut handled = false;
            if !has_shortcut_mod
                && let Some(chars) = event.charactersIgnoringModifiers()
            {
                let s = from_nsstring(&chars);
                if s == "\r" || s == "\x03" {
                    let default_btn = self
                        .ivars()
                        .default_button
                        .borrow()
                        .as_ref()
                        .and_then(Weak::load);
                    let default_enabled = default_btn.as_ref().is_none_or(|b| b.isEnabled());
                    let first = self.firstResponder();
                    let in_multiline = first
                        .as_ref()
                        .and_then(|r| r.downcast_ref::<NSTextView>())
                        .is_some_and(|tv| !tv.isFieldEditor());
                    let in_other_button = first
                        .as_ref()
                        .and_then(|r| r.downcast_ref::<NSButton>())
                        .is_some_and(|btn| {
                            default_btn
                                .as_ref()
                                .is_none_or(|def| !std::ptr::eq(&**def, btn))
                        });
                    if default_enabled && !in_multiline && !in_other_button {
                        self.ivars().on_accept.clone().signal::<GlobalRuntime>(());
                        handled = true;
                    }
                }
            }
            if handled {
                true
            } else {
                unsafe { msg_send![super(self), performKeyEquivalent: event] }
            }
        }
    }
}

#[derive(Debug)]
struct DialogDelegateIvars {
    did_resize: Rc<Callback>,
    did_move: Rc<Callback>,
    should_close: Rc<Callback>,
    defaults_change: Rc<Callback>,
    did_change_backing: Rc<Callback>,
    in_should_close: Cell<bool>,
    dropped_in_should_close: Cell<bool>,
}

impl Default for DialogDelegateIvars {
    fn default() -> Self {
        Self {
            did_resize: Rc::new(Callback::new()),
            did_move: Rc::new(Callback::new()),
            should_close: Rc::new(Callback::new()),
            defaults_change: Rc::new(Callback::new()),
            did_change_backing: Rc::new(Callback::new()),
            in_should_close: Cell::new(false),
            dropped_in_should_close: Cell::new(false),
        }
    }
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioDialogDelegate"]
    #[ivars = DialogDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct DialogDelegate;

    #[allow(non_snake_case)]
    impl DialogDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(DialogDelegateIvars::default());
            unsafe { msg_send![super(this), init] }
        }

        #[unsafe(method(userDefaultsDidChange))]
        unsafe fn userDefaultsDidChange(&self) {
            self.ivars().defaults_change.clone().signal::<GlobalRuntime>(());
        }
    }

    unsafe impl NSObjectProtocol for DialogDelegate {}

    #[allow(non_snake_case)]
    unsafe impl NSWindowDelegate for DialogDelegate {
        #[unsafe(method(windowDidResize:))]
        unsafe fn windowDidResize(&self, _notification: &NSNotification) {
            self.ivars().did_resize.clone().signal::<GlobalRuntime>(());
        }

        #[unsafe(method(windowDidMove:))]
        unsafe fn windowDidMove(&self, _notification: &NSNotification) {
            self.ivars().did_move.clone().signal::<GlobalRuntime>(());
        }

        #[unsafe(method(windowShouldClose:))]
        unsafe fn windowShouldClose(&self, _sender: &NSWindow) -> bool {
            let _keep_alive = self.retain();
            let ivars = self.ivars();
            ivars.in_should_close.set(true);
            ivars.dropped_in_should_close.set(false);
            ivars.should_close.clone().signal::<GlobalRuntime>(());
            ivars.in_should_close.set(false);
            ivars.dropped_in_should_close.get()
        }

        #[unsafe(method(windowDidChangeBackingProperties:))]
        unsafe fn windowDidChangeBackingProperties(&self, _notification: &NSNotification) {
            self.ivars()
                .did_change_backing
                .clone()
                .signal::<GlobalRuntime>(());
        }
    }
}

impl DialogDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}

#[derive(Debug)]
pub struct Dialog {
    wnd: Retained<NSWindow>,
    content_view: Retained<NSView>,
    delegate: Retained<DialogDelegate>,
    owner: Option<Weak<NSWindow>>,
    modal: bool,
    sheet: bool,
    sheet_presented: Cell<bool>,
    modal_session: Cell<Option<NSModalSession>>,
    default_button: Rc<RefCell<Option<Weak<NSButton>>>>,
    on_cancel: Rc<Callback>,
    on_accept: Rc<Callback>,
}

impl Dialog {
    pub fn new(
        owner: Option<BorrowedWindow<'_>>,
        modal: bool,
        resizable: bool,
        sheet: bool,
    ) -> Result<Self> {
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let owner_weak = owner.map(|w| Weak::new(&**w.as_app_kit()));
        let on_cancel = Rc::new(Callback::new());
        let on_accept = Rc::new(Callback::new());
        let default_button = Rc::new(RefCell::new(None));
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(360.0, 240.0));
        let mut mask = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
        if resizable {
            mask |= NSWindowStyleMask::Resizable;
        }

        catch(|| unsafe {
            let this = mtm.alloc::<DialogWindow>().set_ivars(DialogWindowIvars {
                on_cancel: on_cancel.clone(),
                on_accept: on_accept.clone(),
                default_button: default_button.clone(),
            });
            let dlg: Retained<DialogWindow> = msg_send![
                super(this),
                initWithContentRect: frame,
                styleMask: mask,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ];
            let wnd: Retained<NSWindow> = dlg.into_super();

            let delegate = DialogDelegate::new(mtm);
            let del_obj = ProtocolObject::from_ref(&*delegate);
            wnd.setReleasedWhenClosed(false);
            wnd.setDelegate(Some(del_obj));
            wnd.setAcceptsMouseMovedEvents(true);

            NSDistributedNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &delegate,
                sel!(userDefaultsDidChange),
                Some(ns_string!("AppleInterfaceThemeChangedNotification")),
                None,
            );

            let content_view = wnd.contentView().ok_or(Error::NullPointer)?.clone();

            Ok(Self {
                wnd,
                content_view,
                delegate,
                owner: owner_weak,
                modal,
                sheet,
                sheet_presented: Cell::new(false),
                modal_session: Cell::new(None),
                default_button,
                on_cancel,
                on_accept,
            })
        })
        .flatten()
    }

    fn screen(&self) -> Result<Retained<NSScreen>> {
        let mtm = self.wnd.mtm();
        catch(|| {
            self.wnd
                .screen()
                .or_else(|| NSScreen::mainScreen(mtm))
                .or_else(|| NSScreen::screens(mtm).firstObject())
        })?
        .ok_or(Error::NullPointer)
    }

    fn dismiss_presentation(&self) {
        if self.sheet_presented.replace(false) {
            if let Some(owner) = self.owner.as_ref().and_then(Weak::load) {
                let _ = catch(|| owner.endSheet(&self.wnd));
            } else if let Some(parent) = self.wnd.sheetParent() {
                let _ = catch(|| parent.endSheet(&self.wnd));
            }
        }
        if let Some(session) = self.modal_session.take() {
            let _ = catch(|| {
                let app = NSApplication::sharedApplication(self.wnd.mtm());
                end_modal_session(&app, session);
            });
        }
    }

    pub fn is_visible(&self) -> Result<bool> {
        catch(|| self.wnd.isVisible())
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        if v {
            if self.sheet
                && let Some(owner) = self.owner.as_ref().and_then(Weak::load)
            {
                if !self.sheet_presented.get() {
                    self.sheet_presented.set(true);
                    catch(|| {
                        owner.beginSheet_completionHandler(&self.wnd, None);
                    })?;
                }
            } else if self.modal {
                if self.modal_session.get().is_none() {
                    let session = catch(|| {
                        let app = NSApplication::sharedApplication(self.wnd.mtm());
                        begin_modal_session(&app, &self.wnd)
                    })?;
                    self.modal_session.set(Some(session));
                }
            } else {
                catch(|| {
                    self.wnd.makeKeyAndOrderFront(None);
                })?;
            }
        } else {
            self.dismiss_presentation();
            catch(|| {
                self.wnd.orderOut(None);
            })?;
        }
        Ok(())
    }

    pub fn loc(&self) -> Result<Point> {
        catch(|| {
            let frame = self.wnd.frame();
            let screen_frame = self.screen()?.frame();
            Ok(transform_cgrect(from_cgsize(screen_frame.size), frame).origin)
        })
        .flatten()
    }

    pub fn set_loc(&mut self, p: Point) -> Result<()> {
        catch(|| {
            let frame = self.wnd.frame();
            let screen_frame = self.screen()?.frame();
            let frame = transform_rect(
                from_cgsize(screen_frame.size),
                Rect::new(p, from_cgsize(frame.size)),
            );
            self.wnd.setFrame_display(frame, true);
            Ok(())
        })
        .flatten()
    }

    pub fn size(&self) -> Result<Size> {
        catch(|| from_cgsize(self.wnd.frame().size))
    }

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        catch(|| {
            let mut frame = self.wnd.frame();
            let ydiff = v.height - frame.size.height;
            frame.size = to_cgsize(v);
            frame.origin.y -= ydiff;
            self.wnd.setFrame_display(frame, true);
        })
    }

    pub fn client_size(&self) -> Result<Size> {
        catch(|| from_cgsize(self.content_view.frame().size))
    }

    pub fn scale_factor(&self) -> Result<f64> {
        catch(|| {
            let s = self.wnd.backingScaleFactor();
            if s.is_finite() && s > 0.0 { s } else { 1.0 }
        })
    }

    pub fn text(&self) -> Result<String> {
        catch(|| from_nsstring(&self.wnd.title()))
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        catch(|| self.wnd.setTitle(&NSString::from_str(s.as_ref())))
    }

    pub fn grab_png(&mut self, path: &std::path::Path) -> Result<bool> {
        crate::widgets::grab_nswindow_png(&self.wnd, path)
    }

    pub fn set_default_button(&mut self, button: Option<BorrowedWidget<'_>>) -> Result<()> {
        if let Some(prev) = self
            .default_button
            .borrow_mut()
            .take()
            .and_then(|w| w.load())
        {
            let _ = catch(|| prev.setKeyEquivalent(ns_string!("")));
        }
        if let Some(button) = button
            && let Some(ns_btn) = button.as_app_kit().downcast_ref::<NSButton>()
        {
            catch(|| ns_btn.setKeyEquivalent(ns_string!("\r")))?;
            *self.default_button.borrow_mut() = Some(Weak::new(ns_btn));
        }
        Ok(())
    }

    pub fn center_on_owner(&mut self) -> Result<()> {
        catch(|| {
            if let Some(owner) = self.owner.as_ref().and_then(Weak::load) {
                let owner_frame = owner.frame();
                let mut frame = self.wnd.frame();
                frame.origin.x =
                    owner_frame.origin.x + (owner_frame.size.width - frame.size.width) * 0.5;
                frame.origin.y =
                    owner_frame.origin.y + (owner_frame.size.height - frame.size.height) * 0.5;
                if let Some(screen) = owner.screen().or_else(|| self.wnd.screen()) {
                    let vis = screen.visibleFrame();
                    let max_x =
                        (vis.origin.x + vis.size.width - frame.size.width).max(vis.origin.x);
                    let max_y =
                        (vis.origin.y + vis.size.height - frame.size.height).max(vis.origin.y);
                    frame.origin.x = frame.origin.x.clamp(vis.origin.x, max_x);
                    frame.origin.y = frame.origin.y.clamp(vis.origin.y, max_y);
                }
                self.wnd.setFrame_display(frame, true);
            } else {
                self.wnd.center();
            }
        })
    }

    pub async fn wait_size(&self) {
        self.delegate.ivars().did_resize.wait().await
    }

    pub async fn wait_move(&self) {
        self.delegate.ivars().did_move.wait().await
    }

    pub async fn wait_close(&self) {
        self.delegate.ivars().should_close.wait().await
    }

    pub async fn wait_accept(&self) {
        self.on_accept.wait().await
    }

    pub async fn wait_cancel(&self) {
        self.on_cancel.wait().await
    }

    pub async fn wait_theme_changed(&self) {
        self.delegate.ivars().defaults_change.wait().await
    }

    pub async fn wait_scale_factor_changed(&self) {
        self.delegate.ivars().did_change_backing.wait().await
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.dismiss_presentation();
        let _ = catch(|| unsafe {
            NSDistributedNotificationCenter::defaultCenter().removeObserver(&self.delegate);
        });
        let in_should_close = self.delegate.ivars().in_should_close.get();
        let _ = catch(|| {
            self.wnd.setDelegate(None);
            if in_should_close {
                self.delegate.ivars().dropped_in_should_close.set(true);
                self.wnd.orderOut(None);
            } else {
                self.wnd.close();
            }
        });
    }
}

impl AsWindow for Dialog {
    fn as_window(&self) -> BorrowedWindow<'_> {
        BorrowedWindow::app_kit(&self.wnd)
    }
}

impl AsContainer for Dialog {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::app_kit(&self.content_view)
    }
}

pub fn app_grab_active_dialog_png(path: &std::path::Path) -> Result<bool> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let target = catch(|| {
        let app = NSApplication::sharedApplication(mtm);
        if let Some(modal) = app.modalWindow()
            && modal.isVisible()
        {
            return Some(modal);
        }
        let ordered = app.orderedWindows();
        for wnd in ordered.iter() {
            if wnd.isVisible() && wnd.downcast_ref::<DialogWindow>().is_some() {
                return Some(wnd);
            }
        }
        None
    })?;
    match target {
        Some(wnd) => crate::widgets::grab_nswindow_png(&wnd, path),
        None => Ok(false),
    }
}
