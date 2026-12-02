use std::{cell::Cell, rc::Rc};

use inherit_methods_macro::inherit_methods;
use objc2::{
    DeclaredClass, MainThreadOnly, Message, available, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject,
};
use objc2_app_kit::{NSSplitView, NSSplitViewDelegate, NSSplitViewDividerStyle, NSView};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{
    MainThreadMarker, NSInteger, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect,
    NSSize,
};
use winio_callback::Callback;
use winio_handle::{AsContainer, BorrowedContainer};
use winio_primitive::{Measurement, Orient, Point, Size, clamp_split_pos};

use crate::{GlobalRuntime, Result, catch, from_cgsize, widgets::Widget};

struct ProgrammaticGuard<'a>(&'a Cell<bool>);

impl<'a> ProgrammaticGuard<'a> {
    fn enter(flag: &'a Cell<bool>) -> Self {
        flag.set(true);
        Self(flag)
    }
}

impl Drop for ProgrammaticGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

#[derive(Debug)]
struct SplitterDelegateIvars {
    orient: Orient,
    min_first: Cell<f64>,
    min_second: Cell<f64>,
    split_pos: Cell<f64>,
    desired_pos: Cell<Option<f64>>,
    laid_out: Cell<bool>,
    initialized: Cell<bool>,
    enabled: Cell<bool>,
    programmatic: Cell<bool>,
    on_moved: Rc<Callback>,
}

fn layout_split_subviews(split_view: &NSSplitView, ivars: &SplitterDelegateIvars) {
    let subviews = split_view.subviews();
    if subviews.count() < 2 {
        return;
    }
    let first = subviews.objectAtIndex(0);
    let second = subviews.objectAtIndex(1);
    let bounds = split_view.bounds();
    let sash = split_view.dividerThickness();
    let is_vertical = ivars.orient == Orient::Vertical;
    let total = if is_vertical {
        bounds.size.height
    } else {
        bounds.size.width
    };
    if total <= sash {
        first.setFrame(NSRect::ZERO);
        second.setFrame(NSRect::ZERO);
        return;
    }
    ivars.laid_out.set(true);
    let target = if let Some(desired) = ivars.desired_pos.take() {
        desired
    } else if ivars.initialized.get() {
        ivars.split_pos.get()
    } else {
        (total - sash) * 0.5
    };
    let clamped = clamp_split_pos(
        target,
        total,
        sash,
        ivars.min_first.get(),
        ivars.min_second.get(),
    );
    ivars.split_pos.set(clamped);
    ivars.initialized.set(true);
    let available = (total - sash).max(0.0);
    let second_extent = (available - clamped).max(0.0);
    if is_vertical {
        first.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(bounds.size.width, clamped),
        ));
        second.setFrame(NSRect::new(
            NSPoint::new(0.0, clamped + sash),
            NSSize::new(bounds.size.width, second_extent),
        ));
    } else {
        first.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(clamped, bounds.size.height),
        ));
        second.setFrame(NSRect::new(
            NSPoint::new(clamped + sash, 0.0),
            NSSize::new(second_extent, bounds.size.height),
        ));
    }
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioSplitterDelegate"]
    #[ivars = SplitterDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct SplitterDelegate;

    unsafe impl NSObjectProtocol for SplitterDelegate {}

    #[allow(non_snake_case)]
    unsafe impl NSSplitViewDelegate for SplitterDelegate {
        #[unsafe(method(splitView:canCollapseSubview:))]
        fn splitView_canCollapseSubview(
            &self,
            _split_view: &NSSplitView,
            _subview: &NSView,
        ) -> bool {
            false
        }

        #[unsafe(method(splitView:constrainMinCoordinate:ofSubviewAt:))]
        fn splitView_constrainMinCoordinate_ofSubviewAt(
            &self,
            split_view: &NSSplitView,
            proposed_minimum_position: CGFloat,
            _divider_index: NSInteger,
        ) -> CGFloat {
            let ivars = self.ivars();
            let bounds = split_view.bounds();
            let total = if ivars.orient == Orient::Vertical {
                bounds.size.height
            } else {
                bounds.size.width
            };
            let sash = split_view.dividerThickness();
            let available = (total - sash).max(0.0);
            if ivars.min_first.get() + ivars.min_second.get() <= available {
                proposed_minimum_position.max(ivars.min_first.get())
            } else {
                proposed_minimum_position
            }
        }

        #[unsafe(method(splitView:constrainMaxCoordinate:ofSubviewAt:))]
        fn splitView_constrainMaxCoordinate_ofSubviewAt(
            &self,
            split_view: &NSSplitView,
            proposed_maximum_position: CGFloat,
            _divider_index: NSInteger,
        ) -> CGFloat {
            let ivars = self.ivars();
            let bounds = split_view.bounds();
            let total = if ivars.orient == Orient::Vertical {
                bounds.size.height
            } else {
                bounds.size.width
            };
            let sash = split_view.dividerThickness();
            let available = (total - sash).max(0.0);
            if ivars.min_first.get() + ivars.min_second.get() <= available {
                proposed_maximum_position.min((available - ivars.min_second.get()).max(0.0))
            } else {
                proposed_maximum_position
            }
        }

        #[unsafe(method(splitView:constrainSplitPosition:ofSubviewAt:))]
        fn splitView_constrainSplitPosition_ofSubviewAt(
            &self,
            split_view: &NSSplitView,
            proposed_position: CGFloat,
            _divider_index: NSInteger,
        ) -> CGFloat {
            let ivars = self.ivars();
            if !ivars.enabled.get() {
                return ivars.split_pos.get();
            }
            let bounds = split_view.bounds();
            let total = if ivars.orient == Orient::Vertical {
                bounds.size.height
            } else {
                bounds.size.width
            };
            let sash = split_view.dividerThickness();
            clamp_split_pos(
                proposed_position,
                total,
                sash,
                ivars.min_first.get(),
                ivars.min_second.get(),
            )
        }

        #[unsafe(method(splitView:effectiveRect:forDrawnRect:ofDividerAtIndex:))]
        fn splitView_effectiveRect_forDrawnRect_ofDividerAtIndex(
            &self,
            _split_view: &NSSplitView,
            proposed_effective_rect: NSRect,
            _drawn_rect: NSRect,
            _divider_index: NSInteger,
        ) -> NSRect {
            if self.ivars().enabled.get() {
                proposed_effective_rect
            } else {
                NSRect::ZERO
            }
        }

        #[unsafe(method(splitView:resizeSubviewsWithOldSize:))]
        fn splitView_resizeSubviewsWithOldSize(
            &self,
            split_view: &NSSplitView,
            _old_size: NSSize,
        ) {
            let ivars = self.ivars();
            let _guard = ProgrammaticGuard::enter(&ivars.programmatic);
            layout_split_subviews(split_view, ivars);
        }

        #[unsafe(method(splitViewDidResizeSubviews:))]
        fn splitViewDidResizeSubviews(&self, notification: &NSNotification) {
            let _keep_alive = self.retain();
            let ivars = self.ivars();
            if ivars.programmatic.get() {
                return;
            }
            if let Some(obj) = notification.object()
                && let Some(split_view) = obj.downcast_ref::<NSSplitView>()
            {
                let subviews = split_view.subviews();
                if subviews.count() >= 1 {
                    let first = subviews.objectAtIndex(0);
                    let pos = if ivars.orient == Orient::Vertical {
                        first.frame().size.height
                    } else {
                        first.frame().size.width
                    };
                    let old = ivars.split_pos.replace(pos);
                    ivars.desired_pos.set(None);
                    ivars.initialized.set(true);
                    if (pos - old).abs() > 0.01 {
                        ivars.on_moved.clone().signal::<GlobalRuntime>(());
                    }
                }
            }
        }
    }
}

