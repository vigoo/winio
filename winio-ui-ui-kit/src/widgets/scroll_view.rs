use std::cell::Cell;

use inherit_methods_macro::inherit_methods;
use objc2::{
    DeclaredClass, MainThreadOnly, Message, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::ProtocolObject,
};
use objc2_core_foundation::{CGPoint, CGSize};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol};
use objc2_ui_kit::{UIScrollView, UIScrollViewDelegate, UIView};
use winio_callback::Callback;
use winio_handle::{AsContainer, BorrowedContainer};
use winio_primitive::{Measurement, Point, Rect, Size, compute_scroll_to_rect};

use crate::{GlobalRuntime, Result, catch, from_cgrect, from_cgsize, to_cgrect, widgets::Widget};

struct ProgrammaticGuard<'a>(&'a Cell<bool>);

impl Drop for ProgrammaticGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

#[derive(Debug)]
pub struct ScrollView {
    handle: Widget,
    view: Retained<UIScrollView>,
    inner_view: Retained<UIView>,
    delegate: Retained<ScrollViewDelegate>,
}

#[inherit_methods(from = "self.handle")]
impl ScrollView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent = parent.as_container();
        let mtm = parent.as_ui_kit().mtm();

        catch(|| {
            let view = UIScrollView::new(mtm);
            let inner_view = UIView::new(mtm);
            view.addSubview(&inner_view);
            view.setScrollEnabled(true);
            let delegate = ScrollViewDelegate::new(mtm);
            unsafe {
                view.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            }
            let handle =
                Widget::from_uiview(parent, unsafe { Retained::cast_unchecked(view.clone()) })?;

            Ok(Self {
                handle,
                view,
                inner_view,
                delegate,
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
        self.delegate.ivars().programmatic.set(true);
        let _guard = ProgrammaticGuard(&self.delegate.ivars().programmatic);
        catch(|| {
            let subviews = self.inner_view.subviews();
            let frames = subviews
                .iter()
                .map(|c| {
                    let mut frame = c.frame();
                    let size = c.sizeThatFits(CGSize::ZERO);
                    frame.size.width = frame.size.width.max(size.width);
                    frame.size.height = frame.size.height.max(size.height);
                    from_cgrect(frame)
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
            rect.size.width = rect.size.width.max(v.width);
            rect.size.height = rect.size.height.max(v.height);
            let frame = to_cgrect(Rect::new(Point::zero(), rect.size));
            self.inner_view.setFrame(frame);
            self.view.setContentSize(frame.size);
            Ok(Measurement::default())
        })
        .flatten()
    }

    pub fn hscroll(&self) -> Result<bool> {
        catch(|| self.view.showsHorizontalScrollIndicator())
    }

    pub fn set_hscroll(&mut self, v: bool) -> Result<()> {
        catch(|| self.view.setShowsHorizontalScrollIndicator(v))
    }

    pub fn vscroll(&self) -> Result<bool> {
        catch(|| self.view.showsVerticalScrollIndicator())
    }

    pub fn set_vscroll(&mut self, v: bool) -> Result<()> {
        catch(|| self.view.setShowsVerticalScrollIndicator(v))
    }

    pub fn scroll_pos(&self) -> Result<Point> {
        catch(|| {
            let offset = self.view.contentOffset();
            Point::new(offset.x.max(0.0), offset.y.max(0.0))
        })
    }

    pub fn set_scroll_pos(&mut self, pos: Point) -> Result<()> {
        self.delegate.ivars().programmatic.set(true);
        let _guard = ProgrammaticGuard(&self.delegate.ivars().programmatic);
        catch(|| {
            let content = self.view.contentSize();
            let bounds = self.view.bounds().size;
            let max_x = (content.width - bounds.width).max(0.0);
            let max_y = (content.height - bounds.height).max(0.0);
            let x = if pos.x.is_finite() { pos.x } else { 0.0 }.clamp(0.0, max_x);
            let y = if pos.y.is_finite() { pos.y } else { 0.0 }.clamp(0.0, max_y);
            self.view.setContentOffset(CGPoint::new(x, y));
        })
    }

    pub fn scroll_to_rect(&mut self, rect: Rect) -> Result<()> {
        let viewport = catch(|| from_cgsize(self.view.bounds().size))?;
        let next = compute_scroll_to_rect(self.scroll_pos()?, viewport, rect);
        self.set_scroll_pos(next)
    }

    pub async fn wait_scroll(&self) {
        self.delegate.ivars().on_scroll.wait().await
    }

    pub async fn start(&self) -> ! {
        std::future::pending().await
    }
}

impl Drop for ScrollView {
    fn drop(&mut self) {
        unsafe {
            self.view.setDelegate(None);
        }
    }
}

winio_handle::impl_as_widget!(ScrollView, handle);

impl AsContainer for ScrollView {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::ui_kit(&self.inner_view)
    }
}

#[derive(Debug, Default)]
struct ScrollViewDelegateIvars {
    on_scroll: Callback,
    programmatic: Cell<bool>,
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioScrollViewDelegateUIKit"]
    #[ivars = ScrollViewDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct ScrollViewDelegate;

    unsafe impl NSObjectProtocol for ScrollViewDelegate {}

    #[allow(non_snake_case)]
    unsafe impl UIScrollViewDelegate for ScrollViewDelegate {
        #[unsafe(method(scrollViewDidScroll:))]
        fn scrollViewDidScroll(&self, _scroll_view: &UIScrollView) {
            let _keep_alive = self.retain();
            if !self.ivars().programmatic.get() {
                self.ivars().on_scroll.signal::<GlobalRuntime>(());
            }
        }
    }

    impl ScrollViewDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(ScrollViewDelegateIvars::default());
            unsafe { msg_send![super(this), init] }
        }
    }
}

impl ScrollViewDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}
