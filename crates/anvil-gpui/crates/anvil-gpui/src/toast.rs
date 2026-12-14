//! Тосты набора: короткий вывод «сделано» или «не вышло» после действия, слой справа внизу
//! над строкой состояния. Только в окне: скрытое окно и уведомления Windows — забота
//! программы (`docs/GPUI-KIT.md` §2.1, §6 п. 10), не набора.
//!
//! Числа и цвета — те же, что у `Toasts` в `anvil-ui` (`crates/anvil-ui/src/widgets.rs`) и в
//! `docs/STYLE.md` / `docs/MOTION.md`: жизнь по умолчанию 4 с, якорь справа внизу (16 от правого
//! края, 48 от нижнего — строка состояния 38 плюс 10), зазор между тостами 6, карточка —
//! `card` с рамкой `border_strong` 1 px, радиус [`sizes::RADIUS_CARD`] (10), поля внутри
//! 14 × 10 ([`sizes::BANNER_PAD_X`] / [`sizes::BANNER_PAD_Y`]), тень всплывающего слоя,
//! значок тона 16 слева от текста 14 ([`crate::typography::BODY`]). Цвет никогда не бывает
//! единственным носителем смысла: рядом всегда значок тона и текст (`Tone::color`/`icon` —
//! как в egui-наборе: Neutral/Accent — `Info`, Success — `Check`, Warning/Danger — `Warning`).
//!
//! Время показа управляемо вызывающим: [`Toasts::push`] — 4 с, [`Toasts::push_for`] — своя
//! длительность, [`Toasts::push_sticky`] — до явного [`Toasts::dismiss`]. Появление — за
//! ступень [`crate::motion::ENTER`] (240 мс, приход), уход — за последнюю ступень
//! [`crate::motion::GRAPH`] (300 мс) жизни, как затухание в `anvil-ui`; при «меньше
//! движения» тост просто есть, а потом просто нет (как в наборе).
//!
//! Кадры и покой. В покое кадры не просятся, и это держит сам GPUI, а не надежда на
//! вызывающего: анимации входа и ухода — одноразовые ([`crate::motion::animation`]), GPUI
//! просит кадры только пока они идут и при уменьшенном движении сразу даёт конечное
//! состояние; видимый неподвижный тост кадров не просит; пустой слой — пустой `div` без
//! анимаций. Единственная запланированная пробудка — один таймер на ближайшую границу
//! (начало ухода или истечение): его ставит интегратор через
//! [`Toasts::next_transition_in`] (см. сниппет ниже), поллинга «каждые 50 мс» из egui-набора
//! здесь нет. Нет тостов или все они липкие — пробудки нет вовсе (`None`).
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): тост не интерактивен — без фокуса и
//! остановки Tab, — но объявление для диктора ставится конструктором слоя: карточка несёт
//! `id`, роль и имя. Ошибка — роль `Role::Alert`, остальные тоны — `Role::Status` (в ARIA это
//! живые области: alert — утверждающая, status — вежливая). Имя — текст тоста, для
//! Success/Warning/Danger с префиксом тона на языке вызова («Ошибка: …» / «Error: …»,
//! [`announcement`]), так что тон слышен, а не только виден. Пустой текст тост не собирает:
//! [`Toasts::push`] возвращает `None` — объявлять нечего. Значок декоративен (без `id` и
//! роли, как все значки набора, [`crate::icons`]).
//!
//! Ограничение GPUI 0.3.0: у `Div` нет сеттера `aria_live` (проверено по исходникам
//! `gpui-0.3.0/src/elements/div.rs` — список `aria_*` без live), поэтому живость объявления
//! несёт роль. Дойдёт ли объявление до настоящего диктора через UIA при появлении узла —
//! ручная проверка на витрине при интеграции, без рабочего стола не автоматизируется
//! (`docs/GPUI-KIT.md` §7).
//!
//! Подключение (делает интегратор, не этот модуль): тосты живут в состоянии вида программы,
//! слой кладётся последним в относительном родителе во всю клиентскую область, но ДО
//! диалогов, чтобы не перекрывать их (`docs/GPUI-KIT.md` §6 п. 10):
//!
//! ```text
//! // в lib.rs набора (при общей интеграции):
//! pub mod toast;
//! pub use toast::{ToastId, ToastLayer, Toasts};
//!
//! // в состоянии вида программы:
//! // toasts: Toasts = Toasts::new()
//!
//! // push из обработчика + одна пробудка на ближайшую границу (без поллинга):
//! // self.toasts.push(text, Tone::Success);
//! self.arm_toasts(cx);
//! // …
//! fn arm_toasts(&mut self, cx: &mut Context<Self>) {
//!     if let Some(delay) = self.toasts.next_transition_in(Instant::now()) {
//!         cx.spawn(async move |this, cx| {
//!             cx.background_executor().timer(delay).await;
//!             let _ = this.update(cx, |this, cx| {
//!                 // Кадр нужен на каждой границе: в начале ухода фаза уже Leaving.
//!                 this.toasts.tick(Instant::now());
//!                 cx.notify();
//!                 this.arm_toasts(cx);
//!             });
//!         }).detach();
//!     }
//! }
//!
//! // отрисовка: последним слоем, до диалогов и меню.
//! div().relative().size_full()
//!     .child(content)
//!     .child(self.toasts.layer(palette, lang))
//! ```
//!
//! Слой — в окне, а не системный: порядок слоёв задаёт порядок детей родителя. Ширина тоста —
//! по тексту, как область в egui (длинный текст переносится внутри доступной ширины
//! родителя); отдельного числа ширины в `STYLE.md` для тостов нет, своего не заводится.

