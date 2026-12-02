use std::{cell::RefCell, rc::Rc};

use inherit_methods_macro::inherit_methods;
use send_wrapper::SendWrapper;
use windows::UI::Text::FontWeight;
use windows_core::{HSTRING, IInspectable, Interface};
use windows_reference::IReference;
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{Color, ListBoxItem, Measurement, Point, Size};
use winui3::Microsoft::UI::Xaml::{
    self as MUX,
    Controls::{self as MUXC, Orientation, SelectionMode},
    Media as MUXM, TextWrapping, Thickness,
};

use crate::{GlobalRuntime, Result, Widget};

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

fn solid_brush(c: Color) -> Result<MUXM::SolidColorBrush> {
    MUXM::SolidColorBrush::CreateInstanceWithColor(windows::UI::Color {
        A: c.a,
        R: c.r,
        G: c.g,
        B: c.b,
    })
}

fn apply_entry_to_item(lbi: &MUXC::ListBoxItem, entry: &RowEntry, index: usize) -> Result<()> {
    match entry {
        RowEntry::Plain(s) => {
            lbi.SetContent(&IReference::<HSTRING>::from(s.as_str()))?;
            lbi.SetIsHitTestVisible(true)?;
            lbi.SetIsTabStop(true)?;
            lbi.SetMinHeight(0.0)?;
            lbi.SetHeight(f64::NAN)?;
        }
        RowEntry::Rich(item) => {
            let selectable = item.is_selectable();
            lbi.SetIsHitTestVisible(selectable)?;
            lbi.SetIsTabStop(selectable)?;
            if !selectable {
                lbi.SetIsSelected(false)?;
            }

            if item.is_section_header {
                let vbox = MUXC::StackPanel::new()?;
                vbox.SetOrientation(Orientation::Vertical)?;
                vbox.SetHorizontalAlignment(MUX::HorizontalAlignment::Stretch)?;
                if index > 0 {
                    let sep = MUXC::Canvas::new()?;
                    sep.SetHeight(1.0)?;
                    sep.SetHorizontalAlignment(MUX::HorizontalAlignment::Stretch)?;
                    sep.SetMargin(Thickness {
                        Left: 0.0,
                        Top: 4.0,
                        Right: 0.0,
                        Bottom: 4.0,
                    })?;
                    let brush = solid_brush(Color::new(128, 128, 128, 60))?;
                    sep.SetBackground(&brush)?;
                    vbox.Children()?.Append(&sep)?;
                }
                let header = MUXC::TextBlock::new()?;
                header.SetText(&HSTRING::from(item.text.to_uppercase()))?;
                header.SetFontSize(11.0)?;
                header.SetFontWeight(FontWeight { Weight: 600 })?;
                header.SetOpacity(0.6)?;
                header.SetTextWrapping(TextWrapping::NoWrap)?;
                vbox.Children()?.Append(&header)?;
                lbi.SetContent(&vbox)?;
            } else {
                let vbox = MUXC::StackPanel::new()?;
                vbox.SetOrientation(Orientation::Vertical)?;
                vbox.SetSpacing(3.0)?;
                vbox.SetPadding(Thickness {
                    Left: 0.0,
                    Top: 4.0,
                    Right: 0.0,
                    Bottom: 4.0,
                })?;

                let top = MUXC::StackPanel::new()?;
                top.SetOrientation(Orientation::Horizontal)?;
                top.SetSpacing(6.0)?;

                if let Some(badge) = item.badge.as_deref().filter(|b| !b.is_empty()) {
                    let badge_tb = MUXC::TextBlock::new()?;
                    badge_tb.SetText(&HSTRING::from(badge))?;
                    badge_tb.SetMinWidth(20.0)?;
                    badge_tb.SetVerticalAlignment(MUX::VerticalAlignment::Center)?;
                    if let Some(c) = item.badge_color {
                        let brush = solid_brush(c)?;
                        badge_tb.SetForeground(&brush)?;
                    }
                    top.Children()?.Append(&badge_tb)?;
                }

                let title_tb = MUXC::TextBlock::new()?;
                title_tb.SetText(&HSTRING::from(item.text.as_str()))?;
                title_tb.SetFontWeight(FontWeight { Weight: 500 })?;
                title_tb.SetTextWrapping(TextWrapping::NoWrap)?;
                title_tb.SetVerticalAlignment(MUX::VerticalAlignment::Center)?;
                if let Some(c) = item.text_color {
                    let brush = solid_brush(c)?;
                    title_tb.SetForeground(&brush)?;
                }
                top.Children()?.Append(&title_tb)?;
                vbox.Children()?.Append(&top)?;

                let subtitle = item.subtitle.as_deref().filter(|s| !s.is_empty());
                let meter = item.clamped_meter();
                if subtitle.is_some() || meter.is_some() {
                    let bottom = MUXC::StackPanel::new()?;
                    bottom.SetOrientation(Orientation::Horizontal)?;
                    bottom.SetSpacing(8.0)?;

                    if let Some((frac, mcolor)) = meter {
                        let track = MUXC::Grid::new()?;
                        track.SetWidth(48.0)?;
                        track.SetHeight(4.0)?;
                        track.SetVerticalAlignment(MUX::VerticalAlignment::Center)?;
                        let track_brush = solid_brush(Color::new(128, 128, 128, 64))?;
                        track.SetBackground(&track_brush)?;

                        let fw = if frac > 0.0 {
                            (48.0 * frac).clamp(3.0, 48.0)
                        } else {
                            0.0
                        };
                        if fw > 0.0 {
                            let fill = MUXC::Canvas::new()?;
                            fill.SetWidth(fw)?;
                            fill.SetHeight(4.0)?;
                            fill.SetHorizontalAlignment(MUX::HorizontalAlignment::Left)?;
                            let fill_brush = solid_brush(mcolor)?;
                            fill.SetBackground(&fill_brush)?;
                            track.Children()?.Append(&fill)?;
                        }
                        bottom.Children()?.Append(&track)?;
                    }

                    if let Some(sub) = subtitle {
                        let sub_tb = MUXC::TextBlock::new()?;
                        sub_tb.SetText(&HSTRING::from(sub))?;
                        sub_tb.SetFontSize(11.5)?;
                        sub_tb.SetOpacity(0.65)?;
                        sub_tb.SetTextWrapping(TextWrapping::NoWrap)?;
                        sub_tb.SetVerticalAlignment(MUX::VerticalAlignment::Center)?;
                        bottom.Children()?.Append(&sub_tb)?;
                    }

                    vbox.Children()?.Append(&bottom)?;
                }

                lbi.SetContent(&vbox)?;
            }

            if let Some(h) = item.effective_height() {
                lbi.SetHeight(h)?;
                lbi.SetMinHeight(h)?;
            } else {
                lbi.SetHeight(f64::NAN)?;
                lbi.SetMinHeight(item.default_row_height(index))?;
            }
        }
    }
    Ok(())
}

