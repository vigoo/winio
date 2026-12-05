use std::rc::Rc;

use gtk4::{glib::Propagation, prelude::*};
use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWindow, BorrowedContainer, BorrowedWindow};
use winio_primitive::{Color, ColorTheme, Point, Size, SystemColors};

use crate::{GlobalRuntime, Result, Widget};

#[derive(Debug)]
pub struct Window {
    on_size: Rc<Callback<()>>,
    on_close: Rc<Callback<()>>,
    on_theme: Rc<Callback<()>>,
    on_scale: Rc<Callback<()>>,
    window: gtk4::Window,
    swindow: gtk4::ScrolledWindow,
    fixed: gtk4::Fixed,
    #[allow(unused)]
    settings: gtk4::Settings,
}

impl Window {
    pub fn new() -> Result<Self> {
        let window = gtk4::Window::new();

        set_color_theme(&window);

        let swindow = gtk4::ScrolledWindow::new();
        swindow.set_hscrollbar_policy(gtk4::PolicyType::External);
        swindow.set_vscrollbar_policy(gtk4::PolicyType::External);
        swindow.set_vexpand(true);
        let fixed = gtk4::Fixed::new();
        // The content is a vertical box so that a menu bar can sit above the
        // scrolled window that hosts the widgets.
        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        content.append(&swindow);
        window.set_child(Some(&content));
        swindow.set_child(Some(&fixed));

        let on_size = Rc::new(Callback::new());
        let on_close = Rc::new(Callback::new());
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
        let settings = gtk4::Settings::for_display(&WidgetExt::display(&window));
        settings.connect_closure("notify::gtk-theme-name", true, {
            let on_theme = on_theme.clone();
            let window = window.clone();
            gtk4::glib::RustClosure::new_local(move |_| {
                set_color_theme(&window);
                on_theme.signal::<GlobalRuntime>(());
                None
            })
        });
        settings.connect_closure("notify::gtk-application-prefer-dark-theme", true, {
            let on_theme = on_theme.clone();
            let window = window.clone();
            gtk4::glib::RustClosure::new_local(move |_| {
                set_color_theme(&window);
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
            on_theme,
            on_scale,
            window,
            swindow,
            fixed,
            settings,
        })
    }

    pub fn is_visible(&self) -> Result<bool> {
        Ok(self.window.get_visible())
    }

    pub fn set_visible(&self, v: bool) -> Result<()> {
        if v {
            self.window.present();
        } else {
            self.window.set_visible(v);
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
        self.window.set_default_size(s.width as _, s.height as _);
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
        grab_gtk_window_png(&self.window, path)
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

    pub async fn wait_theme_changed(&self) {
        self.on_theme.wait().await
    }

    pub async fn wait_scale_factor_changed(&self) {
        self.on_scale.wait().await
    }
}

impl AsWindow for Window {
    fn as_window(&self) -> BorrowedWindow<'_> {
        BorrowedWindow::gtk(&self.window)
    }
}

impl AsContainer for Window {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::gtk(&self.fixed)
    }
}

#[inline]
fn rgba_to_color(c: gtk4::gdk::RGBA) -> Color {
    Color::new(
        (c.red().clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.green().clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.blue().clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.alpha().clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

#[inline]
fn blend_color(a: Color, b: Color, weight_a: u16, weight_b: u16) -> Color {
    let total = (weight_a + weight_b) as u32;
    Color::new(
        ((a.r as u32 * weight_a as u32 + b.r as u32 * weight_b as u32) / total) as u8,
        ((a.g as u32 * weight_a as u32 + b.g as u32 * weight_b as u32) / total) as u8,
        ((a.b as u32 * weight_a as u32 + b.b as u32 * weight_b as u32) / total) as u8,
        0xFF,
    )
}

fn set_color_theme(w: &gtk4::Window) {
    let color = w.color();
    let brightness = color.red() * 0.299 + color.green() * 0.587 + color.blue() * 0.114;
    let theme = if brightness > 0.5 {
        ColorTheme::Dark
    } else {
        ColorTheme::Light
    };
    super::COLOR_THEME.set(Some(theme));

    #[allow(deprecated)]
    let ctx = w.style_context();
    #[allow(deprecated)]
    let lookup = |name: &str| ctx.lookup_color(name).map(rgba_to_color);

    let accent = lookup("accent_bg_color")
        .or_else(|| lookup("theme_selected_bg_color"))
        .unwrap_or(Color::new(0x35, 0x84, 0xE4, 0xFF));
    let mut colors = match theme {
        ColorTheme::Dark => SystemColors::dark_default(accent),
        _ => SystemColors::light_default(accent),
    };
    if let Some(c) = lookup("window_bg_color").or_else(|| lookup("theme_bg_color")) {
        colors.window_background = c;
    }
    if let Some(c) = lookup("view_bg_color").or_else(|| lookup("theme_base_color")) {
        colors.control_background = c;
    }
    colors.text = lookup("window_fg_color")
        .or_else(|| lookup("theme_fg_color"))
        .unwrap_or_else(|| rgba_to_color(color));
    colors.secondary_text = blend_color(colors.text, colors.window_background, 2, 1);
    if let Some(c) = lookup("insensitive_fg_color") {
        colors.disabled_text = c;
    }
    if let Some(c) = lookup("theme_selected_bg_color").or_else(|| lookup("accent_bg_color")) {
        colors.selection_background = c;
    }
    if let Some(c) = lookup("theme_selected_fg_color").or_else(|| lookup("accent_fg_color")) {
        colors.selection_text = c;
    }
    if let Some(c) = lookup("borders") {
        colors.border = c;
        colors.separator = c;
    }
    super::SYSTEM_COLORS.set(Some(colors));
}

#[derive(Debug)]
pub struct View {
    fixed: gtk4::Fixed,
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl View {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let fixed = gtk4::Fixed::new();
        let handle = Widget::new(parent, unsafe { fixed.clone().unsafe_cast() })?;
        Ok(Self { fixed, handle })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()>;
}

winio_handle::impl_as_widget!(View, handle);

impl AsContainer for View {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::gtk(&self.fixed)
    }
}

pub(crate) fn grab_gtk_window_png(window: &gtk4::Window, path: &std::path::Path) -> Result<bool> {
    if !window.is_visible() {
        return Ok(false);
    }
    let w = window.width();
    let h = window.height();
    if w <= 0 || h <= 0 {
        return Ok(false);
    }
    let paintable = gtk4::WidgetPaintable::new(Some(window));
    let snapshot = gtk4::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(w), f64::from(h));
    let Some(node) = snapshot.to_node() else {
        return Ok(false);
    };
    let Some(renderer) = window.renderer() else {
        return Ok(false);
    };
    let bounds = gtk4::graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
    let texture = renderer.render_texture(&node, Some(&bounds));
    texture.save_to_png(path)?;
    Ok(true)
}

pub fn app_grab_active_dialog_png(path: &std::path::Path) -> Result<bool> {
    let toplevels = gtk4::Window::toplevels();
    let count = toplevels.n_items();
    for i in (0..count).rev() {
        if let Some(obj) = toplevels.item(i)
            && let Ok(win) = obj.downcast::<gtk4::Window>()
            && win.is_visible()
            && (win.is_modal() || win.transient_for().is_some())
        {
            return grab_gtk_window_png(&win, path);
        }
    }
    Ok(false)
}
