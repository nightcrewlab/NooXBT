//! Arayüzün çizimi. Her karede tıklanabilir bölgeler (`hits`) yeniden kaydedilir;
//! fare olayları bu listeye göre çözülür (basit "anlık mod" arayüz).

use std::f32::consts::PI;
use std::time::Instant;

use crate::app::App;
use crate::bt::{Device, Kind, RadioInfo};
use crate::gfx::{Align, Font, Gfx, R};
use crate::theme::*;
use crate::util::{fmt_addr, hash_str};

pub const W: f32 = 372.0;
pub const H: f32 = 572.0;
const HEADER_H: f32 = 64.0;
const TABS_H: f32 = 46.0;
const FOOT_H: f32 = 30.0;
pub const CONTENT_TOP: f32 = HEADER_H + TABS_H;
pub const CONTENT_H: f32 = H - CONTENT_TOP - FOOT_H;
pub fn tab_names() -> [&'static str; 3] {
    t!(["AYGITLAR", "TARAMA", "AYARLAR"], ["DEVICES", "SCAN", "SETTINGS"])
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Tab(usize),
    Radio,
    Row(String),
    Disconnect(String),
    Connect(String),
    Forget(String),
    Refresh,
    Scan,
    Pair(String),
    Autostart,
    BatteryInterval(u32),
    ScanSecs(u32),
    Unnamed,
    AdminOn,
    AdminOff,
    Lang(u32),
    AutoUpdate,
    CheckUpdate,
    Quit,
}

pub struct UiState {
    pub tab: usize,
    pub needle: f32,
    pub hover: Option<Action>,
    pub hits: Vec<(R, Action)>,
    pub expanded: Option<String>,
    pub scroll: [f32; 3],
    pub content_h: [f32; 3],
    pub confirm: Option<(String, Instant)>,
    pub toast: Option<(String, Instant, bool)>,
    pub admin_flash: Option<Instant>,
    pub t0: Instant,
    pub mouse: (f32, f32),
}

impl UiState {
    pub fn new() -> Self {
        Self {
            tab: 0,
            needle: tab_center(0),
            hover: None,
            hits: Vec::new(),
            expanded: None,
            scroll: [0.0; 3],
            content_h: [0.0; 3],
            confirm: None,
            toast: None,
            admin_flash: None,
            t0: Instant::now(),
            mouse: (-1.0, -1.0),
        }
    }

    pub fn hit_at(&self, x: f32, y: f32) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, a)| a.clone())
    }

    /// İbre hâlâ hedefine gidiyor mu?
    pub fn needle_moving(&self) -> bool {
        (self.needle - tab_center(self.tab)).abs() > 0.4
    }
}

pub fn tab_center(i: usize) -> f32 {
    let cw = (W - 32.0) / 3.0;
    16.0 + cw * (i as f32 + 0.5)
}

struct Ctx<'a> {
    g: &'a mut Gfx,
    hits: Vec<(R, Action)>,
    hover: Option<Action>,
    clip: Option<R>,
}

impl Ctx<'_> {
    fn hit(&mut self, r: R, a: Action) {
        let r = match self.clip {
            Some(c) => {
                let x0 = r.x.max(c.x);
                let y0 = r.y.max(c.y);
                let x1 = r.right().min(c.right());
                let y1 = r.bottom().min(c.bottom());
                if x1 <= x0 || y1 <= y0 {
                    return;
                }
                R::new(x0, y0, x1 - x0, y1 - y0)
            }
            None => r,
        };
        self.hits.push((r, a));
    }
    fn hov(&self, a: &Action) -> bool {
        self.hover.as_ref() == Some(a)
    }
}

// ================================================================== ana çizim

pub fn paint(app: &mut App) {
    let Some(mut g) = app.gfx.take() else { return };
    let (pw, ph) = app.px_size();
    if !g.begin(pw, ph) {
        app.gfx = Some(g);
        return;
    }
    let hover = app.ui.hover.clone();
    let mut cx = Ctx {
        g: &mut g,
        hits: Vec::new(),
        hover,
        clip: None,
    };
    let t = app.ui.t0.elapsed().as_secs_f32();

    cx.g.clear(BG);
    header(&mut cx, app, t);
    tabs(&mut cx, app);

    // ---- içerik
    let view = R::new(0.0, CONTENT_TOP, W, CONTENT_H);
    cx.g.clip(view);
    cx.clip = Some(view);
    let tab = app.ui.tab;
    let top = CONTENT_TOP + 10.0 - app.ui.scroll[tab];
    let end = match tab {
        0 => devices_tab(&mut cx, app, top, t),
        1 => scan_tab(&mut cx, app, top, t),
        _ => settings_tab(&mut cx, app, top),
    };
    app.ui.content_h[tab] = end + app.ui.scroll[tab] - CONTENT_TOP + 8.0;
    scrollbar(&mut cx, app);
    cx.g.unclip();
    cx.clip = None;

    footer(&mut cx, app);
    scanlines(cx.g);
    // ince çerçeve (Windows 10'da DWM kenarlığı olmadığı için)
    cx.g.round_stroke(R::new(0.0, 0.0, W, H), 0.0, LINE, 1.0);

    app.ui.hits = std::mem::take(&mut cx.hits);
    if !g.end() {
        // hedef kayboldu (ekran kartı sıfırlandı vb.) — bir sonraki karede yeniden oluşur
    }
    app.gfx = Some(g);
}

fn scanlines(g: &mut Gfx) {
    let mut y = 1.0;
    while y < H {
        g.line(0.0, y, W, y, (0.0, 0.0, 0.0, 0.16), 1.0);
        y += 3.0;
    }
}

