//! Macro `view!` bergaya JSX untuk Transcendence Framework. Lihat dokumentasi di crate `transcendence`.

use proc_macro2::{Delimiter, Group, Ident, Literal, Span, TokenStream, TokenTree};
use quote::{quote, quote_spanned};

/// Tulis UI dengan sintaks mirip HTML/JSX.
///
/// ```ignore
/// view! {
///     <div class="kartu" class:aktif={aktif}>
///         <h1>"Nilai: " {count.get()}</h1>
///         <input type="text" value={teks} on:input={move |v| t.set(v)} />
///         <button on:click={move || c.update(|n| *n += 1)} disabled={!boleh}>"+1"</button>
///         {daftar.iter().map(|x| view! { <li key={x.id}>{&x.nama}</li> }).collect::<Vec<_>>()}
///         <Kartu judul="Halo">"isi"</Kartu>
///     </div>
/// }
/// ```
///
/// Grammar lengkap dan daftar pesan error: `docs/view-macro.md`.
#[proc_macro]
pub fn view(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    expand(TokenStream::from(input)).into()
}

/// Ekspansi `view!` di atas `proc_macro2` (bisa diuji tanpa kompiler).
fn expand(input: TokenStream) -> TokenStream {
    let mut p = Parser {
        tokens: input.into_iter().collect(),
        pos: 0,
    };
    match p.nodes(None) {
        Ok(nodes) => match nodes.len() {
            0 => quote!(::transcendence::Node::Text(::std::string::String::new())),
            1 => nodes.into_iter().next().unwrap().root(),
            _ => {
                let items = nodes.into_iter().map(|n| n.root());
                quote!({
                    #[allow(clippy::useless_vec)]
                    let __nodes: ::std::vec::Vec<::transcendence::Node> = ::std::vec![#(#items),*];
                    __nodes
                })
            }
        },
        Err((span, msg)) => quote_spanned!(span=> ::core::compile_error!(#msg)),
    }
}

type Result<T> = std::result::Result<T, (Span, String)>;

enum ViewNode {
    /// Kode builder elemen / komponen, sudah dalam bentuk ekspresi.
    Element(TokenStream),
    Component(TokenStream),
    Text(Literal),
    Expr(Group),
}

impl ViewNode {
    /// Sebagai nilai akhir macro.
    fn root(self) -> TokenStream {
        match self {
            ViewNode::Element(t) => quote!(::transcendence::Node::from(#t)),
            ViewNode::Component(t) => t,
            ViewNode::Text(l) => quote!(::transcendence::Node::from(#l)),
            ViewNode::Expr(g) => {
                let inner = g.stream();
                quote!({ #inner })
            }
        }
    }
    /// Sebagai argumen `.child(...)`.
    fn child(self) -> TokenStream {
        match self {
            ViewNode::Element(t) | ViewNode::Component(t) => t,
            ViewNode::Text(l) => quote!(#l),
            ViewNode::Expr(g) => {
                let inner = g.stream();
                quote!({ #inner })
            }
        }
    }
}

struct Parser {
    tokens: Vec<TokenTree>,
    pos: usize,
}

fn is_punct(t: Option<&TokenTree>, c: char) -> bool {
    matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

impl Parser {
    fn peek(&self) -> Option<&TokenTree> {
        self.tokens.get(self.pos)
    }
    fn peek_at(&self, n: usize) -> Option<&TokenTree> {
        self.tokens.get(self.pos + n)
    }
    fn next(&mut self) -> Option<TokenTree> {
        let t = self.tokens.get(self.pos).cloned();
        self.pos += 1;
        t
    }
    fn span(&self) -> Span {
        self.peek()
            .map(|t| t.span())
            .or_else(|| self.tokens.last().map(|t| t.span()))
            .unwrap_or_else(Span::call_site)
    }
    fn expect_punct(&mut self, c: char) -> Result<()> {
        if is_punct(self.peek(), c) {
            self.pos += 1;
            Ok(())
        } else {
            Err((self.span(), format!("view!: diharapkan `{c}`")))
        }
    }

    /// Nama tag/atribut: `div`, `my-widget`, `on:click`, `aria-label`.
    fn name(&mut self, allow_colon: bool) -> Result<(String, Span)> {
        let span = self.span();
        let mut name = match self.next() {
            Some(TokenTree::Ident(i)) => i.to_string(),
            _ => return Err((span, "view!: diharapkan nama".into())),
        };
        loop {
            let sep = match self.peek() {
                Some(TokenTree::Punct(p)) if p.as_char() == '-' => '-',
                Some(TokenTree::Punct(p)) if allow_colon && p.as_char() == ':' => ':',
                _ => break,
            };
            if !matches!(self.peek_at(1), Some(TokenTree::Ident(_))) {
                break;
            }
            self.pos += 1;
            name.push(sep);
            if let Some(TokenTree::Ident(i)) = self.next() {
                name.push_str(&i.to_string());
            }
        }
        Ok((name.trim_start_matches("r#").to_string(), span))
    }

    /// Nama atribut; `on:`/`class:` tanpa nama sesudahnya dilaporkan jelas.
    fn attr_name(&mut self, allow_colon: bool) -> Result<(String, Span)> {
        let (name, span) = self.name(allow_colon)?;
        if allow_colon && (name == "on" || name == "class") && is_punct(self.peek(), ':') {
            return Err((
                span,
                format!("view!: nama setelah `{name}:` kosong, mis. `{name}:click`"),
            ));
        }
        Ok((name, span))
    }

    /// Daftar node sampai `</tag>` (atau akhir input jika `close` = None).
    /// `close` membawa span tag pembuka agar error "tidak ditutup" menunjuk
    /// ke sana, bukan ke akhir makro.
    fn nodes(&mut self, close: Option<(&str, Span)>) -> Result<Vec<ViewNode>> {
        let mut out = Vec::new();
        loop {
            match self.peek() {
                None => {
                    return match close {
                        None => Ok(out),
                        Some((tag, open)) => Err((
                            open,
                            format!("view!: `<{tag}>` tidak ditutup; tambahkan `</{tag}>` atau tulis `<{tag} />`"),
                        )),
                    }
                }
                Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                    if is_punct(self.peek_at(1), '/') {
                        let Some((tag, _)) = close else {
                            let span = self.span();
                            self.pos += 2;
                            let name = self.name(false).map(|n| n.0).unwrap_or_default();
                            return Err((
                                span,
                                format!("view!: tag penutup `</{name}>` tanpa tag pembuka"),
                            ));
                        };
                        self.pos += 2;
                        let (name, span) = self.name(false)?;
                        if name != tag {
                            return Err((
                                span,
                                format!("view!: diharapkan `</{tag}>`, ditemukan `</{name}>`"),
                            ));
                        }
                        self.expect_punct('>')?;
                        return Ok(out);
                    }
                    out.push(self.element()?);
                }
                Some(TokenTree::Literal(_)) => {
                    let Some(TokenTree::Literal(l)) = self.next() else {
                        unreachable!()
                    };
                    out.push(ViewNode::Text(l));
                }
                Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => {
                    let Some(TokenTree::Group(g)) = self.next() else {
                        unreachable!()
                    };
                    out.push(ViewNode::Expr(g));
                }
                Some(t) => {
                    let hint = match t {
                        TokenTree::Ident(i) => format!("; tulis \"{i}\" atau {{{i}}}"),
                        _ => String::new(),
                    };
                    return Err((
                        t.span(),
                        format!(
                            "view!: teks harus dalam tanda kutip (\"...\") dan ekspresi dalam {{...}}{hint}"
                        ),
                    ));
                }
            }
        }
    }

    fn attr_value(&mut self) -> Result<Option<Value>> {
        if !is_punct(self.peek(), '=') {
            return Ok(None);
        }
        self.pos += 1;
        let span = self.span();
        match self.next() {
            Some(TokenTree::Literal(l)) => Ok(Some(Value::Lit(l))),
            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => {
                Ok(Some(Value::Expr(g)))
            }
            _ => Err((
                span,
                "view!: nilai atribut harus \"teks\" atau {ekspresi}".into(),
            )),
        }
    }

    fn element(&mut self) -> Result<ViewNode> {
        let open = self.span();
        self.expect_punct('<')?;
        if is_punct(self.peek(), '>') {
            return Err((
                open,
                "view!: fragment `<>` tidak didukung; tulis beberapa elemen berurutan \
                 (hasilnya Vec<Node>)"
                    .into(),
            ));
        }
        let (tag, tag_span) = self.name(false)?;
        let is_component = tag.starts_with(|c: char| c.is_ascii_uppercase());

        let mut calls = Vec::new(); // untuk elemen
        let mut fields = Vec::new(); // untuk komponen
        let mut seen: Vec<String> = Vec::new();
        loop {
            match self.peek() {
                Some(TokenTree::Punct(p)) if p.as_char() == '/' || p.as_char() == '>' => break,
                None => {
                    return Err((
                        tag_span,
                        format!("view!: tag `<{tag}` tidak ditutup dengan `>` atau `/>`"),
                    ))
                }
                _ => {}
            }
            let (name, span) = self.attr_name(!is_component)?;
            if seen.contains(&name) {
                return Err((span, format!("view!: atribut `{name}` ditulis dua kali")));
            }
            seen.push(name.clone());
            let value = self.attr_value()?;
            if is_component {
                if name.contains('-') {
                    return Err((
                        span,
                        format!("view!: prop komponen `{name}` harus berupa nama field Rust"),
                    ));
                }
                let field = Ident::new(&name, span);
                let v = value.map_or_else(|| quote!(true), Value::tokens);
                fields.push(quote_spanned!(span=> #field: ::core::convert::Into::into(#v)));
                continue;
            }
            calls.push(element_attr(&name, span, value)?);
        }

        let self_closing = is_punct(self.peek(), '/');
        if self_closing {
            self.pos += 1;
        }
        self.expect_punct('>')?;
        let children = if self_closing {
            Vec::new()
        } else {
            self.nodes(Some((&tag, tag_span)))?
        };

        if is_component {
            let ty = Ident::new(&tag, tag_span);
            if !children.is_empty() {
                let kids = children.into_iter().map(|c| {
                    let c = c.child();
                    quote!(::transcendence::IntoChildren::push_into(#c, &mut __kids);)
                });
                fields.push(quote!(children: {
                    let mut __kids = ::std::vec::Vec::new();
                    #(#kids)*
                    __kids
                }));
            }
            return Ok(ViewNode::Component(quote_spanned!(tag_span=> {
                #[allow(clippy::needless_update)]
                let __props = #ty { #(#fields,)* ..::core::default::Default::default() };
                ::transcendence::Component::render(__props)
            })));
        }

        let kids = children.into_iter().map(|c| {
            let c = c.child();
            quote!(.child(#c))
        });
        Ok(ViewNode::Element(quote_spanned!(tag_span=>
            ::transcendence::el(#tag) #(#calls)* #(#kids)*
        )))
    }
}

/// Nilai atribut: `"teks"` atau `{ekspresi}`.
enum Value {
    Lit(Literal),
    Expr(Group),
}

impl Value {
    fn tokens(self) -> TokenStream {
        match self {
            Value::Lit(l) => quote!(#l),
            Value::Expr(g) => {
                let inner = g.stream();
                quote!({ #inner })
            }
        }
    }
}

fn element_attr(name: &str, span: Span, value: Option<Value>) -> Result<TokenStream> {
    let need = |v: Option<Value>| {
        v.map(Value::tokens)
            .ok_or_else(|| (span, format!("view!: atribut `{name}` membutuhkan nilai")))
    };
    if let Some(event) = name.strip_prefix("on:") {
        let f = match value {
            Some(Value::Expr(_)) => need(value)?,
            Some(Value::Lit(l)) => {
                return Err((
                    l.span(),
                    format!(
                        "view!: handler `{name}` harus closure dalam {{...}}, mis. \
                         {name}={{move || ...}}; JavaScript inline tidak didukung"
                    ),
                ))
            }
            None => {
                return Err((
                    span,
                    format!("view!: `{name}` membutuhkan handler, mis. {name}={{move || ...}}"),
                ))
            }
        };
        let method = match event {
            "click" => "on_click",
            "input" => "on_input",
            "toggle" => "on_toggle",
            "submit" => "on_submit",
            "key" => "on_key",
            _ => return Ok(quote_spanned!(span=> .on(#event, #f))),
        };
        let m = Ident::new(method, span);
        return Ok(quote_spanned!(span=> .#m(#f)));
    }
    if let Some(class) = name.strip_prefix("class:") {
        let cond = need(value)?;
        return Ok(quote_spanned!(span=> .class_if(#class, #cond)));
    }
    if name.contains(':') {
        return Err((
            span,
            format!("view!: awalan atribut `{name}` tidak dikenal (pakai on: atau class:)"),
        ));
    }
    Ok(match (name, value) {
        ("key", v) => {
            let v = need(v)?;
            quote_spanned!(span=> .key(#v))
        }
        ("class", Some(v)) => {
            let v = v.tokens();
            quote_spanned!(span=> .class(#v))
        }
        (_, Some(v)) => {
            let v = v.tokens();
            quote_spanned!(span=> .attr_value(#name, #v))
        }
        (_, None) => quote_spanned!(span=> .attr(#name, "")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pesan `compile_error!` dan lokasinya (baris, kolom 1-based), atau
    /// `None` bila ekspansi berhasil.
    fn error(src: &str) -> Option<(String, usize, usize)> {
        let out = expand(src.parse().expect("token valid"));
        let toks: Vec<TokenTree> = out.into_iter().collect();
        // Lokasi = span token `compile_error` (quote_spanned); literal pesan
        // sendiri ber-span call_site.
        let start = toks.iter().find_map(|t| match t {
            TokenTree::Ident(i) if i == "compile_error" => Some(i.span().start()),
            _ => None,
        })?;
        let Some(TokenTree::Group(g)) = toks.last() else {
            panic!("bentuk compile_error tak terduga")
        };
        let lit = g.stream().into_iter().next().unwrap();
        let msg: String = syn_str(&lit.to_string());
        Some((msg, start.line, start.column + 1))
    }

    /// Literal string Rust → isinya (cukup untuk pesan kita: hanya `\"`).
    fn syn_str(lit: &str) -> String {
        lit.trim_matches('"').replace("\\\"", "\"")
    }

    fn assert_err(src: &str, want: &str, line: usize, col: usize) {
        let (msg, l, c) = error(src).unwrap_or_else(|| panic!("diharapkan error: {src}"));
        assert!(msg.contains(want), "pesan {msg:?} tidak memuat {want:?}");
        assert_eq!((l, c), (line, col), "lokasi error untuk {msg:?}");
    }

    #[test]
    fn valid_input_expands_without_errors() {
        for ok in [
            r#"<div id="a" class:x={b} on:click={move || f()}>"t" {x}</div>"#,
            r#"<input disabled />"#,
            r#"<p>"a"</p> <p>"b"</p>"#,
            r#"<Kartu judul="x" jumlah={3}>"isi"</Kartu>"#,
            "",
        ] {
            assert_eq!(error(ok), None, "{ok}");
        }
    }

    #[test]
    fn unclosed_tag_points_at_the_opening_tag() {
        assert_err("<div>\n  <p>\"x\"</p>\n", "`<div>` tidak ditutup", 1, 2);
        assert_err(
            "<ul>\n  <li>\"x\"\n</ul>",
            "diharapkan `</li>`, ditemukan `</ul>`",
            3,
            3,
        );
        assert_err("<div id=\"a\"", "tag `<div` tidak ditutup", 1, 2);
    }

    #[test]
    fn malformed_tags_are_reported() {
        assert_err("</div>", "tag penutup `</div>` tanpa tag pembuka", 1, 1);
        assert_err("<>\"x\"</>", "fragment `<>` tidak didukung", 1, 1);
        assert_err("<p>halo</p>", "tulis \"halo\" atau {halo}", 1, 4);
        assert_err("<1>", "diharapkan nama", 1, 2);
    }

    #[test]
    fn invalid_attributes_are_reported() {
        assert_err("<a href=x />", "nilai atribut harus", 1, 9);
        assert_err(
            "<a id=\"1\" id=\"2\" />",
            "atribut `id` ditulis dua kali",
            1,
            11,
        );
        assert_err(
            "<a foo:bar={1} />",
            "awalan atribut `foo:bar` tidak dikenal",
            1,
            4,
        );
        assert_err("<a class:x />", "atribut `class:x` membutuhkan nilai", 1, 4);
        assert_err(
            "<Kartu aria-label=\"x\" />",
            "prop komponen `aria-label`",
            1,
            8,
        );
    }

    #[test]
    fn malformed_events_are_reported() {
        assert_err(
            "<button on:click=\"alert(1)\" />",
            "harus closure dalam {...}",
            1,
            18,
        );
        assert_err(
            "<button on:click />",
            "`on:click` membutuhkan handler",
            1,
            9,
        );
        assert_err("<button on:={f} />", "nama setelah `on:` kosong", 1, 9);
        assert_err(
            "<b on:click={f} on:click={g} />",
            "atribut `on:click` ditulis dua kali",
            1,
            17,
        );
    }
}
