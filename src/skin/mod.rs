//! Rust, skin/mod.rs, klasik deriler — Winamp 2'nin .wsz dosyaları: içindeki resimler sabit yerlerden kesilen küçük
//! parçalardır. Eksik resmin yerini kendi derimiz (own.rs) tutar. Parçaların ve düğmelerin yerleri, webamp'in (MIT)
//! ölçtüğü değerlerdir. Ekrana çizim: app/skinview.rs

mod bmp;
mod own;
mod zip;

pub use bmp::Sheet;
use eframe::egui::Color32;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    Main,
    Buttons,
    Title,
    Toggles,
    Seek,
    Volume,
    Balance,
    Stereo,
    Status,
    Digits,
    /// eksi işareti ve boşluğu da olan yeni rakamlar
    DigitsEx,
    Text,
    List,
    Eq,
}

impl Part {
    pub const ALL: [Part; 14] = [
        Part::Main,
        Part::Buttons,
        Part::Title,
        Part::Toggles,
        Part::Seek,
        Part::Volume,
        Part::Balance,
        Part::Stereo,
        Part::Status,
        Part::Digits,
        Part::DigitsEx,
        Part::Text,
        Part::List,
        Part::Eq,
    ];

    fn file(self) -> &'static str {
        match self {
            Part::Main => "main.bmp",
            Part::Buttons => "cbuttons.bmp",
            Part::Title => "titlebar.bmp",
            Part::Toggles => "shufrep.bmp",
            Part::Seek => "posbar.bmp",
            Part::Volume => "volume.bmp",
            Part::Balance => "balance.bmp",
            Part::Stereo => "monoster.bmp",
            Part::Status => "playpaus.bmp",
            Part::Digits => "numbers.bmp",
            Part::DigitsEx => "nums_ex.bmp",
            Part::Text => "text.bmp",
            Part::List => "pledit.bmp",
            Part::Eq => "eqmain.bmp",
        }
    }
}

/// Bir resmin içindeki parça, deri pikseli
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cut {
    pub part: Part,
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

pub const fn cut(part: Part, x: usize, y: usize, w: usize, h: usize) -> Cut {
    Cut { part, x, y, w, h }
}

/// Pencerenin eni ve bir bölümün boyu, deri pikseli
pub const WIDE: usize = 275;
pub const HIGH: usize = 116;

/// Çalma listesi ve spektrum renkleri
#[derive(Clone, PartialEq, Debug)]
pub struct Colors {
    pub normal: Color32,
    pub current: Color32,
    pub back: Color32,
    pub selected: Color32,
    /// zemin, nokta, 16 çubuk rengi (tepeden aşağı), 5 dalga, tepe noktası
    pub vis: [Color32; 24],
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            normal: Color32::from_rgb(0, 255, 0),
            current: Color32::WHITE,
            back: Color32::BLACK,
            selected: Color32::from_rgb(0, 0, 255),
            vis: own::VIS,
        }
    }
}

pub struct Skin {
    pub name: String,
    sheets: HashMap<Part, Sheet>,
    pub colors: Colors,
}

impl Skin {
    /// Uygulamanın kendi derisi
    pub fn own() -> Self {
        Self {
            name: "RustCloud".into(),
            sheets: own::sheets(),
            colors: own::colors(),
        }
    }

