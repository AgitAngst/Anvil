//! Узоры обоев для GPUI-программ. Модуль доступен только с фичей `wallpaper`
//! крейта `anvil-gpui` (по умолчанию выключена — плитка тянет path-зависимость
//! на `anvil-wallpaper`, потребитель берёт дерево репозитория целиком).
//! Плитку рисует `anvil-wallpaper` (без окон — его же берёт ядро телефона);
//! здесь она становится [`RenderImage`] GPUI и повторяется на весь
//! прямоугольник. Узоры, правила и как взять их в клиент не на GPUI —
//! `docs/WALLPAPERS.md`.
//!
//! GPUI-вариант egui-`wallpaper` из `anvil-ui` с теми же именами и числами:
//! [`Pattern`], [`Tiles`], [`Tiles::get`], [`paint`], [`uv`], [`image`],
//! [`title`]. Отличия только в механике: текстуры egui нет, поэтому плитка —
//! `Arc<RenderImage>` (кадр в BGRA, как хранит GPUI), а повторение плитки —
//! цикл по плиткам в `canvas` ([`paint`]), потому что элемент `img` GPUI
//! картинку только растягивает (`ObjectFit`), а не повторяет.
//!
//! ```ignore
//! // в состоянии вида: поле `tiles: anvil_gpui::wallpaper::Tiles`;
//! // где рисуется лента (масштаб окна — `window.scale_factor()`):
//! if let Some(tile) = self.tiles.get(scale, Pattern::Snow, palette.bg, palette.weak) {
//!     // первым слоем в relative-контейнер на всю площадь:
//!     div().relative().size_full().child(anvil_gpui::wallpaper::paint(tile))
//! }
//! // образец в выборе узора мельче: paint_with_tile(tile, px(TILE / 2.0))
//! ```
//!
//! Слой декоративный: у элемента нет `id` и роли, в дерево доступности он не
//! попадает и остановкой Tab не является (как значки набора, `icons`).

use std::{collections::HashMap, sync::Arc};

use gpui::{Canvas, Corners, Pixels, RenderImage, Rgba, Size, Styled, canvas, point, px, size};

pub use anvil_wallpaper::{Pattern, STRENGTH, TILE, mix, tile};

use crate::Lang;

/// Канал `Rgba` (0.0…1.0, лежит на шаге 1/255 у токенов палитры) в байт.
fn chan(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn rgb8(color: Rgba) -> [u8; 3] {
    [chan(color.r), chan(color.g), chan(color.b)]
}

fn rgba8(color: Rgba) -> [u8; 4] {
    [chan(color.r), chan(color.g), chan(color.b), chan(color.a)]
}

/// Плитка [`RenderImage`]-ом: фон `bg` и узор цветом `ink` поверх, `scale`
/// пикселей на точку — чтобы на экране с масштабом 150 % узор не расплывался.
/// Кадр отдаётся GPUI в BGRA: `tile` даёт RGBA, каналы R и B меняются местами
/// (так же GPUI сам переворачивает распакованные картинки).
pub fn image(pattern: Pattern, scale: f32, bg: Rgba, ink: Rgba) -> Arc<RenderImage> {
    let (side, mut rgba) = tile(pattern, scale, rgb8(bg), rgb8(ink));
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer =
        image::ImageBuffer::from_raw(side as u32, side as u32, rgba).expect("tile() даёт ровно side×side×4 байта");
    Arc::new(RenderImage::new(smallvec::SmallVec::from_elem(image::Frame::new(buffer), 1)))
}

/// Название узора для людей на языке программы.
pub fn title(pattern: Pattern, lang: Lang) -> &'static str {
    match lang {
        Lang::Ru => pattern.title_ru(),
        Lang::En => pattern.title_en(),
    }
}

/// Ключ кэша плитки: узор, RGBA фона, RGBA узора и масштаб ×100 округлённо.
type TileKey = (Pattern, [u8; 4], [u8; 4], u32);

/// Плитки узоров: по одной на узор, цвета и масштаб экрана. Строятся, когда
/// понадобились, — в ленте один узор, в выборе все.
#[derive(Default)]
pub struct Tiles {
    made: HashMap<TileKey, Arc<RenderImage>>,
}

impl Tiles {
    /// Плитка узора на фоне `bg` цветом `ink`; `None` — «Без узора». `scale` —
    /// пикселей на точку (`window.scale_factor()` у вызывающего): при той же
    /// паре цветов и масштабе плитка берётся из кэша, смена темы (цвета) и
    /// переезд на экран с другим масштабом строят свою.
    pub fn get(&mut self, scale: f32, pattern: Pattern, bg: Rgba, ink: Rgba) -> Option<Arc<RenderImage>> {
        if pattern == Pattern::Plain {
            return None;
        }
        let key = (pattern, rgba8(bg), rgba8(ink), (scale * 100.0).round() as u32);
        Some(self.made.entry(key).or_insert_with(|| image(pattern, scale, bg, ink)).clone())
    }
}

/// Нарисовать узор плитками [`TILE`] точек на весь свой прямоугольник. Узор
/// стоит на месте, пока содержимое прокручивается, — как обои, а не как часть
/// переписки. Элемент занимает всю площадь родителя (`size_full`) — вызывающий
/// ставит его первым слоем в `relative`-контейнер.
pub fn paint(tile: Arc<RenderImage>) -> Canvas<()> {
    paint_with_tile(tile, px(TILE))
}

