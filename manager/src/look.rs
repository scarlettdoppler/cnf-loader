//! Drawing: the colours, the fonts and the few shapes the window is made of. Sizes are in units of 1/96 inch.

use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{HSTRING, Interface, Result, w};
use windows_numerics::Vector2;

pub type Rect = D2D_RECT_F;

pub const fn rect(left: f32, top: f32, width: f32, height: f32) -> Rect {
    Rect { left, top, right: left + width, bottom: top + height }
}

pub fn inside(area: &Rect, x: f32, y: f32) -> bool {
    x >= area.left && x < area.right && y >= area.top && y < area.bottom
}

/// The ground, the band at the top, a plate on the ground.
pub const GROUND: u32 = 0x18_1B_22;
pub const BAND: u32 = 0x20_20_2C;
pub const PLATE: u32 = 0x1C_1C_2B;
pub const RAISED: u32 = 0x2F_31_39;
pub const HAIR: u32 = 0x3A_3D_46;
pub const WHITE: u32 = 0xFF_FF_FF;
pub const DIM: u32 = 0xA9_A8_B4;
pub const ACCENT: u32 = 0x5A_A7_E0;
pub const GOOD: u32 = 0x7F_D1_8B;
pub const WARM: u32 = 0xF0_A8_48;
pub const BAD: u32 = 0xEE_5A_5A;

fn colour(rgb: u32, alpha: f32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a: alpha }
}

/// A colour between two, for what moves.
pub fn between(from: u32, to: u32, at: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |all, shift| {
        let (from, to) = (((from >> shift) & 0xFF) as f32, ((to >> shift) & 0xFF) as f32);
        all | (((to - from).mul_add(at, from).round() as u32) << shift)
    })
}

#[derive(Clone, Copy)]
pub enum Font {
    Title,
    Body,
    Small,
    Key,
}

#[derive(Clone, Copy)]
pub enum Side {
    Left,
    Middle,
    Right,
}

pub struct Look {
    factory: ID2D1Factory,
    writer: IDWriteFactory,
    fonts: [IDWriteTextFormat; 4],
    target: Option<(ID2D1HwndRenderTarget, ID2D1SolidColorBrush)>,
}

