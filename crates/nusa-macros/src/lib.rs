//! Macro `view!` bergaya JSX untuk Nusa. Lihat dokumentasi di crate `nusa`.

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
#[proc_macro]
pub fn view(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let mut p = Parser {
        tokens: TokenStream::from(input).into_iter().collect(),
        pos: 0,
    };
    match p.nodes(None) {
        Ok(nodes) => {
            let out = match nodes.len() {
                0 => quote!(::nusa::Node::Text(::std::string::String::new())),
                1 => nodes.into_iter().next().unwrap().root(),
                _ => {
                    let items = nodes.into_iter().map(|n| n.root());
                    quote!({
                        #[allow(clippy::useless_vec)]
                        let __nodes: ::std::vec::Vec<::nusa::Node> = ::std::vec![#(#items),*];
                        __nodes
                    })
                }
            };
            out.into()
        }
        Err((span, msg)) => quote_spanned!(span=> ::core::compile_error!(#msg)).into(),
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
            ViewNode::Element(t) => quote!(::nusa::Node::from(#t)),
            ViewNode::Component(t) => t,
            ViewNode::Text(l) => quote!(::nusa::Node::from(#l)),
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

    /// Daftar node sampai `</tag>` (atau akhir input jika `close` = None).
    fn nodes(&mut self, close: Option<&str>) -> Result<Vec<ViewNode>> {
        let mut out = Vec::new();
        loop {
            match self.peek() {
                None => {
                    return match close {
                        None => Ok(out),
                        Some(tag) => Err((self.span(), format!("view!: `<{tag}>` tidak ditutup"))),
                    }
                }
                Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                    if is_punct(self.peek_at(1), '/') {
                        let Some(tag) = close else {
                            return Err((self.span(), "view!: tag penutup tanpa pembuka".into()));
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
                    return Err((
                        t.span(),
                        "view!: teks harus dalam tanda kutip (\"...\") dan ekspresi dalam {...}"
                            .into(),
                    ))
                }
            }
        }
    }

    fn attr_value(&mut self) -> Result<Option<TokenStream>> {
        if !is_punct(self.peek(), '=') {
            return Ok(None);
        }
        self.pos += 1;
        let span = self.span();
        match self.next() {
            Some(TokenTree::Literal(l)) => Ok(Some(quote!(#l))),
            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => {
                let inner = g.stream();
                Ok(Some(quote!({ #inner })))
            }
            _ => Err((
                span,
                "view!: nilai atribut harus \"teks\" atau {ekspresi}".into(),
            )),
        }
    }

    fn element(&mut self) -> Result<ViewNode> {
        self.expect_punct('<')?;
        let (tag, tag_span) = self.name(false)?;
        let is_component = tag.starts_with(|c: char| c.is_ascii_uppercase());

        let mut calls = Vec::new(); // untuk elemen
        let mut fields = Vec::new(); // untuk komponen
        loop {
            match self.peek() {
                Some(TokenTree::Punct(p)) if p.as_char() == '/' || p.as_char() == '>' => break,
                None => return Err((tag_span, format!("view!: `<{tag}` tidak ditutup"))),
                _ => {}
            }
            let (name, span) = self.name(!is_component)?;
            let value = self.attr_value()?;
            if is_component {
                let field = Ident::new(&name, span);
                let v = value.unwrap_or_else(|| quote!(true));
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
            self.nodes(Some(&tag))?
        };

        if is_component {
            let ty = Ident::new(&tag, tag_span);
            if !children.is_empty() {
                let kids = children.into_iter().map(|c| {
                    let c = c.child();
                    quote!(::nusa::IntoChildren::push_into(#c, &mut __kids);)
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
                ::nusa::Component::render(__props)
            })));
        }

        let kids = children.into_iter().map(|c| {
            let c = c.child();
            quote!(.child(#c))
        });
        Ok(ViewNode::Element(quote_spanned!(tag_span=>
            ::nusa::el(#tag) #(#calls)* #(#kids)*
        )))
    }
}

fn element_attr(name: &str, span: Span, value: Option<TokenStream>) -> Result<TokenStream> {
    let need = |v: Option<TokenStream>| {
        v.ok_or_else(|| (span, format!("view!: atribut `{name}` membutuhkan nilai")))
    };
    if let Some(event) = name.strip_prefix("on:") {
        let f = need(value)?;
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
        ("class", Some(v)) => quote_spanned!(span=> .class(#v)),
        (_, Some(v)) => quote_spanned!(span=> .attr_value(#name, #v)),
        (_, None) => quote_spanned!(span=> .attr(#name, "")),
    })
}
