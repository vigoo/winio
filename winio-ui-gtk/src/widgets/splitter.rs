use std::{cell::Cell, rc::Rc};

use gtk4::{glib, glib::object::Cast, prelude::*};
use inherit_methods_macro::inherit_methods;
use winio_callback::Callback;
use winio_handle::{AsContainer, BorrowedContainer};
use winio_primitive::{Measurement, Orient, Point, Size, clamp_split_pos};

use crate::{GlobalRuntime, Result, Widget};

/// Fallback separator thickness before GTK allocates the `GtkPaned` separator.
const DEFAULT_GTK_PANED_SEPARATOR_PX: f64 = 1.0;

#[derive(Debug)]
struct SplitterState {
    orient: Orient,
    min_first: Cell<f64>,
    min_second: Cell<f64>,
    split_pos: Cell<f64>,
    desired_pos: Cell<Option<f64>>,
    laid_out: Cell<bool>,
    initialized: Cell<bool>,
    enabled: Cell<bool>,
    last_size: Cell<Size>,
    programmatic: Cell<bool>,
    resize_suppress_gen: Cell<u64>,
    resize_suppressed: Cell<bool>,
    on_moved: Callback<()>,
}

fn find_paned_separator(
    paned: &gtk4::Paned,
    first_clip: &gtk4::ScrolledWindow,
    second_clip: &gtk4::ScrolledWindow,
) -> Option<gtk4::Widget> {
    let mut child = paned.first_child();
    while let Some(w) = child {
        if w.upcast_ref::<gtk4::Widget>() != first_clip.upcast_ref::<gtk4::Widget>()
            && w.upcast_ref::<gtk4::Widget>() != second_clip.upcast_ref::<gtk4::Widget>()
        {
            return Some(w);
        }
        child = w.next_sibling();
    }
    None
}

fn measure_separator_px(
    paned: &gtk4::Paned,
    first_clip: &gtk4::ScrolledWindow,
    second_clip: &gtk4::ScrolledWindow,
    orient: Orient,
) -> f64 {
    if let Some(sep) = find_paned_separator(paned, first_clip, second_clip) {
        let px = match orient {
            Orient::Horizontal => sep.width(),
            Orient::Vertical => sep.height(),
        };
        if px > 0 {
            return f64::from(px);
        }
    }
    DEFAULT_GTK_PANED_SEPARATOR_PX
}

fn configure_clip_pane(clip: &gtk4::ScrolledWindow) {
    clip.set_hscrollbar_policy(gtk4::PolicyType::External);
    clip.set_vscrollbar_policy(gtk4::PolicyType::External);
    clip.set_kinetic_scrolling(false);
    clip.set_propagate_natural_width(false);
    clip.set_propagate_natural_height(false);
    clip.set_focusable(false);
    // Keep the internal viewport pinned at (0, 0) so wheel events or focus
    // changes never silently scroll clipped pane content offscreen.
    let hadj = clip.hadjustment();
    hadj.connect_value_changed(|adj| {
        if adj.value() != 0.0 {
            adj.set_value(0.0);
        }
    });
    let vadj = clip.vadjustment();
    vadj.connect_value_changed(|adj| {
        if adj.value() != 0.0 {
            adj.set_value(0.0);
        }
    });
}

#[derive(Debug)]
pub struct Splitter {
    paned: gtk4::Paned,
    first_clip: gtk4::ScrolledWindow,
    second_clip: gtk4::ScrolledWindow,
    first_fixed: gtk4::Fixed,
    second_fixed: gtk4::Fixed,
    handle: Widget,
    state: Rc<SplitterState>,
}

