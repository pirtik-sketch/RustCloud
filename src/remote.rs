//! Rust, remote.rs, komut satırından kumanda — `RustCloud --next`, `RustCloud --volume 40`, `RustCloud şarkı.mp3`.
//! Çalışan uygulama yalnızca bu bilgisayardan gelen ve ayar klasöründeki anahtarı bilen bağlantıyı dinler.
//! Uygulama ikinci kez açılınca da iş buradan ilkine verilir.

use crate::util::version_newer;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const VERSION: &str = env!("APP_VERSION");
/// Bu bilgisayardaki açık kapı hemen açılır; eski kayıtsa açılış bunun kadar bekler
const KNOCK: Duration = Duration::from_millis(250);
const PATIENCE: Duration = Duration::from_millis(1500);
/// Bir istek ya da yanıt en çok bu kadar bayt
const MAX: u64 = 256 * 1024;
/// Yanıtın başı: kapıyı başka bir program almış olabilir
const HELLO: &str = "rustcloud ";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Cmd {
    Play,
    Pause,
    Toggle,
    Next,
    Prev,
    /// 0..1
    Volume(f32),
    VolumeStep(f32),
    Like,
    Add,
    /// sıradaki ses çıkışına geç
    Output,
    /// küçük arama kutusu
    Find,
    /// bu çalan ne
    Hear,
    Show,
    Status,
    Quit,
    /// dosyalar, klasörler ya da bir bağlantı
    Open(Vec<String>),
}

impl Cmd {
    /// Uygulama kapalıysa açılıp yapılır
    fn opens(&self) -> bool {
        matches!(self, Cmd::Open(_) | Cmd::Show | Cmd::Play | Cmd::Find)
    }
}

fn help() -> &'static str {
    t!(
        "RustCloud'u komut satırından yönet:
  --play  --pause  --toggle     çal, duraklat, değiştir
  --next  --prev                sonraki, önceki parça
  --volume 40 | +5 | -5         ses düzeyi (0-100)
  --like  --add                 çalanı beğen, listene ekle
  --output                      sıradaki ses çıkışına geç
  --search                      küçük arama kutusunu aç
  --hear                        başka yerde çalan şarkıyı tanı
  --status                      ne çalıyor
  --show  --quit                pencereyi getir, kapat
  <dosya, klasör, bağlantı>     aç ve çal
  --tray                        tepside başlat
  --new                         RustCloud açıkken bir tane daha aç
  --version  --help",
        "Control RustCloud from the command line:
  --play  --pause  --toggle     play, pause, toggle
  --next  --prev                next, previous track
  --volume 40 | +5 | -5         volume (0-100)
  --like  --add                 like the playing track, add it to your playlist
  --output                      switch to the next audio output
  --search                      open the small search box
  --hear                        name the song playing elsewhere
  --status                      what's playing
  --show  --quit                show the window, quit
  <file, folder, link>          open and play
  --tray                        start in the tray
  --new                         open another RustCloud while one is running
  --version  --help"
    )
}

/// Komut satırını anla; anlaşılmazsa None
pub fn parse(args: &[String]) -> Option<Vec<Cmd>> {
    let mut out = Vec::new();
    let mut files = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        out.push(match a.as_str() {
            "--play" => Cmd::Play,
            "--pause" => Cmd::Pause,
            "--toggle" => Cmd::Toggle,
            "--next" => Cmd::Next,
            "--prev" | "--previous" => Cmd::Prev,
            "--like" => Cmd::Like,
            "--add" => Cmd::Add,
            "--output" => Cmd::Output,
            "--search" => Cmd::Find,
            "--hear" => Cmd::Hear,
            "--show" => Cmd::Show,
            "--status" => Cmd::Status,
            "--quit" => Cmd::Quit,
            "--volume" => {
                let v = it.next()?.trim_end_matches('%');
                let n: f32 = v.parse().ok().filter(|n: &f32| n.is_finite())?;
                if v.starts_with(['+', '-']) {
                    Cmd::VolumeStep(n / 100.0)
                } else {
                    Cmd::Volume((n / 100.0).clamp(0.0, 1.0))
                }
            }
            "--tray" | "--new" => continue,
            a if a.starts_with("--") => return None,
            a if a.starts_with("http://") || a.starts_with("https://") => Cmd::Open(vec![a.to_owned()]),
            a => {
                // çalışan uygulamanın klasörü başkadır: tam yol gönderilir
                let p = std::path::absolute(a).unwrap_or_else(|_| PathBuf::from(a));
                files.push(p.to_string_lossy().into_owned());
                continue;
            }
        });
    }
    if !files.is_empty() {
        out.push(Cmd::Open(files));
    }
    Some(out)
}