fn scrollbar(cx: &mut Ctx, app: &App) {
    let tab = app.ui.tab;
    let total = app.ui.content_h[tab];
    if total <= CONTENT_H + 1.0 {
        return;
    }
    let frac = CONTENT_H / total;
    let h = (CONTENT_H * frac).max(24.0);
    let max_scroll = total - CONTENT_H;
    let y = CONTENT_TOP + (CONTENT_H - h) * (app.ui.scroll[tab] / max_scroll).clamp(0.0, 1.0);
    cx.g.round(R::new(W - 5.0, y + 2.0, 2.5, h - 4.0), 1.2, alpha(AMBER, 0.45));
}

// ================================================================== başlık

fn logo(g: &mut Gfx, x: f32, y: f32, s: f32, col: Col) {
    let cx = x + s / 2.0;
    let cy = y + s / 2.0;
    let r = s * 0.44;
    // ayar kadranı: altta boşluk bırakan yay + uçlarda çentik
    g.arc(cx, cy, r, 130.0, 410.0, col, 1.8);
    for a in [130.0f32, 410.0] {
        let (sn, cs) = a.to_radians().sin_cos();
        g.line(cx + cs * (r - 3.0), cy + sn * (r - 3.0), cx + cs * (r + 1.5), cy + sn * (r + 1.5), col, 1.8);
    }
    bt_rune(g, cx - s * 0.17, cy - s * 0.27, s * 0.34, s * 0.54, col, 1.8);
}

fn bt_rune(g: &mut Gfx, x: f32, y: f32, w: f32, h: f32, col: Col, sw: f32) {
    let p = |fx: f32, fy: f32| (x + fx * w, y + fy * h);
    g.poly(
        &[p(0.0, 0.27), p(1.0, 0.73), p(0.5, 1.0), p(0.5, 0.0), p(1.0, 0.27), p(0.0, 0.73)],
        col,
        sw,
        false,
        false,
    );
}

fn header(cx: &mut Ctx, app: &App, t: f32) {
    let on = app.radio == RadioInfo::On;
    logo(cx.g, 16.0, 15.0, 34.0, if on { AMBER } else { DIM });
    cx.g.text("NooXBT", R::new(60.0, 12.0, 160.0, 24.0), Font::Head, 19.0, Align::Left, TEXT);

    let connected = app.paired.iter().filter(|d| d.connected).count();
    let status = match app.radio {
        RadioInfo::On => t!(format!("RADYO AÇIK  ·  {} BAĞLI", connected), format!("RADIO ON  ·  {} CONNECTED", connected)),
        RadioInfo::Off => t!("RADYO KAPALI", "RADIO OFF").to_string(),
        RadioInfo::Disabled => t!("RADYO DEVRE DIŞI", "RADIO DISABLED").to_string(),
        RadioInfo::NoAdapter => t!("ADAPTÖR YOK", "NO ADAPTER").to_string(),
        RadioInfo::Unknown => t!("OKUNUYOR…", "READING…").to_string(),
    };
    let led = if on && connected > 0 { LIVE } else if on { AMBER } else { FAINT };
    cx.g.circle(63.5, 44.0, 2.6, led);
    cx.g.track(&status, R::new(71.0, 36.0, 200.0, 16.0), Font::Label, 10.5, Align::Left, DIM);

    // ---- radyo anahtarı
    if matches!(app.radio, RadioInfo::NoAdapter) {
        return;
    }
    let r = R::new(W - 16.0 - 62.0, 20.0, 62.0, 26.0);
    let busy = app.radio_busy;
    let hov = cx.hov(&Action::Radio);
    cx.g.round(r, 4.0, if on { AMBER_LOW } else { PANEL });
    cx.g.round_stroke(r, 4.0, if hov { AMBER } else { LINE }, 1.0);
    let knob_w = 26.0;
    let mut kx = if on { r.right() - knob_w - 3.0 } else { r.x + 3.0 };
    if busy {
        kx = r.x + (r.w - knob_w) / 2.0 + (t * 6.0).sin() * 6.0;
    }
    let knob = R::new(kx, r.y + 3.0, knob_w, r.h - 6.0);
    cx.g.round(knob, 2.5, if on { AMBER } else { FAINT });
    // tutamaçtaki oluklar
    for i in 0..3 {
        let lx = knob.x + 9.0 + i as f32 * 4.0;
        cx.g.line(lx, knob.y + 5.0, lx, knob.bottom() - 5.0, alpha(BG, 0.55), 1.0);
    }
    if !busy {
        if on {
            cx.g.text("I", R::new(r.x + 4.0, r.y, 26.0, r.h), Font::Head, 12.0, Align::Center, AMBER);
        } else {
            cx.g.text("O", R::new(r.right() - 30.0, r.y, 26.0, r.h), Font::Head, 11.0, Align::Center, DIM);
        }
    }
    cx.hit(r.inset(-4.0, -6.0), Action::Radio);
}

// ================================================================== sekmeler (ayar skalası)