    /// Deri dosyasını oku; hata kullanıcıya gösterilecek cümledir
    pub fn read(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let wanted = |n: &str| n.ends_with(".bmp") || matches!(n, "pledit.txt" | "viscolor.txt" | "skin.xml");
        let files = zip::open(bytes, wanted)
            .ok_or_else(|| t!("Bu bir .wsz derisi değil", "This isn't a .wsz skin").to_owned())?;
        let mut sheets = HashMap::new();
        for p in Part::ALL {
            let sheet = files.get(p.file()).and_then(|b| Sheet::read(b));
            sheets.extend(sheet.map(|s| (p, s)));
        }
        if !sheets.contains_key(&Part::Main) && sheets.len() < 3 {
            return Err(match files.contains_key("skin.xml") {
                true => t!(
                    "Bu yeni nesil (.wal) bir deri; yalnızca klasik Winamp 2 derileri çalışır",
                    "This is a modern (.wal) skin; only classic Winamp 2 skins work"
                ),
                false => t!(
                    "Dosyanın içinde deri resmi yok",
                    "There are no skin pictures in this file"
                ),
            }
            .to_owned());
        }
        let text = |n: &str| files.get(n).map(|b| String::from_utf8_lossy(b).into_owned());
        let mut colors = Colors::default();
        if let Some(t) = text("pledit.txt") {
            read_list_colors(&t, &mut colors);
        }
        if let Some(t) = text("viscolor.txt") {
            let rows = t.lines().filter_map(rgb_row);
            for (slot, c) in colors.vis.iter_mut().zip(rows) {
                *slot = c;
            }
        }
        // denge çubuğu olmayan eski derilerde ses düzeyininki kullanılır
        if let (None, Some(v)) = (sheets.get(&Part::Balance), sheets.get(&Part::Volume)) {
            sheets.insert(Part::Balance, v.clone());
        }
        let plain_digits = sheets.contains_key(&Part::Digits);
        for (p, s) in own::sheets() {
            // kendi rakamları olan deriye bizim eksi işaretimiz karışmasın
            if p != Part::DigitsEx || !plain_digits {
                sheets.entry(p).or_insert(s);
            }
        }
        Ok(Self {
            name: name.to_owned(),
            sheets,
            colors,
        })
    }

    pub fn sheet(&self, p: Part) -> Option<&Sheet> {
        self.sheets.get(&p)
    }

    /// Parçanın resimde gerçekten bulunan kısmı: derilerin boyları tabloya hep uymaz
    pub fn fit(&self, c: Cut) -> Option<Cut> {
        let s = self.sheets.get(&c.part)?;
        let (w, h) = (
            (c.x + c.w).min(s.w).checked_sub(c.x)?,
            (c.y + c.h).min(s.h).checked_sub(c.y)?,
        );
        (w > 0 && h > 0).then_some(Cut { w, h, ..c })
    }

    /// Yazı resmindeki asıl renk: harfi olmayan (CJK…) adlar bununla yazılır
    pub fn ink(&self) -> Color32 {
        let Some(s) = self.sheets.get(&Part::Text) else {
            return Color32::WHITE;
        };
        let back = s.at(s.w.min(155).saturating_sub(3), 2).unwrap_or(Color32::BLACK);
        let mut seen: HashMap<[u8; 4], u32> = HashMap::new();
        for c in s.px.iter().filter(|c| **c != back) {
            *seen.entry(c.to_array()).or_default() += 1;
        }
        let top = seen.into_iter().max_by_key(|(c, n)| (*n, *c)).map(|x| x.0);
        top.map_or(Color32::WHITE, |c| Color32::from_rgb(c[0], c[1], c[2]))
    }