/// То же, что [`paint`], но плитка в квадрате `tile_side` точек: образец в
/// выборе узора берут вдвое мельче (`px(TILE / 2.0)`) — иначе в маленьком
/// образце видно одну-две фигуры. Сколько плиток ложится на прямоугольник,
/// считает [`uv`].
pub fn paint_with_tile(tile: Arc<RenderImage>, tile_side: Pixels) -> Canvas<()> {
    canvas(
        move |_, _, _| (),
        move |bounds, _, window, _| {
            if tile_side <= Pixels::ZERO || bounds.size.width <= Pixels::ZERO || bounds.size.height <= Pixels::ZERO {
                return;
            }
            let cols = (f32::from(bounds.size.width) / f32::from(tile_side)).ceil() as u32;
            let rows = (f32::from(bounds.size.height) / f32::from(tile_side)).ceil() as u32;
            for row in 0..rows {
                for col in 0..cols {
                    let tile_bounds = gpui::Bounds {
                        origin: point(
                            bounds.origin.x + px(f32::from(tile_side) * col as f32),
                            bounds.origin.y + px(f32::from(tile_side) * row as f32),
                        ),
                        size: size(tile_side, tile_side),
                    };
                    // Граница плитки за пределами `bounds` обрежется самой
                    // GPUI (`paint_image` рисует пересечение), поэтому цикл
                    // идёт по целым плиткам без ручной обрезки последней.
                    let _ = window.paint_image(bounds, tile_bounds, Corners::all(px(0.0)), tile.clone(), 0, false);
                }
            }
        },
    )
    .size_full()
}

/// Сколько плиток ложится на прямоугольник этого размера: плитка — [`TILE`]
/// точек. Образец в выборе узора берёт вдвое мельче, то есть считает плитки
/// предмета размером `size * 2.0` — и передаёт этот размер в [`paint_with_tile`]
/// половиной [`TILE`].
pub fn uv(rect_size: Size<Pixels>) -> (f32, f32) {
    (f32::from(rect_size.width) / TILE, f32::from(rect_size.height) / TILE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Rgba;

    const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
    }

    #[test]
    fn the_image_is_the_pattern_on_the_background_at_the_screen_scale() {
        let (bg, ink) = (rgb(14, 22, 33), rgb(159, 184, 208));
        let picture = image(Pattern::Amber, 1.0, bg, ink);
        assert_eq!(picture.size(0).width.0, TILE as i32);
        assert_eq!(picture.size(0).height.0, TILE as i32);
        // Кадр лежит в BGRA: пиксель — [b, g, r, a], непрозрачный целиком.
        let bytes = picture.as_bytes(0).expect("кадр плитки читается");
        assert_eq!(bytes.len(), (TILE as usize) * (TILE as usize) * 4);
        assert!(bytes.as_chunks::<4>().0.iter().all(|p| p[3] == 255), "the tile is opaque");
        let brightest_r = bytes.as_chunks::<4>().0.iter().map(|p| p[2]).max().unwrap();
        let brightest_b = bytes.as_chunks::<4>().0.iter().map(|p| p[0]).max().unwrap();
        assert_eq!(brightest_r, mix([14, 22, 33], [159, 184, 208], STRENGTH)[0], "mixed the way egui mixes");
        assert_eq!(brightest_b, mix([14, 22, 33], [159, 184, 208], STRENGTH)[2]);
        assert_eq!(image(Pattern::Snow, 1.5, bg, ink).size(0).width.0, 288, "a 150 % screen gets a sharper tile");
    }

    #[test]
    fn a_tile_covers_its_own_size_and_titles_follow_the_language() {
        assert_eq!(uv(size(px(TILE), px(TILE))), (1.0, 1.0));
        assert_eq!(uv(size(px(TILE * 2.0), px(TILE / 2.0))), (2.0, 0.5));
        assert_eq!(title(Pattern::Paws, Lang::Ru), "Лапки");
        assert_eq!(title(Pattern::Paws, Lang::En), "Paws");
    }

    #[test]
    fn tiles_cache_by_pattern_colours_and_scale() {
        let (bg, ink) = (rgb(14, 22, 33), rgb(159, 184, 208));
        let mut tiles = Tiles::default();
        assert!(tiles.get(1.0, Pattern::Plain, bg, ink).is_none(), "«Без узора» — только фон, плитки нет");
        let first = tiles.get(1.0, Pattern::Snow, bg, ink).expect("узор плитка есть");
        let again = tiles.get(1.0, Pattern::Snow, bg, ink).expect("узор плитка есть");
        assert!(Arc::ptr_eq(&first, &again), "та же тройка — та же плитка из кэша");
        let other_scale = tiles.get(1.5, Pattern::Snow, bg, ink).expect("узор плитка есть");
        assert!(!Arc::ptr_eq(&first, &other_scale), "другой масштаб — другая плитка");
        let other_ink = tiles.get(1.0, Pattern::Snow, bg, rgb(1, 2, 3)).expect("узор плитка есть");
        assert!(!Arc::ptr_eq(&first, &other_ink), "другой цвет узора — другая плитка");
    }
}
