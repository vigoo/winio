use std::cell::RefCell;

use inherit_methods_macro::inherit_methods;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBorderType, NSBox, NSBoxType, NSColor, NSControl,
    NSControlTextEditingDelegate, NSFont, NSFontAttributeName, NSFontWeightMedium,
    NSFontWeightSemibold, NSLineBreakMode, NSScrollView, NSStringDrawing, NSTableColumn,
    NSTableView, NSTableViewColumnAutoresizingStyle, NSTableViewDataSource, NSTableViewDelegate,
    NSTextAlignment, NSTextField, NSTitlePosition, NSView,
};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{
    NSDictionary, NSIndexSet, NSInteger, NSNotification, NSObject, NSObjectProtocol, NSPoint,
    NSRect, NSSize, NSString,
};
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{Color, ListBoxItem, Measurement, Point, Size};

use crate::{Error, GlobalRuntime, Result, Widget, catch, from_cgsize};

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

    fn row_height(&self, row: usize) -> f64 {
        match self {
            Self::Plain(_) => 22.0,
            Self::Rich(item) => item.default_row_height(row),
        }
    }
}

fn nscolor_from_color(c: Color) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        f64::from(c.r) / 255.0,
        f64::from(c.g) / 255.0,
        f64::from(c.b) / 255.0,
        f64::from(c.a) / 255.0,
    )
}

fn make_color_box(
    mtm: MainThreadMarker,
    frame: NSRect,
    color: &NSColor,
    corner_radius: CGFloat,
    mask: NSAutoresizingMaskOptions,
) -> Retained<NSBox> {
    let b = NSBox::initWithFrame(mtm.alloc::<NSBox>(), frame);
    b.setBoxType(NSBoxType::Custom);
    b.setBorderType(NSBorderType::NoBorder);
    b.setTitlePosition(NSTitlePosition::NoTitle);
    b.setFillColor(color);
    if corner_radius > 0.0 {
        b.setCornerRadius(corner_radius);
    }
    b.setAutoresizingMask(mask);
    b
}

fn configure_label(
    label: &NSTextField,
    frame: NSRect,
    font: &NSFont,
    color: Option<&NSColor>,
    mask: NSAutoresizingMaskOptions,
) {
    label.setFrame(frame);
    label.setFont(Some(font));
    if let Some(c) = color {
        label.setTextColor(Some(c));
    }
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setUsesSingleLineMode(true);
    label.setMaximumNumberOfLines(1);
    label.setAutoresizingMask(mask);
}

