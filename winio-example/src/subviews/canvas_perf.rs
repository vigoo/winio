use std::time::Instant;

use anyhow::Result;
use winio::prelude::*;

const THUMB_COUNT: usize = 60;
const THUMB_SIZE: u32 = 256;
const LARGE_WIDTH: u32 = 6000;
const LARGE_HEIGHT: u32 = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PerfMode {
    ThumbnailGrid,
    Large24Mp,
}

pub struct CanvasPerfPage {
    window: Child<TabViewItem>,
    mode_btn: Child<Button>,
    filter_btn: Child<Button>,
    clip_btn: Child<Button>,
    status: Child<Label>,
    canvas: Child<Canvas>,
    mode: PerfMode,
    interpolation: InterpolationMode,
    clip_enabled: bool,
    scroll_y: f64,
    pan: Vector,
    zoom: f64,
    dragging: bool,
    last_drag_pos: Point,
    thumbs: Vec<DrawingImage>,
    swatch: Option<DrawingImage>,
    large_image: Option<DrawingImage>,
    last_draw_ms: f64,
    frame_count: u64,
}

#[derive(Debug)]
pub enum CanvasPerfMessage {
    ToggleMode,
    CycleFilter,
    ToggleClip,
    MouseDown(MouseEvent),
    MouseUp(MouseEvent),
    MouseMove(MouseMoveEvent),
    MouseWheel(MouseWheelEvent),
}

fn generate_thumbnail_rgba(index: usize) -> Vec<u8> {
    let w = THUMB_SIZE as usize;
    let h = THUMB_SIZE as usize;
    let mut pixels = vec![0u8; w * h * 4];
    let hue_r = ((index * 53 + 40) % 215 + 30) as u8;
    let hue_g = ((index * 97 + 80) % 215 + 30) as u8;
    let hue_b = ((index * 131 + 120) % 215 + 30) as u8;
    for y in 0..h {
        let fy = (y * 255) / h;
        for x in 0..w {
            let fx = (x * 255) / w;
            let stripe = ((x + y + index * 11) / 16).is_multiple_of(2);
            let border = x < 4 || y < 4 || x >= w - 4 || y >= h - 4;
            let (r, g, b) = if border {
                (250, 250, 250)
            } else if stripe {
                (
                    hue_r.saturating_add((fx / 4) as u8),
                    hue_g.saturating_add((fy / 4) as u8),
                    hue_b,
                )
            } else {
                (
                    (hue_r / 2).saturating_add((fy / 3) as u8),
                    (hue_g / 2).saturating_add((fx / 3) as u8),
                    hue_b.saturating_add(30),
                )
            };
            let idx = (y * w + x) * 4;
            pixels[idx] = r;
            pixels[idx + 1] = g;
            pixels[idx + 2] = b;
            pixels[idx + 3] = 255;
        }
    }
    pixels
}

fn generate_swatch_rgba() -> Vec<u8> {
    let size = 16usize;
    let mut pixels = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let check = (x + y).is_multiple_of(2);
            pixels[idx] = if check { 245 } else { 28 };
            pixels[idx + 1] = ((x * 255) / (size - 1)) as u8;
            pixels[idx + 2] = ((y * 255) / (size - 1)) as u8;
            pixels[idx + 3] = 255;
        }
    }
    pixels
}

fn generate_24mp_rgba() -> Vec<u8> {
    let w = LARGE_WIDTH as usize;
    let h = LARGE_HEIGHT as usize;
    let mut pixels = vec![0u8; w * h * 4];
    for y in 0..h {
        let g = ((y * 255) / h) as u8;
        let row_grid = y % 200 < 4;
        let row_off = y * w * 4;
        for x in 0..w {
            let idx = row_off + x * 4;
            let col_grid = x % 200 < 4;
            let diag = (x + y) % 400 < 6;
            if row_grid || col_grid {
                pixels[idx] = 240;
                pixels[idx + 1] = 240;
                pixels[idx + 2] = 245;
            } else if diag {
                pixels[idx] = 250;
                pixels[idx + 1] = 170;
                pixels[idx + 2] = 40;
            } else {
                pixels[idx] = ((x * 255) / w) as u8;
                pixels[idx + 1] = g;
                pixels[idx + 2] = 160u8.wrapping_sub(((x ^ y) >> 4) as u8);
            }
            pixels[idx + 3] = 255;
        }
    }
    pixels
}

fn filter_label(mode: InterpolationMode) -> &'static str {
    match mode {
        InterpolationMode::NearestNeighbor => "Filter: Nearest",
        InterpolationMode::Linear => "Filter: Linear",
        InterpolationMode::HighQuality => "Filter: HighQuality",
    }
}

