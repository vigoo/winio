use std::{cell::Cell, rc::Rc};

use inherit_methods_macro::inherit_methods;
use send_wrapper::SendWrapper;
use windows_core::{EventRevoker, HSTRING, Interface, h};
use windows_reference::IReference;
use winio_callback::Callback;
use winio_handle::{AsContainer, AsWidget, BorrowedContainer};
use winio_primitive::{Measurement, Orient, Point, Size, clamp_split_pos};
use winui3::Microsoft::UI::{
    Input::{InputCursor, InputSystemCursor, InputSystemCursorShape},
    Xaml::{self as MUX, Controls as MUXC, Media as MUXM},
};

use crate::{GlobalRuntime, Result, View, Widget};

const SASH_THICKNESS_LOGICAL: f64 = 5.0;

struct SplitterState {
    root: MUXC::Canvas,
    first_elem: MUX::FrameworkElement,
    second_elem: MUX::FrameworkElement,
    first_clip: MUXM::RectangleGeometry,
    second_clip: MUXM::RectangleGeometry,
    sash: MUXC::Canvas,
    sash_line: MUXC::Canvas,
    orient: Orient,
    min_first: Cell<f64>,
    min_second: Cell<f64>,
    split_pos: Cell<f64>,
    desired_pos: Cell<Option<f64>>,
    laid_out: Cell<bool>,
    initialized: Cell<bool>,
    last_size: Cell<Size>,
    enabled: Cell<bool>,
    dragging: Cell<bool>,
    drag_start_root: Cell<f64>,
    drag_start_pos: Cell<f64>,
    on_moved: SendWrapper<Rc<Callback<()>>>,
}

impl std::fmt::Debug for SplitterState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SplitterState")
            .field("orient", &self.orient)
            .field("split_pos", &self.split_pos.get())
            .finish_non_exhaustive()
    }
}

impl SplitterState {
    fn is_vertical(&self) -> bool {
        self.orient == Orient::Vertical
    }

    fn zero_children(&self) -> Result<()> {
        set_canvas_rect(
            &self.first_elem,
            (0.0, 0.0, 0.0, 0.0),
            Some(&self.first_clip),
        )?;
        set_canvas_rect(
            &self.second_elem,
            (0.0, 0.0, 0.0, 0.0),
            Some(&self.second_clip),
        )?;
        set_canvas_rect(&self.sash.cast()?, (0.0, 0.0, 0.0, 0.0), None)?;
        set_canvas_rect(&self.sash_line.cast()?, (0.0, 0.0, 0.0, 0.0), None)?;
        Ok(())
    }

    fn apply_layout_with_pos(&self, target_pos: f64, from_user: bool) -> Result<bool> {
        let size = self.last_size.get();
        let total = if self.is_vertical() {
            size.height
        } else {
            size.width
        };
        if total <= SASH_THICKNESS_LOGICAL {
            self.zero_children()?;
            return Ok(false);
        }
        let clamped = clamp_split_pos(
            target_pos,
            total,
            SASH_THICKNESS_LOGICAL,
            self.min_first.get(),
            self.min_second.get(),
        );
        let old = self.split_pos.replace(clamped);
        self.initialized.set(true);
        if from_user {
            self.desired_pos.set(None);
        }

        let available = (total - SASH_THICKNESS_LOGICAL).max(0.0);
        let second_extent = (available - clamped).max(0.0);
        let (first_rect, sash_rect, line_rect, second_rect) = if self.is_vertical() {
            let w = size.width.max(0.0);
            let line_y = ((SASH_THICKNESS_LOGICAL - 1.0) * 0.5).floor().max(0.0);
            (
                (0.0, 0.0, w, clamped),
                (0.0, clamped, w, SASH_THICKNESS_LOGICAL),
                (0.0, line_y, w, 1.0),
                (0.0, clamped + SASH_THICKNESS_LOGICAL, w, second_extent),
            )
        } else {
            let h = size.height.max(0.0);
            let line_x = ((SASH_THICKNESS_LOGICAL - 1.0) * 0.5).floor().max(0.0);
            (
                (0.0, 0.0, clamped, h),
                (clamped, 0.0, SASH_THICKNESS_LOGICAL, h),
                (line_x, 0.0, 1.0, h),
                (clamped + SASH_THICKNESS_LOGICAL, 0.0, second_extent, h),
            )
        };

        set_canvas_rect(&self.first_elem, first_rect, Some(&self.first_clip))?;
        set_canvas_rect(&self.second_elem, second_rect, Some(&self.second_clip))?;
        set_canvas_rect(&self.sash.cast()?, sash_rect, None)?;
        set_canvas_rect(&self.sash_line.cast()?, line_rect, None)?;

        Ok((clamped - old).abs() > 0.01)
    }
}

