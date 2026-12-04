//! Virtual node dan API builder untuk menyusun UI.

use std::fmt;
use std::rc::Rc;

/// Data event yang dikirim dari platform (browser / webview) ke Rust.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Event {
    /// Nama event, mis. `"click"`, `"input"`, `"keydown"`.
    pub name: String,
    /// Isi `value` elemen (untuk `<input>`, `<textarea>`, `<select>`).
    pub value: String,
    /// Status `checked` (untuk checkbox / radio).
    pub checked: bool,
    /// Tombol yang ditekan (untuk event keyboard).
    pub key: String,
}

pub type Handler = Rc<dyn Fn(Event)>;

/// Satu simpul pohon UI.
#[derive(Clone)]
pub enum Node {
    Element(Element),
    Text(String),
}

/// Elemen dengan tag, atribut, listener event, dan anak.
#[derive(Clone)]
pub struct Element {
    pub tag: String,
    pub key: Option<String>,
    pub attrs: Vec<(String, String)>,
    pub listeners: Vec<(String, Handler)>,
    pub children: Vec<Node>,
}

impl fmt::Debug for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Node::Text(t) => write!(f, "{t:?}"),
            Node::Element(e) => {
                let events: Vec<_> = e.listeners.iter().map(|(n, _)| n).collect();
                f.debug_struct(&e.tag)
                    .field("attrs", &e.attrs)
                    .field("on", &events)
                    .field("children", &e.children)
                    .finish()
            }
        }
    }
}

/// Buat elemen dengan tag apa pun.
pub fn el(tag: impl Into<String>) -> Element {
    Element {
        tag: tag.into(),
        key: None,
        attrs: Vec::new(),
        listeners: Vec::new(),
        children: Vec::new(),
    }
}

/// Buat simpul teks.
pub fn text(s: impl Into<String>) -> Node {
    Node::Text(s.into())
}

impl Element {
    /// Set atribut (menimpa jika sudah ada).
    pub fn attr(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let name = name.into();
        let value = value.into();
        match self.attrs.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.attrs.push((name, value)),
        }
        self
    }

    /// Set atribut boolean (mis. `disabled`, `checked`) hanya jika `on` true.
    pub fn flag(self, name: impl Into<String>, on: bool) -> Self {
        if on {
            self.attr(name, "")
        } else {
            self
        }
    }

    pub fn id(self, v: impl Into<String>) -> Self {
        self.attr("id", v)
    }

    /// Tambah kelas CSS (bisa dipanggil berkali-kali).
    pub fn class(mut self, v: impl AsRef<str>) -> Self {
        let v = v.as_ref();
        if v.is_empty() {
            return self;
        }
        match self.attrs.iter_mut().find(|(n, _)| n == "class") {
            Some(slot) => {
                slot.1.push(' ');
                slot.1.push_str(v);
            }
            None => self.attrs.push(("class".into(), v.into())),
        }
        self
    }

    /// Tambah kelas hanya jika kondisi terpenuhi.
    pub fn class_if(self, v: impl AsRef<str>, cond: bool) -> Self {
        if cond {
            self.class(v)
        } else {
            self
        }
    }

    pub fn style(self, v: impl Into<String>) -> Self {
        self.attr("style", v)
    }

    /// Kunci identitas untuk daftar dinamis, agar elemen dipindah,
    /// bukan dibuat ulang, saat urutan berubah.
    pub fn key(mut self, k: impl ToString) -> Self {
        self.key = Some(k.to_string());
        self
    }

    /// Tambah anak: elemen, teks, angka, `Option`, atau `Vec`.
    pub fn child(mut self, c: impl IntoChildren) -> Self {
        c.push_into(&mut self.children);
        self
    }

    /// Tambah banyak anak dari iterator.
    pub fn children<I>(mut self, items: I) -> Self
    where
        I: IntoIterator,
        I::Item: IntoChildren,
    {
        for c in items {
            c.push_into(&mut self.children);
        }
        self
    }

    /// Pasang handler event umum.
    pub fn on(mut self, event: impl Into<String>, f: impl Fn(Event) + 'static) -> Self {
        self.listeners.push((event.into(), Rc::new(f)));
        self
    }

    pub fn on_click(self, f: impl Fn() + 'static) -> Self {
        self.on("click", move |_| f())
    }

    /// Dipanggil setiap isi input berubah, dengan nilai terbaru.
    pub fn on_input(self, f: impl Fn(String) + 'static) -> Self {
        self.on("input", move |e| f(e.value))
    }

    /// Untuk checkbox: dipanggil dengan status `checked` terbaru.
    pub fn on_toggle(self, f: impl Fn(bool) + 'static) -> Self {
        self.on("change", move |e| f(e.checked))
    }

    /// Submit form (default browser otomatis dicegah).
    pub fn on_submit(self, f: impl Fn() + 'static) -> Self {
        self.on("submit", move |_| f())
    }

    /// Dipanggil dengan nama tombol, mis. `"Enter"`.
    pub fn on_key(self, f: impl Fn(String) + 'static) -> Self {
        self.on("keydown", move |e| f(e.key))
    }
}