impl SplitterDelegate {
    fn new(mtm: MainThreadMarker, orient: Orient) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(SplitterDelegateIvars {
            orient,
            min_first: Cell::new(0.0),
            min_second: Cell::new(0.0),
            split_pos: Cell::new(0.0),
            desired_pos: Cell::new(None),
            laid_out: Cell::new(false),
            initialized: Cell::new(false),
            enabled: Cell::new(true),
            programmatic: Cell::new(false),
            on_moved: Rc::new(Callback::new()),
        });
        unsafe { msg_send![super(this), init] }
    }
}

#[derive(Debug)]
pub struct Splitter {
    handle: Widget,
    split_view: Retained<NSSplitView>,
    first_view: Retained<NSView>,
    second_view: Retained<NSView>,
    delegate: Retained<SplitterDelegate>,
}

#[inherit_methods(from = "self.handle")]
impl Splitter {
    pub fn new(parent: impl AsContainer, orient: Orient) -> Result<Self> {
        let parent = parent.as_container();
        let mtm = parent.as_app_kit().mtm();

        catch(|| unsafe {
            let split_view = NSSplitView::new(mtm);
            // In AppKit, `isVertical == true` means a vertical divider line
            // separating left and right panes (`Orient::Horizontal`).
            split_view.setVertical(orient == Orient::Horizontal);
            split_view.setDividerStyle(NSSplitViewDividerStyle::Thin);

            let first_view = NSView::new(mtm);
            let second_view = NSView::new(mtm);
            if available!(macos = 14.0) {
                first_view.setClipsToBounds(true);
                second_view.setClipsToBounds(true);
            }

            split_view.addSubview(&first_view);
            split_view.addSubview(&second_view);

            let delegate = SplitterDelegate::new(mtm, orient);
            let del_obj = ProtocolObject::from_ref(&*delegate);
            split_view.setDelegate(Some(del_obj));

            let handle = Widget::from_nsview(parent, Retained::cast_unchecked(split_view.clone()))?;

            Ok(Self {
                handle,
                split_view,
                first_view,
                second_view,
                delegate,
            })
        })
        .flatten()
    }