fn tabs(cx: &mut Ctx, app: &App) {
    let y = HEADER_H;
    let cw = (W - 32.0) / 3.0;
    for (i, name) in tab_names().iter().enumerate() {
        let r = R::new(16.0 + cw * i as f32, y, cw, 30.0);
        let active = app.ui.tab == i;
        let hov = cx.hov(&Action::Tab(i));
        let col = if active { TEXT } else if hov { alpha(TEXT, 0.8) } else { DIM };
        cx.g.track(name, r, Font::Head, 12.0, Align::Center, col);
        cx.hit(R::new(r.x, y, r.w, TABS_H), Action::Tab(i));
    }
    // frekans skalası
    let base = y + TABS_H - 8.0;
    cx.g.line(16.0, base, W - 16.0, base, LINE, 1.0);
    let mut x = 16.0;
    let mut i = 0;
    while x <= W - 16.0 + 0.1 {
        let tall = i % 5 == 0;
        cx.g.line(x, base, x, base - if tall { 6.0 } else { 3.0 }, if tall { FAINT } else { LINE }, 1.0);
        x += 7.0;
        i += 1;
    }
    // ibre
    let nx = app.ui.needle;
    cx.g.line(nx, base - 15.0, nx, base + 4.0, alpha(AMBER, 0.18), 7.0);
    cx.g.line(nx, base - 13.0, nx, base + 4.0, AMBER, 1.6);
    cx.g.poly(
        &[(nx - 4.5, base - 17.0), (nx + 4.5, base - 17.0), (nx, base - 11.0)],
        AMBER,
        1.0,
        true,
        true,
    );
}

// ================================================================== alt bilgi

fn footer(cx: &mut Ctx, app: &App) {
    let y = H - FOOT_H;
    cx.g.fill(R::new(0.0, y, W, FOOT_H), BG);
    cx.g.line(0.0, y + 0.5, W, y + 0.5, LINE, 1.0);
    if let Some((msg, _, err)) = &app.ui.toast {
        cx.g.circle(18.0, y + FOOT_H / 2.0, 2.6, if *err { RED } else { AMBER });
        cx.g.text(msg, R::new(28.0, y, W - 40.0, FOOT_H), Font::Body, 11.5, Align::Left, if *err { RED } else { AMBER });
    } else {
        cx.g.text(concat!("NooXBT ", env!("CARGO_PKG_VERSION")), R::new(16.0, y, 150.0, FOOT_H), Font::Mono, 10.5, Align::Left, FAINT);
        cx.g.track("NooXRii", R::new(W - 166.0, y, 150.0, FOOT_H), Font::Label, 10.5, Align::Right, FAINT);
    }
}

// ================================================================== ortak parçalar

fn section(cx: &mut Ctx, y: f32, title: &str, count: Option<usize>, refresh: bool) -> f32 {
    let label = match count {
        Some(n) => format!("{}  ·  {}", title, n),
        None => title.to_string(),
    };
    let tw = cx.g.measure_track(&label, Font::Label, 10.5);
    cx.g.track(&label, R::new(16.0, y, tw + 4.0, 18.0), Font::Label, 10.5, Align::Left, DIM);
    let line_end = if refresh { W - 86.0 } else { W - 16.0 };
    cx.g.line(16.0 + tw + 10.0, y + 9.5, line_end, y + 9.5, LINE, 1.0);
    if refresh {
        let r = R::new(W - 80.0, y - 2.0, 64.0, 22.0);
        let hov = cx.hov(&Action::Refresh);
        cx.g.track(t!("YENİLE", "REFRESH"), r, Font::Label, 10.5, Align::Right, if hov { AMBER } else { DIM });
        cx.hit(r, Action::Refresh);
    }
    y + 26.0
}

#[derive(Clone, Copy, PartialEq)]
enum Btn {
    Normal,
    Primary,
    Danger,
    Disabled,
}

fn button(cx: &mut Ctx, r: R, label: &str, kind: Btn, action: Action) {
    let hov = kind != Btn::Disabled && cx.hov(&action);
    let (fill, stroke, txt) = match kind {
        Btn::Primary => (
            if hov { AMBER } else { alpha(AMBER, 0.88) },
            AMBER,
            BG,
        ),
        Btn::Danger => (
            if hov { alpha(RED, 0.14) } else { (0.0, 0.0, 0.0, 0.0) },
            if hov { RED } else { alpha(RED, 0.45) },
            RED,
        ),
        Btn::Disabled => ((0.0, 0.0, 0.0, 0.0), LINE, FAINT),
        Btn::Normal => (
            if hov { PANEL_HI } else { (0.0, 0.0, 0.0, 0.0) },
            if hov { AMBER } else { LINE },
            if hov { AMBER } else { TEXT },
        ),
    };
    cx.g.round(r, 4.0, fill);
    cx.g.round_stroke(r, 4.0, stroke, 1.0);
    cx.g.track(label, r, Font::Head, 11.0, Align::Center, txt);
    if kind != Btn::Disabled {
        cx.hit(r, action);
    }
}

fn kind_icon(g: &mut Gfx, kind: Kind, x: f32, y: f32, col: Col) {
    // 20x20 kutu
    let sw = 1.5;
    match kind {
        Kind::Audio => {
            g.arc(x + 10.0, y + 11.0, 7.0, 180.0, 360.0, col, sw);
            g.round(R::new(x + 1.5, y + 10.5, 4.0, 7.5), 1.5, col);
            g.round(R::new(x + 14.5, y + 10.5, 4.0, 7.5), 1.5, col);
        }
        Kind::Input => {
            g.round_stroke(R::new(x + 4.5, y + 1.5, 11.0, 17.0), 5.0, col, sw);
            g.line(x + 10.0, y + 3.5, x + 10.0, y + 8.0, col, sw);
        }
        Kind::Phone => {
            g.round_stroke(R::new(x + 5.0, y + 1.0, 10.0, 18.0), 2.0, col, sw);
            g.line(x + 8.5, y + 15.5, x + 11.5, y + 15.5, col, sw);
        }
        Kind::Computer => {
            g.round_stroke(R::new(x + 1.5, y + 3.0, 17.0, 11.0), 1.5, col, sw);
            g.line(x + 6.0, y + 17.5, x + 14.0, y + 17.5, col, sw);
            g.line(x + 10.0, y + 14.0, x + 10.0, y + 17.5, col, sw);
        }
        Kind::Wearable => {
            g.ring(x + 10.0, y + 10.0, 5.5, col, sw);
            g.line(x + 7.0, y + 4.5, x + 7.5, y + 0.5, col, sw);
            g.line(x + 13.0, y + 4.5, x + 12.5, y + 0.5, col, sw);
            g.line(x + 7.0, y + 15.5, x + 7.5, y + 19.5, col, sw);
            g.line(x + 13.0, y + 15.5, x + 12.5, y + 19.5, col, sw);
        }
        Kind::Other => bt_rune(g, x + 5.0, y + 1.0, 9.5, 18.0, col, sw),
    }
}