fn set_canvas_rect(
    elem: &MUX::FrameworkElement,
    (x, y, w, h): (f64, f64, f64, f64),
    clip: Option<&MUXM::RectangleGeometry>,
) -> Result<()> {
    let w = w.max(0.0);
    let h = h.max(0.0);
    MUXC::Canvas::SetLeft(elem, x)?;
    MUXC::Canvas::SetTop(elem, y)?;
    elem.SetWidth(w)?;
    elem.SetHeight(h)?;
    if let Some(geo) = clip {
        geo.SetRect(windows::Foundation::Rect {
            X: 0.0,
            Y: 0.0,
            Width: w as f32,
            Height: h as f32,
        })?;
    }
    Ok(())
}

fn sanitize_size(s: Size) -> Size {
    Size::new(
        if s.width.is_finite() {
            s.width.max(0.0)
        } else {
            0.0
        },
        if s.height.is_finite() {
            s.height.max(0.0)
        } else {
            0.0
        },
    )
}

fn divider_brush() -> Result<MUXM::Brush> {
    lookup_brush(h!("DividerStrokeColorDefaultBrush"))
        .or_else(|_| lookup_brush(h!("ControlStrokeColorDefaultBrush")))
}

fn lookup_brush(key: &HSTRING) -> Result<MUXM::Brush> {
    let resources = MUX::Application::Current()?.Resources()?;
    let key = IReference::<HSTRING>::from(key);
    resources.Lookup(&key)?.cast()
}

pub struct Splitter {
    _revokers: Vec<EventRevoker>,
    handle: Widget,
    first: View,
    second: View,
    state: SendWrapper<Rc<SplitterState>>,
}

impl std::fmt::Debug for Splitter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Splitter")
            .field("state", &*self.state)
            .finish_non_exhaustive()
    }
}

#[inherit_methods(from = "self.handle")]
impl Splitter {
    pub fn new(parent: impl AsContainer, orient: Orient) -> Result<Self> {
        let root = MUXC::Canvas::new()?;
        let first = View::new(BorrowedContainer::winui(&root))?;
        let second = View::new(BorrowedContainer::winui(&root))?;

        let first_elem = first.as_widget().as_winui().clone();
        let second_elem = second.as_widget().as_winui().clone();
        let first_clip = MUXM::RectangleGeometry::new()?;
        let second_clip = MUXM::RectangleGeometry::new()?;
        first_elem.SetClip(&first_clip)?;
        second_elem.SetClip(&second_clip)?;

        let sash = MUXC::Canvas::new()?;
        let transparent: MUXM::Brush = MUXM::SolidColorBrush::new()?.cast()?;
        sash.SetBackground(&transparent)?;

        let sash_line = MUXC::Canvas::new()?;
        sash_line.SetIsHitTestVisible(false)?;
        if let Ok(brush) = divider_brush() {
            let _ = sash_line.SetBackground(&brush);
        }
        sash.Children()?.Append(&sash_line)?;

        let cursor_shape = if orient == Orient::Vertical {
            InputSystemCursorShape::SizeNorthSouth
        } else {
            InputSystemCursorShape::SizeWestEast
        };
        if let Ok(sys_cursor) = InputSystemCursor::Create(cursor_shape)
            && let Ok(input_cursor) = sys_cursor.cast::<InputCursor>()
        {
            let _ = sash.SetProtectedCursor(&input_cursor);
        }

        root.Children()?.Append(&sash)?;

        let state = SendWrapper::new(Rc::new(SplitterState {
            root: root.clone(),
            first_elem,
            second_elem,
            first_clip,
            second_clip,
            sash: sash.clone(),
            sash_line: sash_line.clone(),
            orient,
            min_first: Cell::new(0.0),
            min_second: Cell::new(0.0),
            split_pos: Cell::new(0.0),
            desired_pos: Cell::new(None),
            laid_out: Cell::new(false),
            initialized: Cell::new(false),
            last_size: Cell::new(Size::zero()),
            enabled: Cell::new(true),
            dragging: Cell::new(false),
            drag_start_root: Cell::new(0.0),
            drag_start_pos: Cell::new(0.0),
            on_moved: SendWrapper::new(Rc::new(Callback::new())),
        }));
        state.zero_children()?;

        let mut revokers = Vec::with_capacity(6);
        {
            let sash_line = sash_line.clone();
            revokers.push(root.ActualThemeChanged(move |_, _| {
                if let Ok(brush) = divider_brush() {
                    let _ = sash_line.SetBackground(&brush);
                }
                Ok(())
            })?);
        }
        {
            let state = state.clone();
            revokers.push(sash.PointerPressed(move |_, args| {
                if !state.enabled.get() {
                    return Ok(());
                }
                let args = args.ok()?;
                let pt = args.GetCurrentPoint(&state.root)?;
                if pt.Properties()?.IsLeftButtonPressed()? {
                    let pos = pt.Position()?;
                    state.drag_start_root.set(if state.is_vertical() {
                        f64::from(pos.Y)
                    } else {
                        f64::from(pos.X)
                    });
                    state.drag_start_pos.set(state.split_pos.get());
                    state.dragging.set(true);
                    let pointer = args.Pointer()?;
                    let _ = state.sash.CapturePointer(&pointer);
                    args.SetHandled(true)?;
                }
                Ok(())
            })?);
        }
        {
            let state = state.clone();
            revokers.push(sash.PointerMoved(move |_, args| {
                if !state.dragging.get() {
                    return Ok(());
                }
                let args = args.ok()?;
                let pt = args.GetCurrentPoint(&state.root)?;
                let pos = pt.Position()?;
                let cur = if state.is_vertical() {
                    f64::from(pos.Y)
                } else {
                    f64::from(pos.X)
                };
                let target = state.drag_start_pos.get() + (cur - state.drag_start_root.get());
                if state.apply_layout_with_pos(target, true)? {
                    let on_moved = state.on_moved.clone();
                    on_moved.signal::<GlobalRuntime>(());
                }
                args.SetHandled(true)?;
                Ok(())
            })?);
        }
        {
            let state = state.clone();
            revokers.push(sash.PointerReleased(move |_, args| {
                if state.dragging.replace(false) {
                    let args = args.ok()?;
                    let _ = state.sash.ReleasePointerCaptures();
                    args.SetHandled(true)?;
                }
                Ok(())
            })?);
        }
        {
            let state = state.clone();
            revokers.push(sash.PointerCanceled(move |_, _| {
                state.dragging.set(false);
                Ok(())
            })?);
        }
        {
            let state = state.clone();
            revokers.push(sash.PointerCaptureLost(move |_, _| {
                state.dragging.set(false);
                Ok(())
            })?);
        }

        let handle = Widget::new(parent, root.cast()?)?;
        Ok(Self {
            handle,
            first,
            second,
            state,
            _revokers: revokers,
        })
    }