    fn is_vertical(&self) -> bool {
        self.delegate.ivars().orient == Orient::Vertical
    }

    fn apply_position(&self, target_pos: f64) -> Result<()> {
        let ivars = self.delegate.ivars();
        let _guard = ProgrammaticGuard::enter(&ivars.programmatic);
        catch(|| {
            let bounds = self.split_view.bounds();
            let sash = self.split_view.dividerThickness();
            let total = if self.is_vertical() {
                bounds.size.height
            } else {
                bounds.size.width
            };
            if total <= sash {
                self.first_view.setFrame(NSRect::ZERO);
                self.second_view.setFrame(NSRect::ZERO);
                return;
            }
            let clamped = clamp_split_pos(
                target_pos,
                total,
                sash,
                ivars.min_first.get(),
                ivars.min_second.get(),
            );
            ivars.split_pos.set(clamped);
            ivars.initialized.set(true);
            self.split_view.setPosition_ofDividerAtIndex(clamped, 0);
        })
    }

    pub fn first(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::app_kit(&self.first_view)
    }

    pub fn second(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::app_kit(&self.second_view)
    }

    pub fn orient(&self) -> Result<Orient> {
        Ok(self.delegate.ivars().orient)
    }

    pub fn first_size(&self) -> Result<Size> {
        if !self.delegate.ivars().laid_out.get() {
            return Ok(Size::zero());
        }
        catch(|| from_cgsize(self.first_view.frame().size))
    }

    pub fn second_size(&self) -> Result<Size> {
        if !self.delegate.ivars().laid_out.get() {
            return Ok(Size::zero());
        }
        catch(|| from_cgsize(self.second_view.frame().size))
    }

    pub fn split_pos(&self) -> Result<f64> {
        let ivars = self.delegate.ivars();
        if let Some(desired) = ivars.desired_pos.get() {
            Ok(desired)
        } else {
            Ok(ivars.split_pos.get())
        }
    }

    pub fn set_split_pos(&mut self, pos: f64) -> Result<()> {
        let pos = if pos.is_finite() { pos.max(0.0) } else { 0.0 };
        let (total, sash) = catch(|| {
            let bounds = self.split_view.bounds();
            let total = if self.is_vertical() {
                bounds.size.height
            } else {
                bounds.size.width
            };
            (total, self.split_view.dividerThickness())
        })?;
        let ivars = self.delegate.ivars();
        ivars.initialized.set(true);
        if ivars.laid_out.get() && total > sash {
            ivars.desired_pos.set(None);
            self.apply_position(pos)?;
        } else {
            ivars.desired_pos.set(Some(pos));
            ivars.split_pos.set(pos);
        }
        Ok(())
    }

    pub fn min_sizes(&self) -> Result<(f64, f64)> {
        let ivars = self.delegate.ivars();
        Ok((ivars.min_first.get(), ivars.min_second.get()))
    }

    pub fn set_min_sizes(&mut self, min_first: f64, min_second: f64) -> Result<()> {
        let min_first = if min_first.is_finite() {
            min_first.max(0.0)
        } else {
            0.0
        };
        let min_second = if min_second.is_finite() {
            min_second.max(0.0)
        } else {
            0.0
        };
        let ivars = self.delegate.ivars();
        ivars.min_first.set(min_first);
        ivars.min_second.set(min_second);
        if ivars.laid_out.get() {
            let current = self.split_pos()?;
            self.apply_position(current)?;
        }
        Ok(())
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.delegate.ivars().enabled.get())
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.delegate.ivars().enabled.set(v);
        let _ = catch(|| {
            if let Some(window) = self.split_view.window() {
                window.invalidateCursorRectsForView(&self.split_view);
            }
        });
        Ok(())
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, v: Size) -> Result<()> {
        let ivars = self.delegate.ivars();
        let _guard = ProgrammaticGuard::enter(&ivars.programmatic);
        self.handle.set_size(v)?;
        catch(|| {
            layout_split_subviews(&self.split_view, ivars);
        })
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        let sash = catch(|| self.split_view.dividerThickness()).unwrap_or(1.0);
        let ivars = self.delegate.ivars();
        let min_extent = ivars.min_first.get() + ivars.min_second.get() + sash;
        let minimum = if self.is_vertical() {
            Size::new(0.0, min_extent)
        } else {
            Size::new(min_extent, 0.0)
        };
        Ok(Measurement::new(minimum, minimum))
    }

    pub async fn wait_moved(&self) {
        self.delegate.ivars().on_moved.wait().await
    }
}

impl Drop for Splitter {
    fn drop(&mut self) {
        let _ = catch(|| {
            self.split_view.setDelegate(None);
        });
    }
}

winio_handle::impl_as_widget!(Splitter, handle);
