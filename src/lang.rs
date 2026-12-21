//! Dil desteği (Türkçe / English). Seçim ayarlarda tutulur; ilk açılışta Windows'un
//! arayüz dili Türkçe ise Türkçe, değilse İngilizce seçilir.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Globalization::GetUserDefaultUILanguage;

static TR: AtomicBool = AtomicBool::new(true);

pub fn is_tr() -> bool {
    TR.load(Ordering::Relaxed)
}

pub fn set(code: &str) {
    TR.store(code != "en", Ordering::Relaxed);
}

/// Windows arayüz dili Türkçe mi? (LANG_TURKISH = 0x1F)
pub fn system_default() -> &'static str {
    let lid = unsafe { GetUserDefaultUILanguage() };
    if lid & 0x3FF == 0x1F {
        "tr"
    } else {
        "en"
    }
}

/// `t!("Türkçe", "English")`
#[macro_export]
macro_rules! t {
    ($tr:expr, $en:expr $(,)?) => {
        if $crate::lang::is_tr() {
            $tr
        } else {
            $en
        }
    };
}
