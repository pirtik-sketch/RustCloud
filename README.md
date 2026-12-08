<p align="center"><img src="assets/icon-256.png" width="96" alt="dalga"></p>

<h1 align="center">dalga</h1>

<p align="center">Hafif, native bir SoundCloud istemcisi. Rust ile yazıldı; Electron, Chromium ya da webview yok.</p>

> SoundCloud ile bağlantılı ya da onlar tarafından onaylanmış değildir. Resmi olmayan bir istemcidir.

## İndir

[**Releases**](https://github.com/pirtik-sketch/Dalga/releases/latest) sayfasından:

- **Windows:** `dalga-windows-x64.exe` dosyasını indir ve çalıştır. Kurulum yok, tek dosya.
- **Linux:** `dalga-linux-x64` dosyasını indir, `chmod +x dalga-linux-x64` ile çalıştırılabilir yap ve aç.

Windows SmartScreen uyarı verebilir, çünkü exe imzalı değil. **Ek bilgi → Yine de çalıştır** ile açılır.

## Özellikler

- Parça arama; parça, playlist, profil ya da `on.soundcloud.com` linki yapıştırma
- Kapak renginden gradyanlı parça başlığı ve tıklayınca sarılan dalga formu
- Önceki/sonraki, karıştır, tekrar, ses ayarı. Kısayollar: Space ve ←/→
- Hesapla giriş: akış, beğeniler, playlist'ler, takip edilenler, takipçiler
- Beğen / beğeniyi kaldır, playlist'e ekle, yeni playlist oluştur
- Düşük kaynak: arayüz sadece bir şey değişince çizilir, kapaklar küçük boyutta ve sınırlı sayıda tutulur

## Hesapla giriş

Uygulama SoundCloud şifreni istemez. Tarayıcıdaki oturumunu kullanır:

1. Tarayıcıda soundcloud.com'a giriş yap.
2. **F12** → **Network** (Ağ) sekmesi → filtreye `api-v2` yaz → **F5** ile sayfayı yenile.
3. Listeden bir satıra tıkla → **Headers** → **Request Headers** → `authorization` değerini kopyala (`OAuth 2-...`).
4. Uygulamada sol paneldeki **Giriş yap**'a bas ve kopyaladığını yapıştır.

Anahtar yalnızca senin bilgisayarında saklanır (Windows: `%APPDATA%\dalga\session.json`, Linux: `~/.config/dalga/session.json`). **Çıkış yap** dosyayı siler. Bu anahtar hesabına tam erişim verir; kimseyle paylaşma.

## Sınırlar

- SoundCloud bazı parçaları yalnızca DRM ile şifrelenmiş olarak veriyor. Bu parçalar listede soluk görünür ve "DRM · çalınamaz" olarak işaretlenir.
- Parçalar çalmadan önce belleğe indirilir. Saatlerce süren mix'ler yüzlerce MB RAM kullanabilir.
- Uygulama SoundCloud'un resmi olmayan web API'sini kullanır. SoundCloud bu API'yi değiştirirse bazı özellikler bozulabilir.
- Varsayılan fontta Japonca/Korece/Çince karakterler görünmez.

## Kaynaktan derleme

```
# Windows (MSVC) ya da Linux
cargo build --release
```

Linux'ta gerekenler: `sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libgl1-mesa-dev`

Teşhis: `dalga --probe "arama"` arama, indirme, çözme ve sarma adımlarını dener, sonucu terminale yazar.

## Lisans

[MIT](LICENSE)
