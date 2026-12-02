use std::{cell::Cell, rc::Rc};

use objc2::{
    DeclaredClass, MainThreadOnly, Message, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::ProtocolObject,
};
use objc2_app_kit::{NSPopover, NSPopoverBehavior, NSPopoverDelegate, NSView, NSViewController};
use objc2_foundation::{MainThreadMarker, NSNotification, NSObject, NSObjectProtocol, NSRectEdge};
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWidget, AsWindow, BorrowedContainer};
use winio_primitive::{PopoverEdge, Rect, Size};

use crate::{
    Error, GlobalRuntime, Result, catch, from_cgsize, to_cgrect, to_cgsize, transform_rect,
};

#[derive(Debug)]
struct PopoverDelegateIvars {
    on_dismiss: Rc<Callback>,
}

impl Default for PopoverDelegateIvars {
    fn default() -> Self {
        Self {
            on_dismiss: Rc::new(Callback::new()),
        }
    }
}

define_class! {
    #[unsafe(super(NSObject))]
    #[name = "WinioPopoverDelegate"]
    #[ivars = PopoverDelegateIvars]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug)]
    struct PopoverDelegate;

    #[allow(non_snake_case)]
    impl PopoverDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(PopoverDelegateIvars::default());
            unsafe { msg_send![super(this), init] }
        }
    }

    unsafe impl NSObjectProtocol for PopoverDelegate {}

    #[allow(non_snake_case)]
    unsafe impl NSPopoverDelegate for PopoverDelegate {
        #[unsafe(method(popoverDidClose:))]
        fn popoverDidClose(&self, _notification: &NSNotification) {
            let _keep_alive = self.retain();
            self.ivars().on_dismiss.clone().signal::<GlobalRuntime>(());
        }
    }
}

impl PopoverDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<Self>(), init] }
    }
}

#[derive(Debug)]
pub struct Popover {
    popover: Retained<NSPopover>,
    #[allow(dead_code)]
    controller: Retained<NSViewController>,
    content_view: Retained<NSView>,
    delegate: Retained<PopoverDelegate>,
    content_size: Cell<Size>,
}

impl Popover {
    pub fn new(_owner: impl AsWindow) -> Result<Self> {
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        catch(|| {
            let popover = NSPopover::new(mtm);
            popover.setBehavior(NSPopoverBehavior::Transient);

            let content_view = NSView::new(mtm);
            let controller = NSViewController::new(mtm);
            controller.setView(&content_view);
            popover.setContentViewController(Some(&controller));

            let delegate = PopoverDelegate::new(mtm);
            let del_obj = ProtocolObject::from_ref(&*delegate);
            popover.setDelegate(Some(del_obj));

            Self {
                popover,
                controller,
                content_view,
                delegate,
                content_size: Cell::new(Size::zero()),
            }
        })
    }

    pub fn show_anchored(
        &mut self,
        anchor: impl AsWidget,
        anchor_rect: Rect,
        preferred_edge: PopoverEdge,
        content_size: Size,
    ) -> Result<()> {
        let view = anchor.as_widget().as_app_kit();
        self.content_size.set(content_size);
        catch(|| {
            let old_h = self.content_view.frame().size.height;
            let cg_size = to_cgsize(content_size);
            self.content_view.setFrameSize(cg_size);
            let ydiff = cg_size.height - old_h;
            if ydiff != 0.0 {
                for subview in self.content_view.subviews().iter() {
                    let mut frame = subview.frame();
                    frame.origin.y += ydiff;
                    subview.setFrame(frame);
                }
            }
            self.popover.setContentSize(cg_size);

            let flipped = view.isFlipped();
            let ns_rect = if flipped {
                to_cgrect(anchor_rect)
            } else {
                transform_rect(from_cgsize(view.bounds().size), anchor_rect)
            };
            let edge = match (preferred_edge, flipped) {
                (PopoverEdge::Left, _) => NSRectEdge::MinX,
                (PopoverEdge::Right, _) => NSRectEdge::MaxX,
                (PopoverEdge::Top, true) | (PopoverEdge::Bottom, false) => NSRectEdge::MinY,
                (PopoverEdge::Bottom, true) | (PopoverEdge::Top, false) => NSRectEdge::MaxY,
            };
            self.popover
                .showRelativeToRect_ofView_preferredEdge(ns_rect, view, edge);
        })
    }

    pub fn hide(&mut self) -> Result<()> {
        catch(|| {
            self.popover.close();
        })
    }

    pub fn is_shown(&self) -> Result<bool> {
        catch(|| self.popover.isShown())
    }

    pub fn content_size(&self) -> Result<Size> {
        Ok(self.content_size.get())
    }

    pub async fn wait_dismissed(&self) {
        self.delegate.ivars().on_dismiss.wait().await
    }
}

impl Drop for Popover {
    fn drop(&mut self) {
        let _ = catch(|| {
            self.popover.setDelegate(None);
            self.popover.close();
        });
    }
}

impl AsContainer for Popover {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::app_kit(&self.content_view)
    }
}
