//! Direct2D + DirectWrite çizim katmanı. Tüm koordinatlar DIP (96 dpi birimi).

use std::collections::HashMap;

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1PathGeometry, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout, IDWriteTextLayout1,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
    DWRITE_FONT_STRETCH, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STRETCH_SEMI_CONDENSED,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::Vector2;

use crate::theme::Col;
use crate::util::utf16;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
    pub fn inset(&self, dx: f32, dy: f32) -> R {
        R::new(self.x + dx, self.y + dy, self.w - 2.0 * dx, self.h - 2.0 * dy)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    /// Bahnschrift SemiBold: başlıklar, sekmeler, butonlar
    Head,
    /// Bahnschrift SemiCondensed: küçük etiketler
    Label,
    /// Segoe UI: gövde metni
    Body,
    /// Segoe UI Semibold: aygıt adları
    BodyBold,
    /// Consolas: adres, dBm, yüzde
    Mono,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    formats: HashMap<(Font, u32, Align, bool), IDWriteTextFormat>,
    round_cap: Option<ID2D1StrokeStyle>,
    hwnd: HWND,
    pub dpi: f32,
}

fn c(col: Col) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: col.0,
        g: col.1,
        b: col.2,
        a: col.3,
    }
}

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

impl Gfx {
    pub fn new(hwnd: HWND, dpi: f32) -> windows_core::Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let round_cap = factory
                .CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        ..Default::default()
                    },
                    None,
                )
                .ok();
            Ok(Self {
                round_cap,
                factory,
                dwrite,
                rt: None,
                brush: None,
                formats: HashMap::new(),
                hwnd,
                dpi,
            })
        }
    }

    pub fn set_dpi(&mut self, dpi: f32) {
        self.dpi = dpi;
        self.rt = None;
        self.brush = None;
    }

    pub fn discard(&mut self) {
        self.rt = None;
        self.brush = None;
    }

    fn ensure(&mut self, px_w: u32, px_h: u32) -> windows_core::Result<()> {
        if self.rt.is_some() {
            return Ok(());
        }
        unsafe {
            // Yazılım hedefi: ekran kartı sürücüsü DLL'leri yüklenmez, bellek küçük kalır.
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                ..Default::default()
            };
            let hprops = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U {
                    width: px_w,
                    height: px_h,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let rt = self.factory.CreateHwndRenderTarget(&props, &hprops)?;
            rt.SetDpi(self.dpi, self.dpi);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&c((1.0, 1.0, 1.0, 1.0)), None)?;
            self.rt = Some(rt);
            self.brush = Some(brush);
        }
        Ok(())
    }

    pub fn resize(&mut self, px_w: u32, px_h: u32) {
        if let Some(rt) = &self.rt {
            unsafe {
                let _ = rt.Resize(&D2D_SIZE_U {
                    width: px_w,
                    height: px_h,
                });
            }
        }
    }

    pub fn begin(&mut self, px_w: u32, px_h: u32) -> bool {
        if self.ensure(px_w, px_h).is_err() {
            return false;
        }
        unsafe {
            self.rt.as_ref().unwrap().BeginDraw();
        }
        true
    }

    /// false dönerse hedef yeniden oluşturulmalı.
    pub fn end(&mut self) -> bool {
        let r = unsafe { self.rt.as_ref().unwrap().EndDraw(None, None) };
        if r.is_err() {
            self.discard();
            return false;
        }
        true
    }

    fn rt(&self) -> &ID2D1HwndRenderTarget {
        self.rt.as_ref().unwrap()
    }

    fn b(&self, col: Col) -> &ID2D1SolidColorBrush {
        let b = self.brush.as_ref().unwrap();
        unsafe { b.SetColor(&c(col)) };
        b
    }

    pub fn clear(&self, col: Col) {
        unsafe { self.rt().Clear(Some(&c(col))) }
    }

    pub fn fill(&self, r: R, col: Col) {
        unsafe { self.rt().FillRectangle(&r.d2d(), self.b(col)) }
    }

    pub fn round(&self, r: R, rad: f32, col: Col) {
        let rr = D2D1_ROUNDED_RECT {
            rect: r.d2d(),
            radiusX: rad,
            radiusY: rad,
        };
        unsafe { self.rt().FillRoundedRectangle(&rr, self.b(col)) }
    }

    pub fn round_stroke(&self, r: R, rad: f32, col: Col, w: f32) {
        let r = r.inset(w / 2.0, w / 2.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: r.d2d(),
            radiusX: rad,
            radiusY: rad,
        };
        unsafe { self.rt().DrawRoundedRectangle(&rr, self.b(col), w, None) }
    }

    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, col: Col, w: f32) {
        unsafe { self.rt().DrawLine(v(x1, y1), v(x2, y2), self.b(col), w, None) }
    }

    pub fn circle(&self, cx: f32, cy: f32, r: f32, col: Col) {
        let e = D2D1_ELLIPSE {
            point: v(cx, cy),
            radiusX: r,
            radiusY: r,
        };
        unsafe { self.rt().FillEllipse(&e, self.b(col)) }
    }

    pub fn ring(&self, cx: f32, cy: f32, r: f32, col: Col, w: f32) {
        let e = D2D1_ELLIPSE {
            point: v(cx, cy),
            radiusX: r,
            radiusY: r,
        };
        unsafe { self.rt().DrawEllipse(&e, self.b(col), w, None) }
    }

    fn path(&self) -> Option<ID2D1PathGeometry> {
        unsafe { self.factory.CreatePathGeometry().ok() }
    }

    /// Yay: açılar derece, 0 = sağ, saat yönünde (a0 -> a1). Kısa doğru parçalarıyla çizilir.
    pub fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, col: Col, w: f32) {
        let span = a1 - a0;
        let steps = ((span.abs() / 5.0).ceil() as usize).max(2);
        let pts: Vec<(f32, f32)> = (0..=steps)
            .map(|i| {
                let a = (a0 + span * i as f32 / steps as f32).to_radians();
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.poly(&pts, col, w, false, false);
    }

    /// Çoklu çizgi (kapalı değil).
    pub fn poly(&self, pts: &[(f32, f32)], col: Col, w: f32, closed: bool, filled: bool) {
        if pts.len() < 2 {
            return;
        }
        let Some(g) = self.path() else { return };
        unsafe {
            let Ok(sink) = g.Open() else { return };
            sink.BeginFigure(
                v(pts[0].0, pts[0].1),
                if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW },
            );
            let rest: Vec<Vector2> = pts[1..].iter().map(|p| v(p.0, p.1)).collect();
            sink.AddLines(&rest);
            sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            let _ = sink.Close();
            if filled {
                self.rt().FillGeometry(&g, self.b(col), None);
            } else {
                self.rt().DrawGeometry(&g, self.b(col), w, self.round_cap.as_ref());
            }
        }
    }

    pub fn clip(&self, r: R) {
        unsafe { self.rt().PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }

    pub fn unclip(&self) {
        unsafe { self.rt().PopAxisAlignedClip() }
    }

    fn format(&mut self, font: Font, size: f32, align: Align, wrap: bool) -> Option<IDWriteTextFormat> {
        let key = (font, (size * 10.0) as u32, align, wrap);
        if let Some(f) = self.formats.get(&key) {
            return Some(f.clone());
        }
        let (family, weight, stretch): (PCWSTR, DWRITE_FONT_WEIGHT, DWRITE_FONT_STRETCH) = match font {
            Font::Head => (w!("Bahnschrift"), DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STRETCH_NORMAL),
            Font::Label => (
                w!("Bahnschrift"),
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STRETCH_SEMI_CONDENSED,
            ),
            Font::Body => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL),
            Font::BodyBold => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STRETCH_NORMAL),
            Font::Mono => (w!("Consolas"), DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL),
        };
        unsafe {
            let f = self
                .dwrite
                .CreateTextFormat(family, None, weight, DWRITE_FONT_STYLE_NORMAL, stretch, size, w!("tr-TR"))
                .ok()?;
            let _ = f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            if wrap {
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            } else {
                let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Ok(sign) = self.dwrite.CreateEllipsisTrimmingSign(&f) {
                    let t = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = f.SetTrimming(&t, &sign);
                }
            }
            self.formats.insert(key, f.clone());
            Some(f)
        }
    }

    /// Tek satır, dikeyde ortalanmış, taşarsa "…" ile kırpılan metin.
    pub fn text(&mut self, s: &str, r: R, font: Font, size: f32, align: Align, col: Col) {
        let Some(f) = self.format(font, size, align, false) else { return };
        let t = utf16(s);
        unsafe {
            self.rt().DrawText(
                &t,
                &f,
                &r.d2d(),
                self.b(col),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    /// Çok satırlı paragraf metni (üstten başlar).
    pub fn para(&mut self, s: &str, r: R, font: Font, size: f32, align: Align, col: Col) {
        let Some(f) = self.format(font, size, align, true) else { return };
        let t = utf16(s);
        unsafe {
            self.rt().DrawText(
                &t,
                &f,
                &r.d2d(),
                self.b(col),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn layout(&mut self, s: &str, r: R, font: Font, size: f32, align: Align, track: f32) -> Option<IDWriteTextLayout> {
        let f = self.format(font, size, align, false)?;
        let t = utf16(s);
        unsafe {
            let l = self.dwrite.CreateTextLayout(&t, &f, r.w.max(1.0), r.h.max(1.0)).ok()?;
            if track != 0.0 {
                if let Ok(l1) = l.cast::<IDWriteTextLayout1>() {
                    let _ = l1.SetCharacterSpacing(
                        track / 2.0,
                        track / 2.0,
                        0.0,
                        DWRITE_TEXT_RANGE { startPosition: 0, length: t.len() as u32 },
                    );
                }
            }
            Some(l)
        }
    }

    /// Harf aralığı açılmış etiket metni (radyo panelindeki baskı hissi).
    pub fn track(&mut self, s: &str, r: R, font: Font, size: f32, align: Align, col: Col) {
        let tr = size * 0.14;
        let Some(l) = self.layout(s, r, font, size, align, tr) else { return };
        unsafe {
            self.rt().DrawTextLayout(v(r.x, r.y), &l, self.b(col), D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }

    pub fn measure_track(&mut self, s: &str, font: Font, size: f32) -> f32 {
        let tr = size * 0.14;
        let Some(l) = self.layout(s, R::new(0.0, 0.0, 4000.0, 100.0), font, size, Align::Left, tr) else {
            return 0.0;
        };
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            if l.GetMetrics(&mut m).is_ok() {
                m.widthIncludingTrailingWhitespace
            } else {
                0.0
            }
        }
    }
}
