use transcendence::prelude::*;

#[derive(Clone)]
struct Todo {
    id: u32,
    title: String,
    done: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Active,
    Done,
}

const CSS: &str = "
* { box-sizing: border-box; }
body { font-family: system-ui, sans-serif; background: #f6f3ee; color: #222; }
.app { max-width: 480px; margin: 32px auto; padding: 0 16px; }
h1 { font-size: 28px; margin: 0 0 16px; }
form { display: flex; gap: 8px; }
input[type=text] { flex: 1; font-size: 16px; padding: 10px 12px; border: 1px solid #d8d0c4;
                   border-radius: 10px; background: #fff; }
button { font-size: 15px; padding: 10px 14px; border: 0; border-radius: 10px;
         background: #b3412e; color: #fff; cursor: pointer; }
ul { list-style: none; padding: 0; margin: 16px 0; }
li { display: flex; align-items: center; gap: 10px; padding: 10px 12px; background: #fff;
     border-radius: 10px; margin-bottom: 6px; }
li.selesai span { text-decoration: line-through; color: #999; }
li span { flex: 1; }
li button { background: transparent; color: #b3412e; padding: 4px 8px; }
.filter { display: flex; gap: 6px; align-items: center; }
.filter button { background: #e7e1d7; color: #222; padding: 6px 10px; font-size: 13px; }
.filter button.aktif { background: #222; color: #fff; }
.sisa { margin-right: auto; color: #666; font-size: 14px; }
.kosong { color: #888; text-align: center; padding: 24px; }
";

/// Komponen = fungsi biasa yang mengembalikan elemen.
fn todo_item(todo: &Todo, todos: &Signal<Vec<Todo>>) -> Element {
    let id = todo.id;
    let (t1, t2) = (todos.clone(), todos.clone());
    li().key(id)
        .class_if("selesai", todo.done)
        .child(
            input()
                .attr("type", "checkbox")
                .flag("checked", todo.done)
                .on_toggle(move |on| {
                    t1.update(|v| {
                        v.iter_mut()
                            .filter(|t| t.id == id)
                            .for_each(|t| t.done = on)
                    })
                }),
        )
        .child(span().child(&todo.title))
        .child(
            button()
                .attr("title", "Hapus")
                .child("✕")
                .on_click(move || t2.update(|v| v.retain(|t| t.id != id))),
        )
}

fn filter_button(label: &str, value: Filter, filter: &Signal<Filter>) -> Element {
    let f = filter.clone();
    button()
        .class_if("aktif", filter.get() == value)
        .child(label)
        .on_click(move || f.set(value))
}

fn main() {
    transcendence::launch(Config::new("Todo Nusa").size(520.0, 640.0).css(CSS), || {
        let todos = Signal::new(vec![
            Todo {
                id: 1,
                title: "Belajar Rust".into(),
                done: true,
            },
            Todo {
                id: 2,
                title: "Bangun aplikasi dengan Nusa".into(),
                done: false,
            },
        ]);
        let draft = Signal::new(String::new());
        let filter = Signal::new(Filter::All);
        let next_id = Signal::new(3u32);

        move || {
            let (d1, d2, t, n) = (draft.clone(), draft.clone(), todos.clone(), next_id.clone());
            let add = move || {
                let title = d2.get().trim().to_string();
                if title.is_empty() {
                    return;
                }
                let id = n.get();
                n.set(id + 1);
                t.update(|v| {
                    v.push(Todo {
                        id,
                        title,
                        done: false,
                    })
                });
                d2.set(String::new());
            };

            let all = todos.get();
            let left = all.iter().filter(|t| !t.done).count();
            let shown: Vec<Todo> = all
                .into_iter()
                .filter(|t| match filter.get() {
                    Filter::All => true,
                    Filter::Active => !t.done,
                    Filter::Done => t.done,
                })
                .collect();

            let tc = todos.clone();
            div()
                .class("app")
                .child(h1().child("Daftar Tugas"))
                .child(
                    form()
                        .on_submit(add)
                        .child(
                            input()
                                .attr("type", "text")
                                .attr("placeholder", "Mau mengerjakan apa?")
                                .attr("value", draft.get())
                                .on_input(move |v| d1.set(v)),
                        )
                        .child(button().attr("type", "submit").child("Tambah")),
                )
                .child(if shown.is_empty() {
                    p().class("kosong").child("Tidak ada tugas.")
                } else {
                    ul().children(shown.iter().map(|t| todo_item(t, &todos)))
                })
                .child(
                    div()
                        .class("filter")
                        .child(span().class("sisa").child(format!("{left} tugas tersisa")))
                        .child(filter_button("Semua", Filter::All, &filter))
                        .child(filter_button("Aktif", Filter::Active, &filter))
                        .child(filter_button("Selesai", Filter::Done, &filter))
                        .child(
                            button()
                                .child("Hapus selesai")
                                .on_click(move || tc.update(|v| v.retain(|t| !t.done))),
                        ),
                )
                .into()
        }
    });
}