fn build_row_view(
    mtm: MainThreadMarker,
    entry: &RowEntry,
    row: usize,
    width: CGFloat,
) -> Retained<NSView> {
    let w = width.max(80.0);
    let h = entry.row_height(row) as CGFloat;
    let container = NSView::initWithFrame(
        mtm.alloc::<NSView>(),
        NSRect::new(NSPoint::ZERO, NSSize::new(w, h)),
    );
    container.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);

    let base_size = NSFont::systemFontSize();

    match entry {
        RowEntry::Plain(text) => {
            let lbl = NSTextField::labelWithString(&NSString::from_str(text), mtm);
            let font = NSFont::systemFontOfSize(base_size);
            let text_h = (base_size + 4.0).min(h);
            let y = ((h - text_h) * 0.5).max(0.0);
            configure_label(
                &lbl,
                NSRect::new(
                    NSPoint::new(6.0, y),
                    NSSize::new((w - 12.0).max(0.0), text_h),
                ),
                &font,
                None,
                NSAutoresizingMaskOptions::ViewWidthSizable,
            );
            container.addSubview(&lbl);
        }
        RowEntry::Rich(item) if item.is_section_header => {
            if row > 0 {
                let sep_y = h - 5.0;
                let sep = make_color_box(
                    mtm,
                    NSRect::new(
                        NSPoint::new(8.0, sep_y),
                        NSSize::new((w - 16.0).max(0.0), 1.0),
                    ),
                    &NSColor::separatorColor(),
                    0.0,
                    NSAutoresizingMaskOptions::ViewWidthSizable,
                );
                container.addSubview(&sep);
            }
            let font = unsafe {
                NSFont::systemFontOfSize_weight((base_size - 1.5).max(9.0), NSFontWeightSemibold)
            };
            let lbl =
                NSTextField::labelWithString(&NSString::from_str(&item.text.to_uppercase()), mtm);
            let text_h = 16.0_f64.min(h);
            let y = if row == 0 {
                ((h - text_h) * 0.5).max(0.0)
            } else {
                ((h - 10.0 - text_h) * 0.5).max(1.0)
            };
            configure_label(
                &lbl,
                NSRect::new(
                    NSPoint::new(10.0, y),
                    NSSize::new((w - 20.0).max(0.0), text_h),
                ),
                &font,
                Some(&NSColor::secondaryLabelColor()),
                NSAutoresizingMaskOptions::ViewWidthSizable,
            );
            container.addSubview(&lbl);
        }
        RowEntry::Rich(item) => {
            let pad_x = 10.0;
            let right_limit = (w - pad_x).max(pad_x);
            let subtitle = item.subtitle.as_deref().filter(|s| !s.is_empty());
            let meter = item.clamped_meter();
            let two_line = subtitle.is_some() || meter.is_some();

            let title_font =
                unsafe { NSFont::systemFontOfSize_weight(base_size, NSFontWeightMedium) };
            let line1_h = (base_size + 5.0).max(16.0);
            // AppKit NSView is bottom-up: y = 0 is bottom, y = h is top.
            let line1_y = if two_line {
                (h - 7.0 - line1_h).max(0.0)
            } else {
                ((h - line1_h) * 0.5).max(0.0)
            };

            let mut x = pad_x;
            if let Some(badge) = item.badge.as_deref().filter(|b| !b.is_empty()) {
                let badge_font = NSFont::systemFontOfSize(base_size);
                let badge_ns = NSString::from_str(badge);
                let attrs = NSDictionary::from_slices(
                    &[unsafe { NSFontAttributeName }],
                    &[badge_font.as_ref()],
                );
                let measured = unsafe { badge_ns.sizeWithAttributes(Some(&attrs)) };
                let badge_w = (measured.width + 4.0)
                    .max(20.0)
                    .min((right_limit - x).max(0.0));
                let badge_lbl = NSTextField::labelWithString(&badge_ns, mtm);
                let bc = item.badge_color.map(nscolor_from_color);
                configure_label(
                    &badge_lbl,
                    NSRect::new(NSPoint::new(x, line1_y), NSSize::new(badge_w, line1_h)),
                    &badge_font,
                    bc.as_deref(),
                    NSAutoresizingMaskOptions::empty(),
                );
                badge_lbl.setAlignment(NSTextAlignment::Center);
                container.addSubview(&badge_lbl);
                x += badge_w + 4.0;
            }

            let title_lbl = NSTextField::labelWithString(&NSString::from_str(&item.text), mtm);
            let tc = item.text_color.map(nscolor_from_color);
            configure_label(
                &title_lbl,
                NSRect::new(
                    NSPoint::new(x, line1_y),
                    NSSize::new((right_limit - x).max(0.0), line1_h),
                ),
                &title_font,
                tc.as_deref(),
                NSAutoresizingMaskOptions::ViewWidthSizable,
            );
            container.addSubview(&title_lbl);

            if two_line {
                let sub_size = (base_size - 1.5).max(9.0);
                let sub_font = NSFont::systemFontOfSize(sub_size);
                let line2_h = (sub_size + 4.0).max(14.0);
                let line2_y = (line1_y - 3.0 - line2_h).max(4.0);
                let mut sx = pad_x;

                if let Some((frac, mcolor)) = meter {
                    let bar_w = 48.0_f64.min((right_limit - sx).max(0.0));
                    let bar_h = 4.0;
                    let bar_y = line2_y + (line2_h - bar_h) * 0.5;
                    if bar_w > 0.0 {
                        let track_color =
                            NSColor::colorWithSRGBRed_green_blue_alpha(0.5, 0.5, 0.5, 0.25);
                        let track = make_color_box(
                            mtm,
                            NSRect::new(NSPoint::new(sx, bar_y), NSSize::new(bar_w, bar_h)),
                            &track_color,
                            2.0,
                            NSAutoresizingMaskOptions::empty(),
                        );
                        container.addSubview(&track);

                        let fw = if frac > 0.0 {
                            (bar_w * frac).max(3.0).min(bar_w)
                        } else {
                            0.0
                        };
                        if fw > 0.0 {
                            let fill_color = nscolor_from_color(mcolor);
                            let fill = make_color_box(
                                mtm,
                                NSRect::new(NSPoint::new(sx, bar_y), NSSize::new(fw, bar_h)),
                                &fill_color,
                                2.0,
                                NSAutoresizingMaskOptions::empty(),
                            );
                            container.addSubview(&fill);
                        }
                        sx += bar_w + 8.0;
                    }
                }

                if let Some(sub) = subtitle {
                    let sub_lbl = NSTextField::labelWithString(&NSString::from_str(sub), mtm);
                    configure_label(
                        &sub_lbl,
                        NSRect::new(
                            NSPoint::new(sx, line2_y),
                            NSSize::new((right_limit - sx).max(0.0), line2_h),
                        ),
                        &sub_font,
                        Some(&NSColor::secondaryLabelColor()),
                        NSAutoresizingMaskOptions::ViewWidthSizable,
                    );
                    container.addSubview(&sub_lbl);
                }
            }
        }
    }

    container
}

