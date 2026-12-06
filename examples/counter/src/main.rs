use transcendence::prelude::*;

const CSS: &str = "
body { font-family: system-ui, sans-serif; background: #f6f3ee; color: #222; }
.kartu { max-width: 320px; margin: 48px auto; padding: 24px; background: #fff;
         border-radius: 16px; box-shadow: 0 2px 12px #0001; text-align: center; }
.nilai { font-size: 56px; margin: 8px 0; font-variant-numeric: tabular-nums; }
.tombol { display: flex; gap: 8px; justify-content: center; }
button { font-size: 18px; padding: 8px 18px; border: 0; border-radius: 10px;
         background: #b3412e; color: #fff; cursor: pointer; }
button.sekunder { background: #e7e1d7; color: #222; }
.detik { color: #777; font-size: 14px; margin-top: 16px; }
";

fn main() {
    transcendence::launch(
        Config::new("Penghitung Nusa").size(400.0, 420.0).css(CSS),
        || {
            let count = Signal::new(0);
            let seconds = Signal::new(0u32);

            let s = seconds.clone();
            interval(1000, move || s.update(|n| *n += 1));

            move || {
                let (inc, dec, reset) = (count.clone(), count.clone(), count.clone());
                div()
                    .class("kartu")
                    .child(h2().child("Penghitung"))
                    .child(div().class("nilai").id("nilai").child(count.get()))
                    .child(
                        div()
                            .class("tombol")
                            .child(
                                button()
                                    .id("kurang")
                                    .child("−")
                                    .on_click(move || dec.update(|n| *n -= 1)),
                            )
                            .child(
                                button()
                                    .id("tambah")
                                    .child("+")
                                    .on_click(move || inc.update(|n| *n += 1)),
                            )
                            .child(
                                button()
                                    .class("sekunder")
                                    .child("Reset")
                                    .on_click(move || reset.set(0)),
                            ),
                    )
                    .child(
                        p().class("detik")
                            .child(format!("Aplikasi berjalan {} detik", seconds.get())),
                    )
                    .into()
            }
        },
    );
}
