use std::{borrow::Cow, cell::RefCell, rc::Rc};

use image::{DynamicImage, RgbaImage};
use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{
    BitmapRect, BitmapSize, BrushPen, Color, CursorShape, DrawingImageOptions, Font,
    InterpolationMode, KeyEvent, LinearGradientBrush, Measurement, MouseEvent, MouseMoveEvent,
    MouseWheelEvent, Point, RadialGradientBrush, Rect, RelativePoint, Size, SolidColorBrush,
    Transform,
};

#[cfg(feature = "accessibility")]
use crate::registry::CanvasState;
use crate::{
    Error, Result, Widget,
    registry::{self, DrawOp, WidgetExtra, WidgetKind, WidgetRecord},
};

#[derive(Debug)]
pub struct Canvas {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Canvas {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::Canvas,
            Some(parent_id),
            true,
            WidgetExtra::Canvas(Box::default()),
        );
        Ok(Self { handle })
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

    pub fn scale_factor(&self) -> Result<f64> {
        let override_sf = self.handle.record.borrow().scale_factor_override;
        Ok(override_sf.unwrap_or_else(|| registry::with_registry(|r| r.scale_factor)))
    }

    pub fn set_cursor(&mut self, cursor: CursorShape) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Canvas(c) = &mut rec.extra else {
            unreachable!();
        };
        c.cursor = cursor;
        Ok(())
    }

    pub fn set_mouse_capture(&mut self, capture: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Canvas(c) = &mut rec.extra else {
            unreachable!();
        };
        c.mouse_captured = capture;
        Ok(())
    }

    pub fn focus(&mut self) -> Result<()> {
        registry::set_focus(Some(self.handle.id));
        Ok(())
    }

    pub fn is_focused(&self) -> Result<bool> {
        Ok(self.handle.record.borrow().focused)
    }

    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        {
            let mut rec = self.handle.record.borrow_mut();
            let WidgetExtra::Canvas(c) = &mut rec.extra else {
                unreachable!();
            };
            c.draw_ops.clear();
            c.transform = Transform::identity();
            c.interpolation_mode = InterpolationMode::Linear;
            c.clip_stack.clear();
        }
        Ok(DrawingContext {
            target: DrawTarget::Canvas(self.handle.record.clone()),
            _marker: std::marker::PhantomData,
        })
    }

    pub async fn wait_mouse_move(&self) -> MouseMoveEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_move.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_enter(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_enter.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_leave(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_leave.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_down(&self) -> MouseEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_down.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_up(&self) -> MouseEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_up.clone()
        };
        sig.wait().await
    }

    pub async fn wait_mouse_wheel(&self) -> MouseWheelEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_mouse_wheel.clone()
        };
        sig.wait().await
    }

    pub async fn wait_key_down(&self) -> KeyEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_key_down.clone()
        };
        sig.wait().await
    }

    pub async fn wait_key_up(&self) -> KeyEvent {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_key_up.clone()
        };
        sig.wait().await
    }

    pub async fn wait_key_char(&self) -> char {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_key_char.clone()
        };
        sig.wait().await
    }

    pub async fn wait_focus_in(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_focus_in.clone()
        };
        sig.wait().await
    }

    pub async fn wait_focus_out(&self) {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_focus_out.clone()
        };
        sig.wait().await
    }

    pub async fn wait_context_menu(&self) -> Point {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_context_menu.clone()
        };
        sig.wait().await
    }

    #[cfg(feature = "accessibility")]
    pub fn enable_accessibility(&mut self, initial_tree: accesskit::TreeUpdate) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Canvas(c) = &mut rec.extra else {
            unreachable!();
        };
        c.a11y_enabled = true;
        c.a11y_nodes.clear();
        apply_a11y_update(c, initial_tree);
        Ok(())
    }

    #[cfg(feature = "accessibility")]
    pub fn update_accessibility(&mut self, update: accesskit::TreeUpdate) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Canvas(c) = &mut rec.extra else {
            unreachable!();
        };
        if c.a11y_enabled {
            apply_a11y_update(c, update);
        }
        Ok(())
    }

    #[cfg(feature = "accessibility")]
    pub async fn wait_accessibility_action(&self) -> accesskit::ActionRequest {
        let sig = {
            let rec = self.handle.record.borrow();
            let WidgetExtra::Canvas(c) = &rec.extra else {
                unreachable!();
            };
            c.on_a11y_action.clone()
        };
        sig.wait().await
    }
}