    /// Ayarlardaki küçük resim: ana pencere, üstünde düğmeleri ve örnek bir ad
    pub fn portrait(&self) -> Sheet {
        let mut out = Sheet::new(WIDE, HIGH, Color32::BLACK);
        let mut put = |c: Cut, x: usize, y: usize| {
            let (Some(c), Some(s)) = (self.fit(c), self.sheets.get(&c.part)) else {
                return;
            };
            for j in 0..c.h.min(HIGH - y) {
                for i in 0..c.w.min(WIDE - x) {
                    out.px[(y + j) * WIDE + x + i] = s.px[(c.y + j) * s.w + c.x + i];
                }
            }
        };
        put(BACK, 0, 0);
        put(TITLE, 0, 0);
        for (c, x) in [(PREV, 16), (PLAY, 39), (PAUSE, 62), (STOP, 85), (NEXT, 108)] {
            put(c, x, 88);
        }
        put(EJECT, 136, 89);
        put(SHUFFLE, 164, 89);
        put(REPEAT, 210, 89);
        put(EQ_BTN, 219, 58);
        put(LIST_BTN, 242, 58);
        put(cut(Part::Volume, 0, 15 * 20, 68, 13), 107, 57);
        put(VOLUME_KNOB, 107 + 38, 58);
        put(cut(Part::Balance, 9, 0, 38, 13), 177, 57);
        put(BALANCE_KNOB, 177 + 12, 58);
        put(MONO, 212, 41);
        put(STEREO_ON, 239, 41);
        put(SEEK, 16, 72);
        put(SEEK_KNOB, 90, 72);
        put(PLAYING, 26, 28);
        let digits = if self.sheets.contains_key(&Part::DigitsEx) {
            Part::DigitsEx
        } else {
            Part::Digits
        };
        for (n, x) in [(0, 48), (1, 60), (2, 78), (4, 90)] {
            put(cut(digits, n * 9, 0, 9, 13), x, 26);
        }
        for (i, ch) in self.name.chars().take(30).enumerate() {
            put(glyph(ch).unwrap_or(BLANK), 111 + i * 5, 27);
        }
        out
    }
}

pub const BACK: Cut = cut(Part::Main, 0, 0, 275, 116);
pub const TITLE: Cut = cut(Part::Title, 27, 0, 275, 14);
pub const TITLE_IDLE: Cut = cut(Part::Title, 27, 15, 275, 14);
/// Basılı hâli 18 piksel altta
pub const PREV: Cut = cut(Part::Buttons, 0, 0, 23, 18);
pub const PLAY: Cut = cut(Part::Buttons, 23, 0, 23, 18);
pub const PAUSE: Cut = cut(Part::Buttons, 46, 0, 23, 18);
pub const STOP: Cut = cut(Part::Buttons, 69, 0, 23, 18);
pub const NEXT: Cut = cut(Part::Buttons, 92, 0, 22, 18);
/// Basılı hâli 16 piksel altta
pub const EJECT: Cut = cut(Part::Buttons, 114, 0, 22, 16);
/// Açık hâli 30, basılı hâli 15 piksel altta
pub const SHUFFLE: Cut = cut(Part::Toggles, 28, 0, 47, 15);
pub const REPEAT: Cut = cut(Part::Toggles, 0, 0, 28, 15);
/// Açık hâli 12 altta, basılı hâli 46 sağda
pub const EQ_BTN: Cut = cut(Part::Toggles, 0, 61, 23, 12);
pub const LIST_BTN: Cut = cut(Part::Toggles, 23, 61, 23, 12);
pub const SEEK: Cut = cut(Part::Seek, 0, 0, 248, 10);
pub const SEEK_KNOB: Cut = cut(Part::Seek, 248, 0, 29, 10);
pub const SEEK_KNOB_HELD: Cut = cut(Part::Seek, 278, 0, 29, 10);
pub const VOLUME_KNOB: Cut = cut(Part::Volume, 15, 422, 14, 11);
pub const VOLUME_KNOB_HELD: Cut = cut(Part::Volume, 0, 422, 14, 11);
pub const BALANCE_KNOB: Cut = cut(Part::Balance, 15, 422, 14, 11);
pub const BALANCE_KNOB_HELD: Cut = cut(Part::Balance, 0, 422, 14, 11);
pub const STEREO_ON: Cut = cut(Part::Stereo, 0, 0, 29, 12);
pub const STEREO: Cut = cut(Part::Stereo, 0, 12, 29, 12);
pub const MONO: Cut = cut(Part::Stereo, 29, 12, 27, 12);
pub const PLAYING: Cut = cut(Part::Status, 0, 0, 9, 9);
pub const PAUSED: Cut = cut(Part::Status, 9, 0, 9, 9);
pub const STOPPED: Cut = cut(Part::Status, 18, 0, 9, 9);
/// Yazının boş hücresi
pub const BLANK: Cut = cut(Part::Text, 150, 0, 5, 6);