fn battery(g: &mut Gfx, right: f32, y: f32, pct: u8) {
    let col = if pct <= 20 { RED } else { AMBER };
    let segs = ((pct as f32) / 20.0).ceil() as usize;
    let text = t!(format!("%{}", pct), format!("{}%", pct));
    g.text(&text, R::new(right - 40.0, y - 2.0, 40.0, 16.0), Font::Mono, 11.0, Align::Right, if pct <= 20 { RED } else { TEXT });
    let gx = right - 40.0 - 6.0 - 38.0;
    for i in 0..5 {
        let r = R::new(gx + i as f32 * 7.0, y + 1.0, 5.0, 10.0);
        g.fill(r, if i < segs { col } else { LINE });
    }
    g.fill(R::new(gx + 35.0, y + 4.0, 2.0, 4.0), if segs >= 5 { col } else { LINE });
}

fn signal(g: &mut Gfx, x: f32, y: f32, rssi: Option<i32>) {
    let lit = match rssi {
        Some(v) if v >= -60 => 4,
        Some(v) if v >= -70 => 3,
        Some(v) if v >= -80 => 2,
        Some(_) => 1,
        None => 0,
    };
    for i in 0..4 {
        let h = 4.0 + i as f32 * 3.0;
        g.fill(R::new(x + i as f32 * 5.0, y + 13.0 - h, 3.0, h), if i < lit { AMBER } else { LINE });
    }
}

fn spinner(g: &mut Gfx, cx: f32, cy: f32, t: f32) {
    let a = (t * 360.0 * 1.3) % 360.0;
    g.ring(cx, cy, 7.0, LINE, 1.5);
    g.arc(cx, cy, 7.0, a, a + 100.0, AMBER, 1.8);
}

fn notice(cx: &mut Ctx, y: f32, title: &str, body: &str, btn: Option<(&str, Action)>) -> f32 {
    let r = R::new(12.0, y, W - 24.0, if btn.is_some() { 128.0 } else { 92.0 });
    cx.g.round(r, 6.0, PANEL);
    cx.g.round_stroke(r, 6.0, LINE, 1.0);
    cx.g.text(title, R::new(28.0, y + 14.0, W - 56.0, 22.0), Font::Head, 15.0, Align::Left, TEXT);
    cx.g.para(body, R::new(28.0, y + 40.0, W - 56.0, 44.0), Font::Body, 12.0, Align::Left, DIM);
    if let Some((label, a)) = btn {
        button(cx, R::new(28.0, y + 86.0, 150.0, 28.0), label, Btn::Primary, a);
    }
    r.bottom() + 12.0
}

fn radio_notice(cx: &mut Ctx, app: &App, y: f32) -> Option<f32> {
    match app.radio {
        RadioInfo::On | RadioInfo::Unknown => None,
        RadioInfo::Off => Some(notice(
            cx,
            y,
            t!("Bluetooth kapalı", "Bluetooth is off"),
            t!("Aygıtları görmek ve taramak için Bluetooth radyosunu aç.", "Turn on the Bluetooth radio to see and scan for devices."),
            Some((t!("BLUETOOTH'U AÇ", "TURN ON"), Action::Radio)),
        )),
        RadioInfo::Disabled => Some(notice(
            cx,
            y,
            t!("Bluetooth devre dışı", "Bluetooth is disabled"),
            t!("Radyo bir donanım anahtarı veya Uçak modu ile kapatılmış olabilir.", "The radio may be turned off by a hardware switch or Airplane mode."),
            Some((t!("TEKRAR DENE", "TRY AGAIN"), Action::Radio)),
        )),
        RadioInfo::NoAdapter => Some(notice(
            cx,
            y,
            t!("Bluetooth adaptörü bulunamadı", "No Bluetooth adapter found"),
            t!("Bu bilgisayarda etkin bir Bluetooth adaptörü yok ya da sürücüsü kapalı.", "This PC has no active Bluetooth adapter, or its driver is disabled."),
            None,
        )),
    }
}

// ================================================================== AYGITLAR

