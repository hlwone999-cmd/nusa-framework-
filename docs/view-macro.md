# Macro `view!`: grammar dan diagnostik

`view!` menulis pohon UI dengan sintaks mirip HTML/JSX dan menghasilkan kode builder
biasa (`el("div").attr(..).child(..)`). Tidak ada bahasa template baru: setiap nilai
di dalam `{...}` adalah ekspresi Rust biasa.

## Grammar

```text
view      := node*                         // 0 node → Node teks kosong,
                                           // 1 node → Node, ≥2 → Vec<Node>
node      := element | component | text | expr
text      := LITERAL                       // "teks", 42, 1.5, 'c' (selalu di-escape)
expr      := "{" rust-expr "}"             // apa pun yang IntoChildren:
                                           // Node, String, &str, angka, Vec<Node>,
                                           // Option<Node>, komponen(..)
element   := "<" tag attr* "/>"
           | "<" tag attr* ">" node* "</" tag ">"
tag       := ident ("-" ident)*            // huruf kecil: div, my-widget
component := "<" Type prop* "/>"
           | "<" Type prop* ">" node* "</" Type ">"   // Type diawali huruf besar
attr      := name ("=" value)?
name      := ident ("-" ident)*            // id, aria-label, data-x
           | "on:" ident                   // event
           | "class:" ident ("-" ident)*   // kelas bersyarat
prop      := ident ("=" value)?            // field struct komponen
value     := LITERAL | "{" rust-expr "}"
```

Kata kunci Rust boleh dipakai dengan `r#` (`<input r#type="text" />`).

### Atribut

| Tulisan | Hasil |
|---|---|
| `id="a"` / `data-x={42}` / `checked={b}` | `.attr_value(..)`: string, angka, atau `bool` (`false` = atribut tidak ditulis) |
| `disabled` (tanpa nilai) | `.attr("disabled", "")` |
| `class="a b"` | `.class("a b")` |
| `class:aktif={kondisi}` | `.class_if("aktif", kondisi)` |
| `key={id}` | `.key(id)` (daftar ber-key, ADR-003) |
| `on:click={move \|\| ..}` | `.on_click(..)` |
| `on:input={move \|v: String\| ..}` | `.on_input(..)` |
| `on:toggle={move \|b: bool\| ..}` | `.on_toggle(..)` (checkbox, event `change`) |
| `on:submit={move \|\| ..}` | `.on_submit(..)` |
| `on:key={move \|k: String\| ..}` | `.on_key(..)` (event `keydown`) |
| `on:<lain>={move \|e: Event\| ..}` | `.on("<lain>", ..)` |

Atribut berbahaya (`onclick=`, `srcdoc`, URL `javascript:`, `style` dengan
`expression(` dll.) ditolak saat runtime oleh kebijakan keamanan (ADR-016), bukan oleh
macro.

### Komponen

`<Kartu judul="x" jumlah={3}>..</Kartu>` menjadi
`Kartu { judul: "x".into(), jumlah: 3.into(), children: vec![..], ..Default::default() }`
lalu `Component::render`. Struct komponen harus `Default`; prop tanpa nilai bernilai
`true`. Untuk komponen dengan state dan lifecycle pakai `component(..)` sebagai ekspresi
`{penghitung(3)}`.

## Pesan error

Semua kesalahan sintaks dilaporkan saat kompilasi dengan lokasi yang menunjuk token
penyebabnya. Daftar ini dikunci oleh `crates/transcendence/tests/ui/*.stderr` (trybuild) dan
unit test di `crates/transcendence-macros`.

| Kesalahan | Pesan | Ditunjuk |
|---|---|---|
| Tag tidak ditutup | `` `<div>` tidak ditutup; tambahkan `</div>` atau tulis `<div />` `` | nama tag pembuka |
| Penutup salah | `` diharapkan `</li>`, ditemukan `</ul>` `` | nama tag penutup |
| Penutup tanpa pembuka | `` tag penutup `</div>` tanpa tag pembuka `` | `<` |
| `<div` tanpa `>` | `` tag `<div` tidak ditutup dengan `>` atau `/>` `` | nama tag |
| Fragment `<>` | `` fragment `<>` tidak didukung; tulis beberapa elemen berurutan `` | `<` |
| Teks tanpa kutip | `` teks harus dalam tanda kutip ...; tulis "halo" atau {halo} `` | kata itu |
| Nilai atribut salah | `` nilai atribut harus "teks" atau {ekspresi} `` | nilai |
| Atribut ganda | `` atribut `id` ditulis dua kali `` | atribut kedua |
| Awalan tak dikenal | `` awalan atribut `foo:bar` tidak dikenal (pakai on: atau class:) `` | atribut |
| `class:x` tanpa nilai | `` atribut `class:x` membutuhkan nilai `` | atribut |
| Prop dengan `-` | `` prop komponen `aria-label` harus berupa nama field Rust `` | prop |
| Handler berupa string | `` handler `on:click` harus closure dalam {...} ...; JavaScript inline tidak didukung `` | string |
| Handler tidak ada | `` `on:click` membutuhkan handler, mis. on:click={move \|\| ...} `` | atribut |
| `on:` tanpa nama | `` nama setelah `on:` kosong, mis. `on:click` `` | atribut |
| Closure berjumlah argumen salah | error rustc E0593 dengan saran `\|_\|` | atribut |

Format `.stderr` mengikuti versi rustc; bila CI memakai rustc baru yang mengubah format,
perbarui dengan `TRYBUILD=overwrite cargo test -p transcendence --test compile_fail` dan periksa
diff-nya.

## Batasan

* Belum ada fragment `<>`, slot, atau directive (`if`/`for`); pakai ekspresi Rust
  (`{kondisi.then(|| view!{..})}`, `{iter.map(..).collect::<Vec<_>>()}`).
* Komentar HTML `<!-- -->` tidak didukung; pakai komentar Rust `//`.
* Nama atribut dengan karakter selain huruf, angka, `_`, `-`, dan `:` (mis. `@click`)
  tidak bisa ditulis; pakai builder `.attr(..)`.
* Belum ada lint aksesibilitas (handoff §3.8, P2).
