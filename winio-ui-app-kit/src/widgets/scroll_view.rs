use std::cell::Cell;

use inherit_methods_macro::inherit_methods;
use objc2::{
    DeclaredClass, MainThreadOnly, Message, define_class, msg_send,
    rc::{Allocated, Retained},
    sel,
};
use objc2_app_kit::{NSControl, NSScrollView, NSView, NSViewBoundsDidChangeNotification};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSNotificationCenter, NSObject, NSPoint, NSSize,
};
use winio_callback::Callback;
use winio_handle::{AsContainer, BorrowedContainer};
use winio_primitive::{Measurement, Point, Rect, Size, compute_scroll_to_rect};

use crate::{
    GlobalRuntime, Result, catch, from_cgsize, to_cgsize, transform_cgrect, transform_rect,
    widgets::Widget,
};

struct ProgrammaticGuard<'a>(&'a Cell<bool>);

impl Drop for ProgrammaticGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

#[derive(Debug)]
pub struct ScrollView {
    handle: Widget,
    view: Retained<NSScrollView>,
    inner_view: Retained<NSView>,
    observer: Retained<ScrollViewObserver>,
}

#[inherit_methods(from = "self.handle")]
impl ScrollView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent = parent.as_container();
        let mtm = parent.as_app_kit().mtm();

        catch(|| unsafe {
            let view = NSScrollView::new(mtm);
            let inner_view = NSView::new(mtm);
            let handle = Widget::from_nsview(parent, Retained::cast_unchecked(view.clone()))?;

            view.setHasVerticalScroller(true);
            view.setHasHorizontalScroller(true);
            view.setDocumentView(Some(&inner_view));

            let clip = view.contentView();
            clip.setPostsBoundsChangedNotifications(true);
            let observer = ScrollViewObserver::new(mtm);
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &observer,
                sel!(onBoundsDidChange:),
                Some(NSViewBoundsDidChangeNotification),
                Some(&clip),
            );

            Ok(Self {
                handle,
                view,
                inner_view,
                observer,
            })
        })
        .flatten()
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        self.handle.set_size(v)?;
        self.measure().map(|_| ())
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        let v = self.size()?;
        let prev_scroll = self.scroll_pos().unwrap_or_default();
        self.observer.ivars().programmatic.set(true);
        let _guard = ProgrammaticGuard(&self.observer.ivars().programmatic);
        catch(|| {
            let inner_size = from_cgsize(self.inner_view.frame().size);
            let subviews = self.inner_view.subviews();
            let frames = subviews
                .iter()
                .map(|c| {
                    let mut frame = c.frame();
                    let size = {
                        let size = c.fittingSize();
                        if size != NSSize::ZERO {
                            size
                        } else if let Ok(c) = c.downcast::<NSControl>() {
                            c.sizeThatFits(NSSize::ZERO)
                        } else {
                            NSSize::ZERO
                        }
                    };
                    frame.size.width = frame.size.width.max(size.width);
                    frame.size.height = frame.size.height.max(size.height);
                    transform_cgrect(inner_size, frame)
                })
                .collect::<Vec<_>>();
            let rect = frames
                .iter()
                .copied()
                .reduce(|a, b| a.union(&b))
                .unwrap_or_default();
            let mut rect = rect.to_box2d();
            rect.min = rect.min.min(Point::zero());
            let mut rect = rect.to_rect();
            rect.size.height = rect.size.height.max(v.height);
            rect.size.width = rect.size.width.max(v.width);
            let frame = objc2_foundation::NSRect::new(NSPoint::ZERO, to_cgsize(rect.size));
            self.inner_view.setFrame(frame);
            let inner_size = from_cgsize(frame.size);
            for (c, rect) in subviews.into_iter().zip(frames) {
                c.setFrame(transform_rect(inner_size, rect));
            }
            let visible = self.view.documentVisibleRect();
            let max_x = (inner_size.width - visible.size.width).max(0.0);
            let max_y = (inner_size.height - visible.size.height).max(0.0);
            let x = if prev_scroll.x.is_finite() {
                prev_scroll.x
            } else {
                0.0
            }
            .clamp(0.0, max_x);
            let y = if prev_scroll.y.is_finite() {
                prev_scroll.y
            } else {
                0.0
            }
            .clamp(0.0, max_y);
            let clip = self.view.contentView();
            clip.scrollToPoint(NSPoint::new(x, max_y - y));
            self.view.reflectScrolledClipView(&clip);
            Ok(Measurement::default())
        })
        .flatten()
    }

    pub fn hscroll(&self) -> Result<bool> {
        catch(|| self.view.hasHorizontalScroller())
    }

    pub fn set_hscroll(&mut self, v: bool) -> Result<()> {
        catch(|| self.view.setHasHorizontalScroller(v))
    }

    pub fn vscroll(&self) -> Result<bool> {
        catch(|| self.view.hasVerticalScroller())
    }

    pub fn set_vscroll(&mut self, v: bool) -> Result<()> {
        catch(|| self.view.setHasVerticalScroller(v))
    }

    pub fn scroll_pos(&self) -> Result<Point> {
        catch(|| {
            let visible = self.view.documentVisibleRect();
            let inner_size = from_cgsize(self.inner_view.frame().size);
            let max_y = (inner_size.height - visible.size.height).max(0.0);
            Point::new(
                visible.origin.x.max(0.0),
                (max_y - visible.origin.y).max(0.0),
            )
        })
    }

    pub fn set_scroll_pos(&mut self, pos: Point) -> Result<()> {
        self.observer.ivars().programmatic.set(true);
        let _guard = ProgrammaticGuard(&self.observer.ivars().programmatic);
        catch(|| {
            let visible = self.view.documentVisibleRect();
            let inner_size = from_cgsize(self.inner_view.frame().size);
            let max_x = (inner_size.width - visible.size.width).max(0.0);
            let max_y = (inner_size.height - visible.size.height).max(0.0);
            let x = if pos.x.is_finite() { pos.x } else { 0.0 }.clamp(0.0, max_x);
            let y = if pos.y.is_finite() { pos.y } else { 0.0 }.clamp(0.0, max_y);
            let cocoa_y = max_y - y;
            let clip = self.view.contentView();
            clip.scrollToPoint(NSPoint::new(x, cocoa_y));
            self.view.reflectScrolledClipView(&clip);
        })
    }

    pub fn scroll_to_rect(&mut self, rect: Rect) -> Result<()> {
        let viewport = catch(|| from_cgsize(self.view.documentVisibleRect().size))?;
        let next = compute_scroll_to_rect(self.scroll_pos()?, viewport, rect);
        self.set_scroll_pos(next)
    }

    pub async fn wait_scroll(&self) {
        self.observer.ivars().on_scroll.wait().await
    }

    pub async fn start(&self) -> ! {
        std::future::pending().await
    }
}

impl Drop for ScrollView {
    fn drop(&mut self) {
        unsafe {
            NSNotificationCenter::defaultCenter().removeObserver(&self.observer);
        }
    }
}

winio_handle::impl_as_widget!(ScrollView, handle);

impl AsContainer for ScrollView {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::app_kit(&self.inner_view)
    }
}

#[derive(Debug, Default)]
struct ScrollViewObserverIvars {
    on_scroll: Callback,
    programmatic: Cell<bool>,
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioScrollViewObserver"]
    #[ivars = ScrollViewObserverIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct ScrollViewObserver;

    #[allow(non_snake_case)]
    impl ScrollViewObserver {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(ScrollViewObserverIvars::default());
            unsafe { msg_send![super(this), init] }
        }

        #[unsafe(method(onBoundsDidChange:))]
        unsafe fn onBoundsDidChange(&self, _notification: &NSNotification) {
            let _keep_alive = self.retain();
            if !self.ivars().programmatic.get() {
                self.ivars().on_scroll.signal::<GlobalRuntime>(());
            }
        }
    }
}

impl ScrollViewObserver {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}