    pub fn first(&self) -> BorrowedContainer<'_> {
        self.first.as_container()
    }

    pub fn second(&self) -> BorrowedContainer<'_> {
        self.second.as_container()
    }

    pub fn orient(&self) -> Result<Orient> {
        Ok(self.state.orient)
    }

    pub fn first_size(&self) -> Result<Size> {
        if !self.state.laid_out.get() {
            return Ok(Size::zero());
        }
        Ok(sanitize_size(self.first.size()?))
    }

    pub fn second_size(&self) -> Result<Size> {
        if !self.state.laid_out.get() {
            return Ok(Size::zero());
        }
        Ok(sanitize_size(self.second.size()?))
    }

    pub fn split_pos(&self) -> Result<f64> {
        if let Some(desired) = self.state.desired_pos.get() {
            Ok(desired)
        } else {
            Ok(self.state.split_pos.get())
        }
    }

    pub fn set_split_pos(&mut self, pos: f64) -> Result<()> {
        let pos = if pos.is_finite() { pos.max(0.0) } else { 0.0 };
        self.state.initialized.set(true);
        let size = self.state.last_size.get();
        let total = if self.state.is_vertical() {
            size.height
        } else {
            size.width
        };
        if self.state.laid_out.get() && total > SASH_THICKNESS_LOGICAL {
            self.state.desired_pos.set(None);
            self.state.apply_layout_with_pos(pos, false)?;
        } else {
            self.state.desired_pos.set(Some(pos));
            self.state.split_pos.set(pos);
        }
        Ok(())
    }

    pub fn min_sizes(&self) -> Result<(f64, f64)> {
        Ok((self.state.min_first.get(), self.state.min_second.get()))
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
        self.state.min_first.set(min_first);
        self.state.min_second.set(min_second);
        if self.state.laid_out.get() {
            let current = self.split_pos()?;
            self.state.apply_layout_with_pos(current, false)?;
        }
        Ok(())
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()> {
        if !v && self.state.dragging.replace(false) {
            let _ = self.state.sash.ReleasePointerCaptures();
        }
        self.handle.set_visible(v)
    }

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.state.enabled.get())
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.state.enabled.set(v);
        if !v && self.state.dragging.replace(false) {
            let _ = self.state.sash.ReleasePointerCaptures();
        }
        self.state.sash.SetIsHitTestVisible(v)?;
        Ok(())
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.state.last_size.set(s);
        self.handle.set_size(s)?;
        let total = if self.state.is_vertical() {
            s.height
        } else {
            s.width
        };
        if total > SASH_THICKNESS_LOGICAL {
            self.state.laid_out.set(true);
            let target = if let Some(desired) = self.state.desired_pos.take() {
                desired
            } else if self.state.initialized.get() {
                self.state.split_pos.get()
            } else {
                (total - SASH_THICKNESS_LOGICAL) * 0.5
            };
            self.state.initialized.set(true);
            self.state.apply_layout_with_pos(target, false)?;
        } else {
            self.state.zero_children()?;
        }
        Ok(())
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        let min_extent =
            self.state.min_first.get() + self.state.min_second.get() + SASH_THICKNESS_LOGICAL;
        let minimum = if self.state.is_vertical() {
            Size::new(0.0, min_extent)
        } else {
            Size::new(min_extent, 0.0)
        };
        Ok(Measurement::new(minimum, minimum))
    }

    pub async fn wait_moved(&self) {
        self.state.on_moved.wait().await
    }
}

winio_handle::impl_as_widget!(Splitter, handle);