impl Component for CanvasPerfPage {
    type Error = anyhow::Error;
    type Event = ();
    type Init<'a> = &'a TabView;
    type Message = CanvasPerfMessage;

    async fn init(init: Self::Init<'_>, _sender: &ComponentSender<Self>) -> Result<Self> {
        init! {
            window: TabViewItem = (init) => {
                text: "Canvas Perf",
            },
            mode_btn: Button = (&window) => {
                text: "Mode: 60 Thumbs",
            },
            filter_btn: Button = (&window) => {
                text: filter_label(InterpolationMode::Linear),
            },
            clip_btn: Button = (&window) => {
                text: "Clip: On",
            },
            status: Label = (&window) => {
                text: "Scroll/drag to test 60x 256px thumbs or switch to 24 MP (6000x4000) preview.",
                halign: HAlign::Left,
            },
            canvas: Canvas = (&window),
        }
        canvas.set_cursor(CursorShape::OpenHand)?;
        Ok(Self {
            window,
            mode_btn,
            filter_btn,
            clip_btn,
            status,
            canvas,
            mode: PerfMode::ThumbnailGrid,
            interpolation: InterpolationMode::Linear,
            clip_enabled: true,
            scroll_y: 0.0,
            pan: Vector::zero(),
            zoom: 0.15,
            dragging: false,
            last_drag_pos: Point::zero(),
            thumbs: Vec::new(),
            swatch: None,
            large_image: None,
            last_draw_ms: 0.0,
            frame_count: 0,
        })
    }

    async fn start(&mut self, sender: &ComponentSender<Self>) -> ! {
        start! {
            sender,
            self.window => {},
            self.mode_btn => {
                ButtonEvent::Click => CanvasPerfMessage::ToggleMode,
            },
            self.filter_btn => {
                ButtonEvent::Click => CanvasPerfMessage::CycleFilter,
            },
            self.clip_btn => {
                ButtonEvent::Click => CanvasPerfMessage::ToggleClip,
            },
            self.status => {},
            self.canvas => {
                CanvasEvent::MouseDown(ev) => CanvasPerfMessage::MouseDown(ev),
                CanvasEvent::MouseUp(ev) => CanvasPerfMessage::MouseUp(ev),
                CanvasEvent::MouseMove(ev) => CanvasPerfMessage::MouseMove(ev),
                CanvasEvent::MouseWheel(ev) => CanvasPerfMessage::MouseWheel(ev),
            },
        }
    }

    async fn update_children(&mut self) -> Result<bool> {
        update_children!(
            self.window,
            self.mode_btn,
            self.filter_btn,
            self.clip_btn,
            self.status,
            self.canvas
        )
    }

    async fn update(
        &mut self,
        message: Self::Message,
        _sender: &ComponentSender<Self>,
    ) -> Result<bool> {
        match message {
            CanvasPerfMessage::ToggleMode => {
                self.mode = match self.mode {
                    PerfMode::ThumbnailGrid => PerfMode::Large24Mp,
                    PerfMode::Large24Mp => {
                        // Drop the 24 MP image when returning to grid mode so
                        // memory returns immediately.
                        self.large_image = None;
                        PerfMode::ThumbnailGrid
                    }
                };
                self.mode_btn.set_text(match self.mode {
                    PerfMode::ThumbnailGrid => "Mode: 60 Thumbs",
                    PerfMode::Large24Mp => "Mode: 24 MP (6000x4000)",
                })?;
                Ok(true)
            }
            CanvasPerfMessage::CycleFilter => {
                self.interpolation = match self.interpolation {
                    InterpolationMode::NearestNeighbor => InterpolationMode::Linear,
                    InterpolationMode::Linear => InterpolationMode::HighQuality,
                    InterpolationMode::HighQuality => InterpolationMode::NearestNeighbor,
                };
                self.filter_btn.set_text(filter_label(self.interpolation))?;
                Ok(true)
            }
            CanvasPerfMessage::ToggleClip => {
                self.clip_enabled = !self.clip_enabled;
                self.clip_btn.set_text(if self.clip_enabled {
                    "Clip: On"
                } else {
                    "Clip: Off"
                })?;
                Ok(true)
            }
            CanvasPerfMessage::MouseDown(ev) => {
                if ev.button == MouseButton::Left {
                    self.dragging = true;
                    self.last_drag_pos = ev.pos;
                    self.canvas.set_mouse_capture(true)?;
                    self.canvas.set_cursor(CursorShape::ClosedHand)?;
                    return Ok(true);
                }
                Ok(false)
            }
            CanvasPerfMessage::MouseUp(ev) => {
                if ev.button == MouseButton::Left && self.dragging {
                    self.dragging = false;
                    self.canvas.set_mouse_capture(false)?;
                    self.canvas.set_cursor(CursorShape::OpenHand)?;
                    return Ok(true);
                }
                Ok(false)
            }
            CanvasPerfMessage::MouseMove(ev) => {
                if self.dragging {
                    let delta = ev.pos - self.last_drag_pos;
                    self.last_drag_pos = ev.pos;
                    match self.mode {
                        PerfMode::ThumbnailGrid => {
                            self.scroll_y = (self.scroll_y - delta.y).max(0.0);
                        }
                        PerfMode::Large24Mp => {
                            self.pan += delta;
                        }
                    }
                    return Ok(true);
                }
                Ok(false)
            }
            CanvasPerfMessage::MouseWheel(ev) => {
                let step = match ev.mode {
                    WheelDeltaMode::Lines => ev.delta.y * 28.0,
                    WheelDeltaMode::Pixels => ev.delta.y,
                };
                match self.mode {
                    PerfMode::ThumbnailGrid => {
                        self.scroll_y = (self.scroll_y - step).max(0.0);
                    }
                    PerfMode::Large24Mp => {
                        let factor = if step >= 0.0 { 1.15 } else { 1.0 / 1.15 };
                        self.zoom = (self.zoom * factor).clamp(0.05, 8.0);
                    }
                }
                Ok(true)
            }
        }
    }

