use std::{cell::Cell, f64::consts::FRAC_PI_2, rc::Rc};

use gtk4::{
    glib::object::Cast,
    pango,
    prelude::{BoxExt, DrawingAreaExt, DrawingAreaExtManual, ListBoxRowExt, WidgetExt},
};
use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{Color, ListBoxItem, Measurement, Point, Size};

use crate::{Error, GlobalRuntime, Result, widgets::Widget};

#[derive(Debug, Clone)]
enum RowEntry {
    Plain(String),
    Rich(ListBoxItem),
}

impl RowEntry {
    fn text(&self) -> &str {
        match self {
            Self::Plain(s) => s,
            Self::Rich(item) => &item.text,
        }
    }

    fn is_selectable(&self) -> bool {
        match self {
            Self::Plain(_) => true,
            Self::Rich(item) => item.is_selectable(),
        }
    }

    fn is_section_header(&self) -> bool {
        matches!(self, Self::Rich(item) if item.is_section_header)
    }
}

fn color_to_pango_u16(v: u8) -> u16 {
    u16::from(v) * 257
}

fn add_color_attrs(attrs: &pango::AttrList, color: Color) {
    attrs.insert(pango::AttrColor::new_foreground(
        color_to_pango_u16(color.r),
        color_to_pango_u16(color.g),
        color_to_pango_u16(color.b),
    ));
    if color.a < 255 {
        attrs.insert(pango::AttrInt::new_foreground_alpha(color_to_pango_u16(
            color.a,
        )));
    }
}

fn draw_rounded_rect(
    cr: &gtk4::cairo::Context,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
) -> std::result::Result<(), gtk4::cairo::Error> {
    if w <= 0.0 || h <= 0.0 {
        return Ok(());
    }
    let r = r.min(w * 0.5).min(h * 0.5);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 3.0 * FRAC_PI_2);
    cr.close_path();
    cr.fill()
}

