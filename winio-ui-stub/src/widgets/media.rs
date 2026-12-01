use std::time::Duration;

use inherit_methods_macro::inherit_methods;
use winio_handle::AsContainer;
use winio_primitive::{Measurement, Point, Size};

use crate::{
    Result, Widget,
    registry::{MediaState, WidgetExtra, WidgetKind},
};

#[derive(Debug)]
pub struct Media {
    handle: Widget,
}

#[inherit_methods(from = "self.handle")]
impl Media {
    pub fn new(parent: impl AsContainer) -> Result<Self> {
        let parent_id = parent.as_container().as_stub();
        let handle = Widget::new(
            WidgetKind::Media,
            Some(parent_id),
            true,
            WidgetExtra::Media(MediaState::default()),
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

    pub fn url(&self) -> Result<String> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Media(m) = &rec.extra else {
            unreachable!();
        };
        Ok(m.url.clone())
    }

    pub async fn load(&mut self, url: impl AsRef<str>) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Media(m) = &mut rec.extra else {
            unreachable!();
        };
        m.url = url.as_ref().to_string();
        m.current_time = Duration::ZERO;
        Ok(())
    }

    pub fn play(&mut self) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Media(m) = &mut rec.extra else {
            unreachable!();
        };
        m.playing = true;
        Ok(())
    }

    pub fn pause(&mut self) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Media(m) = &mut rec.extra else {
            unreachable!();
        };
        m.playing = false;
        Ok(())
    }

    pub fn full_time(&self) -> Result<Option<Duration>> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Media(m) = &rec.extra else {
            unreachable!();
        };
        Ok(m.full_time)
    }

    pub fn current_time(&self) -> Result<Duration> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Media(m) = &rec.extra else {
            unreachable!();
        };
        Ok(m.current_time)
    }

    pub fn set_current_time(&mut self, time: Duration) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Media(m) = &mut rec.extra else {
            unreachable!();
        };
        m.current_time = time;
        Ok(())
    }

    pub fn volume(&self) -> Result<f64> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Media(m) = &rec.extra else {
            unreachable!();
        };
        Ok(m.volume)
    }

    pub fn set_volume(&mut self, v: f64) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Media(m) = &mut rec.extra else {
            unreachable!();
        };
        m.volume = v.clamp(0.0, 1.0);
        Ok(())
    }

    pub fn is_muted(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Media(m) = &rec.extra else {
            unreachable!();
        };
        Ok(m.muted)
    }

    pub fn set_muted(&mut self, v: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Media(m) = &mut rec.extra else {
            unreachable!();
        };
        m.muted = v;
        Ok(())
    }

    pub fn is_looped(&self) -> Result<bool> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Media(m) = &rec.extra else {
            unreachable!();
        };
        Ok(m.looped)
    }

    pub fn set_looped(&mut self, v: bool) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Media(m) = &mut rec.extra else {
            unreachable!();
        };
        m.looped = v;
        Ok(())
    }

    pub fn playback_rate(&self) -> Result<f64> {
        let rec = self.handle.record.borrow();
        let WidgetExtra::Media(m) = &rec.extra else {
            unreachable!();
        };
        Ok(m.playback_rate)
    }

    pub fn set_playback_rate(&mut self, v: f64) -> Result<()> {
        let mut rec = self.handle.record.borrow_mut();
        let WidgetExtra::Media(m) = &mut rec.extra else {
            unreachable!();
        };
        m.playback_rate = v;
        Ok(())
    }
}

winio_handle::impl_as_widget!(Media, handle);