#[inherit_methods(from = "self.handle")]
impl Splitter {
    pub fn new(parent: impl AsContainer, orient: Orient) -> Result<Self> {
        let gtk_orient = match orient {
            Orient::Horizontal => gtk4::Orientation::Horizontal,
            Orient::Vertical => gtk4::Orientation::Vertical,
        };
        let paned = gtk4::Paned::new(gtk_orient);
        paned.set_shrink_start_child(true);
        paned.set_shrink_end_child(true);
        paned.set_resize_start_child(false);
        paned.set_resize_end_child(true);

        // Wrap each `GtkFixed` in a non-scrolling external `ScrolledWindow` so
        // child widgets are clipped to their pane and cannot force a minimum
        // size that locks the divider against shrinking.
        let first_fixed = gtk4::Fixed::new();
        let first_clip = gtk4::ScrolledWindow::new();
        configure_clip_pane(&first_clip);
        first_clip.set_child(Some(&first_fixed));

        let second_fixed = gtk4::Fixed::new();
        let second_clip = gtk4::ScrolledWindow::new();
        configure_clip_pane(&second_clip);
        second_clip.set_child(Some(&second_fixed));

        paned.set_start_child(Some(&first_clip));
        paned.set_end_child(Some(&second_clip));

        let handle = Widget::new(parent, unsafe { paned.clone().unsafe_cast() })?;

        let state = Rc::new(SplitterState {
            orient,
            min_first: Cell::new(0.0),
            min_second: Cell::new(0.0),
            split_pos: Cell::new(0.0),
            desired_pos: Cell::new(None),
            laid_out: Cell::new(false),
            initialized: Cell::new(false),
            enabled: Cell::new(true),
            last_size: Cell::new(Size::zero()),
            programmatic: Cell::new(false),
            resize_suppress_gen: Cell::new(0),
            resize_suppressed: Cell::new(false),
            on_moved: Callback::new(),
        });

        paned.connect_position_notify({
            let state = state.clone();
            let first_clip = first_clip.clone();
            let second_clip = second_clip.clone();
            move |paned| {
                if state.programmatic.get() {
                    return;
                }
                if !state.enabled.get() {
                    let locked = state.split_pos.get().round() as i32;
                    if paned.position() != locked {
                        state.programmatic.set(true);
                        paned.set_position(locked);
                        state.programmatic.set(false);
                    }
                    return;
                }
                let size = state.last_size.get();
                let recorded = match state.orient {
                    Orient::Horizontal => size.width,
                    Orient::Vertical => size.height,
                };
                let total = if recorded > 0.0 {
                    recorded
                } else {
                    match state.orient {
                        Orient::Horizontal => f64::from(paned.width()),
                        Orient::Vertical => f64::from(paned.height()),
                    }
                };
                let sep = measure_separator_px(paned, &first_clip, &second_clip, state.orient);
                let raw_pos = f64::from(paned.position().max(0));
                let final_pos = if total > sep {
                    let clamped = clamp_split_pos(
                        raw_pos,
                        total,
                        sep,
                        state.min_first.get(),
                        state.min_second.get(),
                    );
                    let clamped_i32 = clamped.round() as i32;
                    if clamped_i32 != paned.position() {
                        state.programmatic.set(true);
                        paned.set_position(clamped_i32);
                        state.programmatic.set(false);
                    }
                    f64::from(clamped_i32)
                } else {
                    raw_pos
                };
                let old = state.split_pos.replace(final_pos);
                state.desired_pos.set(None);
                state.initialized.set(true);
                if !state.resize_suppressed.get() && (final_pos - old).abs() > 0.5 {
                    state.on_moved.signal::<GlobalRuntime>(());
                }
            }
        });

        Ok(Self {
            paned,
            first_clip,
            second_clip,
            first_fixed,
            second_fixed,
            handle,
            state,
        })
    }

    fn is_vertical(&self) -> bool {
        self.state.orient == Orient::Vertical
    }

    fn separator_px(&self) -> f64 {
        measure_separator_px(
            &self.paned,
            &self.first_clip,
            &self.second_clip,
            self.state.orient,
        )
    }

    fn effective_size(&self) -> Result<Size> {
        let recorded = self.state.last_size.get();
        if recorded.width > 0.0 || recorded.height > 0.0 {
            return Ok(recorded);
        }
        self.handle.size()
    }

    fn total_extent(&self) -> Result<f64> {
        let s = self.effective_size()?;
        Ok(if self.is_vertical() {
            s.height
        } else {
            s.width
        })
    }

    fn sync_pane_minimums(&self, total: f64, sep: f64) {
        let available = (total - sep).max(0.0);
        let min_first = self.state.min_first.get();
        let min_second = self.state.min_second.get();
        let (eff_first, eff_second) = if available > 0.0 && min_first + min_second <= available {
            (min_first.round() as i32, min_second.round() as i32)
        } else {
            (0, 0)
        };
        if self.is_vertical() {
            self.first_clip.set_size_request(-1, eff_first);
            self.second_clip.set_size_request(-1, eff_second);
        } else {
            self.first_clip.set_size_request(eff_first, -1);
            self.second_clip.set_size_request(eff_second, -1);
        }
    }

    fn sync_separator_enabled(&self) {
        let enabled = self.state.enabled.get();
        if let Some(sep) = find_paned_separator(&self.paned, &self.first_clip, &self.second_clip) {
            sep.set_sensitive(enabled);
            sep.set_can_target(enabled);
        }
    }

    fn set_paned_position_silent(&self, pos_i32: i32) {
        self.state.split_pos.set(f64::from(pos_i32.max(0)));
        self.state.programmatic.set(true);
        self.paned.set_position(pos_i32.max(0));
        self.state.programmatic.set(false);
    }