use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{AnimationExt, App, ElementId, Rgba, Role, SharedString, Window, div};

use crate::icons::Icon;
use crate::lang::Lang;
use crate::motion::{self, Curve};
use crate::palette::Palette;
use crate::sizes;
use crate::types::Tone;
use crate::typography::BODY;

/// Жизнь тоста по умолчанию, с: как `LIFE` в `Toasts` у `anvil-ui`.
pub const DEFAULT_LIFE: Duration = Duration::from_secs(4);

/// Отступ слоя от правого края окна, px: 16, как якорь области в `anvil-ui` (`-16`).
pub const ANCHOR_RIGHT: f32 = sizes::BAR_PAD_X;
/// Отступ слоя от нижнего края окна, px: строка состояния ([`sizes::STATUS_BAR_H`], 38)
/// плюс 10 — как якорь области в `anvil-ui` (`-48`).
pub const ANCHOR_BOTTOM: f32 = sizes::STATUS_BAR_H + 10.0;
/// Зазор между тостами стопки, px: `add_space(6.0)` в `anvil-ui`.
pub const STACK_GAP: f32 = sizes::GAP_Y;

/// Ступень появления тоста: доля входа в затухании — [`motion::ENTER`] (в `anvil-ui` вход
/// считался по жёстким 0.15 с; здесь число — из шкалы `docs/MOTION.md`).
/// Функция, не константа: `Duration::from_secs_f32` не const в этой версии.
fn fade_in() -> Duration {
    motion::duration(motion::ENTER)
}
/// Окно ухода в конце жизни: последние [`motion::GRAPH`] (300 мс) — то же окно, что
/// затухание в `anvil-ui` (`(LIFE - age) / 0.3`).
fn fade_out() -> Duration {
    motion::duration(motion::GRAPH)
}

/// Идентификатор тоста в стопке: выдаётся [`Toasts::push`] и подобными, нужен для
/// [`Toasts::dismiss`]. Монотонный внутри стопки, без переиспользования.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

impl ToastId {
    /// Порядковый номер тоста внутри стопки (с нуля, по возрастанию выдачи).
    pub const fn seq(self) -> u64 {
        self.0
    }
}

/// Один тост стопки: текст, тон, момент появления и жизнь (`None` — липкий).
#[derive(Debug, Clone)]
struct ToastItem {
    id: ToastId,
    text: SharedString,
    tone: Tone,
    shown_at: Instant,
    life: Option<Duration>,
}

/// Стопка тостов окна: очередь коротких сообщений после действий. Живёт в состоянии вида
/// программы; отрисовку отдаёт [`Toasts::layer`], время держит [`Toasts::tick`] и
/// [`Toasts::next_transition_in`] (подключение — см. документацию модуля).
#[derive(Debug, Default)]
pub struct Toasts {
    items: Vec<ToastItem>,
    next: u64,
}

impl Toasts {
    /// Пустая стопка.
    pub fn new() -> Toasts {
        Toasts { items: Vec::new(), next: 0 }
    }

    /// Тост с жизнью по умолчанию ([`DEFAULT_LIFE`], 4 с). Пустой или состоящий из одних
    /// пробелов текст отклоняется: возвращённый `None` значит «тоста нет и объявлять нечего».
    pub fn push(&mut self, text: impl Into<SharedString>, tone: Tone) -> Option<ToastId> {
        self.push_for(text, tone, DEFAULT_LIFE)
    }

    /// Тост со своей жизнью `life`. Ноль — жизнь уже истекла: тост виден не будет, ближайшая
    /// пробудка по [`Toasts::next_transition_in`] — сразу. Пустой текст — `None`, как в [`Toasts::push`].
    pub fn push_for(&mut self, text: impl Into<SharedString>, tone: Tone, life: Duration) -> Option<ToastId> {
        self.push_inner(text, tone, Some(life), Instant::now())
    }