fn build_row_widget(entry: &RowEntry, index: usize) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    match entry {
        RowEntry::Plain(text) => {
            let label = gtk4::Label::new(Some(text));
            label.set_halign(gtk4::Align::Start);
            label.set_xalign(0.0);
            row.set_child(Some(&label));
            row.set_selectable(true);
            row.set_activatable(true);
        }
        RowEntry::Rich(item) => {
            let selectable = item.is_selectable();
            row.set_selectable(selectable);
            row.set_activatable(selectable);
            if item.is_section_header {
                let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                if index > 0 {
                    let sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);
                    sep.set_margin_start(8);
                    sep.set_margin_end(8);
                    sep.set_margin_top(4);
                    sep.set_margin_bottom(4);
                    sep.set_opacity(0.35);
                    vbox.append(&sep);
                }
                let label = gtk4::Label::new(Some(&item.text.to_uppercase()));
                label.set_halign(gtk4::Align::Start);
                label.set_xalign(0.0);
                label.set_hexpand(true);
                label.set_ellipsize(pango::EllipsizeMode::End);
                label.set_margin_start(10);
                label.set_margin_end(10);
                label.set_margin_top(if index == 0 { 4 } else { 2 });
                label.set_margin_bottom(2);
                let attrs = pango::AttrList::new();
                attrs.insert(pango::AttrInt::new_weight(pango::Weight::Semibold));
                attrs.insert(pango::AttrFloat::new_scale(0.85));
                attrs.insert(pango::AttrInt::new_letter_spacing(800));
                label.set_attributes(Some(&attrs));
                label.set_opacity(0.6);
                vbox.append(&label);
                row.set_child(Some(&vbox));
            } else {
                let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 3);
                vbox.set_margin_start(10);
                vbox.set_margin_end(10);
                vbox.set_margin_top(6);
                vbox.set_margin_bottom(6);
                vbox.set_valign(gtk4::Align::Center);

                let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
                if let Some(badge) = item.badge.as_deref().filter(|b| !b.is_empty()) {
                    let badge_lbl = gtk4::Label::new(Some(badge));
                    badge_lbl.set_width_request(20);
                    badge_lbl.set_halign(gtk4::Align::Center);
                    if let Some(color) = item.badge_color {
                        let attrs = pango::AttrList::new();
                        add_color_attrs(&attrs, color);
                        badge_lbl.set_attributes(Some(&attrs));
                    }
                    top.append(&badge_lbl);
                }

                let title_lbl = gtk4::Label::new(Some(&item.text));
                title_lbl.set_halign(gtk4::Align::Start);
                title_lbl.set_xalign(0.0);
                title_lbl.set_hexpand(true);
                title_lbl.set_ellipsize(pango::EllipsizeMode::End);
                let title_attrs = pango::AttrList::new();
                title_attrs.insert(pango::AttrInt::new_weight(pango::Weight::Medium));
                if let Some(color) = item.text_color {
                    add_color_attrs(&title_attrs, color);
                }
                title_lbl.set_attributes(Some(&title_attrs));
                top.append(&title_lbl);
                vbox.append(&top);

                let subtitle = item.subtitle.as_deref().filter(|s| !s.is_empty());
                let meter = item.clamped_meter();
                if subtitle.is_some() || meter.is_some() {
                    let bottom = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
                    if let Some((frac, color)) = meter {
                        let da = gtk4::DrawingArea::new();
                        da.set_content_width(48);
                        da.set_content_height(6);
                        da.set_valign(gtk4::Align::Center);
                        da.set_draw_func(move |_da, cr, w, h| {
                            let w = f64::from(w);
                            let h = f64::from(h);
                            let bar_h = 4.0_f64.min(h);
                            let bar_y = (h - bar_h) * 0.5;
                            cr.set_source_rgba(0.5, 0.5, 0.5, 0.25);
                            let _ = draw_rounded_rect(cr, 0.0, bar_y, w, bar_h, 2.0);
                            let fw = if frac > 0.0 {
                                (w * frac).max(3.0).min(w)
                            } else {
                                0.0
                            };
                            if fw > 0.0 {
                                cr.set_source_rgba(
                                    f64::from(color.r) / 255.0,
                                    f64::from(color.g) / 255.0,
                                    f64::from(color.b) / 255.0,
                                    f64::from(color.a) / 255.0,
                                );
                                let _ = draw_rounded_rect(cr, 0.0, bar_y, fw, bar_h, 2.0);
                            }
                        });
                        bottom.append(&da);
                    }
                    if let Some(sub) = subtitle {
                        let sub_lbl = gtk4::Label::new(Some(sub));
                        sub_lbl.set_halign(gtk4::Align::Start);
                        sub_lbl.set_xalign(0.0);
                        sub_lbl.set_hexpand(true);
                        sub_lbl.set_ellipsize(pango::EllipsizeMode::End);
                        let sub_attrs = pango::AttrList::new();
                        sub_attrs.insert(pango::AttrFloat::new_scale(0.85));
                        sub_lbl.set_attributes(Some(&sub_attrs));
                        sub_lbl.set_opacity(0.65);
                        bottom.append(&sub_lbl);
                    }
                    vbox.append(&bottom);
                }

                row.set_child(Some(&vbox));
            }
            let min_h = item.default_row_height(index).round() as i32;
            row.set_size_request(-1, min_h);
        }
    }
    row
}