#[cfg(feature = "accessibility")]
fn apply_a11y_update(c: &mut CanvasState, update: accesskit::TreeUpdate) {
    if let Some(tree) = &update.tree {
        c.a11y_root = Some(tree.root);
    }
    c.a11y_focus = Some(update.focus);
    for (id, node) in &update.nodes {
        c.a11y_nodes.insert(*id, node.clone());
    }
    if let Some(root) = c.a11y_root {
        let mut reachable = std::collections::HashSet::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if reachable.insert(id)
                && let Some(node) = c.a11y_nodes.get(&id)
            {
                for &child in node.children() {
                    stack.push(child);
                }
            }
        }
        c.a11y_nodes.retain(|id, _| reachable.contains(id));
    }
    c.a11y_updates.push(update);
}

winio_handle::impl_as_widget!(Canvas, handle);

pub trait Brush {}

impl<B: Brush> Brush for &B {}

impl Brush for SolidColorBrush {}

impl Brush for LinearGradientBrush {}

impl Brush for RadialGradientBrush {}

pub trait Pen {}

impl<P: Pen> Pen for &P {}

impl<B: Brush> Pen for BrushPen<B> {}

enum DrawTarget {
    Canvas(Rc<RefCell<WidgetRecord>>),
    Image {
        transform: Transform,
        interpolation_mode: InterpolationMode,
        clip_stack: Vec<Rect>,
    },
}

pub struct DrawingContext<'a> {
    target: DrawTarget,
    _marker: std::marker::PhantomData<&'a mut ()>,
}

