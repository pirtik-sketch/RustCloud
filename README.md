# dalga

Hafif, native SoundCloud istemcisi. Rust + egui (OpenGL/glow) + rodio. Webview, Chromium veya Electron yok.

## Derleme

Windows 10/11 (MSVC):

```
rustup default stable-x86_64-pc-windows-msvc
cargo build --release
target\release\dalga.exe
```

Linux (Debian/Ubuntu):

```
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libgl1-mesa-dev
cargo build --release
./target/release/dalga
```

## Neler var

- Parça araması (kaydırdıkça sonraki sayfalar yüklenir)
- Parça, playlist/albüm, profil ve `on.soundcloud.com` kısa linki yapıştırma
- Renkli kapaklı parça başlığı, tıklayınca sarılan dalga formu
- Alt oynatıcı: önceki/sonraki, karıştır, tekrar (kapalı / tümü / tek), ses ayarı, sessiz
- Kısayollar: Space oynat/duraklat, ←/→ 10 sn geri/ileri
- Go+ parçaları "önizleme" olarak işaretlenir (yalnızca ~30 sn çalınır)

## Nasıl çalışıyor

- `client_id` her açılışta soundcloud.com JS dosyalarından okunur, 401/403 gelirse bir kez yenilenir. Kodda sabit anahtar yok.
- SoundCloud MP3/Opus stream'lerini kaldırıp AAC HLS'e geçti. Öncelik sırası: AAC HLS (fMP4) > progressive MP3 > HLS MP3. Şifreli (DRM) HLS ve Opus atlanır.
- Parça 4 paralel bağlantıyla belleğe indirilir, sonra çalınır. Bu yüzden sarma her yerde çalışır. Bellekteki ses ~3–8 MB/parça; parça değişince serbest kalır.
- Kapaklar yalnızca ekranda görünen satırlar için, küçük boyutta (67 px) indirilir. En fazla 160 doku tutulur, eskiler silinir.
- Arayüz yalnızca olay olunca yeniden çizilir; çalarken saniyede 4 kare.

## Bilinen sınırlar

- Varsayılan egui fontunda Japonca/Korece/Çince karakterler kare görünür.
- Giriş yapma (beğeniler, akış) yok; yalnızca herkese açık içerik.
- İşletim sistemi medya tuşları / MPRIS bağlı değil.
- glow için OpenGL 2.0+ sürücüsü gerekir.