/// Açılışta: iş çalışan RustCloud'a verildiyse ya da pencere gerekmiyorsa çıkış kodu, yoksa None
pub fn at_start(args: &[String]) -> Option<i32> {
    let has = |f: &str| args.iter().any(|a| a == f);
    if has("--help") || has("-h") {
        say(help());
        return Some(0);
    }
    if has("--version") {
        say(&format!("RustCloud {VERSION}"));
        return Some(0);
    }
    let Some(cmds) = parse(args) else {
        say(help());
        return Some(2);
    };
    if has("--new") {
        return None;
    }
    let opens = cmds.is_empty() || cmds.iter().any(Cmd::opens);
    if let Some(door) = door() {
        if opens && version_newer(VERSION, &door.version) {
            // elle indirilen yeni sürüm, açık kalan eskisinin yerini alır
            if ask(&door, &[Cmd::Quit]).is_some() {
                wait_until_closed(&door);
            }
            return None;
        }
        let what = match (cmds.is_empty(), has("--tray")) {
            (true, true) => vec![Cmd::Status], // bilgisayarla başlatma: zaten açık mı
            (true, false) => vec![Cmd::Show],
            _ => cmds.clone(),
        };
        if let Some(answer) = ask(&door, &what) {
            if !cmds.is_empty() && !answer.is_empty() {
                say(&answer);
            }
            return Some(0);
        }
    }
    if opens {
        return None;
    }
    say(t!("RustCloud açık değil", "RustCloud isn't running"));
    Some(1)
}

/// Çalışan uygulamanın kapısı, ayar klasöründe durur
#[derive(Serialize, Deserialize)]
struct Door {
    port: u16,
    key: String,
    version: String,
}

#[derive(Serialize, Deserialize)]
struct Ask {
    key: String,
    cmds: Vec<Cmd>,
}

fn door_file() -> Option<PathBuf> {
    crate::session::config_dir().map(|d| d.join("remote.json"))
}

fn door() -> Option<Door> {
    serde_json::from_str(&std::fs::read_to_string(door_file()?).ok()?).ok()
}

fn knock(door: &Door) -> Option<TcpStream> {
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, door.port)), KNOCK).ok()
}

/// İsteği çalışan uygulamaya ilet → yanıtı; orada kimse yoksa None
fn ask(door: &Door, cmds: &[Cmd]) -> Option<String> {
    let mut s = knock(door)?;
    // pencereyi öne getirme izni, onu başlatan bizde
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
        AllowSetForegroundWindow(ASFW_ANY);
    }
    s.set_read_timeout(Some(PATIENCE)).ok()?;
    s.set_write_timeout(Some(PATIENCE)).ok()?;
    let ask = serde_json::to_string(&Ask {
        key: door.key.clone(),
        cmds: cmds.to_vec(),
    });
    s.write_all(format!("{}\n", ask.ok()?).as_bytes()).ok()?;
    let mut answer = String::new();
    s.take(MAX).read_to_string(&mut answer).ok()?;
    answer.strip_prefix(HELLO).map(str::to_owned)
}

