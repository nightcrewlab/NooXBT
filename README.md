<p align="center">
  <img src="docs/ikon.png" width="112" alt="NooXBT">
</p>

<h1 align="center">NooXBT</h1>

<p align="center">
  Windows 10 ve 11 için sistem tepsisinde yaşayan, hafif ve hızlı Bluetooth yöneticisi.<br>
  <b>Geliştiren:</b> NooXRii · NIGHTCREW &nbsp;|&nbsp; <b>Sürüm:</b> 1.1.0 &nbsp;|&nbsp; <b>Dil:</b> Rust
</p>

<p align="center">
  🇹🇷 <b>Türkçe</b> &nbsp;·&nbsp; 🇬🇧 <a href="README.en.md">English</a>
</p>

---

## 📡 Nedir?

NooXBT, Windows'un Ayarlar > Bluetooth sayfasına girmeden aygıtlarını tek tıkla yönetmen için yazıldı. Tepsideki simgeye tıklayınca görev çubuğunun yanında küçük bir panel açılır; odak başka yere geçince panel kapanır ve uygulama tepside sessizce bekler.

Arayüz, eski bir radyo alıcısının kehribar ekranından esinlenen **"Frekans"** temasını kullanır: sekmeler bir ayar skalası, seçili sekme bir ibre, tarama ise dönen bir radar kadranıdır.

![NooXBT arayüz önizlemesi](docs/onizleme.png)

> Önizleme Linux üzerinde Wine ile alındı; Windows'ta yazı tipleri Bahnschrift, Segoe UI ve Consolas olarak görünür.

---

## ⬇️ İndir