impl DrawingContext<'_> {
    fn record_op(&mut self, op: DrawOp) {
        if let DrawTarget::Canvas(rec) = &self.target {
            let mut r = rec.borrow_mut();
            if let WidgetExtra::Canvas(c) = &mut r.extra {
                c.draw_ops.push(op);
            }
        }
    }

    pub fn close(self) -> Result<()> {
        Ok(())
    }

    pub fn set_transform(&mut self, transform: Transform) -> Result<()> {
        match &mut self.target {
            DrawTarget::Canvas(rec) => {
                let mut r = rec.borrow_mut();
                if let WidgetExtra::Canvas(c) = &mut r.extra {
                    c.transform = transform;
                    c.draw_ops.push(DrawOp::SetTransform(transform));
                }
            }
            DrawTarget::Image { transform: t, .. } => {
                *t = transform;
            }
        }
        Ok(())
    }

    pub fn transform(&self) -> Result<Transform> {
        match &self.target {
            DrawTarget::Canvas(rec) => {
                let r = rec.borrow();
                let WidgetExtra::Canvas(c) = &r.extra else {
                    unreachable!();
                };
                Ok(c.transform)
            }
            DrawTarget::Image { transform, .. } => Ok(*transform),
        }
    }

    pub fn clear(&mut self, color: Color) -> Result<()> {
        self.record_op(DrawOp::Clear(color));
        Ok(())
    }

    pub fn push_clip(&mut self, rect: Rect) -> Result<()> {
        match &mut self.target {
            DrawTarget::Canvas(rec) => {
                let mut r = rec.borrow_mut();
                if let WidgetExtra::Canvas(c) = &mut r.extra {
                    c.clip_stack.push(rect);
                    c.draw_ops.push(DrawOp::PushClip(rect));
                }
            }
            DrawTarget::Image { clip_stack, .. } => {
                clip_stack.push(rect);
            }
        }
        Ok(())
    }

    pub fn pop_clip(&mut self) -> Result<()> {
        match &mut self.target {
            DrawTarget::Canvas(rec) => {
                let mut r = rec.borrow_mut();
                if let WidgetExtra::Canvas(c) = &mut r.extra {
                    c.clip_stack.pop();
                    c.draw_ops.push(DrawOp::PopClip);
                }
            }
            DrawTarget::Image { clip_stack, .. } => {
                clip_stack.pop();
            }
        }
        Ok(())
    }

    pub fn interpolation_mode(&self) -> InterpolationMode {
        match &self.target {
            DrawTarget::Canvas(rec) => {
                let r = rec.borrow();
                let WidgetExtra::Canvas(c) = &r.extra else {
                    unreachable!();
                };
                c.interpolation_mode
            }
            DrawTarget::Image {
                interpolation_mode, ..
            } => *interpolation_mode,
        }
    }

    pub fn set_interpolation_mode(&mut self, mode: InterpolationMode) {
        match &mut self.target {
            DrawTarget::Canvas(rec) => {
                let mut r = rec.borrow_mut();
                if let WidgetExtra::Canvas(c) = &mut r.extra {
                    c.interpolation_mode = mode;
                    c.draw_ops.push(DrawOp::SetInterpolationMode(mode));
                }
            }
            DrawTarget::Image {
                interpolation_mode, ..
            } => {
                *interpolation_mode = mode;
            }
        }
    }

    pub fn draw_path(&mut self, _pen: impl Pen, _path: &DrawingPath) -> Result<()> {
        self.record_op(DrawOp::DrawPath);
        Ok(())
    }

    pub fn fill_path(&mut self, _brush: impl Brush, _path: &DrawingPath) -> Result<()> {
        self.record_op(DrawOp::FillPath);
        Ok(())
    }

    pub fn draw_arc(&mut self, _pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.record_op(DrawOp::DrawArc { rect, start, end });
        Ok(())
    }

    pub fn draw_pie(&mut self, _pen: impl Pen, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.record_op(DrawOp::DrawPie { rect, start, end });
        Ok(())
    }

    pub fn fill_pie(&mut self, _brush: impl Brush, rect: Rect, start: f64, end: f64) -> Result<()> {
        self.record_op(DrawOp::FillPie { rect, start, end });
        Ok(())
    }

    pub fn draw_ellipse(&mut self, _pen: impl Pen, rect: Rect) -> Result<()> {
        self.record_op(DrawOp::DrawEllipse(rect));
        Ok(())
    }

    pub fn fill_ellipse(&mut self, _brush: impl Brush, rect: Rect) -> Result<()> {
        self.record_op(DrawOp::FillEllipse(rect));
        Ok(())
    }

    pub fn draw_line(&mut self, _pen: impl Pen, start: Point, end: Point) -> Result<()> {
        self.record_op(DrawOp::DrawLine { start, end });
        Ok(())
    }

    pub fn draw_rect(&mut self, _pen: impl Pen, rect: Rect) -> Result<()> {
        self.record_op(DrawOp::DrawRect(rect));
        Ok(())
    }

    pub fn fill_rect(&mut self, _brush: impl Brush, rect: Rect) -> Result<()> {
        self.record_op(DrawOp::FillRect(rect));
        Ok(())
    }

    pub fn draw_round_rect(&mut self, _pen: impl Pen, rect: Rect, round: Size) -> Result<()> {
        self.record_op(DrawOp::DrawRoundRect { rect, round });
        Ok(())
    }

    pub fn fill_round_rect(&mut self, _brush: impl Brush, rect: Rect, round: Size) -> Result<()> {
        self.record_op(DrawOp::FillRoundRect { rect, round });
        Ok(())
    }

    pub fn draw_str(
        &mut self,
        _brush: impl Brush,
        font: Font,
        anchor: RelativePoint,
        pos: Point,
        text: &str,
    ) -> Result<()> {
        self.record_op(DrawOp::DrawStr {
            font,
            anchor,
            pos,
            text: text.to_string(),
        });
        Ok(())
    }

    pub fn measure_str(&self, font: Font, text: &str) -> Result<Size> {
        let lines: Vec<&str> = text.split('\n').collect();
        let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let width = (max_chars as f64) * font.size * 0.6;
        let height = (lines.len().max(1) as f64) * font.size * 1.2;
        Ok(Size::new(width, height))
    }

    pub fn create_image(&self, image: Cow<'_, DynamicImage>) -> Result<DrawingImage> {
        Ok(DrawingImage {
            inner: image.into_owned(),
        })
    }

    pub fn create_image_with_options(
        &self,
        image: Cow<'_, DynamicImage>,
        _options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        Ok(DrawingImage {
            inner: image.into_owned(),
        })
    }

    pub fn create_image_from_rgba_bytes(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        _options: DrawingImageOptions,
    ) -> Result<DrawingImage> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or(Error::InvalidHandle)?;
        if pixels.len() != expected {
            return Err(Error::InvalidHandle);
        }
        let img =
            RgbaImage::from_raw(width, height, pixels.to_vec()).ok_or(Error::InvalidHandle)?;
        Ok(DrawingImage {
            inner: DynamicImage::ImageRgba8(img),
        })
    }

    pub fn draw_image(
        &mut self,
        _image: &DrawingImage,
        rect: Rect,
        clip: Option<BitmapRect>,
    ) -> Result<()> {
        self.record_op(DrawOp::DrawImage { rect, clip });
        Ok(())
    }

    pub fn create_path_builder(&self, start: Point) -> Result<DrawingPathBuilder> {
        Ok(DrawingPathBuilder {
            points: vec![start],
        })
    }
}