#[derive(Debug)]
pub struct ListBox {
    on_select: SendWrapper<Rc<Callback<()>>>,
    rows: SendWrapper<Rc<RefCell<Vec<RowEntry>>>>,
    handle: Widget,
    list_box: MUXC::ListBox,
}

#[inherit_methods(from = "self.handle")]
impl ListBox {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let list_box = MUXC::ListBox::new()?;
        let on_select = SendWrapper::new(Rc::new(Callback::new()));
        let rows = SendWrapper::new(Rc::new(RefCell::new(Vec::<RowEntry>::new())));
        {
            let on_select = on_select.clone();
            let rows = rows.clone();
            let lb_clone = list_box.clone();
            list_box
                .SelectionChanged(move |_, _| {
                    // Guard against keyboard navigation selecting non-selectable rows.
                    let mut deselect = Vec::new();
                    {
                        let entries = rows.borrow();
                        if let Ok(items) = lb_clone.Items() {
                            for (idx, entry) in entries.iter().enumerate() {
                                if !entry.is_selectable()
                                    && let Ok(obj) = items.GetAt(idx as _)
                                    && let Ok(lbi) = obj.cast::<MUXC::ListBoxItem>()
                                    && lbi.IsSelected().unwrap_or(false)
                                {
                                    deselect.push(lbi);
                                }
                            }
                        }
                    }
                    if !deselect.is_empty() {
                        for lbi in deselect {
                            let _ = lbi.SetIsSelected(false);
                        }
                        return Ok(());
                    }
                    on_select.signal::<GlobalRuntime>(());
                    Ok(())
                })?
                .forget();
        }
        Ok(Self {
            on_select,
            rows,
            handle: Widget::new(parent, list_box.cast()?)?,
            list_box,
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

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub fn is_multiple(&self) -> Result<bool> {
        Ok(self.list_box.SelectionMode()? != SelectionMode::Single)
    }

    pub fn set_multiple(&mut self, v: bool) -> Result<()> {
        self.list_box.SetSelectionMode(if v {
            SelectionMode::Multiple
        } else {
            SelectionMode::Single
        })?;
        Ok(())
    }

    pub fn is_selected(&self, i: usize) -> Result<bool> {
        self.list_box
            .Items()?
            .GetAt(i as _)?
            .cast::<MUXC::ListBoxItem>()?
            .IsSelected()
    }

    pub fn set_selected(&mut self, i: usize, v: bool) -> Result<()> {
        if v && self
            .rows
            .borrow()
            .get(i)
            .is_some_and(|r| !r.is_selectable())
        {
            return Ok(());
        }
        self.list_box
            .Items()?
            .GetAt(i as _)?
            .cast::<MUXC::ListBoxItem>()?
            .SetIsSelected(v)?;
        Ok(())
    }

    pub async fn wait_select(&self) {
        self.on_select.wait().await;
    }

    fn refresh_header_separator_at(&self, i: usize) -> Result<()> {
        let entry = self.rows.borrow().get(i).cloned();
        if let Some(entry) = entry
            && entry.is_section_header()
        {
            let lbi = self
                .list_box
                .Items()?
                .GetAt(i as _)?
                .cast::<MUXC::ListBoxItem>()?;
            apply_entry_to_item(&lbi, &entry, i)?;
        }
        Ok(())
    }

    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        let idx = i.min(self.rows.borrow().len());
        let entry = RowEntry::Plain(s.as_ref().to_string());
        let item = MUXC::ListBoxItem::new()?;
        apply_entry_to_item(&item, &entry, idx)?;
        self.rows.borrow_mut().insert(idx, entry);
        self.list_box
            .Items()?
            .InsertAt(idx as _, &item.cast::<IInspectable>()?)?;
        if idx == 0 {
            self.refresh_header_separator_at(1)?;
        }
        Ok(())
    }

    pub fn remove(&mut self, i: usize) -> Result<()> {
        self.list_box.Items()?.RemoveAt(i as _)?;
        if i < self.rows.borrow().len() {
            self.rows.borrow_mut().remove(i);
        }
        if i == 0 {
            self.refresh_header_separator_at(0)?;
        }
        Ok(())
    }

    pub fn get(&self, i: usize) -> Result<String> {
        if let Some(entry) = self.rows.borrow().get(i) {
            return Ok(entry.text().to_string());
        }
        let item = self.list_box.Items()?.GetAt(i as _)?;
        Ok(item
            .cast::<MUXC::ListBoxItem>()?
            .Content()?
            .cast::<IReference<HSTRING>>()?
            .Value()?
            .to_string_lossy())
    }

    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        let item = self
            .list_box
            .Items()?
            .GetAt(i as _)?
            .cast::<MUXC::ListBoxItem>()?;
        let entry = RowEntry::Plain(s.as_ref().to_string());
        apply_entry_to_item(&item, &entry, i)?;
        if let Some(slot) = self.rows.borrow_mut().get_mut(i) {
            *slot = entry;
        }
        Ok(())
    }