#[derive(Debug)]
pub struct ListBox {
    handle: Widget,
    #[allow(unused)]
    view: Retained<NSScrollView>,
    table: Retained<NSTableView>,
    #[allow(unused)]
    column: Retained<NSTableColumn>,
    delegate: Retained<ListBoxDelegate>,
}

#[inherit_methods(from = "self.handle")]
impl ListBox {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent = parent.as_container();
        let mtm = parent.as_app_kit().mtm();

        catch(|| unsafe {
            let table = NSTableView::new(mtm);
            let column = NSTableColumn::new(mtm);
            column.setEditable(false);
            table.addTableColumn(&column);
            table.setHeaderView(None);
            table.setColumnAutoresizingStyle(
                NSTableViewColumnAutoresizingStyle::UniformColumnAutoresizingStyle,
            );

            let view = NSScrollView::new(mtm);
            view.setHasVerticalScroller(true);
            view.setDocumentView(Some(&table));
            let handle = Widget::from_nsview(parent, Retained::cast_unchecked(view.clone()))?;

            let delegate = ListBoxDelegate::new(mtm);
            let del_obj = ProtocolObject::from_ref(&*delegate);
            table.setDelegate(Some(del_obj));
            let del_obj = ProtocolObject::from_ref(&*delegate);
            table.setDataSource(Some(del_obj));

            Ok(Self {
                handle,
                view,
                table,
                column,
                delegate,
            })
        })
        .flatten()
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn measure(&self) -> Result<Measurement> {
        let minimum = catch(|| unsafe {
            let font = NSFont::systemFontOfSize(NSFont::systemFontSize());
            let attrs = NSDictionary::from_slices(&[NSFontAttributeName], &[font.as_ref()]);
            let mut width = 0.0f64;
            let mut height = 0.0f64;
            for entry in self.delegate.ivars().data.borrow().iter() {
                let s = NSString::from_str(entry.text());
                let size = s.sizeWithAttributes(Some(&attrs));
                width = width.max(size.width);
                height = height.max(size.height);
            }
            Size::new(width + 40.0, height)
        })?;
        let mut preferred = catch(|| unsafe {
            from_cgsize(
                Retained::cast_unchecked::<NSControl>(self.table.clone())
                    .sizeThatFits(NSSize::ZERO),
            )
        })?;
        preferred.width = minimum.width;
        Ok(Measurement::new(preferred, minimum))
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()>;

    pub fn tooltip(&self) -> Result<String>;

    pub fn set_tooltip(&mut self, s: impl AsRef<str>) -> Result<()>;

    pub async fn wait_select(&self) {
        self.delegate.ivars().select.wait().await
    }

    pub fn is_multiple(&self) -> Result<bool> {
        catch(|| self.table.allowsMultipleSelection())
    }

    pub fn set_multiple(&mut self, v: bool) -> Result<()> {
        catch(|| self.table.setAllowsMultipleSelection(v))
    }

    pub fn is_selected(&self, i: usize) -> Result<bool> {
        catch(|| self.table.isRowSelected(i as _))
    }

    pub fn set_selected(&mut self, i: usize, v: bool) -> Result<()> {
        let data = self.delegate.ivars().data.borrow();
        let Some(entry) = data.get(i) else {
            return Err(Error::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("index {i} out of bounds"),
            )));
        };
        if v && !entry.is_selectable() {
            return Ok(());
        }
        drop(data);
        catch(|| {
            if v {
                let extend = self.table.allowsMultipleSelection();
                self.table.selectRowIndexes_byExtendingSelection(
                    &NSIndexSet::indexSetWithIndex(i),
                    extend,
                );
            } else {
                self.table.deselectRow(i as _);
            }
        })
    }

    pub fn len(&self) -> Result<usize> {
        Ok(self.delegate.ivars().data.borrow().len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    pub fn clear(&mut self) -> Result<()> {
        self.delegate.ivars().data.borrow_mut().clear();
        catch(|| self.table.reloadData())
    }

    pub fn get(&self, i: usize) -> Result<String> {
        self.delegate
            .ivars()
            .data
            .borrow()
            .get(i)
            .map(|e| e.text().to_string())
            .ok_or_else(|| {
                Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("index {i} out of bounds"),
                ))
            })
    }

    pub fn set(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        {
            let mut data = self.delegate.ivars().data.borrow_mut();
            let Some(slot) = data.get_mut(i) else {
                return Err(Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("index {i} out of bounds"),
                )));
            };
            *slot = RowEntry::Plain(s.as_ref().to_string());
        }
        catch(|| self.table.reloadData())
    }

    pub fn insert(&mut self, i: usize, s: impl AsRef<str>) -> Result<()> {
        {
            let mut data = self.delegate.ivars().data.borrow_mut();
            let idx = i.min(data.len());
            data.insert(idx, RowEntry::Plain(s.as_ref().to_string()));
        }
        catch(|| self.table.reloadData())
    }

    pub fn insert_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        {
            let mut data = self.delegate.ivars().data.borrow_mut();
            let idx = i.min(data.len());
            data.insert(idx, RowEntry::Rich(item.clone()));
        }
        catch(|| self.table.reloadData())
    }

    pub fn set_rich(&mut self, i: usize, item: &ListBoxItem) -> Result<()> {
        {
            let mut data = self.delegate.ivars().data.borrow_mut();
            let Some(slot) = data.get_mut(i) else {
                return Err(Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("index {i} out of bounds"),
                )));
            };
            *slot = RowEntry::Rich(item.clone());
        }
        if !item.is_selectable() {
            let _ = catch(|| self.table.deselectRow(i as _));
        }
        catch(|| self.table.reloadData())
    }

    pub fn remove(&mut self, i: usize) -> Result<()> {
        {
            let mut data = self.delegate.ivars().data.borrow_mut();
            if i >= data.len() {
                return Err(Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("index {i} out of bounds"),
                )));
            }
            data.remove(i);
        }
        catch(|| self.table.reloadData())
    }
}