    fn render(&mut self, _sender: &ComponentSender<Self>) -> Result<()> {
        let csize = self.window.size()?;
        {
            let mut toolbar = layout! {
                StackPanel::new(Orient::Horizontal),
                self.mode_btn => { margin: Margin::new(4.0, 4.0, 4.0, 4.0) },
                self.filter_btn => { margin: Margin::new(4.0, 4.0, 4.0, 4.0) },
                self.clip_btn => { margin: Margin::new(4.0, 4.0, 4.0, 4.0) },
            };
            let mut grid = layout! {
                Grid::from_str("1*", "auto,auto,1*").unwrap(),
                toolbar => { column: 0, row: 0, halign: HAlign::Left },
                self.status => { column: 0, row: 1, margin: Margin::new(8.0, 2.0, 8.0, 4.0), halign: HAlign::Stretch },
                self.canvas => { column: 0, row: 2, margin: Margin::new(8.0, 4.0, 8.0, 8.0), halign: HAlign::Stretch, valign: VAlign::Stretch },
            };
            grid.set_size(csize)?;
        }

        let start = Instant::now();
        let size = self.canvas.size()?;
        if size.width < 2.0 || size.height < 2.0 {
            return Ok(());
        }
        let palette = SystemColors::current()?;
        let scale = self.canvas.scale_factor().unwrap_or(1.0);
        let draw_result = self.draw_canvas(size, &palette);
        if let Err(err) = draw_result {
            if err.is_device_lost() {
                // Re-upload display-only images on next paint if Direct2D target reset.
                self.thumbs.clear();
                self.swatch = None;
                self.large_image = None;
                self.draw_canvas(size, &palette)?;
            } else {
                return Err(err.into());
            }
        }
        self.last_draw_ms = start.elapsed().as_secs_f64() * 1000.0;
        self.frame_count += 1;
        let fps = if self.last_draw_ms > 0.001 {
            1000.0 / self.last_draw_ms
        } else {
            999.0
        };
        let mode_str = match self.mode {
            PerfMode::ThumbnailGrid => format!("{THUMB_COUNT}x {THUMB_SIZE}px thumbs"),
            PerfMode::Large24Mp => format!(
                "{LARGE_WIDTH}x{LARGE_HEIGHT} (24 MP, zoom {:.0}%)",
                self.zoom * 100.0
            ),
        };
        self.status.set_text(format!(
            "{mode_str} | Frame #{}: {:.2} ms ({:.0} FPS) | Scale: {scale:.2}x | \
             retain_cpu_copy=false",
            self.frame_count, self.last_draw_ms, fps
        ))?;
        Ok(())
    }
}