fn devices_tab(cx: &mut Ctx, app: &App, mut y: f32, t: f32) -> f32 {
    if let Some(end) = radio_notice(cx, app, y) {
        return end;
    }
    let connected: Vec<&Device> = app.paired.iter().filter(|d| d.connected).collect();
    let others: Vec<&Device> = app.paired.iter().filter(|d| !d.connected).collect();

    y = section(cx, y, t!("BAĞLI", "CONNECTED"), Some(connected.len()), true);
    if connected.is_empty() {
        cx.g.text(t!("Şu an bağlı aygıt yok", "No connected devices right now"), R::new(16.0, y - 4.0, W - 32.0, 22.0), Font::Body, 12.0, Align::Left, FAINT);
        y += 26.0;
    }
    for (i, d) in connected.iter().enumerate() {
        y = device_row(cx, app, d, i + 1, y, t);
    }
    y += 6.0;
    y = section(cx, y, t!("EŞLEŞMİŞ", "PAIRED"), Some(others.len()), false);
    if app.paired.is_empty() {
        cx.g.para(
            t!("Eşleşmiş aygıt yok. Yeni bir aygıt eklemek için TARAMA sekmesine geç.", "No paired devices. Go to the SCAN tab to add a new one."),
            R::new(16.0, y - 2.0, W - 32.0, 40.0),
            Font::Body,
            12.0,
            Align::Left,
            FAINT,
        );
        y += 44.0;
    }
    for (i, d) in others.iter().enumerate() {
        y = device_row(cx, app, d, connected.len() + i + 1, y, t);
    }
    y
}

fn device_row(cx: &mut Ctx, app: &App, d: &Device, ch: usize, y: f32, t: f32) -> f32 {
    let expanded = app.ui.expanded.as_deref() == Some(d.id.as_str());
    let base_h = 58.0;
    let h = if expanded { base_h + 46.0 } else { base_h };
    let r = R::new(12.0, y, W - 24.0, h);
    let row_action = Action::Row(d.id.clone());
    let hov = cx.hov(&row_action);
    cx.g.round(r, 6.0, if hov || expanded { PANEL_HI } else { PANEL });
    if expanded {
        cx.g.round_stroke(r, 6.0, AMBER_LOW, 1.0);
    }
    cx.hit(R::new(r.x, r.y, r.w, base_h), row_action);

    // kanal numarası + LED
    cx.g.text(&format!("{:02}", ch), R::new(r.x + 8.0, y + 6.0, 20.0, 12.0), Font::Mono, 9.0, Align::Left, FAINT);
    let ly = y + base_h / 2.0 + 4.0;
    if d.connected {
        cx.g.circle(r.x + 14.0, ly, 7.0, alpha(LIVE, 0.16));
        cx.g.circle(r.x + 14.0, ly, 3.2, LIVE);
    } else {
        cx.g.ring(r.x + 14.0, ly, 3.0, FAINT, 1.2);
    }

    kind_icon(cx.g, d.kind, r.x + 28.0, y + 19.0, if d.connected { TEXT } else { DIM });

    let busy = app.busy.contains(&d.id);
    let right_w = if d.battery.is_some() || busy { 96.0 } else { 12.0 };
    let name = if d.name.is_empty() { t!("Adsız aygıt", "Unnamed device") } else { d.name.as_str() };
    cx.g.text(name, R::new(r.x + 58.0, y + 9.0, r.w - 58.0 - right_w, 20.0), Font::BodyBold, 13.5, Align::Left, if d.connected { TEXT } else { alpha(TEXT, 0.78) });

    let mut sub = fmt_addr(d.addr);
    if d.le {
        sub.push_str(" · BLE");
    }
    let state = if !app.settings.disabled_for(d.addr).is_empty() {
        t!("KESİK (NooXBT)", "CUT (NooXBT)")
    } else if d.connected {
        t!("BAĞLI", "CONNECTED")
    } else {
        t!("BAĞLI DEĞİL", "NOT CONNECTED")
    };
    sub.push_str(" · ");
    sub.push_str(state);
    cx.g.text(&sub, R::new(r.x + 58.0, y + 30.0, r.w - 58.0 - right_w, 16.0), Font::Mono, 10.0, Align::Left, DIM);

    if busy {
        spinner(cx.g, r.right() - 22.0, y + base_h / 2.0, t);
    } else if let Some(p) = d.battery {
        battery(cx.g, r.right() - 12.0, y + base_h / 2.0 - 6.0, p);
    }

    if expanded {
        let by = y + base_h + 4.0;
        cx.g.line(r.x + 12.0, by - 4.0, r.right() - 12.0, by - 4.0, LINE, 1.0);
        let bh = 30.0;
        let mut bx = r.x + 12.0;
        if !d.le {
            if d.connected {
                let w = 138.0;
                button(cx, R::new(bx, by + 4.0, w, bh), t!("BAĞLANTIYI KES", "DISCONNECT"), if busy { Btn::Disabled } else { Btn::Normal }, Action::Disconnect(d.id.clone()));
                bx += w + 8.0;
            } else {
                let w = 92.0;
                button(cx, R::new(bx, by + 4.0, w, bh), t!("BAĞLAN", "CONNECT"), if busy { Btn::Disabled } else { Btn::Primary }, Action::Connect(d.id.clone()));
                bx += w + 8.0;
            }
        } else {
            cx.g.text(t!("BLE: bağlantıyı Windows yönetir", "BLE: Windows manages the link"), R::new(bx, by + 4.0, 190.0, bh), Font::Body, 11.0, Align::Left, FAINT);
        }
        let _ = bx;
        let confirm = app
            .ui
            .confirm
            .as_ref()
            .map(|(id, _)| id == &d.id)
            .unwrap_or(false);
        let fw = if confirm { 112.0 } else { 74.0 };
        button(
            cx,
            R::new(r.right() - 12.0 - fw, by + 4.0, fw, bh),
            if confirm { t!("EMİN MİSİN?", "SURE?") } else { t!("UNUT", "FORGET") },
            if busy { Btn::Disabled } else { Btn::Danger },
            Action::Forget(d.id.clone()),
        );
    }
    y + h + 8.0
}

// ================================================================== TARAMA

