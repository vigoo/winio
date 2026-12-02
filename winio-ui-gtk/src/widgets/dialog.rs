use std::rc::Rc;

use gtk4::{
    gdk,
    glib::{Propagation, SignalHandlerId, WeakRef},
    prelude::*,
};
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWindow, BorrowedContainer, BorrowedWidget, BorrowedWindow};
use winio_primitive::{Point, Size};

use crate::{GlobalRuntime, Result};

#[derive(Debug)]
pub struct Dialog {
    on_size: Rc<Callback<()>>,
    on_close: Rc<Callback<()>>,
    on_accept: Rc<Callback<()>>,
    on_cancel: Rc<Callback<()>>,
    on_theme: Rc<Callback<()>>,
    on_scale: Rc<Callback<()>>,
    window: gtk4::Window,
    swindow: gtk4::ScrolledWindow,
    fixed: gtk4::Fixed,
    default_button: WeakRef<gtk4::Widget>,
    settings: gtk4::Settings,
    theme_handlers: Vec<SignalHandlerId>,
}

impl Dialog {
    pub fn new(
        owner: Option<BorrowedWindow<'_>>,
        modal: bool,
        resizable: bool,
        _sheet: bool,
    ) -> Result<Self> {
        let window = gtk4::Window::new();
        window.set_modal(modal);
        window.set_resizable(resizable);
        window.set_hide_on_close(true);
        if let Some(owner) = owner {
            window.set_transient_for(Some(owner.to_gtk()));
        }

        let swindow = gtk4::ScrolledWindow::new();
        swindow.set_hscrollbar_policy(gtk4::PolicyType::External);
        swindow.set_vscrollbar_policy(gtk4::PolicyType::External);
        swindow.set_vexpand(true);
        let fixed = gtk4::Fixed::new();
        // Wrap in a vertical `gtk4::Box` matching `Window` so `Popover`
        // parenting to `window.child()` gets a container with a layout manager.
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        content.append(&swindow);
        window.set_child(Some(&content));
        swindow.set_child(Some(&fixed));

        let on_size = Rc::new(Callback::new());
        let on_close = Rc::new(Callback::new());
        let on_accept = Rc::new(Callback::new());
        let on_cancel = Rc::new(Callback::new());
        let on_theme = Rc::new(Callback::new());
        let on_scale = Rc::new(Callback::new());

        window.connect_default_width_notify({
            let on_size = on_size.clone();
            move |_| {
                on_size.signal::<GlobalRuntime>(());
            }
        });
        window.connect_default_height_notify({
            let on_size = on_size.clone();
            move |_| {
                on_size.signal::<GlobalRuntime>(());
            }
        });
        window.connect_state_flags_changed({
            let on_size = on_size.clone();
            move |_, _| {
                on_size.signal::<GlobalRuntime>(());
            }
        });
        window.connect_close_request({
            let on_close = on_close.clone();
            move |_| {
                on_close.signal::<GlobalRuntime>(());
                Propagation::Stop
            }
        });

        let key_controller = gtk4::EventControllerKey::new();
        key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
        key_controller.connect_key_pressed({
            let window_weak = window.downgrade();
            let on_accept = on_accept.clone();
            let on_cancel = on_cancel.clone();
            move |_, key, _, state| {
                let Some(win) = window_weak.upgrade() else {
                    return Propagation::Proceed;
                };
                let focus = gtk4::prelude::GtkWindowExt::focus(&win);
                // Let active popovers (e.g. `GtkDropDown`, `MenuButton`,
                // `Popover`) consume Escape and Enter before the dialog.
                let in_popover = focus.as_ref().is_some_and(|w| {
                    w.is::<gtk4::Popover>() || w.ancestor(gtk4::Popover::static_type()).is_some()
                });
                if in_popover {
                    return Propagation::Proceed;
                }
                if key == gdk::Key::Escape {
                    on_cancel.signal::<GlobalRuntime>(());
                    return Propagation::Stop;
                }
                let has_shortcut_mod = state.intersects(
                    gdk::ModifierType::CONTROL_MASK
                        | gdk::ModifierType::ALT_MASK
                        | gdk::ModifierType::SUPER_MASK,
                );
                if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) && !has_shortcut_mod {
                    let in_multiline = focus.as_ref().is_some_and(|w| {
                        w.is::<gtk4::TextView>()
                            || w.ancestor(gtk4::TextView::static_type()).is_some()
                    });
                    let default_widget = win.default_widget();
                    let focused_button = focus.as_ref().and_then(|w| {
                        if w.is::<gtk4::Button>() {
                            Some(w.clone())
                        } else {
                            w.ancestor(gtk4::Button::static_type())
                        }
                    });
                    let in_other_button = focused_button
                        .as_ref()
                        .is_some_and(|b| default_widget.as_ref() != Some(b));
                    let in_other_control = focus.as_ref().is_some_and(|w| {
                        w.is::<gtk4::CheckButton>()
                            || w.ancestor(gtk4::CheckButton::static_type()).is_some()
                            || w.is::<gtk4::DropDown>()
                            || w.ancestor(gtk4::DropDown::static_type()).is_some()
                            || w.is::<gtk4::MenuButton>()
                            || w.ancestor(gtk4::MenuButton::static_type()).is_some()
                    });
                    let default_enabled = default_widget.as_ref().is_none_or(|w| w.is_sensitive());
                    if !in_multiline && !in_other_button && !in_other_control && default_enabled {
                        on_accept.signal::<GlobalRuntime>(());
                        return Propagation::Stop;
                    }
                }
                Propagation::Proceed
            }
        });
        window.add_controller(key_controller);