#[derive(Debug, Clone)]
pub struct DrawingImage {
    pub(crate) inner: DynamicImage,
}

impl DrawingImage {
    pub fn new(size: BitmapSize) -> Result<Self> {
        let w = u32::try_from(size.width).map_err(|_| Error::InvalidHandle)?;
        let h = u32::try_from(size.height).map_err(|_| Error::InvalidHandle)?;
        Ok(Self {
            inner: DynamicImage::ImageRgba8(RgbaImage::new(w, h)),
        })
    }

    pub fn size(&self) -> Result<BitmapSize> {
        Ok(BitmapSize::new(
            self.inner.width() as usize,
            self.inner.height() as usize,
        ))
    }

    pub fn context(&mut self) -> Result<DrawingContext<'_>> {
        Ok(DrawingContext {
            target: DrawTarget::Image {
                transform: Transform::identity(),
                interpolation_mode: InterpolationMode::Linear,
                clip_stack: Vec::new(),
            },
            _marker: std::marker::PhantomData,
        })
    }
}

#[derive(Debug, Clone)]
pub struct DrawingPath {
    #[allow(dead_code)]
    points: Vec<Point>,
    #[allow(dead_code)]
    closed: bool,
}

#[derive(Debug, Clone)]
pub struct DrawingPathBuilder {
    points: Vec<Point>,
}

impl DrawingPathBuilder {
    pub fn add_line(&mut self, p: Point) -> Result<()> {
        self.points.push(p);
        Ok(())
    }

    pub fn add_arc(
        &mut self,
        center: Point,
        _radius: Size,
        _start: f64,
        _end: f64,
        _clockwise: bool,
    ) -> Result<()> {
        self.points.push(center);
        Ok(())
    }

    pub fn add_bezier(&mut self, _p1: Point, _p2: Point, p3: Point) -> Result<()> {
        self.points.push(p3);
        Ok(())
    }

    pub fn build(self, close: bool) -> Result<DrawingPath> {
        Ok(DrawingPath {
            points: self.points,
            closed: close,
        })
    }
}
