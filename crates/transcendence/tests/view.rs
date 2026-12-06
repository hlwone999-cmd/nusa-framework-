use transcendence::prelude::*;
use transcendence::ssr::render_to_string;

#[derive(Default)]
struct Kartu {
    judul: String,
    jumlah: i32,
    children: Vec<Node>,
}

impl Component for Kartu {
    fn render(self) -> Node {
        view! {
            <section class="kartu">
                <h3>{self.judul} " (" {self.jumlah} ")"</h3>
                {self.children}
            </section>
        }
    }
}

#[test]
fn elements_attrs_text_and_exprs() {
    let nama = "Ani";
    let aktif = true;
    let n: Node = view! {
        <div id="utama" class="a" class:aktif={aktif} class:mati={false} data-x={42}>
            <h1>"Halo, " {nama} "!"</h1>
            <input type="checkbox" checked={true} disabled={false} />
            <br/>
            <my-widget aria-label="w"></my-widget>
        </div>
    };
    assert_eq!(
        render_to_string(&n),
        "<div id=\"utama\" class=\"a aktif\" data-x=\"42\"><h1>Halo, Ani!</h1>\
         <input type=\"checkbox\" checked><br><my-widget aria-label=\"w\"></my-widget></div>"
    );
}

#[test]
fn lists_conditionals_and_components() {
    let items = ["satu", "dua"];
    let tampil = false;
    let n: Node = view! {
        <ul>
            {items.iter().map(|s| view! { <li key={*s}>{*s}</li> }).collect::<Vec<_>>()}
            {tampil.then(|| view! { <li>"tersembunyi"</li> })}
            <Kartu judul="Info" jumlah={3}>
                <p>"isi"</p>
            </Kartu>
            <Kartu />
        </ul>
    };
    assert_eq!(
        render_to_string(&n),
        "<ul><li>satu</li><li>dua</li>\
         <section class=\"kartu\"><h3>Info (3)</h3><p>isi</p></section>\
         <section class=\"kartu\"><h3> (0)</h3></section></ul>"
    );
}

#[test]
fn events_work_through_runtime() {
    let count = Signal::new(0);
    let teks = Signal::new(String::new());
    let (c, t) = (count.clone(), teks.clone());
    let mut rt = transcendence::Runtime::new(move || {
        let (c2, t2) = (c.clone(), t.clone());
        view! {
            <div>
                <button on:click={move || c2.update(|n| *n += 1)}>{c.get()}</button>
                <input on:input={move |v| t2.set(v)} on:mouseenter={|_e: Event| {}} />
            </div>
        }
    });
    rt.mount();
    rt.dispatch(
        2,
        Event {
            name: "click".into(),
            ..Default::default()
        },
    );
    rt.dispatch(
        4,
        Event {
            name: "input".into(),
            value: "hai".into(),
            ..Default::default()
        },
    );
    assert_eq!((count.get(), teks.get().as_str()), (1, "hai"));
}

#[test]
fn multiple_roots_make_vec() {
    let v: Vec<Node> = view! { <p>"a"</p> <p>"b"</p> };
    assert_eq!(v.len(), 2);
}