const ROWS: [&str; 3] = [
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ\"@",
    "0123456789….:()-'!_+\\/[]^&%,=$#",
    "ÅÖÄ?*",
];

/// Harfi yazı resmindeki hücresine çevir; karşılığı yoksa None
pub fn glyph(c: char) -> Option<Cut> {
    let c = fold(c);
    if c == ' ' {
        return Some(BLANK);
    }
    let cell = |(y, row): (usize, &&str)| row.chars().position(|x| x == c).map(|x| (x, y));
    let (x, y) = ROWS.iter().enumerate().find_map(cell)?;
    Some(cut(Part::Text, x * 5, y * 6, 5, 6))
}

/// Yazı resminde yalnızca büyük harfler var; aksanlar düşer
fn fold(c: char) -> char {
    match c {
        'a'..='z' => c.to_ascii_uppercase(),
        'ı' | 'İ' | 'í' | 'Í' | 'î' | 'Î' | 'ï' | 'Ï' | 'ì' | 'Ì' => 'I',
        'ş' | 'Ş' | 'ß' | 'š' | 'Š' => 'S',
        'ğ' | 'Ğ' => 'G',
        'ç' | 'Ç' | 'ć' | 'Ć' | 'č' | 'Č' => 'C',
        'ü' | 'Ü' | 'û' | 'Û' | 'ú' | 'Ú' | 'ù' | 'Ù' => 'U',
        'ö' | 'Ö' | 'ø' | 'Ø' => 'Ö',
        'ä' | 'Ä' | 'æ' | 'Æ' => 'Ä',
        'å' | 'Å' => 'Å',
        'â' | 'Â' | 'á' | 'Á' | 'à' | 'À' | 'ã' | 'Ã' => 'A',
        'é' | 'É' | 'è' | 'È' | 'ê' | 'Ê' | 'ë' | 'Ë' => 'E',
        'ó' | 'Ó' | 'ò' | 'Ò' | 'ô' | 'Ô' | 'õ' | 'Õ' => 'O',
        'ñ' | 'Ñ' => 'N',
        'ý' | 'Ý' | 'ÿ' => 'Y',
        '’' | '‘' | '`' | '´' => '\'',
        '“' | '”' | '«' | '»' => '"',
        '–' | '—' | '~' => '-',
        '{' | '<' => '(',
        '}' | '>' => ')',
        '|' | ';' => ':',
        '·' | '•' => '.',
        '\u{a0}' | '\t' | '\n' => ' ',
        c => c,
    }
}

/// "#RRGGBB"; # olmayabilir, arkasında fazladan yazı olabilir
fn hex(s: &str) -> Option<Color32> {
    let d: Vec<u32> = s
        .trim()
        .trim_start_matches('#')
        .chars()
        .map_while(|c| c.to_digit(16))
        .take(6)
        .collect();
    let c = |i: usize| (d[i] * 16 + d[i + 1]) as u8;
    (d.len() == 6).then(|| Color32::from_rgb(c(0), c(2), c(4)))
}

fn read_list_colors(text: &str, to: &mut Colors) {
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with(';')) {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let Some(c) = hex(v) else { continue };
        match k.trim().to_lowercase().as_str() {
            "normal" => to.normal = c,
            "current" => to.current = c,
            "normalbg" => to.back = c,
            "selectedbg" => to.selected = c,
            _ => {}
        }
    }
}

