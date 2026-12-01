use std::{cell::Cell, rc::Rc};

use inherit_methods_macro::inherit_methods;
use send_wrapper::SendWrapper;
use windows_core::Interface;
use winio_callback::Callback;
use winio_handle::{AsContainer, BorrowedContainer};
use winio_primitive::{Measurement, Point, Rect, Size, compute_scroll_to_rect};
use winui3::Microsoft::UI::Xaml::{
    Controls as MUXC, FrameworkElement, HorizontalAlignment, VerticalAlignment,
};

use crate::{GlobalRuntime, Result, Widget, widgets::Convertible};

type ScrollTarget = SendWrapper<Rc<Cell<Option<(f64, f64)>>>>;

#[derive(Debug)]
pub struct ScrollView {
    on_scroll: SendWrapper<Rc<Callback>>,
    programmatic: SendWrapper<Rc<Cell<bool>>>,
    last_programmatic: ScrollTarget,
    handle: Widget,
    view: MUXC::ScrollViewer,
    canvas: MUXC::Canvas,
}

fn set_canvas_to_fit_children(canvas: &MUXC::Canvas) -> Result<()> {
    let rect = canvas
        .Children()?
        .into_iter()
        .map(|c| {
            let c = c.cast::<FrameworkElement>()?;
            let left = MUXC::Canvas::GetLeft(&c)?;
            let top = MUXC::Canvas::GetTop(&c)?;
            let size = Size::from_native(c.DesiredSize()?);
            Result::Ok(Rect::new(Point::new(left, top), size))
        })
        .reduce(|a, b| a.and_then(|a| b.map(|b| (a, b))).map(|(a, b)| a.union(&b)))
        .unwrap_or_else(|| Ok(Rect::zero()))?;
    canvas.SetWidth(rect.max_x())?;
    canvas.SetHeight(rect.max_y())?;
    Ok(())
}

#[inherit_methods(from = "self.handle")]
impl ScrollView {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let view = MUXC::ScrollViewer::new()?;
        let canvas = MUXC::Canvas::new()?;
        canvas.SetHorizontalAlignment(HorizontalAlignment::Left)?;
        canvas.SetVerticalAlignment(VerticalAlignment::Top)?;
        view.SetContent(&canvas)?;
        view.SetHorizontalScrollBarVisibility(MUXC::ScrollBarVisibility::Auto)?;
        view.SetVerticalScrollBarVisibility(MUXC::ScrollBarVisibility::Auto)?;
        canvas
            .Loaded(|sender, _| {
                let canvas = sender.ok()?.cast::<MUXC::Canvas>()?;
                set_canvas_to_fit_children(&canvas)?;
                Ok(())
            })?
            .forget();
        let on_scroll = SendWrapper::new(Rc::new(Callback::new()));
        let programmatic = SendWrapper::new(Rc::new(Cell::new(false)));
        let last_programmatic = SendWrapper::new(Rc::new(Cell::new(None::<(f64, f64)>)));
        {
            let on_scroll = on_scroll.clone();
            let programmatic = programmatic.clone();
            let last_programmatic = last_programmatic.clone();
            view.ViewChanged(move |sender, _| {
                if programmatic.get() {
                    last_programmatic.set(None);
                    return Ok(());
                }
                if let Some((tx, ty)) = last_programmatic.replace(None)
                    && let Ok(sv) = sender.ok().and_then(|s| s.cast::<MUXC::ScrollViewer>())
                    && let (Ok(h), Ok(v)) = (sv.HorizontalOffset(), sv.VerticalOffset())
                    && (h - tx).abs() < 1.0
                    && (v - ty).abs() < 1.0
                {
                    return Ok(());
                }
                on_scroll.signal::<GlobalRuntime>(());
                Ok(())
            })?
            .forget();
        }
        Ok(Self {
            on_scroll,
            programmatic,
            last_programmatic,
            handle: Widget::new(parent, view.cast()?)?,
            view,
            canvas,
        })
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool>;

    pub fn set_enabled(&mut self, v: bool) -> Result<()>;

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.handle.set_size(s)?;
        set_canvas_to_fit_children(&self.canvas)?;
        Ok(())
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        set_canvas_to_fit_children(&self.canvas)?;
        Ok(Measurement::default())
    }

    pub fn hscroll(&self) -> Result<bool> {
        Ok(self.view.HorizontalScrollBarVisibility()? != MUXC::ScrollBarVisibility::Disabled)
    }

    pub fn set_hscroll(&mut self, v: bool) -> Result<()> {
        self.view.SetHorizontalScrollBarVisibility(if v {
            MUXC::ScrollBarVisibility::Auto
        } else {
            MUXC::ScrollBarVisibility::Disabled
        })?;
        Ok(())
    }

    pub fn vscroll(&self) -> Result<bool> {
        Ok(self.view.VerticalScrollBarVisibility()? != MUXC::ScrollBarVisibility::Disabled)
    }

    pub fn set_vscroll(&mut self, v: bool) -> Result<()> {
        self.view.SetVerticalScrollBarVisibility(if v {
            MUXC::ScrollBarVisibility::Auto
        } else {
            MUXC::ScrollBarVisibility::Disabled
        })?;
        Ok(())
    }

    pub fn scroll_pos(&self) -> Result<Point> {
        Ok(Point::new(
            self.view.HorizontalOffset()?,
            self.view.VerticalOffset()?,
        ))
    }

    pub fn set_scroll_pos(&mut self, pos: Point) -> Result<()> {
        let max_x = self.view.ScrollableWidth()?.max(0.0);
        let max_y = self.view.ScrollableHeight()?.max(0.0);
        let x = if pos.x.is_finite() { pos.x } else { 0.0 }.clamp(0.0, max_x);
        let y = if pos.y.is_finite() { pos.y } else { 0.0 }.clamp(0.0, max_y);
        self.programmatic.set(true);
        self.last_programmatic.set(Some((x, y)));
        let res = self
            .view
            .ChangeViewWithOptionalAnimation(Some(x), Some(y), None, true);
        self.programmatic.set(false);
        match res {
            Ok(true) => Ok(()),
            Ok(false) => {
                self.last_programmatic.set(None);
                Ok(())
            }
            Err(err) => {
                self.last_programmatic.set(None);
                Err(err)
            }
        }
    }

    pub fn scroll_to_rect(&mut self, rect: Rect) -> Result<()> {
        let viewport = Size::new(self.view.ViewportWidth()?, self.view.ViewportHeight()?);
        let next = compute_scroll_to_rect(self.scroll_pos()?, viewport, rect);
        self.set_scroll_pos(next)
    }

    pub async fn wait_scroll(&self) {
        self.on_scroll.wait().await;
    }

    pub async fn start(&self) -> ! {
        std::future::pending().await
    }
}

winio_handle::impl_as_widget!(ScrollView, handle);

impl AsContainer for ScrollView {
    fn as_container(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::winui(&self.canvas)
    }
}