winio_handle::impl_as_widget!(ListBox, handle);

#[derive(Debug, Default)]
struct ListBoxDelegateIvars {
    select: Callback,
    data: RefCell<Vec<RowEntry>>,
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioListBoxDelegate"]
    #[ivars = ListBoxDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct ListBoxDelegate;

    #[allow(non_snake_case)]
    impl ListBoxDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(ListBoxDelegateIvars::default());
            unsafe { msg_send![super(this), init] }
        }
    }

    unsafe impl NSObjectProtocol for ListBoxDelegate {}

    unsafe impl NSControlTextEditingDelegate for ListBoxDelegate {}

    #[allow(non_snake_case)]
    unsafe impl NSTableViewDelegate for ListBoxDelegate {
        #[unsafe(method(tableViewSelectionDidChange:))]
        unsafe fn tableViewSelectionDidChange(&self, _notification: &NSNotification) {
            self.ivars().select.signal::<GlobalRuntime>(());
        }

        #[unsafe(method(tableView:shouldSelectRow:))]
        fn tableView_shouldSelectRow(&self, _table_view: &NSTableView, row: NSInteger) -> bool {
            if row < 0 {
                return false;
            }
            self.ivars()
                .data
                .borrow()
                .get(row as usize)
                .is_some_and(RowEntry::is_selectable)
        }

        #[unsafe(method(tableView:heightOfRow:))]
        fn tableView_heightOfRow(&self, _table_view: &NSTableView, row: NSInteger) -> CGFloat {
            if row < 0 {
                return 22.0;
            }
            let r = row as usize;
            self.ivars()
                .data
                .borrow()
                .get(r)
                .map_or(22.0, |e| e.row_height(r))
        }

        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn tableView_viewForTableColumn_row(
            &self,
            table_view: &NSTableView,
            table_column: Option<&NSTableColumn>,
            row: NSInteger,
        ) -> Option<Retained<NSView>> {
            if row < 0 {
                return None;
            }
            let r = row as usize;
            let entry = self.ivars().data.borrow().get(r)?.clone();
            let width = table_column
                .map(|c| c.width())
                .filter(|w| *w > 0.0)
                .unwrap_or_else(|| table_view.bounds().size.width);
            Some(build_row_view(table_view.mtm(), &entry, r, width))
        }
    }

    #[allow(non_snake_case)]
    unsafe impl NSTableViewDataSource for ListBoxDelegate {
        #[unsafe(method(numberOfRowsInTableView:))]
        unsafe fn numberOfRowsInTableView(&self, _table_view: &NSTableView) -> NSInteger {
            self.ivars().data.borrow().len() as _
        }
    }
}

impl ListBoxDelegate {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}