    /// Липкий тост: не гаснет сам, убирает только [`Toasts::dismiss`] или [`Toasts::clear`].
    /// Для сообщения, которое нельзя потерять молча дольше, чем его читают. Пустой текст — `None`.
    pub fn push_sticky(&mut self, text: impl Into<SharedString>, tone: Tone) -> Option<ToastId> {
        self.push_inner(text, tone, None, Instant::now())
    }

    fn push_inner(
        &mut self,
        text: impl Into<SharedString>,
        tone: Tone,
        life: Option<Duration>,
        now: Instant,
    ) -> Option<ToastId> {
        let text: SharedString = text.into();
        if text.trim().is_empty() {
            return None;
        }
        let id = ToastId(self.next);
        self.next = self.next.wrapping_add(1);
        self.items.push(ToastItem { id, text, tone, shown_at: now, life });
        Some(id)
    }

    /// Убрать один тост по его [`ToastId`]. `false` — такого тоста уже нет (ушёл сам или убран).
    pub fn dismiss(&mut self, id: ToastId) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        self.items.len() != before
    }

    /// Убрать все тосты стопки.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Сколько тостов сейчас в стопке (включая ещё не убранные истёкшие — их снимает [`Toasts::tick`]).
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Пуста ли стопка.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Убрать истёкшие к моменту `now`. Возвращает `true`, если что-то убралось, — тогда виду
    /// нужна одна перерисовка; в покое и без изменений — `false`, кадров не просим.
    pub fn tick(&mut self, now: Instant) -> bool {
        let before = self.items.len();
        self.items.retain(|item| !is_expired(now.duration_since(item.shown_at), item.life));
        self.items.len() != before
    }

    /// Самый ранний момент истечения любого тоста стопки; `None` — пусто или все липкие.
    pub fn deadline(&self) -> Option<Instant> {
        self.items.iter().filter_map(|item| item.life.map(|life| item.shown_at + life)).min()
    }

    /// Сколько ждать до ближайшей границы от `now`: начала ухода (истечение минус окно
    /// `fade_out()`) или самого истечения — смотря что раньше. По этой задержке интегратор
    /// ставит один таймер GPUI, а не поллинг: нет тостов или все липкие — пробудки нет (`None`),
    /// в покое окно кадров не просит. Уже истёкший, но ещё не убранный тост даёт `Some(0)`.
    pub fn next_transition_in(&self, now: Instant) -> Option<Duration> {
        let mut best: Option<Duration> = None;
        for item in &self.items {
            let Some(life) = item.life else { continue };
            let expiry = item.shown_at + life;
            let leave_start = expiry.checked_sub(fade_out()).unwrap_or(item.shown_at);
            for at in [leave_start, expiry] {
                let wait = at.saturating_duration_since(now);
                best = Some(best.map_or(wait, |b| b.min(wait)));
            }
        }
        best
    }

    /// Тосты, появившиеся после `at` и ещё живые сейчас: окно спрятано — их надо показать
    /// иначе (уведомлениями Windows), как `since` в `anvil-ui`. Порядок — по появлению.
    pub fn since(&self, at: Instant) -> Vec<(SharedString, Tone)> {
        let now = Instant::now();
        self.items
            .iter()
            .filter(|item| item.shown_at > at && !is_expired(now.duration_since(item.shown_at), item.life))
            .map(|item| (item.text.clone(), item.tone))
            .collect()
    }

    /// Слой стопки для отрисовки: снимок тостов сейчас, палитра обязательна (как у остальных
    /// компонентов набора — без неё слой не собирается, запасной темы нет), язык задаёт
    /// объявление для диктора. Истёкшие, ещё не убранные [`Toasts::tick`], в слой не попадают.
    pub fn layer(&self, palette: Palette, lang: Lang) -> ToastLayer {
        ToastLayer::new(palette, lang, self)
    }
}

/// Фаза тоста по возрасту: вход, покой, уход. При уменьшенном движении фазы входа и ухода
/// нет — тост просто есть (`Visible`), пока не истёк.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Entering,
    Visible,
    Leaving,
}

/// Истёк ли тост возраста `age` при жизни `life` (`None` — липкий, не истекает).
fn is_expired(age: Duration, life: Option<Duration>) -> bool {
    life.is_some_and(|life| age >= life)
}

/// Фаза по возрасту. Короткая жизнь (меньше входа и ухода вместе) — уход старше входа:
/// тост сразу на затухании, как произведение долей в [`fade`].
fn phase(age: Duration, life: Option<Duration>, reduced: bool) -> Phase {
    if reduced {
        return Phase::Visible;
    }
    if let Some(life) = life {
        let leave_start_age = life.checked_sub(fade_out()).unwrap_or(Duration::ZERO);
        if age >= leave_start_age {
            return Phase::Leaving;
        }
    }
    if age < fade_in() { Phase::Entering } else { Phase::Visible }
}

