//! "Frekans" teması — eski bir radyo alıcısının kehribar fosfor ekranından esinlenir.
//! Sıcak kömür siyahı zemin, kehribar vurgu, bağlantı için tek bir deniz-yeşili LED rengi.

pub type Col = (f32, f32, f32, f32);

pub const fn hex(rgb: u32) -> Col {
    (
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
        1.0,
    )
}

pub const fn alpha(c: Col, a: f32) -> Col {
    (c.0, c.1, c.2, a)
}

/// Pencere zemini — sıcak kömür
pub const BG: Col = hex(0x13110F);
/// Kart / satır zemini
pub const PANEL: Col = hex(0x1C1916);
/// Üzerine gelinmiş satır
pub const PANEL_HI: Col = hex(0x25211C);
/// Ayırıcı çizgiler, kadran çizgileri
pub const LINE: Col = hex(0x312B25);
/// Ana metin — eski kâğıt
pub const TEXT: Col = hex(0xEFE4D0);
/// İkincil metin
pub const DIM: Col = hex(0x948876);
/// Çok sönük metin / pasif
pub const FAINT: Col = hex(0x5C544A);
/// Kehribar — ana vurgu (ibre, seçili sekme, pil dilimleri)
pub const AMBER: Col = hex(0xFFB547);
/// Kehribarın sönük hali
pub const AMBER_LOW: Col = hex(0x5E4320);
/// Bağlı LED'i — deniz-yeşili fosfor
pub const LIVE: Col = hex(0x74E0C4);
/// Tehlike / düşük pil
pub const RED: Col = hex(0xFF6147);