impl Look {
    pub fn new() -> Result<Self> {
        // SAFETY: plain calls; texts end with a zero and live as long as the calls.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let writer: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut system = None;
            writer.GetSystemFontCollection(&mut system, false)?;
            let has = |name: &str| {
                let (mut index, mut found) = (0, windows::core::BOOL(0));
                system.as_ref().is_some_and(|all| all.FindFamilyName(&HSTRING::from(name), &mut index, &mut found).is_ok() && found.as_bool())
            };
            // The font of road signs, narrow as in games, comes with Windows 10 and 11.
            let family = if has("Bahnschrift") { "Bahnschrift" } else { "Segoe UI" };
            let font = |weight, size| -> Result<IDWriteTextFormat> {
                let font = writer.CreateTextFormat(
                    &HSTRING::from(family),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_SEMI_CONDENSED,
                    size,
                    w!(""),
                )?;
                font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                let dots = writer.CreateEllipsisTrimmingSign(&font)?;
                font.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
                Ok(font)
            };
            let fonts = [
                font(DWRITE_FONT_WEIGHT_NORMAL, 28.0)?,
                font(DWRITE_FONT_WEIGHT_NORMAL, 18.0)?,
                font(DWRITE_FONT_WEIGHT_NORMAL, 14.0)?,
                font(DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0)?,
            ];
            Ok(Self { factory, writer, fonts, target: None })
        }
    }

    /// Draws one picture of the window. `draw` gets its size.
    pub fn paint(&mut self, window: HWND, draw: impl FnOnce(&Self, f32, f32)) -> Result<()> {
        // SAFETY: the window is there; what is drawn on belongs to this thread.
        unsafe {
            let (mut area, dpi) = (RECT::default(), GetDpiForWindow(window).max(96) as f32);
            GetClientRect(window, &mut area)?;
            let size = D2D_SIZE_U { width: area.right.max(1) as u32, height: area.bottom.max(1) as u32 };
            if self.target.is_none() {
                let place = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: window, pixelSize: size, ..Default::default() };
                let target = self.factory.CreateHwndRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES::default(), &place)?;
                let brush = target.CreateSolidColorBrush(&colour(WHITE, 1.0), None)?;
                self.target = Some((target, brush));
            }
            let Some((target, _)) = self.target.clone() else {
                return Ok(());
            };
            if target.GetPixelSize() != size {
                target.Resize(&size)?;
            }
            target.SetDpi(dpi, dpi);
            target.BeginDraw();
            target.Clear(Some(&colour(GROUND, 1.0)));
            draw(self, size.width as f32 * 96.0 / dpi, size.height as f32 * 96.0 / dpi);
            match target.EndDraw(None, None) {
                Err(error) if error.code() == D2DERR_RECREATE_TARGET => self.target = None,
                result => return result,
            }
        }
        Ok(())
    }

    fn with(&self, rgb: u32, alpha: f32, draw: impl FnOnce(&ID2D1RenderTarget, &ID2D1Brush)) {
        if let Some((target, brush)) = &self.target {
            // SAFETY: plain call between the beginning and the end of a picture.
            unsafe { brush.SetColor(&colour(rgb, alpha)) };
            if let (Ok(target), Ok(brush)) = (target.cast(), brush.cast()) {
                draw(&target, &brush);
            }
        }
    }

    pub fn fill(&self, area: Rect, radius: f32, rgb: u32, alpha: f32) {
        let shape = D2D1_ROUNDED_RECT { rect: area, radiusX: radius, radiusY: radius };
        // SAFETY: as in `with`.
        self.with(rgb, alpha, |target, brush| unsafe { target.FillRoundedRectangle(&shape, brush) });
    }

    /// A plate that is `from` at its left end and `to` at its right one.
    pub fn fade(&self, area: Rect, from: u32, to: u32) {
        let ends = [(0.0, from), (1.0, to)].map(|(position, rgb)| D2D1_GRADIENT_STOP { position, color: colour(rgb, 1.0) });
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: area.left, Y: 0.0 }, endPoint: Vector2 { X: area.right, Y: 0.0 } };
        // SAFETY: as in `with`.
        self.with(WHITE, 1.0, |target, _| unsafe {
            let brush = target
                .CreateGradientStopCollection(&ends, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|ends| target.CreateLinearGradientBrush(&line, None, &ends));
            if let Ok(brush) = brush {
                target.FillRectangle(&area, &brush);
            }
        });
    }

    pub fn dot(&self, x: f32, y: f32, radius: f32, rgb: u32) {
        let shape = D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: radius, radiusY: radius };
        // SAFETY: as in `with`.
        self.with(rgb, 1.0, |target, brush| unsafe { target.FillEllipse(&shape, brush) });
    }

    /// One line of text, in the middle of the area's height, cut with dots where it does not fit.
    pub fn text(&self, text: &str, font: Font, side: Side, area: Rect, rgb: u32) {
        let (text, font): (Vec<u16>, _) = (text.encode_utf16().collect(), &self.fonts[font as usize]);
        let side = match side {
            Side::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            Side::Middle => DWRITE_TEXT_ALIGNMENT_CENTER,
            Side::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        // SAFETY: as in `with`.
        self.with(rgb, 1.0, |target, brush| unsafe {
            let _ = font.SetTextAlignment(side);
            target.DrawText(&text, font, &area, brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        });
    }

    pub fn width(&self, text: &str, font: Font) -> f32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = DWRITE_TEXT_METRICS::default();
        // SAFETY: plain calls.
        let done = unsafe { self.writer.CreateTextLayout(&text, &self.fonts[font as usize], 10_000.0, 100.0).and_then(|layout| layout.GetMetrics(&mut size)) };
        if done.is_ok() { size.widthIncludingTrailingWhitespace.ceil() } else { 0.0 }
    }

    /// Draws only inside the area until [`Look::unclip`].
    pub fn clip(&self, area: Rect) {
        // SAFETY: as in `with`; each call has its end.
        self.with(WHITE, 1.0, |target, _| unsafe { target.PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) });
    }

    pub fn unclip(&self) {
        // SAFETY: as in `clip`.
        self.with(WHITE, 1.0, |target, _| unsafe { target.PopAxisAlignedClip() });
    }
}