/// Непрозрачность тоста возраста `age`: приход за `fade_in()` кривой наружу, уход за
/// последние `fade_out()` жизни кривой внутрь, произведение — как `multiply_with_opacity`
/// в `anvil-ui`. Липкий — только приход; истёкший — 0; уменьшенное движение — всегда 1.
#[allow(dead_code)] // рендер идёт через with_animation по фазам; fade держит математику и тесты той же кривой в покое
fn fade(age: Duration, life: Option<Duration>, reduced: bool) -> f32 {
    if reduced {
        return 1.0;
    }
    let age = age.as_secs_f32();
    let coming = motion::ease_out((age / fade_in().as_secs_f32()).clamp(0.0, 1.0));
    let leaving = match life {
        None => 1.0,
        Some(life) => motion::ease_in(((life.as_secs_f32() - age) / fade_out().as_secs_f32()).clamp(0.0, 1.0)),
    };
    (coming * leaving).clamp(0.0, 1.0)
}

/// Наибольшая ширина карточки тоста при ширине окна `viewport_w`: окно минус
/// поле якоря с обеих сторон, но не уже нуля на крошечных окнах.
fn card_max_width(viewport_w: f32) -> f32 {
    (viewport_w - ANCHOR_RIGHT * 2.0).max(0.0)
}

/// Цвет тона из палитры — те же поля, что `Tone::color` в `anvil-ui`.
fn tone_color(palette: &Palette, tone: Tone) -> Rgba {
    match tone {
        Tone::Neutral => palette.weak,
        Tone::Accent => palette.accent_text,
        Tone::Success => palette.success,
        Tone::Warning => palette.warning,
        Tone::Danger => palette.danger,
    }
}

/// Значок тона — те же пары, что `Tone::icon` в `anvil-ui`.
fn tone_icon(tone: Tone) -> Icon {
    match tone {
        Tone::Neutral | Tone::Accent => Icon::Info,
        Tone::Success => Icon::Check,
        Tone::Warning | Tone::Danger => Icon::Warning,
    }
}

/// Роль объявления: ошибка — утверждающая живая область, остальные — вежливая.
fn tone_role(tone: Tone) -> Role {
    if tone == Tone::Danger { Role::Alert } else { Role::Status }
}

/// Слово тона для объявления на языке `lang`; нейтральный и акцентный тоны объявления не
/// несут — у них текста тоста достаточно. Слова собственные у тостов, не из словаря набора:
/// их интеграция позже может перенести в `lang.rs` вместе с остальными строками галереи.
fn tone_word(lang: Lang, tone: Tone) -> Option<&'static str> {
    match (lang, tone) {
        (_, Tone::Neutral | Tone::Accent) => None,
        (Lang::Ru, Tone::Success) => Some("Готово"),
        (Lang::En, Tone::Success) => Some("Done"),
        (Lang::Ru, Tone::Warning) => Some("Внимание"),
        (Lang::En, Tone::Warning) => Some("Warning"),
        (Lang::Ru, Tone::Danger) => Some("Ошибка"),
        (Lang::En, Tone::Danger) => Some("Error"),
    }
}

/// Имя для диктора: текст тоста, с префиксом тона там, где тон несёт смысл
/// («Ошибка: Сборка упала» / «Error: Build failed»).
fn announcement(lang: Lang, tone: Tone, text: &str) -> String {
    match tone_word(lang, tone) {
        Some(word) => format!("{word}: {text}"),
        None => text.to_owned(),
    }
}

/// Цвет GPUI из канала палитры (как `col` в остальных компонентах набора).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Слой тостов: стопка карточек справа внизу, старые выше, новые ближе к углу. Собирается из
/// снимка [`Toasts`] палитрой и языком вызова; сам по себе состояния не держит — время и
/// список живут в [`Toasts`] вида программы.
#[derive(IntoElement)]
pub struct ToastLayer {
    palette: Palette,
    lang: Lang,
    items: Vec<ToastItem>,
}

impl ToastLayer {
    /// Слой по стопке `toasts` сейчас: палитра обязательна на этапе компиляции, запасной
    /// темы нет. Истёкшие тосты снимок не берёт, даже если [`Toasts::tick`] ещё не звали.
    pub fn new(palette: Palette, lang: Lang, toasts: &Toasts) -> ToastLayer {
        let now = Instant::now();
        ToastLayer {
            palette,
            lang,
            items: toasts
                .items
                .iter()
                .filter(|item| !is_expired(now.duration_since(item.shown_at), item.life))
                .cloned()
                .collect(),
        }
    }

    /// Пустой слой: ничего не рисует и кадров не просит.
    pub fn empty(palette: Palette, lang: Lang) -> ToastLayer {
        ToastLayer { palette, lang, items: Vec::new() }
    }
}