        let settings = gtk4::Settings::for_display(&WidgetExt::display(&window));
        let h1 = settings.connect_closure("notify::gtk-theme-name", true, {
            let on_theme = on_theme.clone();
            gtk4::glib::RustClosure::new_local(move |_| {
                on_theme.signal::<GlobalRuntime>(());
                None
            })
        });
        let h2 = settings.connect_closure("notify::gtk-application-prefer-dark-theme", true, {
            let on_theme = on_theme.clone();
            gtk4::glib::RustClosure::new_local(move |_| {
                on_theme.signal::<GlobalRuntime>(());
                None
            })
        });

        window.connect_scale_factor_notify({
            let on_scale = on_scale.clone();
            move |_| {
                on_scale.signal::<GlobalRuntime>(());
            }
        });
        window.connect_realize({
            let on_scale = on_scale.clone();
            move |w| {
                on_scale.signal::<GlobalRuntime>(());
                if let Some(surface) = w.surface() {
                    let on_scale = on_scale.clone();
                    surface.connect_scale_notify(move |_| {
                        on_scale.signal::<GlobalRuntime>(());
                    });
                }
            }
        });

        Ok(Self {
            on_size,
            on_close,
            on_accept,
            on_cancel,
            on_theme,
            on_scale,
            window,
            swindow,
            fixed,
            default_button: WeakRef::new(),
            settings,
            theme_handlers: vec![h1, h2],
        })
    }

    pub fn is_visible(&self) -> Result<bool> {
        Ok(self.window.get_visible())
    }

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        if v {
            self.window.present();
        } else {
            self.window.set_visible(false);
        }
        Ok(())
    }

    pub fn loc(&self) -> Result<Point> {
        Ok(Point::zero())
    }

    pub fn set_loc(&mut self, _p: Point) -> Result<()> {
        Ok(())
    }

    pub fn size(&self) -> Result<Size> {
        let mut width = self.window.width();
        if width == 0 {
            width = self.window.default_width();
        }
        let mut height = self.window.height();
        if height == 0 {
            height = self.window.default_height();
        }
        Ok(Size::new(width as _, height as _))
    }

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.window
            .set_default_size(s.width.round() as _, s.height.round() as _);
        if !self.window.is_resizable() {
            self.swindow
                .set_size_request(s.width.round() as _, s.height.round() as _);
        }
        Ok(())
    }

    pub fn client_size(&self) -> Result<Size> {
        let mut width = self.swindow.width();
        if width == 0 {
            width = self.window.default_width();
        }
        let mut height = self.swindow.height();
        if height == 0 {
            height = self.window.default_height();
        }
        Ok(Size::new(width as _, height as _))
    }

    pub fn scale_factor(&self) -> Result<f64> {
        let scale = self
            .window
            .surface()
            .map(|s| s.scale())
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or_else(|| self.window.scale_factor().max(1) as f64);
        Ok(scale)
    }

    pub fn text(&self) -> Result<String> {
        Ok(self
            .window
            .title()
            .map(|s| s.to_string())
            .unwrap_or_default())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        self.window.set_title(Some(s.as_ref()));
        Ok(())
    }

    pub fn grab_png(&mut self, path: &std::path::Path) -> Result<bool> {
        crate::widgets::grab_gtk_window_png(&self.window, path)
    }

    pub fn set_default_button(&mut self, button: Option<BorrowedWidget<'_>>) -> Result<()> {
        if let Some(prev) = self.default_button.upgrade() {
            prev.remove_css_class("suggested-action");
        }
        match button {
            Some(btn) => {
                let widget = btn.to_gtk();
                widget.add_css_class("suggested-action");
                self.window.set_default_widget(Some(widget));
                self.default_button.set(Some(widget));
            }
            None => {
                self.window.set_default_widget(gtk4::Widget::NONE);
                self.default_button.set(None::<&gtk4::Widget>);
            }
        }
        Ok(())
    }

    pub fn center_on_owner(&mut self) -> Result<()> {
        // GTK 4 / Wayland positions transient modal windows over their parent
        // automatically.
        Ok(())
    }

    pub async fn wait_size(&self) {
        self.on_size.wait().await
    }

    pub async fn wait_move(&self) {
        std::future::pending().await
    }

    pub async fn wait_close(&self) {
        self.on_close.wait().await
    }

    pub async fn wait_accept(&self) {
        self.on_accept.wait().await
    }

    pub async fn wait_cancel(&self) {
        self.on_cancel.wait().await
    }

    pub async fn wait_theme_changed(&self) {
        self.on_theme.wait().await
    }

    pub async fn wait_scale_factor_changed(&self) {
        self.on_scale.wait().await
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        for id in self.theme_handlers.drain(..) {
            self.settings.disconnect(id);
        }
        self.window.set_visible(false);
        // Defer `destroy()` so dropping `Dialog` synchronously inside a GTK
        // signal handler (e.g. `key-pressed`, `close-request`, or button
        // `clicked`) never tears down the `GtkWindow` mid-dispatch.
        let win = self.window.clone();
        gtk4::glib::idle_add_local_once(move || {
            win.destroy();
        });
    }
}

impl AsWindow for Dialog {
    fn as_window(&self) -> BorrowedWindow<'_> {
        BorrowedWindow::gtk(&self.window)
    }
}

impl AsContainer for Dialog {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::gtk(&self.fixed)
    }
}