fn scan_tab(cx: &mut Ctx, app: &App, mut y: f32, t: f32) -> f32 {
    if let Some(end) = radio_notice(cx, app, y) {
        return end;
    }
    let ccx = W / 2.0;
    let ccy = y + 92.0;
    let r = 70.0;
    let hov = cx.hov(&Action::Scan);

    // kadran dış çentikleri
    for i in 0..72 {
        let a = (i as f32 * 5.0).to_radians();
        let long = i % 6 == 0;
        let (s, c) = a.sin_cos();
        let r0 = r + 6.0;
        let r1 = if long { r + 13.0 } else { r + 9.0 };
        cx.g.line(ccx + c * r0, ccy + s * r0, ccx + c * r1, ccy + s * r1, if long { AMBER_LOW } else { LINE }, 1.0);
    }
    for rr in [r, r * 0.66, r * 0.33] {
        cx.g.ring(ccx, ccy, rr, LINE, 1.0);
    }
    cx.g.line(ccx - r, ccy, ccx + r, ccy, alpha(LINE, 0.7), 1.0);
    cx.g.line(ccx, ccy - r, ccx, ccy + r, alpha(LINE, 0.7), 1.0);

    if app.scanning {
        let sweep = (t * 150.0) % 360.0;
        for k in 0..28 {
            let a = (sweep - k as f32 * 2.2).to_radians();
            let (s, c) = a.sin_cos();
            let al = 0.55 * (1.0 - k as f32 / 28.0).powf(1.6);
            cx.g.line(ccx, ccy, ccx + c * r, ccy + s * r, alpha(AMBER, al), 2.2);
        }
    }
    // bulunan aygıtlar radar üzerinde birer nokta
    for d in visible_found(app) {
        let ang = (hash_str(&d.id) % 360) as f32;
        let strength = d.rssi.map(|v| ((v + 100) as f32 / 60.0).clamp(0.0, 1.0)).unwrap_or(0.3);
        let dist = r * (0.92 - strength * 0.62);
        let (s, c) = ang.to_radians().sin_cos();
        let px = ccx + c * dist;
        let py = ccy + s * dist;
        let mut glow = 0.25;
        if app.scanning {
            let sweep = (t * 150.0) % 360.0;
            let diff = (sweep - ang).rem_euclid(360.0);
            glow = 0.25 + 0.6 * (1.0 - (diff / 200.0).min(1.0));
        }
        cx.g.circle(px, py, 6.0, alpha(LIVE, glow * 0.3));
        cx.g.circle(px, py, 2.6, alpha(LIVE, 0.4 + glow * 0.6));
    }

    // merkez düğmesi
    cx.g.circle(ccx, ccy, 31.0, if hov { PANEL_HI } else { PANEL });
    cx.g.ring(ccx, ccy, 31.0, if hov || app.scanning { AMBER } else { AMBER_LOW }, 1.5);
    let label = if app.scanning { t!("DUR", "STOP") } else { t!("TARA", "SCAN") };
    cx.g.track(label, R::new(ccx - 40.0, ccy - 12.0, 80.0, 24.0), Font::Head, 14.0, Align::Center, AMBER);
    cx.hit(R::new(ccx - r, ccy - r, r * 2.0, r * 2.0), Action::Scan);

    y = ccy + r + 22.0;
    let info = if app.scanning {
        let left = app.scan_end.saturating_duration_since(Instant::now()).as_secs();
        t!(format!("TARANIYOR  ·  {} SN", left), format!("SCANNING  ·  {} S", left))
    } else {
        t!("Aygıtını eşleştirme moduna al, sonra TARA'ya bas", "Put your device in pairing mode, then press SCAN").to_string()
    };
    if app.scanning {
        cx.g.track(&info, R::new(16.0, y, W - 32.0, 18.0), Font::Label, 11.0, Align::Center, AMBER);
    } else {
        cx.g.text(&info, R::new(16.0, y, W - 32.0, 18.0), Font::Body, 12.0, Align::Center, DIM);
    }
    y += 30.0;

    let list = visible_found(app);
    y = section(cx, y, t!("BULUNAN", "FOUND"), Some(list.len()), false);
    if list.is_empty() {
        let msg = if app.scanning { t!("Aranıyor…", "Searching…") } else { t!("Henüz yeni aygıt bulunmadı.", "No new devices found yet.") };
        cx.g.text(msg, R::new(16.0, y - 4.0, W - 32.0, 22.0), Font::Body, 12.0, Align::Left, FAINT);
        y += 26.0;
    }
    for d in list {
        y = found_row(cx, app, d, y);
    }
    y
}

fn visible_found(app: &App) -> Vec<&Device> {
    let mut v: Vec<&Device> = app
        .found
        .iter()
        .filter(|d| app.settings.show_unnamed || !d.name.is_empty())
        .collect();
    v.sort_by(|a, b| b.rssi.unwrap_or(-127).cmp(&a.rssi.unwrap_or(-127)));
    v
}

fn found_row(cx: &mut Ctx, app: &App, d: &Device, y: f32) -> f32 {
    let h = 52.0;
    let r = R::new(12.0, y, W - 24.0, h);
    cx.g.round(r, 6.0, PANEL);
    kind_icon(cx.g, d.kind, r.x + 12.0, y + 16.0, DIM);
    let name = if d.name.is_empty() { t!("Adsız aygıt", "Unnamed device") } else { d.name.as_str() };
    let btn_w = 92.0;
    cx.g.text(name, R::new(r.x + 42.0, y + 7.0, r.w - 42.0 - btn_w - 40.0, 20.0), Font::BodyBold, 13.0, Align::Left, TEXT);
    let mut sub = fmt_addr(d.addr);
    if d.le {
        sub.push_str(" · BLE");
    }
    if let Some(v) = d.rssi {
        sub.push_str(&format!(" · {} dBm", v));
    }
    cx.g.text(&sub, R::new(r.x + 42.0, y + 27.0, r.w - 42.0 - btn_w - 40.0, 16.0), Font::Mono, 10.0, Align::Left, DIM);
    signal(cx.g, r.right() - btn_w - 38.0, y + 19.0, d.rssi);
    let busy = app.busy.contains(&d.id);
    button(
        cx,
        R::new(r.right() - btn_w - 10.0, y + 11.0, btn_w, 30.0),
        if busy { t!("EŞLEŞİYOR", "PAIRING") } else { t!("EŞLEŞTİR", "PAIR") },
        if busy { Btn::Disabled } else { Btn::Normal },
        Action::Pair(d.id.clone()),
    );
    y + h + 8.0
}