impl RenderOnce for ToastLayer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let reduced = cx.reduce_motion();
        // Карточка не шире окна минус поля якоря с обеих сторон: длинный текст
        // переносится внутри карточки, а не вылезает за левый край окна.
        let viewport_w: f32 = window.viewport_size().width / sizes::px(1.0);
        let card_max_w = card_max_width(viewport_w);
        let now = Instant::now();
        let mut layer = div()
            .absolute()
            .right(sizes::px(ANCHOR_RIGHT))
            .bottom(sizes::px(ANCHOR_BOTTOM))
            .flex()
            .flex_col()
            .items_end()
            .gap(sizes::px(STACK_GAP));
        for item in &self.items {
            let age = now.duration_since(item.shown_at);
            if is_expired(age, item.life) {
                continue;
            }
            let announce = announcement(self.lang, item.tone, &item.text);
            debug_assert!(!announce.is_empty(), "тост без текста для объявления");
            let card = div()
                .max_w(sizes::px(card_max_w))
                .id(ElementId::from(format!("anvil-toast-{}", item.id.seq())))
                .role(tone_role(item.tone))
                .aria_label(announce)
                .flex()
                .items_center()
                .gap(sizes::px(sizes::GAP_X))
                .rounded(sizes::px(sizes::RADIUS_CARD))
                .border_1()
                .border_color(col(palette.border_strong))
                .bg(col(palette.card))
                .shadow(vec![palette.popup_shadow()])
                .px(sizes::px(sizes::BANNER_PAD_X))
                .py(sizes::px(sizes::BANNER_PAD_Y))
                .font(BODY.font())
                .text_size(BODY.size_px())
                .text_color(col(palette.text))
                .child(
                    div().flex_none().child(
                        tone_icon(item.tone)
                            .element(sizes::px(sizes::ICON_IN_CONTROL), col(tone_color(&palette, item.tone))),
                    ),
                )
                // min_w(0): без него flex-ряд не даёт тексту уже его строки, и
                // длинный тост вылезал бы за карточку вопреки max_w выше.
                .child(div().min_w(sizes::px(0.0)).child(item.text.clone()));
            // Анимация — только вход и уход, по одному разу и без повторов: GPUI просит
            // кадры, пока одноразовая анимация идёт, улеглась — кадров нет. При уменьшенном
            // движении GPUI сам дал бы конечное состояние, но ветка explicit: тост просто есть.
            match phase(age, item.life, reduced) {
                Phase::Entering => {
                    layer = layer.child(card.with_animation(
                        ElementId::from(format!("anvil-toast-{}-enter", item.id.seq())),
                        motion::animation(motion::ENTER, Curve::Out),
                        |this, delta| this.opacity(delta),
                    ));
                }
                Phase::Leaving => {
                    layer = layer.child(card.with_animation(
                        ElementId::from(format!("anvil-toast-{}-leave", item.id.seq())),
                        motion::animation(motion::GRAPH, Curve::In),
                        |this, delta| this.opacity(1.0 - delta),
                    ));
                }
                Phase::Visible => {
                    layer = layer.child(card);
                }
            }
        }
        layer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    /// Тост возрастом `age` относительно `now` — как если бы его показали `age` назад.
    fn item_at(id: u64, tone: Tone, life: Option<Duration>, now: Instant, age: Duration) -> ToastItem {
        ToastItem { id: ToastId(id), text: SharedString::from("Текст"), tone, shown_at: now - age, life }
    }

    fn toasts_with(items: Vec<ToastItem>) -> Toasts {
        let next = items.iter().map(|item| item.id.seq() + 1).max().unwrap_or(0);
        Toasts { items, next }
    }

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn lifetimes_default_custom_and_sticky() {
        let mut toasts = Toasts::new();
        let first = toasts.push("Сделано", Tone::Success).expect("текст есть");
        let custom = toasts.push_for("Долго", Tone::Neutral, Duration::from_secs(30)).expect("текст есть");
        let sticky = toasts.push_sticky("Держится", Tone::Warning).expect("текст есть");
        assert_eq!([first.seq(), custom.seq(), sticky.seq()], [0, 1, 2], "номера растут по выдаче");
        assert_eq!(toasts.items[0].life, Some(DEFAULT_LIFE));
        assert_eq!(toasts.items[1].life, Some(Duration::from_secs(30)));
        assert_eq!(toasts.items[2].life, None, "липкий без жизни");
        assert_eq!(toasts.len(), 3);
        assert!(!toasts.is_empty());
        assert_eq!(toasts.deadline(), Some(toasts.items[0].shown_at + DEFAULT_LIFE), "ближайшее истечение — первый");
    }

    #[test]
    fn empty_text_is_rejected() {
        let mut toasts = Toasts::new();
        assert_eq!(toasts.push("", Tone::Success), None);
        assert_eq!(toasts.push("   ", Tone::Danger), None, "объявлять нечего");
        assert_eq!(toasts.push_for("\t\n", Tone::Warning, Duration::from_secs(4)), None);
        assert_eq!(toasts.push_sticky("", Tone::Neutral), None);
        assert!(toasts.is_empty(), "пустых тостов в стопке нет");
        assert!(toasts.push("Есть текст", Tone::Neutral).is_some());
    }

    #[test]
    fn numbers_match_anvil_ui_and_style() {
        assert_eq!(DEFAULT_LIFE, Duration::from_secs(4), "жизнь 4 с, как LIFE в anvil-ui");
        assert_eq!(ANCHOR_RIGHT, 16.0, "якорь справа −16");
        assert_eq!(ANCHOR_BOTTOM, 48.0, "якорь снизу −48");
        assert_eq!(ANCHOR_BOTTOM, sizes::STATUS_BAR_H + 10.0, "строка состояния плюс 10");
        assert_eq!(STACK_GAP, 6.0, "зазор стопки 6");
        assert_eq!(fade_in(), motion::duration(motion::ENTER), "вход за ступень ENTER");
        assert_eq!(fade_out(), motion::duration(motion::GRAPH), "уход за последнюю ступень GRAPH");
        assert_eq!(sizes::RADIUS_CARD, 10.0, "радиус карточки уведомления");
        assert_eq!(sizes::BANNER_PAD_X, 14.0);
        assert_eq!(sizes::BANNER_PAD_Y, 10.0);
        assert_eq!(sizes::ICON_IN_CONTROL, 16.0, "значок тона 16");
        assert_eq!(BODY.size, 14.0, "текст тоста основной");
    }

    #[test]
    fn fade_enters_holds_and_leaves() {
        let life = Some(Duration::from_secs(4));
        assert_eq!(fade(Duration::ZERO, life, false), 0.0, "рождение прозрачно");
        assert!(fade(fade_in() / 4, life, false) > 0.5, "приход быстрый, как ease_out");
        assert_eq!(fade(fade_in(), life, false), 1.0, "к концу входа полностью виден");
        assert_eq!(fade(Duration::from_secs(2), life, false), 1.0, "в покое виден целиком");
        let leave_start = Duration::from_secs(4) - fade_out();
        assert!(
            fade(leave_start, life, false) > 0.99,
            "уход ещё не начался (кривая на границе — с плавающей точностью)"
        );
        let midway = fade(leave_start + fade_out() / 2, life, false);
        assert!(midway > 0.0 && midway < 0.5, "середина ухода: {midway}");
        assert_eq!(fade(Duration::from_secs(4), life, false), 0.0, "в момент истечения прозрачен");
        assert_eq!(fade(Duration::from_secs(9), life, false), 0.0, "после истечения — ноль");
        // Липкий: только вход, ухода нет никогда.
        assert_eq!(fade(Duration::from_secs(3600), None, false), 1.0);
        // Уменьшенное движение: просто есть — всегда 1 до самого истечения.
        for age in [Duration::ZERO, fade_in(), Duration::from_secs(2), Duration::from_secs(4)] {
            assert_eq!(fade(age, life, true), 1.0, "reduced, возраст {age:?}");
        }
    }

    #[test]
    fn fade_of_short_life_never_exceeds_one() {
        // Жизнь короче входа и ухода вместе: произведение долей не выходит за 0..=1 (как в anvil-ui),
        // на обоих концах жизни прозрачно.
        let life = Some(Duration::from_millis(200));
        assert_eq!(fade(Duration::ZERO, life, false), 0.0);
        for millis in (0..=200).step_by(10) {
            let value = fade(Duration::from_millis(millis), life, false);
            assert!((0.0..=1.0).contains(&value), "{millis} мс: {value}");
        }
        assert_eq!(fade(Duration::from_millis(200), life, false), 0.0);
    }

    #[test]
    fn phases_follow_age_and_reduced_motion_is_still() {
        let life = Some(Duration::from_secs(4));
        assert_eq!(phase(Duration::ZERO, life, false), Phase::Entering);
        assert_eq!(phase(fade_in(), life, false), Phase::Visible);
        assert_eq!(phase(Duration::from_secs(4) - fade_out(), life, false), Phase::Leaving);
        assert_eq!(phase(Duration::from_secs(2), None, false), Phase::Visible, "липкий не уходит");
        for age in [Duration::ZERO, fade_in(), Duration::from_secs(3), Duration::from_secs(4)] {
            assert_eq!(phase(age, life, true), Phase::Visible, "reduced: без фаз, возраст {age:?}");
        }
    }

    #[test]
    fn tick_prunes_only_expired() {
        let now = Instant::now();
        let mut toasts = toasts_with(vec![
            item_at(0, Tone::Success, Some(Duration::from_secs(4)), now, Duration::from_secs(2)),
            item_at(1, Tone::Danger, Some(Duration::from_secs(4)), now, Duration::from_secs(4)),
            item_at(2, Tone::Neutral, None, now, Duration::from_secs(3600)),
        ]);
        assert!(toasts.tick(now), "истёкший снят — нужна одна перерисовка");
        assert_eq!(toasts.items.iter().map(|i| i.id.seq()).collect::<Vec<_>>(), [0, 2], "живой и липкий остались");
        assert!(!toasts.tick(now), "дальше снимать некого — тишина");
        let later = now + Duration::from_secs(2);
        assert!(toasts.tick(later), "первый дошёл до 4 с");
        assert_eq!(toasts.len(), 1, "липкий не истекает никогда");
    }

    #[test]
    fn next_transition_is_the_nearest_boundary_or_none_at_rest() {
        let now = Instant::now();
        assert_eq!(Toasts::new().next_transition_in(now), None, "пусто — пробуждаться некому");
        // Покой: только липкие — пробудки нет, кадров в покое нет.
        let sticky = toasts_with(vec![item_at(0, Tone::Neutral, None, now, Duration::from_secs(5))]);
        assert_eq!(sticky.next_transition_in(now), None);
        assert_eq!(sticky.deadline(), None);
        // Один тост: ближайшая граница — начало ухода за fade_out() до истечения.
        let one =
            toasts_with(vec![item_at(0, Tone::Success, Some(Duration::from_secs(4)), now, Duration::from_secs(1))]);
        assert_eq!(one.next_transition_in(now), Some(Duration::from_secs(4) - fade_out() - Duration::from_secs(1)));
        // Внутри ухода следующая граница — само истечение.
        let leaving = toasts_with(vec![item_at(
            0,
            Tone::Success,
            Some(Duration::from_secs(4)),
            now,
            Duration::from_secs(4) - fade_out(),
        )]);
        assert_eq!(
            leaving.next_transition_in(now),
            Some(Duration::ZERO),
            "ровно на границе ухода пробудка немедленная: фаза переключится в Leaving при следующем кадре"
        );
        // Два тоста: ближайший из всех.
        let two = toasts_with(vec![
            item_at(0, Tone::Success, Some(Duration::from_secs(4)), now, Duration::from_secs(1)),
            item_at(1, Tone::Danger, Some(Duration::from_secs(30)), now, Duration::ZERO),
        ]);
        assert_eq!(two.next_transition_in(now), Some(Duration::from_secs(4) - fade_out() - Duration::from_secs(1)));
        // Истёкший, но не убранный tick-ом, — пробудка сразу.
        let stale =
            toasts_with(vec![item_at(0, Tone::Success, Some(Duration::from_secs(4)), now, Duration::from_secs(5))]);
        assert_eq!(stale.next_transition_in(now), Some(Duration::ZERO));
        assert_eq!(stale.deadline(), Some(now - Duration::from_secs(1)), "истечение в прошлом видно как есть");
    }

    #[test]
    fn dismiss_and_clear() {
        let mut toasts = Toasts::new();
        let a = toasts.push("А", Tone::Neutral).unwrap();
        let b = toasts.push_sticky("Б", Tone::Accent).unwrap();
        assert!(toasts.dismiss(a));
        assert!(!toasts.dismiss(a), "второй раз убирать нечего");
        assert_eq!(toasts.len(), 1);
        assert!(toasts.dismiss(b));
        assert!(toasts.is_empty());
        let _ = toasts.push("В", Tone::Warning);
        toasts.clear();
        assert!(toasts.is_empty());
        let after = toasts.push("Г", Tone::Success).unwrap();
        assert_eq!(after.seq(), 3, "номера не переиспользуются после очистки");
    }

    #[test]
    fn since_returns_only_fresh_live_toasts() {
        let now = Instant::now();
        let mut toasts = toasts_with(vec![
            item_at(0, Tone::Neutral, None, now, Duration::from_secs(60)),
            item_at(1, Tone::Success, Some(Duration::from_secs(3600)), now, Duration::from_secs(5)),
            item_at(2, Tone::Danger, Some(Duration::from_millis(1)), now, Duration::from_secs(5)),
        ]);
        toasts.items[1].text = SharedString::from("Свежий");
        toasts.items[2].text = SharedString::from("Мёртвый");
        let got = toasts.since(now - Duration::from_secs(10));
        assert_eq!(got, vec![(SharedString::from("Свежий"), Tone::Success)], "старый отсечён, истёкший отсечён");
        assert!(toasts.since(now + Duration::from_secs(10)).is_empty(), "будущее отсекает всё");
    }

    #[test]
    fn announcement_speaks_ru_and_en() {
        assert_eq!(announcement(Lang::Ru, Tone::Success, "Сохранено"), "Готово: Сохранено");
        assert_eq!(announcement(Lang::En, Tone::Success, "Saved"), "Done: Saved");
        assert_eq!(announcement(Lang::Ru, Tone::Warning, "Сочетание занято"), "Внимание: Сочетание занято");
        assert_eq!(announcement(Lang::En, Tone::Warning, "Shortcut taken"), "Warning: Shortcut taken");
        assert_eq!(announcement(Lang::Ru, Tone::Danger, "Сборка упала"), "Ошибка: Сборка упала");
        assert_eq!(announcement(Lang::En, Tone::Danger, "Build failed"), "Error: Build failed");
        assert_eq!(announcement(Lang::Ru, Tone::Neutral, "Версия 2"), "Версия 2", "нейтральный без префикса");
        assert_eq!(announcement(Lang::En, Tone::Accent, "Update ready"), "Update ready");
        for lang in Lang::ALL {
            for tone in [Tone::Neutral, Tone::Accent, Tone::Success, Tone::Warning, Tone::Danger] {
                assert!(!announcement(lang, tone, "Текст").is_empty(), "{lang:?} {tone:?}");
            }
        }
    }

    #[test]
    fn tone_maps_to_anvil_ui_color_icon_and_live_role() {
        for dark in [true, false] {
            for accent in Accent::ALL {
                let p = Palette::new(dark, accent);
                assert_eq!(tone_color(&p, Tone::Neutral), p.weak);
                assert_eq!(tone_color(&p, Tone::Accent), p.accent_text);
                assert_eq!(tone_color(&p, Tone::Success), p.success);
                assert_eq!(tone_color(&p, Tone::Warning), p.warning);
                assert_eq!(tone_color(&p, Tone::Danger), p.danger);
                // Текст тоста — text на card, значок тона — тон-цвет на card: обе пары держат 4.5:1.
                assert!(contrast(p.text, p.card) >= 4.5, "текст на карточке / {}", accent.name);
                for tone in [Tone::Success, Tone::Warning, Tone::Danger] {
                    assert!(contrast(tone_color(&p, tone), p.card) >= 4.5, "{tone:?} / {}", accent.name);
                }
            }
        }
        assert_eq!(tone_icon(Tone::Neutral), Icon::Info);
        assert_eq!(tone_icon(Tone::Accent), Icon::Info);
        assert_eq!(tone_icon(Tone::Success), Icon::Check);
        assert_eq!(tone_icon(Tone::Warning), Icon::Warning);
        assert_eq!(tone_icon(Tone::Danger), Icon::Warning);
        assert_eq!(tone_role(Tone::Danger), Role::Alert, "ошибка объявляется утверждающе");
        for tone in [Tone::Neutral, Tone::Accent, Tone::Success, Tone::Warning] {
            assert_eq!(tone_role(tone), Role::Status, "{tone:?} — вежливо");
        }
    }

    // Числа тени держит единственный тест в palette.rs (`popup_shadow_matches_style`).

    #[test]
    fn card_never_wider_than_window_minus_anchors() {
        assert_eq!(card_max_width(1440.0), 1440.0 - 32.0);
        assert_eq!(card_max_width(1040.0), 1040.0 - 32.0, "минимальное окно Anvil");
        assert_eq!(card_max_width(20.0), 0.0, "крошечное окно — без отрицательной ширины");
    }

    #[test]
    fn palette_is_mandatory_and_expired_items_skip_the_layer() {
        let light = Palette::new(false, Accent::BLUE);
        let now = Instant::now();
        let mut toasts = toasts_with(vec![
            item_at(0, Tone::Success, Some(Duration::from_secs(4)), now, Duration::ZERO),
            item_at(1, Tone::Danger, Some(Duration::from_secs(4)), now, Duration::from_secs(9)),
            item_at(2, Tone::Neutral, None, now, Duration::from_secs(3600)),
        ]);
        toasts.items[0].text = SharedString::from("Живой");
        let layer = ToastLayer::new(light, Lang::Ru, &toasts);
        assert!(!layer.palette.dark, "переданная светлая палитра осталась как есть");
        assert_eq!(layer.items.len(), 2, "истёкший в слой не попал, липкий попал");
        assert_eq!(layer.items[0].text.as_ref(), "Живой");
        let via_method = toasts.layer(light, Lang::En);
        assert_eq!(via_method.items.len(), layer.items.len());
        assert_eq!(via_method.lang, Lang::En);
        assert!(ToastLayer::empty(light, Lang::Ru).items.is_empty());
        assert!(Toasts::new().layer(light, Lang::Ru).items.is_empty(), "пустая стопка — пустой слой, без кадров");
    }
}
