//! Замеры чистой процессорной части набора без внешних зависимостей:
//! `cargo bench -p anvil-gpui`.
//!
//! criterion не тянем: набору нужны только грубые регрессионные цифры для
//! палитры, словаря и кривых движения — их даёт этот харнесс на `std::time`.
//! Замеров рендера и GPUI здесь нет: их меряет живой стенд, а не микробенч.

use std::hint::black_box;
use std::time::Instant;

use anvil_gpui::lang::{Lang, tr};
use anvil_gpui::motion::effects::{blink, enter};
use anvil_gpui::motion::{Curve, ease_in, ease_out, ease_pop, ease_standard};
use anvil_gpui::palette::{Accent, Palette, contrast_ratio, over};

/// Прогрев одним вызовом, затем `iters` вызовов и нс на вызов.
fn bench(name: &str, iters: u32, mut run: impl FnMut()) {
    run();
    let start = Instant::now();
    for _ in 0..iters {
        run();
    }
    let elapsed = start.elapsed();
    let per_op = elapsed.as_nanos() as f64 / f64::from(iters);
    println!("{name:<28} {iters:>10} ops  {per_op:>10.2} ns/op  ({elapsed:?} total)");
}

fn main() {
    let accents = Accent::ALL;
    let mut sink = 0f64;

    bench("Palette::new x12", 100_000, || {
        for accent in accents {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                sink += f64::from(black_box(p.accent.r));
            }
        }
    });

    bench("badge_fill+soft+over x2", 200_000, || {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::VIOLET);
            let fill = p.badge_fill(p.danger);
            sink += f64::from(black_box(over(p.soft(p.success), p.card).g));
            sink += f64::from(black_box(fill.b));
        }
    });

    bench("danger_line+mark x2", 200_000, || {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::BLUE);
            let line = p.danger_line();
            let mark = p.mark(Some(Accent::AMBER));
            sink += f64::from(black_box(line.r));
            sink += f64::from(black_box(mark.0.r));
        }
    });

    bench("contrast_ratio pairs x2", 100_000, || {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::TEAL);
            sink += f64::from(black_box(contrast_ratio(p.text, p.bg)));
            sink += f64::from(black_box(contrast_ratio(p.weak, p.surface)));
            sink += f64::from(black_box(contrast_ratio(p.on_accent, p.accent)));
        }
    });

    bench("tr late key lookup", 200_000, || {
        // Ключ в конце словаря — худший случай линейного поиска.
        let en = tr(Lang::En, "Стрелки, PageUp/PageDown, Home/End и колесо двигают ползунок в фокусе");
        sink += black_box(en.len()) as f64;
    });

    bench("ease curves grid", 200_000, || {
        for i in 0..=20u32 {
            let t = i as f32 / 20.0;
            sink += f64::from(black_box(ease_out(t)));
            sink += f64::from(black_box(ease_in(t)));
            sink += f64::from(black_box(ease_standard(t)));
            sink += f64::from(black_box(ease_pop(t)));
            sink += f64::from(black_box(Curve::Out.at(t)));
            let (alpha, shift) = enter(t);
            sink += f64::from(black_box(alpha)) + f64::from(black_box(shift));
            sink += f64::from(black_box(blink(t * std::f32::consts::TAU)));
        }
    });

    // Итог не печатаем как замер: он только не даёт компилятору выкинуть работу.
    assert!(sink.is_finite(), "bench sink must stay finite");
}
