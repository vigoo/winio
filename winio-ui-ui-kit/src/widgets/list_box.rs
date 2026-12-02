use std::cell::RefCell;

use inherit_methods_macro::inherit_methods;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::ProtocolObject,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSDictionary, NSIndexPath, NSInteger, NSObject, NSObjectProtocol, NSString, ns_string,
};
use objc2_ui_kit::{
    NSFontAttributeName, NSIndexPathUIKitAdditions, NSLineBreakMode, NSStringDrawing,
    NSTextAlignment, UIColor, UIFont, UIFontWeightMedium, UIFontWeightSemibold, UILabel,
    UIScrollViewDelegate, UITableView, UITableViewCell, UITableViewCellSelectionStyle,
    UITableViewCellStyle, UITableViewDataSource, UITableViewDelegate, UITableViewScrollPosition,
    UITableViewStyle, UIView, UIViewAutoresizing,
};
use winio_callback::Callback;
use winio_handle::AsContainer;
use winio_primitive::{Color, ListBoxItem, Measurement, Point, Size};

use crate::{Error, GlobalRuntime, Result, catch, from_cgsize, widgets::Widget};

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
            Self::Plain(_) => 44.0,
            Self::Rich(item) => item.default_row_height(row),
        }
    }
}

fn uicolor_from_color(c: Color) -> Retained<UIColor> {
    UIColor::colorWithRed_green_blue_alpha(
        f64::from(c.r) / 255.0,
        f64::from(c.g) / 255.0,
        f64::from(c.b) / 255.0,
        f64::from(c.a) / 255.0,
    )
}

fn configure_uilabel(
    label: &UILabel,
    text: &str,
    font: &UIFont,
    color: Option<&UIColor>,
    mask: UIViewAutoresizing,
) {
    label.setText(Some(&NSString::from_str(text)));
    unsafe {
        label.setFont(Some(font));
        if let Some(c) = color {
            label.setTextColor(Some(c));
        }
    }
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setNumberOfLines(1);
    label.setAutoresizingMask(mask);
}