/// "24, 33,41, // açıklama" → renk
fn rgb_row(line: &str) -> Option<Color32> {
    let line = line.split("//").next()?;
    let mut n = line
        .split(',')
        .map_while(|f| f.trim().parse::<u32>().ok())
        .map(|v| v.min(255) as u8);
    Some(Color32::from_rgb(n.next()?, n.next()?, n.next()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let list: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_slice())).collect();
        zip::tests::pack(&list)
    }

    #[test]
    fn a_skin_is_read_and_its_gaps_are_filled() {
        let red = Sheet::new(275, 116, Color32::RED);
        let small = Sheet::new(248, 10, Color32::GREEN); // tutamağı olmayan kısa çubuk
        let b = pack(&[
            ("Kirmizi/MAIN.BMP", bmp::tests::bmp24(&red)),
            ("Kirmizi/posbar.bmp", bmp::tests::bmp24(&small)),
            (
                "pledit.txt",
                b"[Text]\r\nNormal=#102030\r\nCurrent=AABBCCDD\r\nNormalBG=#zz\r\n".to_vec(),
            ),
            ("viscolor.txt", b"1,2,3, // zemin\n 4 , 5,6\n".to_vec()),
        ]);
        let s = Skin::read("Kırmızı", &b).unwrap();
        assert_eq!(s.sheet(Part::Main).unwrap().at(5, 5), Some(Color32::RED));
        assert_eq!(s.fit(SEEK), Some(SEEK));
        assert_eq!(s.fit(SEEK_KNOB), None);
        assert!(Part::ALL.iter().all(|p| s.sheet(*p).is_some()));
        assert_eq!(s.colors.normal, Color32::from_rgb(16, 32, 48));
        assert_eq!(s.colors.current, Color32::from_rgb(0xaa, 0xbb, 0xcc));
        assert_eq!(s.colors.back, Color32::BLACK);
        assert_eq!(s.colors.vis[1], Color32::from_rgb(4, 5, 6));
        assert_eq!(s.portrait().px.len(), 275 * 116);
        // rakamları kendisininse bizim ek rakamlar karışmaz
        let digits = Sheet::new(99, 13, Color32::WHITE);
        let b = pack(&[
            ("main.bmp", bmp::tests::bmp24(&red)),
            ("numbers.bmp", bmp::tests::bmp24(&digits)),
        ]);
        assert!(Skin::read("x", &b).unwrap().sheet(Part::DigitsEx).is_none());
    }

    #[test]
    fn other_files_are_refused_with_a_reason() {
        assert!(Skin::read("x", b"merhaba").is_err());
        assert!(Skin::read("x", &pack(&[("a.txt", b"x".to_vec())])).is_err());
        let wal = Skin::read("x", &pack(&[("skin.xml", b"<x/>".to_vec())]));
        assert!(wal.is_err_and(|e| e.contains(".wal")));
    }

    #[test]
    fn our_own_skin_covers_every_piece() {
        let s = Skin::own();
        for c in [
            BACK,
            TITLE,
            TITLE_IDLE,
            PREV,
            NEXT,
            EJECT,
            SHUFFLE,
            REPEAT,
            EQ_BTN,
            LIST_BTN,
            SEEK,
            SEEK_KNOB,
            SEEK_KNOB_HELD,
            VOLUME_KNOB,
            VOLUME_KNOB_HELD,
            BALANCE_KNOB,
            BALANCE_KNOB_HELD,
            STEREO,
            MONO,
            STOPPED,
            BLANK,
        ] {
            assert_eq!(s.fit(c), Some(c), "{c:?}");
        }
    }

    #[test]
    fn names_are_written_in_the_bitmap_letters() {
        for c in "Gece Yarısı Şarkısı (Ölçü: %50) — “İğne” & Ünlü".chars() {
            assert!(glyph(c).is_some(), "{c}");
        }
        assert_eq!(glyph('ş'), glyph('S'));
        assert_eq!(glyph('9'), Some(cut(Part::Text, 45, 6, 5, 6)));
        assert!(glyph('夜').is_none() && glyph('Ж').is_none());
    }
}