impl From<Element> for Node {
    fn from(e: Element) -> Self {
        Node::Element(e)
    }
}

impl From<&str> for Node {
    fn from(s: &str) -> Self {
        Node::Text(s.into())
    }
}

impl From<String> for Node {
    fn from(s: String) -> Self {
        Node::Text(s)
    }
}

/// Apa saja yang bisa dijadikan anak elemen.
pub trait IntoChildren {
    fn push_into(self, out: &mut Vec<Node>);
}

impl IntoChildren for Node {
    fn push_into(self, out: &mut Vec<Node>) {
        out.push(self)
    }
}
impl IntoChildren for Element {
    fn push_into(self, out: &mut Vec<Node>) {
        out.push(Node::Element(self))
    }
}
impl IntoChildren for &str {
    fn push_into(self, out: &mut Vec<Node>) {
        out.push(Node::Text(self.into()))
    }
}
impl IntoChildren for String {
    fn push_into(self, out: &mut Vec<Node>) {
        out.push(Node::Text(self))
    }
}
impl IntoChildren for &String {
    fn push_into(self, out: &mut Vec<Node>) {
        out.push(Node::Text(self.clone()))
    }
}
impl<T: IntoChildren> IntoChildren for Option<T> {
    fn push_into(self, out: &mut Vec<Node>) {
        if let Some(c) = self {
            c.push_into(out)
        }
    }
}
impl<T: IntoChildren> IntoChildren for Vec<T> {
    fn push_into(self, out: &mut Vec<Node>) {
        for c in self {
            c.push_into(out)
        }
    }
}

macro_rules! num_children {
    ($($t:ty),*) => {$(
        impl IntoChildren for $t {
            fn push_into(self, out: &mut Vec<Node>) { out.push(Node::Text(self.to_string())) }
        }
    )*};
}
num_children!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64, bool, char);

/// Fungsi pintas untuk tag HTML umum: `div()`, `button()`, dst.
pub mod tags {
    use super::{el, Element};

    macro_rules! tags {
        ($($name:ident => $tag:literal),* $(,)?) => {$(
            #[doc = concat!("Elemen `<", $tag, ">`.")]
            pub fn $name() -> Element { el($tag) }
        )*};
    }

    tags! {
        div => "div", span => "span", p => "p", a => "a", img => "img",
        h1 => "h1", h2 => "h2", h3 => "h3", h4 => "h4",
        button => "button", input => "input", textarea => "textarea", label => "label",
        form => "form", select => "select", option => "option",
        ul => "ul", ol => "ol", li => "li",
        section => "section", article => "article", header => "header",
        footer => "footer", nav => "nav", main_ => "main", aside => "aside",
        strong => "strong", em => "em", small => "small", code => "code", pre => "pre",
        br => "br", hr => "hr",
        table => "table", thead => "thead", tbody => "tbody", tr => "tr", th => "th", td => "td",
    }
}