fn populate_rich_cell(cell: &UITableViewCell, item: &ListBoxItem, row: usize, width: CGFloat) {
    let mtm = cell.mtm();
    let content = cell.contentView();
    for sub in content.subviews().iter() {
        sub.removeFromSuperview();
    }
    cell.setContentConfiguration(None);

    let selectable = item.is_selectable();
    cell.setSelectionStyle(if selectable {
        UITableViewCellSelectionStyle::Default
    } else {
        UITableViewCellSelectionStyle::None
    });

    let w = width.max(80.0);
    let h = item.default_row_height(row) as CGFloat;
    let base_size = UIFont::systemFontSize();

    if item.is_section_header {
        if row > 0 {
            let sep = UIView::initWithFrame(
                mtm.alloc::<UIView>(),
                CGRect::new(
                    CGPoint::new(8.0, 5.0),
                    CGSize::new((w - 16.0).max(0.0), 1.0),
                ),
            );
            sep.setBackgroundColor(Some(&UIColor::separatorColor()));
            sep.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth);
            content.addSubview(&sep);
        }
        let top_y = if row == 0 { 4.0 } else { 10.0 };
        let lbl = UILabel::initWithFrame(
            mtm.alloc::<UILabel>(),
            CGRect::new(
                CGPoint::new(10.0, top_y),
                CGSize::new((w - 20.0).max(0.0), (h - top_y - 2.0).max(12.0)),
            ),
        );
        let font = unsafe {
            UIFont::systemFontOfSize_weight((base_size - 1.5).max(10.0), UIFontWeightSemibold)
        };
        configure_uilabel(
            &lbl,
            &item.text.to_uppercase(),
            &font,
            Some(&UIColor::secondaryLabelColor()),
            UIViewAutoresizing::FlexibleWidth,
        );
        content.addSubview(&lbl);
        return;
    }

    let pad_x = 10.0;
    let right_limit = (w - pad_x).max(pad_x);
    let subtitle = item.subtitle.as_deref().filter(|s| !s.is_empty());
    let meter = item.clamped_meter();
    let two_line = subtitle.is_some() || meter.is_some();

    let title_font = unsafe { UIFont::systemFontOfSize_weight(base_size, UIFontWeightMedium) };
    let line1_h = (base_size + 5.0).max(18.0);
    let line1_y = if two_line {
        7.0
    } else {
        ((h - line1_h) * 0.5).max(0.0)
    };

    let mut x = pad_x;
    if let Some(badge) = item.badge.as_deref().filter(|b| !b.is_empty()) {
        let badge_font = UIFont::systemFontOfSize(base_size);
        let badge_ns = NSString::from_str(badge);
        let attrs =
            NSDictionary::from_slices(&[unsafe { NSFontAttributeName }], &[badge_font.as_ref()]);
        let measured = unsafe { badge_ns.sizeWithAttributes(Some(&attrs)) };
        let badge_w = (measured.width + 4.0)
            .max(20.0)
            .min((right_limit - x).max(0.0));
        let badge_lbl = UILabel::initWithFrame(
            mtm.alloc::<UILabel>(),
            CGRect::new(CGPoint::new(x, line1_y), CGSize::new(badge_w, line1_h)),
        );
        let bc = item.badge_color.map(uicolor_from_color);
        configure_uilabel(
            &badge_lbl,
            badge,
            &badge_font,
            bc.as_deref(),
            UIViewAutoresizing::empty(),
        );
        badge_lbl.setTextAlignment(NSTextAlignment::Center);
        content.addSubview(&badge_lbl);
        x += badge_w + 4.0;
    }

    let title_lbl = UILabel::initWithFrame(
        mtm.alloc::<UILabel>(),
        CGRect::new(
            CGPoint::new(x, line1_y),
            CGSize::new((right_limit - x).max(0.0), line1_h),
        ),
    );
    let tc = item
        .text_color
        .map(uicolor_from_color)
        .unwrap_or_else(UIColor::labelColor);
    configure_uilabel(
        &title_lbl,
        &item.text,
        &title_font,
        Some(&tc),
        UIViewAutoresizing::FlexibleWidth,
    );
    content.addSubview(&title_lbl);

    if two_line {
        let sub_size = (base_size - 1.5).max(10.0);
        let sub_font = UIFont::systemFontOfSize(sub_size);
        let line2_h = (sub_size + 4.0).max(14.0);
        let line2_y = line1_y + line1_h + 3.0;
        let mut sx = pad_x;

        if let Some((frac, mcolor)) = meter {
            let bar_w = 48.0_f64.min((right_limit - sx).max(0.0));
            let bar_h = 4.0;
            let bar_y = line2_y + (line2_h - bar_h) * 0.5;
            if bar_w > 0.0 {
                let track = UIView::initWithFrame(
                    mtm.alloc::<UIView>(),
                    CGRect::new(CGPoint::new(sx, bar_y), CGSize::new(bar_w, bar_h)),
                );
                let track_color = UIColor::colorWithRed_green_blue_alpha(0.5, 0.5, 0.5, 0.25);
                track.setBackgroundColor(Some(&track_color));
                track.setClipsToBounds(true);
                content.addSubview(&track);

                let fw = if frac > 0.0 {
                    (bar_w * frac).max(3.0).min(bar_w)
                } else {
                    0.0
                };
                if fw > 0.0 {
                    let fill = UIView::initWithFrame(
                        mtm.alloc::<UIView>(),
                        CGRect::new(CGPoint::new(sx, bar_y), CGSize::new(fw, bar_h)),
                    );
                    let fill_color = uicolor_from_color(mcolor);
                    fill.setBackgroundColor(Some(&fill_color));
                    content.addSubview(&fill);
                }
                sx += bar_w + 8.0;
            }
        }

        if let Some(sub) = subtitle {
            let sub_lbl = UILabel::initWithFrame(
                mtm.alloc::<UILabel>(),
                CGRect::new(
                    CGPoint::new(sx, line2_y),
                    CGSize::new((right_limit - sx).max(0.0), line2_h),
                ),
            );
            configure_uilabel(
                &sub_lbl,
                sub,
                &sub_font,
                Some(&UIColor::secondaryLabelColor()),
                UIViewAutoresizing::FlexibleWidth,
            );
            content.addSubview(&sub_lbl);
        }
    }
}

#[derive(Debug)]
pub struct ListBox {
    handle: Widget,
    table: Retained<UITableView>,
    delegate: Retained<ListBoxDelegate>,
}

#[inherit_methods(from = "self.handle")]
impl ListBox {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent = parent.as_container();
        let mtm = parent.as_ui_kit().mtm();