[**Releases**](https://github.com/nightcrewlab/NooXBT/releases/latest) sayfasından `NooXBT-Setup-x.y.z.exe` dosyasını indirip çalıştır. Kurulum yönetici izni istemez.

Kurduktan sonra NooXBT kendini **GitHub'dan otomatik ve sessizce günceller**; her yeni sürümde kurulum ekranıyla uğraşmazsın.

---

## ✨ Özellikler

| Özellik | Açıklama |
|---|---|
| 🔎 **Aktif tarama** | TARA'ya basınca yakındaki yeni aygıtlar listelenir ve radar üzerinde sinyal gücüne göre nokta olarak görünür. Tarama ayarlardaki süre (15/30/60 sn) sonunda kendiliğinden durur. |
| 🎧 **Eşleşmiş aygıtlar** | Bağlı ve bağlı olmayan aygıtlar ayrı listelenir; aygıt türüne göre simge (kulaklık, fare/klavye, telefon, bilgisayar, saat). |
| ✂️ **Bağlantıyı kes / Bağlan** | Klasik Bluetooth aygıtlarda (kulaklık, hoparlör vb.) bağlantı kesilip yeniden kurulabilir. |
| 🗑️ **Unut** | Eşleştirmeyi kaldırır (yanlışlıkla basılmasın diye ikinci tık ister). |
| 🔋 **Pil göstergesi** | Bağlı aygıt pil bilgisi veriyorsa 5 dilimli gösterge + yüzde; seçilen aralıkta (30 sn - 5 dk) güncellenir. Tepsi ipucunda da görünür. |
| 📻 **Bluetooth aç / kapat** | Başlıktaki anahtar veya tepsi menüsü ile radyoyu açıp kapatır. |
| 🌐 **Türkçe / English** | Ayarlar'dan dil seçilir; ilk açılışta Windows'un diline göre otomatik seçilir. Kurulum sihirbazı da iki dilli. |
| 🔄 **Otomatik güncelleme** | Yeni sürümü GitHub'dan indirip arka planda sessizce kurar, sonra kendini yeniden açar. |
| 🚀 **Windows ile başlat** | Ayarlardan tek dokunuşla; oturum açılınca tepside sessizce başlar. |
| 🛡️ **Yönetici modu** | Gerekirse Ayarlar'daki **İZİN VER** ile kendini yönetici olarak yeniden başlatır ve öyle kalır. |
| 🪶 **Hafif** | Tek exe (~800 KB), bağımlılık yok. Arka planda sürekli tarama yok. |

---

## 🔄 Otomatik güncelleme nasıl çalışır?

1. NooXBT açıldıktan 1 dakika sonra ve sonra 6 saatte bir `nightcrewlab/NooXBT` deposunun **en son Release** bilgisine bakar.
2. Daha yeni bir sürüm varsa, o sürümdeki `NooXBT-Setup-*.exe` dosyasını arka planda indirir.
3. Panel kapalıysa hemen, açıksa panel kapanınca kurulumu **sessiz modda** (`/S /UPDATE`) çalıştırır: ekranda kurulum sihirbazı çıkmaz.
4. Kurulum bitince NooXBT tepside yeniden açılır ve "NooXBT güncellendi" bildirimi gösterir. Ayarların ve "Windows ile başlat" tercihin korunur.

Ayarlar > **GÜNCELLEME** kartından otomatik güncellemeyi kapatabilir veya **ŞİMDİ DENETLE** ile elle denetleyebilirsin. Yalnızca bu deponun Release dosyaları kabul edilir. Kurulum yapılmamış (taşınabilir) kopya kendini güncellemez, sadece yeni sürüm olduğunu söyler.

> 1.0.0 sürümünde güncelleyici yoktu: 1.1.0'ı bir kez elle kurman yeterli, sonraki sürümler otomatik gelir.

### Yeni sürüm yayınlamak (geliştirici için)

1. `Cargo.toml` içindeki `version` değerini artır (ör. `1.2.0`); istersen `res/app.rc` içindeki sürüm satırlarını da güncelle.
2. Değişiklikleri gönder ve etiketle:
   ```bat
   git tag v1.2.0
   git push && git push --tags
   ```
3. `.github/workflows/release.yml` Windows'ta derler, NSIS ile `NooXBT-Setup-1.2.0.exe` üretir ve Release'e ekler. Kurulu tüm NooXBT'ler birkaç saat içinde kendini günceller.

Elle yayınlarsan Release'e **`NooXBT-Setup-x.y.z.exe`** adlı dosyayı eklemen yeterli; etiket `vX.Y.Z` biçiminde olmalı.

---

## 📦 Kaynaktan kurulum paketi oluşturma

Klasördeki **`build_setup.bat`** dosyasına çift tıkla. Dosya sırasıyla:

1. **Rust** kurulu mu bakar, yoksa winget ile kurmayı teklif eder.
2. **Visual C++ Build Tools** (Rust'ın bağlayıcısı) var mı bakar. Yoksa iki seçenek sunar:
   - **[V]** Build Tools'u winget ile kurmak (önerilen, ~2-3 GB)
   - **[G]** Visual Studio gerektirmeyen **GNU araç zinciri** ile derlemek (~300 MB; exe'ye simge gömülmez ama kısayollar yine NooXBT simgesini kullanır)
3. `cargo build --release` ile `NooXBT.exe`'yi derler.
4. **NSIS 3** ile kurulum paketini oluşturur (yoksa kurmayı teklif eder).

Her kurulum adımı önce **E/H** sorusuyla onayını ister. Sürüm numarası `Cargo.toml`'dan okunur. Bittiğinde `dist` klasörü açılır:

```
dist/
├── NooXBT-Setup-1.1.0.exe   ← kurulum
└── NooXBT.exe               ← taşınabilir sürüm
```

### Elle derleme

```bat
cargo build --release
"C:\Program Files (x86)\NSIS\makensis.exe" /DVERSION=1.1.0 installer\NooXBT.nsi
```

### Kurulum dosyası ne yapar?

- Yönetici izni istemez; `%LOCALAPPDATA%\Programs\NooXBT` klasörüne kurar.
- Windows Türkçe ise Türkçe, değilse İngilizce açılır.
- Seçenekler: **Windows ile başlat** (varsayılan açık) ve **Masaüstü kısayolu**.
- Başlat menüsü kısayolu ekler, "Uygulamalar ve özellikler" listesine kaydolur.
- Kaldırırken uygulamayı kapatır, başlangıç kaydını, yönetici görevini ve `%APPDATA%\NooXBT` ayarlarını temizler.

---

## 🖱️ Kullanım

| İşlem | Nasıl |
|---|---|
| Paneli aç / kapat | Tepsi simgesine sol tık (Esc veya panel dışına tık kapatır) |
| Hızlı menü | Tepsi simgesine sağ tık: Aç · Bluetooth aç/kapat · Aygıt tara · Çıkış |
| Aygıt işlemleri | AYGITLAR sekmesinde aygıt satırına tıkla → BAĞLANTIYI KES / BAĞLAN / UNUT |
| Yeni aygıt ekle | TARAMA sekmesi → aygıtı eşleştirme moduna al → TARA → EŞLEŞTİR |
| Sekme değiştir | Sekme adına tıkla veya klavyede `Tab` |

Eşleştirme sırasında aygıt bir PIN gösteriyorsa panelin alt satırında da görünür; aygıtta onaylaman yeterli.

### Komut satırı

| Parametre | İşlev |
|---|---|
| `--tray` | Paneli açmadan sadece tepside başlar (Windows ile başlarken kullanılır) |
| `--lang=tr` / `--lang=en` | Dili o açılış için değiştirir |
| `--demo=0..4` | Bluetooth'a dokunmadan örnek verilerle arayüz önizlemesi |

---

## 🛡️ Yönetici izni ne zaman gerekir?

Bluetooth'u açıp kapatmak, taramak, eşleştirmek ve pil okumak **yönetici izni istemez**. Klasik aygıtlarda **bağlantıyı kesme / yeniden bağlama**, Windows'ta aygıtın servislerini kapatıp açarak yapılır ve bazı sistemlerde yönetici izni ister. Böyle bir durumda NooXBT seni otomatik olarak Ayarlar'daki **YÖNETİCİ İZNİ** kartına götürür.

- **İZİN VER:** NooXBT kendini UAC onayıyla yönetici olarak yeniden başlatır ve sonraki açılışlarda da yönetici kalır.
- Yönetici modunda "Windows ile başlat" açıksa, oturum açılışında UAC sormadan başlaması için Görev Zamanlayıcı'da **NooXBT** adlı bir görev oluşturulur (pille çalışırken de başlar).
- **NORMAL MODA DÖN:** görevi siler, normal başlangıç kaydına geçer ve uygulamayı yetkisiz olarak yeniden açar.

---

## ⚙️ Teknik notlar

- **Dil / altyapı:** Rust + resmi `windows` crate. Arayüz Win32 + Direct2D + DirectWrite ile tamamen elle çiziliyor (WebView, Electron veya ağır bir GUI kütüphanesi yok).
- **Bellek:** Panel kapalıyken pencere ve çizim kaynakları tamamen serbest bırakılır, çalışma kümesi işletim sistemine geri verilir. Direct2D yazılım hedefi kullanıldığı için ekran kartı sürücüsü DLL'leri yüklenmez.
- **Tarama:** Yalnızca TARA'ya basınca ve ayarlanan süre kadar çalışır. Arka planda sadece pil aralığında eşleşmiş aygıt durumu okunur; panel açıkken liste 10 sn'de bir tazelenir.
- **Bluetooth API'leri:** `Windows.Devices.Radios` (aç/kapat), `Windows.Devices.Enumeration` (tarama, eşleştirme, unutma), Windows'un pil özelliği `{104EA319-…} 2` ve BLE aygıtlar için GATT Pil Servisi (0x180F), bağlantı kes/bağla için `BluetoothSetServiceState`.
- **Güncelleme:** WinHTTP ile GitHub Releases API (`/repos/nightcrewlab/NooXBT/releases/latest`), ek kütüphane yok.
- **Ayarlar:** `%APPDATA%\NooXBT\ayarlar.ini`

### Proje yapısı

```
nooxbt/
├── src/
│   ├── main.rs        giriş noktası, tek örnek, yönetici yeniden başlatma
│   ├── app.rs         uygulama durumu, tepsi simgesi, panel, olaylar
│   ├── bt.rs          Bluetooth işçi iş parçacığı (WinRT + Win32)
│   ├── ui.rs          arayüz çizimi (sekmeler, radar, ayarlar)
│   ├── gfx.rs         Direct2D / DirectWrite çizim katmanı
│   ├── update.rs      GitHub'dan sessiz otomatik güncelleme
│   ├── lang.rs        Türkçe / English
│   ├── settings.rs    ayarlar, Windows ile başlat, görev zamanlayıcı
│   ├── theme.rs       "Frekans" renk paleti
│   └── util.rs        yardımcılar
├── res/               ikonlar, manifest, sürüm bilgisi (app.rc)
├── installer/         NSIS kurulum betiği ve sihirbaz görselleri
├── .github/workflows/ etiketle otomatik derleme + Release
├── docs/              README görselleri
├── build.rs           kaynakları exe'ye gömer
└── build_setup.bat    tek tıkla derle + kurulum paketi
```

---

## ⚠️ Bilinen sınırlamalar

- **BLE aygıtlar** (çoğu fare, klavye, saat) için Windows bağlantıyı kendisi yönetir; bu aygıtlarda "Bağlantıyı kes" yerine **Unut** kullanılabilir.
- **Pil bilgisi** aygıtın bunu Windows'a bildirmesine bağlıdır; bildirmeyen aygıtlarda gösterge çıkmaz.
- NooXBT ile bağlantısı kesilen bir kulaklık, yeniden **BAĞLAN**'a basılana kadar kendiliğinden bağlanmaz (kesmenin amacı budur).
- Exe ve kurulum dosyası imzasız olduğu için ilk çalıştırmada Windows SmartScreen uyarısı çıkabilir: **Ek bilgi → Yine de çalıştır**.
- Yönetici modunda oluşturulan başlangıç görevi, kaldırma normal yetkiyle yapılırsa silinemeyebilir; önce Ayarlar'dan **NORMAL MODA DÖN** kullanmak en temizidir.

---

## 📄 Lisans

MIT — ayrıntılar için [LICENSE](LICENSE).

<p align="center"><sub>NooXBT · NooXRii · NIGHTCREW · 2026</sub></p>