// ================================================================== AYARLAR

fn toggle(cx: &mut Ctx, x: f32, y: f32, on: bool, action: Action) {
    let r = R::new(x, y, 44.0, 22.0);
    let hov = cx.hov(&action);
    cx.g.round(r, 11.0, if on { AMBER_LOW } else { BG });
    cx.g.round_stroke(r, 11.0, if hov { AMBER } else if on { AMBER } else { LINE }, 1.0);
    let kx = if on { r.right() - 11.0 } else { r.x + 11.0 };
    cx.g.circle(kx, r.y + 11.0, 7.0, if on { AMBER } else { FAINT });
    cx.hit(r.inset(-6.0, -6.0), action);
}

fn setting_row(cx: &mut Ctx, y: f32, title: &str, sub: &str, on: bool, action: Action) -> f32 {
    let r = R::new(12.0, y, W - 24.0, 56.0);
    cx.g.round(r, 6.0, PANEL);
    cx.g.text(title, R::new(r.x + 14.0, y + 9.0, r.w - 90.0, 20.0), Font::BodyBold, 13.0, Align::Left, TEXT);
    cx.g.text(sub, R::new(r.x + 14.0, y + 29.0, r.w - 90.0, 18.0), Font::Body, 11.0, Align::Left, DIM);
    toggle(cx, r.right() - 58.0, y + 17.0, on, action.clone());
    cx.hit(r, action);
    y + 56.0 + 8.0
}

fn segmented(cx: &mut Ctx, y: f32, title: &str, sub: &str, opts: &[(u32, &str)], cur: u32, make: fn(u32) -> Action) -> f32 {
    let r = R::new(12.0, y, W - 24.0, 86.0);
    cx.g.round(r, 6.0, PANEL);
    cx.g.text(title, R::new(r.x + 14.0, y + 9.0, r.w - 28.0, 20.0), Font::BodyBold, 13.0, Align::Left, TEXT);
    cx.g.text(sub, R::new(r.x + 14.0, y + 29.0, r.w - 28.0, 18.0), Font::Body, 11.0, Align::Left, DIM);
    let sx = r.x + 14.0;
    let sw = r.w - 28.0;
    let sy = y + 50.0;
    let seg = R::new(sx, sy, sw, 26.0);
    cx.g.round(seg, 4.0, BG);
    cx.g.round_stroke(seg, 4.0, LINE, 1.0);
    let n = opts.len() as f32;
    let cw = sw / n;
    for (i, (val, label)) in opts.iter().enumerate() {
        let cr = R::new(sx + cw * i as f32, sy, cw, 26.0);
        let a = make(*val);
        let hov = cx.hov(&a);
        let sel = *val == cur;
        if sel {
            cx.g.round(cr.inset(2.0, 2.0), 3.0, AMBER);
        } else if hov {
            cx.g.round(cr.inset(2.0, 2.0), 3.0, PANEL_HI);
        }
        if i > 0 && !sel && opts[i - 1].0 != cur {
            cx.g.line(cr.x, sy + 6.0, cr.x, sy + 20.0, LINE, 1.0);
        }
        cx.g.text(label, cr, Font::Head, 11.5, Align::Center, if sel { BG } else if hov { AMBER } else { DIM });
        cx.hit(cr, a);
    }
    y + 86.0 + 8.0
}