        catch(|| unsafe {
            let table = UITableView::initWithFrame_style(
                UITableView::alloc(mtm),
                CGRect::ZERO,
                UITableViewStyle::Plain,
            );

            let delegate = ListBoxDelegate::new(mtm);
            let del_obj = ProtocolObject::from_ref(&*delegate);
            table.setDelegate(Some(del_obj));
            let del_obj = ProtocolObject::from_ref(&*delegate);
            table.setDataSource(Some(del_obj));

            let handle = Widget::from_uiview(parent, Retained::cast_unchecked(table.clone()))?;

            Ok(Self {
                handle,
                table,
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
            let font = UIFont::systemFontOfSize(UIFont::systemFontSize());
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
        let mut preferred = catch(|| from_cgsize(self.table.sizeThatFits(CGSize::ZERO)))?;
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
        catch(|| {
            if let Some(selected) = self.table.indexPathsForSelectedRows() {
                selected.iter().any(|ip| ip.row() as usize == i)
            } else {
                false
            }
        })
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
            let ip = NSIndexPath::indexPathForRow_inSection(i as _, 0);
            if v {
                self.table.selectRowAtIndexPath_animated_scrollPosition(
                    Some(&ip),
                    false,
                    UITableViewScrollPosition::None,
                );
            } else {
                self.table.deselectRowAtIndexPath_animated(&ip, false);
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
            let _ = catch(|| {
                let ip = NSIndexPath::indexPathForRow_inSection(i as _, 0);
                self.table.deselectRowAtIndexPath_animated(&ip, false);
            });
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
    #[name = "WinioListBoxDelegateUIKit"]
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

    unsafe impl UIScrollViewDelegate for ListBoxDelegate {}

    #[allow(non_snake_case)]
    unsafe impl UITableViewDelegate for ListBoxDelegate {
        #[unsafe(method_id(tableView:willSelectRowAtIndexPath:))]
        fn tableView_willSelectRowAtIndexPath(
            &self,
            _table_view: &UITableView,
            index_path: &NSIndexPath,
        ) -> Option<Retained<NSIndexPath>> {
            let selectable = usize::try_from(index_path.row()).ok().is_some_and(|r| {
                self.ivars()
                    .data
                    .borrow()
                    .get(r)
                    .is_some_and(RowEntry::is_selectable)
            });
            if selectable {
                Some(index_path.retain())
            } else {
                None
            }
        }

        #[unsafe(method(tableView:heightForRowAtIndexPath:))]
        fn tableView_heightForRowAtIndexPath(
            &self,
            _table_view: &UITableView,
            index_path: &NSIndexPath,
        ) -> CGFloat {
            usize::try_from(index_path.row()).ok().map_or(44.0, |row| {
                self.ivars()
                    .data
                    .borrow()
                    .get(row)
                    .map_or(44.0, |e| e.row_height(row))
            })
        }

        #[unsafe(method(tableView:didSelectRowAtIndexPath:))]
        unsafe fn tableView_didSelectRowAtIndexPath(
            &self,
            _table_view: &UITableView,
            _index_path: &NSIndexPath,
        ) {
            self.ivars().select.signal::<GlobalRuntime>(());
        }

        #[unsafe(method(tableView:didDeselectRowAtIndexPath:))]
        fn tableView_didDeselectRowAtIndexPath(
            &self,
            _table_view: &UITableView,
            _index_path: &NSIndexPath,
        ) {
            self.ivars().select.signal::<GlobalRuntime>(());
        }
    }

    #[allow(non_snake_case)]
    unsafe impl UITableViewDataSource for ListBoxDelegate {
        #[unsafe(method(tableView:numberOfRowsInSection:))]
        fn tableView_numberOfRowsInSection(
            &self,
            _table_view: &UITableView,
            _section: NSInteger,
        ) -> NSInteger {
            self.ivars().data.borrow().len() as _
        }

        #[unsafe(method_id(tableView:cellForRowAtIndexPath:))]
        fn tableView_cellForRowAtIndexPath(
            &self,
            table_view: &UITableView,
            index_path: &NSIndexPath,
        ) -> Option<Retained<UITableViewCell>> {
            usize::try_from(index_path.row()).ok().and_then(|row| {
                let entry = self.ivars().data.borrow().get(row).cloned()?;
                match entry {
                    RowEntry::Plain(text) => {
                        let cell_id = ns_string!("WinioPlainCell");
                        let cell = table_view
                            .dequeueReusableCellWithIdentifier(cell_id)
                            .unwrap_or_else(|| {
                                let mtm = table_view.mtm();
                                UITableViewCell::initWithStyle_reuseIdentifier(
                                    UITableViewCell::alloc(mtm),
                                    UITableViewCellStyle::Default,
                                    Some(cell_id),
                                )
                            });
                        cell.setSelectionStyle(UITableViewCellSelectionStyle::Default);
                        let config = cell.defaultContentConfiguration();
                        config.setText(Some(&NSString::from_str(&text)));
                        let config = ProtocolObject::from_ref(&*config);
                        cell.setContentConfiguration(Some(config));
                        Some(cell)
                    }
                    RowEntry::Rich(item) => {
                        let cell_id = ns_string!("WinioRichCell");
                        let cell = table_view
                            .dequeueReusableCellWithIdentifier(cell_id)
                            .unwrap_or_else(|| {
                                let mtm = table_view.mtm();
                                UITableViewCell::initWithStyle_reuseIdentifier(
                                    UITableViewCell::alloc(mtm),
                                    UITableViewCellStyle::Default,
                                    Some(cell_id),
                                )
                            });
                        populate_rich_cell(&cell, &item, row, table_view.bounds().size.width);
                        Some(cell)
                    }
                }
            })
        }
    }
}

impl ListBoxDelegate {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}