fn wait_until_closed(door: &Door) {
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(4) && knock(door).is_some() {
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn serve(mut s: TcpStream, key: &str, run: &impl Fn(Cmd) -> String) -> Option<()> {
    s.set_read_timeout(Some(PATIENCE)).ok()?;
    s.set_write_timeout(Some(PATIENCE)).ok()?;
    let mut line = String::new();
    BufReader::new(s.try_clone().ok()?.take(MAX))
        .read_line(&mut line)
        .ok()?;
    let ask: Ask = serde_json::from_str(&line).ok()?;
    if ask.key != key {
        return None;
    }
    let said: Vec<String> = ask.cmds.into_iter().map(run).filter(|l| !l.is_empty()).collect();
    s.write_all(format!("{HELLO}{}", said.join("\n")).as_bytes()).ok()
}

/// Bu sürecin anahtarı
fn my_key() -> &'static str {
    use std::hash::{BuildHasher, Hasher, RandomState};
    static KEY: OnceLock<String> = OnceLock::new();
    KEY.get_or_init(|| {
        // tohumunu işletim sisteminden alan iki ayrı özet
        let part = || RandomState::new().build_hasher().finish();
        format!("{:016x}{:016x}", part(), part())
    })
}

/// Kapıyı aç. `run` ayrı iş parçacığından çağrılır (pencere gizliyken de) ve yazılacak yanıtı döndürür
pub fn listen(run: impl Fn(Cmd) -> String + Send + 'static) {
    let open = || {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        let door = Door {
            port: l.local_addr().ok()?.port(),
            key: my_key().to_owned(),
            version: VERSION.to_owned(),
        };
        let file = door_file()?;
        std::fs::create_dir_all(file.parent()?).ok()?;
        std::fs::write(&file, serde_json::to_string(&door).ok()?).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
        }
        Some(l)
    };
    let Some(l) = open() else { return };
    let _ = std::thread::Builder::new().name("remote".into()).spawn(move || {
        for s in l.incoming().flatten() {
            serve(s, my_key(), &run);
        }
    });
}

/// Çıkarken: kapı bizimse kaydını sil ki sonraki açılış boşuna aramasın
pub fn close() {
    if door().is_some_and(|d| d.key == my_key()) {
        let _ = door_file().map(std::fs::remove_file);
    }
}

/// Konsola yaz. Windows'ta pencere uygulamasının kendi konsolu yoktur: çağıranınkine bağlanılır
fn say(text: &str) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{
            AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
        };
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() && AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
            let _ = writeln!(std::io::stdout()); // komut istemi çoktan yazıldı
        }
    }
    let _ = writeln!(std::io::stdout(), "{text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Option<Vec<Cmd>> {
        parse(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn command_line_is_understood() {
        assert_eq!(p(&[]), Some(vec![]));
        assert_eq!(p(&["--tray"]), Some(vec![]));
        assert_eq!(
            p(&["--volume", "40", "--play"]),
            Some(vec![Cmd::Volume(0.4), Cmd::Play])
        );
        assert_eq!(p(&["--volume", "-5"]), Some(vec![Cmd::VolumeStep(-0.05)]));
        assert_eq!(p(&["--volume", "250%"]), Some(vec![Cmd::Volume(1.0)]));
        for bad in [
            &["--volume"][..],
            &["--volume", "çok"],
            &["--volume", "nan"],
            &["--uç"],
        ] {
            assert_eq!(p(bad), None, "{bad:?}");
        }
        let link = "https://soundcloud.com/a/b";
        assert_eq!(p(&[link]), Some(vec![Cmd::Open(vec![link.into()])]));
        // dosyalar tek listede ve tam yoluyla
        let Some(v) = p(&["şarkı.mp3", "--new", "iki.flac"]) else {
            panic!()
        };
        let [Cmd::Open(f)] = v.as_slice() else {
            panic!("{v:?}")
        };
        assert!(f.len() == 2 && f.iter().all(|f| std::path::Path::new(f).is_absolute()));
        assert!(f[0].ends_with("şarkı.mp3"));
    }

    #[test]
    fn only_the_right_key_gets_an_answer() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                serve(s, "k1", &|c| format!("{c:?}"));
            }
        });
        let door = |key: &str| Door {
            port,
            key: key.into(),
            version: VERSION.into(),
        };
        let cmds = [
            Cmd::Next,
            Cmd::Volume(0.4),
            Cmd::Open(vec!["/a b/ş.mp3".into(), "/c".into()]),
        ];
        let want = cmds
            .iter()
            .map(|c| format!("{c:?}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(ask(&door("k1"), &cmds), Some(want));
        assert_eq!(ask(&door("başka"), &cmds), None);
        // tarayıcıdan gelen istek
        let mut s = knock(&door("k1")).unwrap();
        s.write_all(b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut a = String::new();
        let _ = s.read_to_string(&mut a);
        assert_eq!(a, "");
    }
}