    fn apply_position(&self, target_pos: f64) -> Result<()> {
        let total = self.total_extent()?;
        let sep = self.separator_px();
        self.sync_pane_minimums(total, sep);
        if total <= sep {
            self.set_paned_position_silent(0);
            return Ok(());
        }
        let clamped = clamp_split_pos(
            target_pos,
            total,
            sep,
            self.state.min_first.get(),
            self.state.min_second.get(),
        );
        self.set_paned_position_silent(clamped.round() as i32);
        Ok(())
    }

    pub fn first(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::gtk(&self.first_fixed)
    }

    pub fn second(&self) -> BorrowedContainer<'_> {
        BorrowedContainer::gtk(&self.second_fixed)
    }

    pub fn orient(&self) -> Result<Orient> {
        Ok(self.state.orient)
    }

    pub fn first_size(&self) -> Result<Size> {
        if !self.state.laid_out.get() {
            return Ok(Size::zero());
        }
        let s = self.effective_size()?;
        let sep = self.separator_px();
        let pos = self.split_pos()?;
        let total = if self.is_vertical() {
            s.height
        } else {
            s.width
        };
        let clamped = pos.clamp(0.0, (total - sep).max(0.0));
        if self.is_vertical() {
            Ok(Size::new(s.width.max(0.0), clamped))
        } else {
            Ok(Size::new(clamped, s.height.max(0.0)))
        }
    }

    pub fn second_size(&self) -> Result<Size> {
        if !self.state.laid_out.get() {
            return Ok(Size::zero());
        }
        let s = self.effective_size()?;
        let sep = self.separator_px();
        let pos = self.split_pos()?;
        let total = if self.is_vertical() {
            s.height
        } else {
            s.width
        };
        let available = (total - sep).max(0.0);
        let second_extent = (available - pos.clamp(0.0, available)).max(0.0);
        if self.is_vertical() {
            Ok(Size::new(s.width.max(0.0), second_extent))
        } else {
            Ok(Size::new(second_extent, s.height.max(0.0)))
        }
    }

    pub fn split_pos(&self) -> Result<f64> {
        if let Some(desired) = self.state.desired_pos.get() {
            return Ok(desired);
        }
        Ok(self.state.split_pos.get())
    }

    pub fn set_split_pos(&mut self, pos: f64) -> Result<()> {
        let pos = if pos.is_finite() { pos.max(0.0) } else { 0.0 };
        self.state.initialized.set(true);
        let total = self.total_extent()?;
        let sep = self.separator_px();
        if self.state.laid_out.get() && total > sep {
            self.state.desired_pos.set(None);
            self.apply_position(pos)?;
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
            self.apply_position(current)?;
        }
        Ok(())
    }

    pub fn is_visible(&self) -> Result<bool>;

    pub fn set_visible(&mut self, v: bool) -> Result<()>;

    pub fn is_enabled(&self) -> Result<bool> {
        Ok(self.state.enabled.get())
    }

    pub fn set_enabled(&mut self, v: bool) -> Result<()> {
        self.state.enabled.set(v);
        self.sync_separator_enabled();
        Ok(())
    }

    pub fn loc(&self) -> Result<Point>;

    pub fn set_loc(&mut self, p: Point) -> Result<()>;

    pub fn size(&self) -> Result<Size>;

    pub fn set_size(&mut self, s: Size) -> Result<()> {
        self.state.last_size.set(s);
        // Suppress spurious `Moved` events if GTK's asynchronous
        // `size_allocate` clamps `position` on the next frame due to a parent
        // resize (e.g. outer window or outer nested splitter resizing).
        let suppress_gen = self.state.resize_suppress_gen.get().wrapping_add(1);
        self.state.resize_suppress_gen.set(suppress_gen);
        self.state.resize_suppressed.set(true);
        {
            let state = self.state.clone();
            glib::idle_add_local_once(move || {
                if state.resize_suppress_gen.get() == suppress_gen {
                    state.resize_suppressed.set(false);
                }
            });
        }

        self.handle.set_size(s)?;
        let total = if self.is_vertical() {
            s.height
        } else {
            s.width
        };
        let sep = self.separator_px();
        self.sync_pane_minimums(total, sep);
        self.sync_separator_enabled();
        if total > sep {
            self.state.laid_out.set(true);
            let target = if let Some(desired) = self.state.desired_pos.take() {
                desired
            } else if self.state.initialized.get() {
                self.state.split_pos.get()
            } else {
                (total - sep) * 0.5
            };
            self.state.initialized.set(true);
            self.apply_position(target)?;
        } else {
            self.set_paned_position_silent(0);
        }
        Ok(())
    }

    pub fn measure(&mut self) -> Result<Measurement> {
        let min_extent =
            self.state.min_first.get() + self.state.min_second.get() + self.separator_px();
        let minimum = if self.is_vertical() {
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