fn settings_tab(cx: &mut Ctx, app: &App, mut y: f32) -> f32 {
    let s = &app.settings;
    y = section(cx, y, t!("GENEL", "GENERAL"), None, false);
    y = segmented(
        cx,
        y,
        t!("Dil", "Language"),
        t!("Arayüz dili / Interface language", "Interface language / Arayüz dili"),
        &[(0, "TÜRKÇE"), (1, "ENGLISH")],
        if crate::lang::is_tr() { 0 } else { 1 },
        Action::Lang,
    );
    y = setting_row(cx, y, t!("Windows ile başlat", "Start with Windows"), t!("Oturum açılınca tepside sessizce başlar", "Starts quietly in the tray when you sign in"), s.autostart, Action::Autostart);
    y = segmented(
        cx,
        y,
        t!("Pil yenileme aralığı", "Battery refresh interval"),
        t!("Yalnızca bağlı aygıtların pili okunur", "Only connected devices are read"),
        &t!([(30, "30 SN"), (60, "1 DK"), (120, "2 DK"), (300, "5 DK")], [(30, "30 S"), (60, "1 MIN"), (120, "2 MIN"), (300, "5 MIN")]),
        s.battery_interval,
        Action::BatteryInterval,
    );
    y = segmented(
        cx,
        y,
        t!("Tarama süresi", "Scan duration"),
        t!("Tarama bu süre sonunda kendiliğinden durur", "Scanning stops on its own after this time"),
        &t!([(15, "15 SN"), (30, "30 SN"), (60, "60 SN")], [(15, "15 S"), (30, "30 S"), (60, "60 S")]),
        s.scan_seconds,
        Action::ScanSecs,
    );
    y = setting_row(cx, y, t!("Adsız aygıtları göster", "Show unnamed devices"), t!("İsim yayınlamayan aygıtlar da listelenir", "Also list devices that broadcast no name"), s.show_unnamed, Action::Unnamed);

    y += 4.0;
    y = section(cx, y, t!("GÜNCELLEME", "UPDATES"), None, false);
    let card = R::new(12.0, y, W - 24.0, 100.0);
    cx.g.round(card, 6.0, PANEL);
    cx.g.text(t!("Otomatik güncelle", "Auto update"), R::new(card.x + 14.0, y + 9.0, card.w - 90.0, 20.0), Font::BodyBold, 13.0, Align::Left, TEXT);
    let (st, st_err) = app.up_status.clone().unwrap_or_else(|| {
        (
            t!(
                format!("Sürüm {} · GitHub'dan sessizce güncellenir", crate::update::CURRENT),
                format!("Version {} · updates silently from GitHub", crate::update::CURRENT)
            ),
            false,
        )
    });
    cx.g.text(&st, R::new(card.x + 14.0, y + 29.0, card.w - 90.0, 18.0), Font::Body, 11.0, Align::Left, if st_err { RED } else { DIM });
    toggle(cx, card.right() - 58.0, y + 17.0, s.auto_update, Action::AutoUpdate);
    button(
        cx,
        R::new(card.x + 14.0, y + 58.0, 170.0, 30.0),
        if app.up_busy { t!("DENETLENİYOR", "CHECKING") } else { t!("ŞİMDİ DENETLE", "CHECK NOW") },
        if app.up_busy { Btn::Disabled } else { Btn::Normal },
        Action::CheckUpdate,
    );
    y = card.bottom() + 14.0;

    y = section(cx, y, t!("YÖNETİCİ İZNİ", "ADMIN PERMISSION"), None, false);
    let card = R::new(12.0, y, W - 24.0, 150.0);
    let flash = app
        .ui
        .admin_flash
        .map(|t| t.elapsed().as_secs_f32() < 4.0)
        .unwrap_or(false);
    cx.g.round(card, 6.0, PANEL);
    cx.g.round_stroke(card, 6.0, if flash { AMBER } else { LINE }, if flash { 1.5 } else { 1.0 });
    let (chip, chip_col) = if app.elevated {
        (t!("YÖNETİCİ", "ADMIN"), LIVE)
    } else if s.admin {
        (t!("İZİN BEKLİYOR", "AWAITING"), AMBER)
    } else {
        ("NORMAL", DIM)
    };
    cx.g.text(t!("Çalışma modu", "Run mode"), R::new(card.x + 14.0, y + 10.0, 150.0, 20.0), Font::BodyBold, 13.0, Align::Left, TEXT);
    let cw = cx.g.measure_track(chip, Font::Label, 10.0) + 18.0;
    let chip_r = R::new(card.right() - 14.0 - cw, y + 10.0, cw, 20.0);
    cx.g.round_stroke(chip_r, 10.0, chip_col, 1.0);
    cx.g.track(chip, chip_r, Font::Label, 10.0, Align::Center, chip_col);
    cx.g.para(
        t!("Bağlantıyı kesme / yeniden bağlama Windows'ta yönetici izni isteyebilir. İzin verince NooXBT kendini yönetici olarak yeniden başlatır ve öyle kalır.", "Disconnecting / reconnecting may need admin rights on Windows. Once allowed, NooXBT restarts itself as admin and stays that way."),
        R::new(card.x + 14.0, y + 38.0, card.w - 28.0, 60.0),
        Font::Body,
        11.5,
        Align::Left,
        DIM,
    );
    if app.elevated {
        button(cx, R::new(card.x + 14.0, y + 106.0, 170.0, 30.0), t!("NORMAL MODA DÖN", "BACK TO NORMAL"), Btn::Normal, Action::AdminOff);
    } else {
        button(cx, R::new(card.x + 14.0, y + 106.0, 130.0, 30.0), t!("İZİN VER", "ALLOW"), Btn::Primary, Action::AdminOn);
    }
    y = card.bottom() + 14.0;

    y = section(cx, y, t!("HAKKINDA", "ABOUT"), None, false);
    let about = R::new(12.0, y, W - 24.0, 76.0);
    cx.g.round(about, 6.0, PANEL);
    logo(cx.g, about.x + 14.0, y + 16.0, 40.0, AMBER);
    cx.g.text(concat!("NooXBT ", env!("CARGO_PKG_VERSION")), R::new(about.x + 66.0, y + 12.0, 170.0, 20.0), Font::Head, 14.0, Align::Left, TEXT);
    cx.g.text(t!("Geliştiren: NooXRii · NIGHTCREW", "Developed by NooXRii · NIGHTCREW"), R::new(about.x + 66.0, y + 32.0, 200.0, 18.0), Font::Body, 11.0, Align::Left, DIM);
    cx.g.text(&t!(format!("Bellek: {:.1} MB", crate::util::mem_mb()), format!("Memory: {:.1} MB", crate::util::mem_mb())), R::new(about.x + 66.0, y + 50.0, 170.0, 16.0), Font::Mono, 10.0, Align::Left, FAINT);
    button(cx, R::new(about.right() - 14.0 - 70.0, y + 23.0, 70.0, 30.0), t!("ÇIKIŞ", "QUIT"), Btn::Danger, Action::Quit);
    let _ = PI;
    about.bottom() + 4.0
}