#[derive(Debug)]
pub struct ListBox {
    on_changed: Rc<Callback<()>>,
    programmatic: Rc<Cell<bool>>,
    #[allow(dead_code)]
    swindow: gtk4::ScrolledWindow,
    rows: Vec<RowEntry>,
    widget: gtk4::ListBox,
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl ListBox {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let swindow = gtk4::ScrolledWindow::new();
        swindow.set_hscrollbar_policy(gtk4::PolicyType::Never);
        let widget = gtk4::ListBox::new();
        widget.set_selection_mode(gtk4::SelectionMode::Single);
        swindow.set_child(Some(&widget));
        let handle = Widget::new(parent, unsafe { swindow.clone().unsafe_cast() })?;
        let on_changed = Rc::new(Callback::new());
        let programmatic = Rc::new(Cell::new(false));
        widget.connect_selected_rows_changed({
            let on_changed = on_changed.clone();
            let programmatic = programmatic.clone();
            move |_| {
                if !programmatic.get() {
                    on_changed.signal::<GlobalRuntime>(());
                }
            }
        });
        Ok(Self {
            on_changed,
            programmatic,
            swindow,
            rows: Vec::new(),
            widget,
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

    pub fn is_multiple(&self) -> Result<bool> {
        Ok(!matches!(
            self.widget.selection_mode(),
            gtk4::SelectionMode::Single
        ))
    }

    pub fn set_multiple(&mut self, v: bool) -> Result<()> {
        self.widget.set_selection_mode(if v {
            gtk4::SelectionMode::Multiple
        } else {
            gtk4::SelectionMode::Single
        });
        Ok(())
    }

    pub fn is_selected(&self, i: usize) -> Result<bool> {
        Ok(self
            .widget
            .row_at_index(i as _)
            .ok_or(Error::Index(i))?
            .is_selected())
    }

    pub fn set_selected(&mut self, i: usize, v: bool) -> Result<()> {
        let entry = self.rows.get(i).ok_or(Error::Index(i))?;
        let row = self.widget.row_at_index(i as _).ok_or(Error::Index(i))?;
        if v && !entry.is_selectable() {
            return Ok(());
        }
        if v {
            self.widget.select_row(Some(&row));
        } else {
            self.widget.unselect_row(&row);
        }
        Ok(())
    }

    pub async fn wait_select(&self) {
        self.on_changed.wait().await
    }

    pub fn len(&self) -> Result<usize> {
        Ok(self.rows.len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.rows.is_empty())
    }

    pub fn clear(&mut self) -> Result<()> {
        self.rows.clear();
        self.widget.remove_all();
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn get(&self, i: usize) -> Result<String> {
        Ok(self.rows.get(i).ok_or(Error::Index(i))?.text().to_string())
    }

    fn replace_row(&mut self, i: usize, entry: RowEntry) -> Result<()> {
        if i >= self.rows.len() {
            return Err(Error::Index(i));
        }
        let was_selected = self
            .widget
            .row_at_index(i as _)
            .is_some_and(|r| r.is_selected());
        let selectable = entry.is_selectable();
        let suppress = was_selected && selectable;
        let prev_prog = if suppress {
            Some(self.programmatic.replace(true))
        } else {
            None
        };
        if let Some(old_row) = self.widget.row_at_index(i as _) {
            self.widget.remove(&old_row);
        }
        let new_row = build_row_widget(&entry, i);
        self.rows[i] = entry;
        self.widget.insert(&new_row, i as _);
        if was_selected && selectable {
            self.widget.select_row(Some(&new_row));
        }
        if let Some(prev) = prev_prog {
            self.programmatic.set(prev);
        }
        self.handle.reset_measurement();
        Ok(())
    }

    fn refresh_header_separator_at(&mut self, i: usize) {
        if let Some(entry) = self.rows.get(i).cloned()
            && entry.is_section_header()
        {
            let _ = self.replace_row(i, entry);
        }
    }

    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        self.replace_row(i, RowEntry::Plain(s.as_ref().to_string()))
    }

    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        let idx = i.min(self.rows.len());
        let entry = RowEntry::Plain(s.as_ref().to_string());
        let row = build_row_widget(&entry, idx);
        self.rows.insert(idx, entry);
        self.widget.insert(&row, idx as _);
        if idx == 0 {
            self.refresh_header_separator_at(1);
        }
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn insert_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        let idx = i.min(self.rows.len());
        let entry = RowEntry::Rich(item.clone());
        let row = build_row_widget(&entry, idx);
        self.rows.insert(idx, entry);
        self.widget.insert(&row, idx as _);
        if idx == 0 {
            self.refresh_header_separator_at(1);
        }
        self.handle.reset_measurement();
        Ok(())
    }

    pub fn set_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        self.replace_row(i, RowEntry::Rich(item.clone()))
    }

    pub fn remove(&mut self, i: usize) -> Result<()> {
        if i >= self.rows.len() {
            return Err(Error::Index(i));
        }
        if let Some(row) = self.widget.row_at_index(i as _) {
            self.widget.remove(&row);
        }
        self.rows.remove(i);
        if i == 0 {
            self.refresh_header_separator_at(0);
        }
        self.handle.reset_measurement();
        Ok(())
    }
}

winio_handle::impl_as_widget!(ListBox, handle);
