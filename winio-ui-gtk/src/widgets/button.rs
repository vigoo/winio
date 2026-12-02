use std::{cell::Cell, rc::Rc};

use gtk4::{
    glib::object::Cast,
    prelude::{BoxExt, ButtonExt, ToggleButtonExt, WidgetExt},
};
use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWidget};
use winio_primitive::{Measurement, Point, Size};

use crate::{GlobalRuntime, Image, Result, widgets::Widget};

#[derive(Debug)]
pub struct Button {
    on_click: Rc<Callback<()>>,
    image: gtk4::Picture,
    label: gtk4::Label,
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Button {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let widget = gtk4::Button::new();
        let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        content.set_halign(gtk4::Align::Center);
        content.set_valign(gtk4::Align::Center);
        content.set_hexpand(false);
        content.set_vexpand(false);
        let image = gtk4::Picture::new();
        image.set_visible(false);
        let label = gtk4::Label::new(None);
        label.set_visible(false);
        content.append(&image);
        content.append(&label);
        widget.set_child(Some(&content));
        let handle = Widget::new(parent, unsafe { widget.clone().unsafe_cast() })?;
        let on_click = Rc::new(Callback::new());
        widget.connect_clicked({
            let on_click = on_click.clone();
            move |_| {
                on_click.signal::<GlobalRuntime>(());
            }
        });
        Ok(Self {
            on_click,
            image,
            label,
            handle,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn text(&self) -> Result<String> {
        Ok(self.label.text().to_string())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        let s = s.as_ref();
        self.label.set_text(s);
        self.label.set_visible(!s.is_empty());
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        match icon {
            Some(icon) => {
                self.image.set_paintable(Some(icon.texture()));
                self.image.set_visible(true);
            }
            None => {
                self.image.set_paintable(gtk4::gdk::Paintable::NONE);
                self.image.set_visible(false);
            }
        }
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn set_style(&mut self, style: winio_primitive::ButtonStyle) -> Result<()> {
        apply_button_style(self.handle.as_widget().to_gtk(), style);
        self.handle.reset_measurement();
        Ok(())
    }

    pub async fn wait_click(&self) {
        self.on_click.wait().await
    }
}

winio_handle::impl_as_widget!(Button, handle);

#[derive(Debug)]
pub struct ToggleButton {
    widget: gtk4::ToggleButton,
    on_click: Rc<Callback<()>>,
    programmatic: Rc<Cell<bool>>,
    image: gtk4::Picture,
    label: gtk4::Label,
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl ToggleButton {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let widget = gtk4::ToggleButton::new();
        let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        content.set_halign(gtk4::Align::Center);
        content.set_valign(gtk4::Align::Center);
        content.set_hexpand(false);
        content.set_vexpand(false);
        let image = gtk4::Picture::new();
        image.set_visible(false);
        let label = gtk4::Label::new(None);
        label.set_visible(false);
        content.append(&image);
        content.append(&label);
        widget.set_child(Some(&content));
        let handle = Widget::new(parent, unsafe { widget.clone().unsafe_cast() })?;
        let on_click = Rc::new(Callback::new());
        let programmatic = Rc::new(Cell::new(false));
        widget.connect_toggled({
            let on_click = on_click.clone();
            let programmatic = programmatic.clone();
            move |_| {
                if !programmatic.get() {
                    on_click.signal::<GlobalRuntime>(());
                }
            }
        });
        Ok(Self {
            widget,
            on_click,
            programmatic,
            image,
            label,
            handle,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn text(&self) -> Result<String> {
        Ok(self.label.text().to_string())
    }

    pub fn set_text(&mut self, s: impl AsRef<str>) -> Result<()> {
        let s = s.as_ref();
        self.label.set_text(s);
        self.label.set_visible(!s.is_empty());
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn set_icon(&mut self, icon: Option<&Image>) -> Result<()> {
        match icon {
            Some(icon) => {
                self.image.set_paintable(Some(icon.texture()));
                self.image.set_visible(true);
            }
            None => {
                self.image.set_paintable(gtk4::gdk::Paintable::NONE);
                self.image.set_visible(false);
            }
        }
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn set_style(&mut self, style: winio_primitive::ButtonStyle) -> Result<()> {
        apply_button_style(self.handle.as_widget().to_gtk(), style);
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn is_checked(&self) -> Result<bool> {
        Ok(self.widget.is_active())
    }

    pub fn set_checked(&mut self, v: bool) -> Result<()> {
        self.programmatic.set(true);
        self.widget.set_active(v);
        self.programmatic.set(false);
        Ok(())
    }

    pub async fn wait_click(&self) {
        self.on_click.wait().await
    }
}

winio_handle::impl_as_widget!(ToggleButton, handle);

fn ensure_button_style_css() {
    thread_local! {
        static INSTALLED: Cell<bool> = const { Cell::new(false) };
    }
    INSTALLED.with(|installed| {
        if installed.get() {
            return;
        }
        installed.set(true);
        if let Some(display) = gtk4::gdk::Display::default() {
            let provider = gtk4::CssProvider::new();
            provider.load_from_string(
                "button.winio-btn-compact, togglebutton.winio-btn-compact {
                    min-height: 24px;
                    padding: 2px 8px;
                    border-radius: 4px;
                }
                button.winio-seg-left, togglebutton.winio-seg-left {
                    min-height: 24px;
                    padding: 2px 9px;
                    border-radius: 4px 0 0 4px;
                    border-right-width: 0;
                }
                button.winio-seg-mid, togglebutton.winio-seg-mid {
                    min-height: 24px;
                    padding: 2px 9px;
                    border-radius: 0;
                    border-right-width: 0;
                }
                button.winio-seg-right, togglebutton.winio-seg-right {
                    min-height: 24px;
                    padding: 2px 9px;
                    border-radius: 0 4px 4px 0;
                }",
            );
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

fn apply_button_style(widget: &impl WidgetExt, style: winio_primitive::ButtonStyle) {
    ensure_button_style_css();
    for cls in [
        "flat",
        "winio-btn-compact",
        "winio-seg-left",
        "winio-seg-mid",
        "winio-seg-right",
    ] {
        widget.remove_css_class(cls);
    }
    match style {
        winio_primitive::ButtonStyle::Standard => {}
        winio_primitive::ButtonStyle::Tool => widget.add_css_class("flat"),
        winio_primitive::ButtonStyle::Compact => widget.add_css_class("winio-btn-compact"),
        winio_primitive::ButtonStyle::SegmentLeft => widget.add_css_class("winio-seg-left"),
        winio_primitive::ButtonStyle::SegmentMiddle => widget.add_css_class("winio-seg-mid"),
        winio_primitive::ButtonStyle::SegmentRight => widget.add_css_class("winio-seg-right"),
    }
}
