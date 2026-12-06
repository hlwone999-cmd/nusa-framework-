//! Showcase Nusa: view!, router, async/HTTP, storage, memo, dan API perangkat.
//! Jalankan: `cargo run -p showcase` (desktop) atau `transcendence dev web -p showcase`.

use transcendence::prelude::*;
use transcendence::{device, http, js, storage, time};

const CSS: &str = "
* { box-sizing: border-box; }
body { font-family: system-ui, sans-serif; background: #f6f3ee; color: #222; }
.app { max-width: 560px; margin: 0 auto; padding: 16px; }
nav { display: flex; gap: 4px; flex-wrap: wrap; margin-bottom: 16px; }
nav a { padding: 6px 12px; border-radius: 999px; color: #222; text-decoration: none; background: #e7e1d7; font-size: 14px; }
nav a.aktif { background: #222; color: #fff; }
.kartu { background: #fff; border-radius: 14px; padding: 16px; margin-bottom: 12px; box-shadow: 0 1px 6px #0001; }
h2 { margin: 0 0 12px; font-size: 20px; }
button { font-size: 14px; padding: 8px 12px; border: 0; border-radius: 8px; background: #b3412e; color: #fff; cursor: pointer; }
button.sekunder { background: #e7e1d7; color: #222; }
input[type=text] { font-size: 15px; padding: 8px 10px; border: 1px solid #d8d0c4; border-radius: 8px; width: 100%; }
.baris { display: flex; gap: 8px; align-items: center; margin: 8px 0; }
.besar { font-size: 44px; font-variant-numeric: tabular-nums; margin: 4px 0 12px; }
.redup { color: #777; font-size: 13px; }
pre { background: #f2eee8; padding: 10px; border-radius: 8px; white-space: pre-wrap; word-break: break-all; }
";

fn main() {
    let config = Config::new("Nusa Showcase")
        .app_id("dev.nusa.showcase")
        .size(600.0, 720.0)
        .css(CSS);
    transcendence::launch(config, || {
        // State yang tersimpan permanen: dibaca saat aplikasi mulai.
        let klik = Signal::new(
            storage::get("klik")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0i32),
        );
        let url = Signal::new(String::from("https://api.github.com/zen"));
        let respons = Signal::new(String::new());
        let memuat = Signal::new(false);
        let info = Signal::new(String::new());

        move || {
            let halaman = Router::new()
                .route("/", {
                    let klik = klik.clone();
                    move |_| beranda(&klik)
                })
                .route("/user/:id", |p| profil(p.get("id")))
                .route("/data", {
                    let (url, respons, memuat) = (url.clone(), respons.clone(), memuat.clone());
                    move |_| data(&url, &respons, &memuat)
                })
                .route("/perangkat", {
                    let info = info.clone();
                    move |_| perangkat(&info)
                })
                .fallback(|| view! { <div class="kartu"><h2>"404"</h2><p>"Halaman tidak ditemukan."</p></div> });

            view! {
                <div class="app">
                    <nav>
                        {link("/", "Beranda")}
                        {link("/user/42", "Profil")}
                        {link("/data", "Data")}
                        {link("/perangkat", "Perangkat")}
                    </nav>
                    {halaman.view()}
                    <p class="redup">"Platform: " {device::platform()} " · route: " {transcendence::router::current()}</p>
                </div>
            }
        }
    });
}

fn beranda(klik: &Signal<i32>) -> Node {
    let (k1, k2) = (klik.clone(), klik.clone());
    let simpan = |k: &Signal<i32>| {
        if let Err(e) = storage::set("klik", &k.get().to_string()) {
            transcendence::diag::error(format!("gagal menyimpan: {e}"));
        }
    };
    view! {
        <div class="kartu">
            <h2>"Penghitung tersimpan"</h2>
            <div class="besar" id="klik">{klik.get()}</div>
            <div class="baris">
                <button id="tambah" on:click={move || { k1.update(|n| *n += 1); simpan(&k1); }}>"Tambah"</button>
                <button class="sekunder" on:click={move || { k2.set(0); simpan(&k2); }}>"Reset"</button>
                <button class="sekunder" id="ke-profil" on:click={|| navigate("/user/7")}>"Buka profil 7"</button>
            </div>
            <p class="redup">"Nilai disimpan dan tetap ada setelah aplikasi ditutup."</p>
        </div>
    }
}

fn profil(id: &str) -> Node {
    view! {
        <div class="kartu">
            <h2 id="judul-profil">"Profil pengguna #" {id}</h2>
            <p>"Parameter " <code>":id"</code> " diambil dari URL."</p>
            <button class="sekunder" on:click={|| navigate("/")}>"Kembali ke beranda"</button>
        </div>
    }
}

fn data(url: &Signal<String>, respons: &Signal<String>, memuat: &Signal<bool>) -> Node {
    let u = url.clone();
    let (url2, respons2, memuat2) = (url.clone(), respons.clone(), memuat.clone());
    let ambil = move || {
        let (url, respons, memuat) = (url2.clone(), respons2.clone(), memuat2.clone());
        memuat.set(true);
        spawn(async move {
            time::sleep(300).await; // tunjukkan indikator memuat
            let teks = match http::get(&url.get()).await {
                Ok(r) => format!(
                    "HTTP {}\n{}",
                    r.status,
                    r.body.chars().take(400).collect::<String>()
                ),
                Err(e) => format!("Gagal: {e}"),
            };
            respons.set(teks);
            memuat.set(false);
        });
    };
    view! {
        <div class="kartu">
            <h2>"HTTP async"</h2>
            <input type="text" id="url" value={url.get()} on:input={move |v| u.set(v)} />
            <div class="baris">
                <button id="ambil" on:click={ambil} disabled={memuat.get()}>
                    {if memuat.get() { "Memuat..." } else { "Ambil data" }}
                </button>
            </div>
            {(!respons.get().is_empty()).then(|| view! { <pre id="respons">{respons.get()}</pre> })}
        </div>
    }
}

fn perangkat(info: &Signal<String>) -> Node {
    let (i1, i2) = (info.clone(), info.clone());
    let ukuran = move || {
        let i = i1.clone();
        spawn(async move {
            let r = js::eval("return [window.innerWidth, window.innerHeight, navigator.language]")
                .await;
            i.set(match r {
                Ok(v) => format!("Layar & bahasa (via jembatan JS): {v}"),
                Err(e) => format!("Error: {e}"),
            });
        });
    };
    let salin = move || {
        let i = i2.clone();
        spawn(async move {
            let r = device::clipboard_write("Disalin dari Nusa").await;
            i.set(match r {
                Ok(()) => "Teks disalin ke clipboard.".into(),
                Err(e) => format!("Clipboard gagal: {e}"),
            });
        });
    };
    view! {
        <div class="kartu">
            <h2>"API perangkat"</h2>
            <div class="baris">
                <button id="ukuran" on:click={ukuran}>"Info layar"</button>
                <button id="salin" class="sekunder" on:click={salin}>"Salin teks"</button>
            </div>
            <p id="info">{info.get()}</p>
        </div>
    }
}