    pub fn insert_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        let idx = i.min(self.rows.borrow().len());
        let entry = RowEntry::Rich(item.clone());
        let lbi = MUXC::ListBoxItem::new()?;
        apply_entry_to_item(&lbi, &entry, idx)?;
        self.rows.borrow_mut().insert(idx, entry);
        self.list_box
            .Items()?
            .InsertAt(idx as _, &lbi.cast::<IInspectable>()?)?;
        if idx == 0 {
            self.refresh_header_separator_at(1)?;
        }
        Ok(())
    }

    pub fn set_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        let lbi = self
            .list_box
            .Items()?
            .GetAt(i as _)?
            .cast::<MUXC::ListBoxItem>()?;
        let entry = RowEntry::Rich(item.clone());
        apply_entry_to_item(&lbi, &entry, i)?;
        if let Some(slot) = self.rows.borrow_mut().get_mut(i) {
            *slot = entry;
        }
        Ok(())
    }

    pub fn len(&self) -> Result<usize> {
        Ok(self.list_box.Items()?.Size()? as usize)
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    pub fn clear(&mut self) -> Result<()> {
        self.rows.borrow_mut().clear();
        self.list_box.Items()?.Clear()?;
        Ok(())
    }
}

winio_handle::impl_as_widget!(ListBox, handle);