impl CanvasPerfPage {
    fn draw_canvas(&mut self, size: Size, palette: &SystemColors) -> winio::Result<()> {
        let mut ctx = self.canvas.context()?;
        ctx.clear(palette.window_background)?;
        ctx.set_interpolation_mode(self.interpolation);

        let gpu_only = DrawingImageOptions::new().with_retain_cpu_copy(false);
        if self.swatch.is_none() {
            let rgba = generate_swatch_rgba();
            self.swatch = Some(ctx.create_image_from_rgba_bytes(16, 16, &rgba, gpu_only)?);
        }

        let viewport = Rect::new(
            Point::new(12.0, 12.0),
            Size::new((size.width - 24.0).max(1.0), (size.height - 24.0).max(1.0)),
        );
        if self.clip_enabled {
            ctx.push_clip(viewport)?;
        }

        let font = FontBuilder::new().family("sans-serif").size(11.0).build();
        match self.mode {
            PerfMode::ThumbnailGrid => {
                if self.thumbs.is_empty() {
                    self.thumbs.reserve(THUMB_COUNT);
                    for i in 0..THUMB_COUNT {
                        let rgba = generate_thumbnail_rgba(i);
                        self.thumbs.push(ctx.create_image_from_rgba_bytes(
                            THUMB_SIZE, THUMB_SIZE, &rgba, gpu_only,
                        )?);
                    }
                }
                let gap = 10.0;
                let cols = ((viewport.size.width / 120.0).floor() as usize).max(1);
                let cell_w =
                    ((viewport.size.width - gap * (cols as f64 + 1.0)) / cols as f64).max(48.0);
                let cell_h = cell_w + 18.0;
                let rows = THUMB_COUNT.div_ceil(cols);
                let max_scroll =
                    (rows as f64 * (cell_h + gap) + gap - viewport.size.height).max(0.0);
                self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);

                for (i, thumb) in self.thumbs.iter().enumerate() {
                    let col = i % cols;
                    let row = i / cols;
                    let x = viewport.origin.x + gap + col as f64 * (cell_w + gap);
                    let y = viewport.origin.y + gap + row as f64 * (cell_h + gap) - self.scroll_y;
                    if y + cell_h < viewport.origin.y || y > viewport.max_y() {
                        continue;
                    }
                    let card = Rect::new(Point::new(x, y), Size::new(cell_w, cell_h));
                    ctx.fill_rect(SolidColorBrush::new(palette.control_background), card)?;
                    if self.clip_enabled {
                        // Nested clip verifies multi-level push_clip/pop_clip.
                        ctx.push_clip(card)?;
                    }
                    let img_rect = Rect::new(
                        Point::new(x + 2.0, y + 2.0),
                        Size::new((cell_w - 4.0).max(1.0), (cell_w - 4.0).max(1.0)),
                    );
                    ctx.draw_image(thumb, img_rect, None)?;
                    ctx.draw_str(
                        SolidColorBrush::new(palette.text),
                        font.clone(),
                        RelativePoint::zero(),
                        Point::new(x + 4.0, y + cell_w + 1.0),
                        format!("#{:02} ({THUMB_SIZE}px)", i + 1),
                    )?;
                    if self.clip_enabled {
                        ctx.pop_clip()?;
                    }
                    ctx.draw_rect(
                        BrushPen::new(SolidColorBrush::new(palette.border), 1.0),
                        card,
                    )?;
                }
            }
            PerfMode::Large24Mp => {
                if self.large_image.is_none() {
                    let rgba = generate_24mp_rgba();
                    self.large_image = Some(ctx.create_image_from_rgba_bytes(
                        LARGE_WIDTH,
                        LARGE_HEIGHT,
                        &rgba,
                        gpu_only,
                    )?);
                }
                if let Some(img) = &self.large_image {
                    let draw_w = LARGE_WIDTH as f64 * self.zoom;
                    let draw_h = LARGE_HEIGHT as f64 * self.zoom;
                    let origin = Point::new(
                        viewport.origin.x + (viewport.size.width - draw_w) / 2.0 + self.pan.x,
                        viewport.origin.y + (viewport.size.height - draw_h) / 2.0 + self.pan.y,
                    );
                    ctx.draw_image(img, Rect::new(origin, Size::new(draw_w, draw_h)), None)?;
                }
            }
        }

        if self.clip_enabled {
            ctx.pop_clip()?;
        }

        // Outer viewport frame + 16x16 zoomed interpolation swatch in bottom-right.
        ctx.draw_rect(
            BrushPen::new(
                SolidColorBrush::new(if self.clip_enabled {
                    palette.accent
                } else {
                    palette.border
                }),
                1.5,
            ),
            viewport,
        )?;
        if let Some(swatch) = &self.swatch {
            let inset = Rect::new(
                Point::new(
                    (size.width - 112.0).max(16.0),
                    (size.height - 112.0).max(16.0),
                ),
                Size::new(96.0, 96.0),
            );
            ctx.draw_image(swatch, inset, None)?;
            ctx.draw_rect(
                BrushPen::new(SolidColorBrush::new(palette.text), 1.0),
                inset,
            )?;
        }

        ctx.close()?;
        Ok(())
    }
}
