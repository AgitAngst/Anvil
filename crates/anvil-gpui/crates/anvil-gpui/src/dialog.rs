//! Диалоги набора: [`Dialog`] (окно поверх затемнения), [`ConfirmDialog`]
//! (подтверждение с пунктами «что произойдёт») и [`PromptDialog`] (ввод в
//! диалоге) — аналоги `chrome::dialog`, `widgets::confirm` и нового `prompt`
//! из `anvil-ui` (`docs/GPUI-KIT.md` §6 п. 8, задача 3.8).
//!
//! Числа и цвета — те же, что в egui-наборе и в `docs/STYLE.md`: диалог —
//! карточка [`Palette::card`] с рамкой `border`, радиусом
//! [`sizes::RADIUS_WINDOW`] (12) и глубокой тенью окна (сдвиг 12, размытие 36,
//! чёрный 140/255 в тёмной теме и 45/255 в светлой — своя тень диалога из
//! §2.1 `STYLE.md`, у всплывающего слоя набора она мельче); затемнение —
//! чёрный 150/255 в тёмной и 90/255 в светлой; заголовок диалога 17
//! полужирным ([`Title::dialog`]); обычный диалог — поля 20 / 12 / 14 / 18,
//! подтверждение — по 20 со всех сторон. Ширина обычного диалога — параметр
//! вызывающего (как в egui), не уже 220 и не шире окна минус 32; высота
//! прокручиваемой части — как `ScrollArea` в egui-`dialog` (высота окна
//! минус 64, не ниже 160, минус 80 на шапку). Подтверждение — те же 420
//! внутренней ширины, что в egui (с полями — 460 снаружи). Появление — за
//! ступень [`motion::STATE`] (180 мс, приход), уход — за [`motion::LEAVE`]
//! (120 мс, уход); при уменьшенном движении обе фазы мгновенны.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): панель несёт роль
//! ([`Role::Dialog`], опасное подтверждение — [`Role::AlertDialog`]), `id` и
//! имя-аргумент конструктора (заголовок); крестик — [`IconButton`] с именем
//! «Закрыть», кнопки подтверждения и отмены — [`Button`] с обязательными
//! именами. Создать диалог без имени нельзя. Ограничения GPUI 0.3.0: у `Div`
//! нет `aria-labelledby` и сеттера модальности — имя диалога ставится
//! напрямую (заголовок внутри при этом — отдельный узел `Heading` с тем же
//! текстом), а модальность держат поведение и фокус, а не флаг дерева.
//!
//! Модальность. Затемнение во всю клиентскую область перекрывает фон
//! ([`InteractiveElement::occlude`]: мышь под ним не ходит), щелчок мимо
//! панели — отмена ([`InteractiveElement::on_mouse_down_out`]). Клавиатура:
//! Esc — отмена, Tab/Shift+Tab не выходит из диалога (ловушка ниже), в
//! `prompt` Enter в поле — подтверждение. Фокус при открытии уходит в диалог
//! (начальный элемент задаёт конструктор вида: у подтверждения это «Отмена» —
//! безопасный выбор для опасного действия, у `prompt` — поле, у обычного
//! диалога — крестик или свой), при закрытии возвращается на элемент,
//! который был сфокусирован до открытия. Ручки фокуса хранит состояние вида
//! программы ([`crate::a11y::tab_stop_handle`]), как у кнопок.
//!
//! Ловушка Tab честно: в GPUI 0.3.0 действие `FocusNext`/`FocusPrev`
//! срабатывает *до* слушателей `on_key_down` и останавливает
//! распространение, поэтому панель шаг поправить не может. Ловушку держит
//! перехватчик клавиш приложения ([`install_key_guard`], ставится один раз
//! на состояние диалога, подписку хранит вид): он бежит раньше действий,
//! сам шагает по циклу (сначала — текущий фокус, без утечки на фон) и
//! останавливает клавишу. Тот же перехватчик держит Esc, Enter в поле
//! prompt и блокирует фону остальные сочетания, пока диалог открыт.
//! Контракт вызывающего: цикл обязан перечислить все остановки Tab внутри
//! диалога по порядку дерева, диалог рисуется последним слоем окна, а
//! перехватчик установлен. Обработчик панели оставлен запасом только для
//! Esc/Enter — Tab там не разбирается в отсутствие перехватчика.
//! Сочетаниям вида как прежде отвечает [`DialogState::is_open`].
//!
//! Двойное подтверждение исключает [`DialogState`]: первое нажатие
//! (клик, Enter/Space, Invoke или Esc) забирает ответ, повторные в том же
//! открытии игнорируются — в том числе второе нажатие до перерисовки и
//! повтор Enter при удержанной клавише. Пока идёт работа
//! ([`DialogState::set_busy`] из обработчика подтверждения), все кнопки
//! диалога недоступны, Esc и щелчок мимо молчат (правило вида: работу не
//! прерывают молча); после неудачи вызывающий зовёт
//! [`DialogState::reset_answer`] (диалог можно подтвердить снова), после
//! успеха — [`DialogState::complete`] (фокус возвращается сразу).
//!
//! Уход — фаза состояния, а не снятие с экрана вызывающим: ответ получен,
//! диалог ещё рисуется за [`motion::LEAVE`] ([`DialogState::is_closing`]),
//! кнопки инертны, Esc/щелчок мимо и фон молчат, фокус ещё внутри. Один
//! таймер ядра ждёт ступень и завершает уход (фокус — инициатору, если
//! обработчик его не двигал); поколение открытия в таймере защищает от
//! устаревшего срабатывания при повторном открытии. При уменьшенном
//! движении уход мгновенный в том же нажатии. Вызывающий рисует диалог,
//! пока включён его показ ИЛИ состояние открыто (фаза ухода входит в
//! открытость): иначе фаза не успеет проиграть.
//!
//! `prompt`: поле передаёт вызывающий ([`PromptDialog::input`]) вместе с
//! его ручкой фокуса — готовый `TextInput` набора диалог не копирует, а
//! вставляет сущностью. Диалог даёт вокруг него остальную механику:
//! начальный фокус в поле, Enter-подтверждение ровно один раз только из
//! поля, только при [`PromptDialog::can_submit`] и только вне
//! IME-композиции ([`PromptDialog::composing_probe`] спрашивает поле в
//! момент клавиши; во время композиции Enter и Esc достаются ей, а не
//! диалогу). Свой `on_submit` на поле при этом не вешают: путь
//! подтверждения один — диалог, иначе Enter сработает дважды.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod dialog;
//! pub use dialog::{ConfirmDialog, Dialog, DialogState, PromptDialog};
//!
//! // в состоянии вида программы:
//! // show_dialog: bool = false
//! // dialog_state: DialogState = DialogState::new()
//! // focus_close/focus_cancel/focus_confirm: FocusHandle = tab_stop_handle(cx)  // один раз
//!
//! // открыть (из обработчика, где есть window и cx):
//! self.dialog_state.open(window, cx);
//! self.show_dialog = true;
//! cx.notify();
//!
//! // отрисовка — последним слоем окна, когда show_dialog:
//! ConfirmDialog::new(palette, lang, "anvil-delete", tr(lang, "Удалить проект?"), tr(lang, "Удалить"), true)
//!     .state(self.dialog_state.clone())
//!     .lines([tr(lang, "Проект будет удалён…")])
//!     .focus_close(self.focus_close.clone())
//!     .focus_cancel(self.focus_cancel.clone())
//!     .focus_confirm(self.focus_confirm.clone())
//!     .on_cancel(cx, |this, _w, cx| { this.show_dialog = false; cx.notify(); })
//!     .on_confirm(cx, |this, _w, cx| { this.show_dialog = false; this.delete_project(cx); cx.notify(); })
//! ```
//!
//! Отрисовка в сниппете выше — по флагу показа; при подключении условие то
//! же плюс фаза ухода: `if self.show_dialog || self.dialog_state.is_open()`.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnimationExt, AnyElement, App, ClickEvent, Context, ElementId, FocusHandle, KeyDownEvent, Rgba, Role, SharedString,
    Window, div,
};

use crate::buttons::{Button, IconButton};
use crate::icons::Icon;
use crate::lang::{Lang, tr};
use crate::motion::{self, Curve};
use crate::palette::Palette;
use crate::sizes;
use crate::text::Title;
use crate::types::Kind;
use crate::typography::BODY;

/// Наименьшая ширина диалога, px: как `max(220.0)` в `chrome::dialog`.
pub const MIN_W: f32 = 220.0;
/// Поле от краёв окна при расчёте ширины, px: диалог не шире окна минус 32.
pub const VIEWPORT_MARGIN: f32 = 32.0;
/// Поле от краёв окна при расчёте высоты, px: не выше окна минус 64.
pub const HEIGHT_MARGIN: f32 = 64.0;
/// Внутренняя ширина подтверждения, px: как `ui.set_width(420.0)` в egui-`confirm`.
pub const CONFIRM_CONTENT_W: f32 = 420.0;
/// Наружная ширина подтверждения, px: внутренняя плюс поля по 20 с двух сторон.
pub const CONFIRM_OUTER_W: f32 = CONFIRM_CONTENT_W + sizes::DIALOG_PAD * 2.0;

/// Шищина диалога по окну: параметр вызывающего, но не уже [`MIN_W`] и не
/// шире окна минус [`VIEWPORT_MARGIN`] (как `width.min(screen - 32).max(220)`
/// в egui-`dialog`).
fn clamp_width(desired: f32, viewport_w: f32) -> f32 {
    desired.min(viewport_w - VIEWPORT_MARGIN).max(MIN_W)
}

/// Высота прокручиваемой части по высоте окна: `(окно − 64, не ниже 160) − 80`
/// (как `max_height` и `ScrollArea` в egui-`dialog`), не ниже нуля.
fn scroll_max_h(viewport_h: f32) -> f32 {
    let total = (viewport_h - HEIGHT_MARGIN).max(160.0);
    (total - 80.0).max(0.0)
}

/// Прозрачность затемнения под диалогом: чёрный 150/255 в тёмной теме и
/// 90/255 в светлой, как `backdrop_color` в egui-наборе.
fn backdrop_alpha(dark: bool) -> f32 {
    if dark { 150.0 / 255.0 } else { 90.0 / 255.0 }
}

/// Тень окна диалога (`window_shadow` из `docs/STYLE.md` §2.1): сдвиг вниз
/// 12, размытие 36, чёрный 140/255 в тёмной теме и 45/255 в светлой. Глубже
/// [`Palette::popup_shadow`] всплывающего слоя — диалог старше меню и тостов.
fn window_shadow(palette: &Palette) -> gpui::BoxShadow {
    let alpha = if palette.dark { 140.0 } else { 45.0 } / 255.0;
    gpui::BoxShadow {
        color: Rgba { r: 0.0, g: 0.0, b: 0.0, a: alpha }.into(),
        offset: gpui::point(gpui::px(0.0), gpui::px(12.0)),
        blur_radius: gpui::px(36.0),
        spread_radius: gpui::px(0.0),
        inset: false,
    }
}

/// Куда уводит ловушка Tab после того, как GPUI уже сделал шаг фокуса:
/// фокус внутри цикла (`Some`) — шаг верный, трогать нечего; фокус снаружи
/// (`None`, шаг ушёл в фон) — на первый элемент вперёд или последний назад.
/// Пустой цикл — хода нет.
fn trap_wrap(focused_inside: Option<usize>, count: usize, backwards: bool) -> Option<usize> {
    if count == 0 || focused_inside.is_some() {
        return None;
    }
    Some(if backwards { count - 1 } else { 0 })
}

/// Оставить из пар «ручка, недоступна» только доступные ручки по порядку.
fn enabled_options<T: Clone>(items: &[(Option<T>, bool)]) -> Vec<T> {
    items.iter().filter(|(_, disabled)| !disabled).filter_map(|(handle, _)| handle.clone()).collect()
}

/// Клавиша, которую диалог разбирает сам.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DialogKey {
    Escape,
    Tab { backwards: bool },
    Enter,
    Other,
}

/// Разобрать клавишу GPUI по именам платформы (`escape`/`tab`/`enter`).
fn classify_key(key: &str, shift: bool) -> DialogKey {
    match key {
        "escape" => DialogKey::Escape,
        "tab" => DialogKey::Tab { backwards: shift },
        "enter" => DialogKey::Enter,
        _ => DialogKey::Other,
    }
}

/// Готово ли поле `prompt` к подтверждению: непустой текст без краевых
/// пробелов. Проверку помощник не навязывает — вызывающий решает сам и
/// результат отдаёт в [`PromptDialog::can_submit`].
pub fn prompt_text_ready(text: &str) -> bool {
    !text.trim().is_empty()
}

/// Цвет GPUI из канала палитры (как `col` в остальных компонентах набора).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Состояние открытого диалога: кто держал фокус до него (туда фокус и
/// вернётся), получен ли ответ, идёт ли работа. Живёт в состоянии вида
/// программы, диалогу передаётся клоном — ядро одно, поэтому защита от
/// двойного подтверждения держится между кадрами, а не внутри одного
/// кадра рендера.
#[derive(Clone, Default)]
pub struct DialogState {
    inner: Rc<RefCell<Inner>>,
}

#[derive(Default)]
struct Inner {
    active: bool,
    answered: bool,
    busy: bool,
    pending_initial: bool,
    /// Идёт уход за [`motion::LEAVE`]: ответ уже получен, диалог ещё на
    /// экране и модален, повторные ответы и фон молчат.
    closing: bool,
    /// Снимок клавишной обвязки последнего рендера — его читает
    /// [`install_key_guard`] в момент клавиши.
    keys: Option<KeySnapshot>,
    /// Вернуть ли фокус запомненному элементу, когда уход кончится
    /// (обработчик ответа фокус сам не двигал).
    restore_on_finalize: bool,
    return_focus: Option<FocusHandle>,
    generation: u64,
}

impl DialogState {
    /// Закрытое состояние: ответов нет, фокус не запомнен.
    pub fn new() -> DialogState {
        DialogState::default()
    }

    /// Открыть диалог: запомнить сфокусированный элемент (фокус вернётся
    /// на него при закрытии), сбросить ответ и занятость, попросить первый
    /// рендер поставить начальный фокус. Звать из обработчика, где есть
    /// `window` и `cx`, до того как диалог появится на экране.
    pub fn open(&self, window: &mut Window, cx: &mut App) {
        let return_focus = window.focused(cx);
        self.activate(return_focus);
    }

    fn activate(&self, return_focus: Option<FocusHandle>) {
        let mut inner = self.inner.borrow_mut();
        inner.active = true;
        inner.answered = false;
        inner.busy = false;
        inner.pending_initial = true;
        inner.closing = false;
        inner.restore_on_finalize = false;
        inner.return_focus = return_focus;
        inner.generation = inner.generation.wrapping_add(1);
    }

    /// Открыт ли диалог сейчас. Этим видом отвечают глобальные сочетания и
    /// фон, пока диалог на экране: [`DialogState::is_open`] равен `true` —
    /// фоновое действие не выполнять.
    pub fn is_open(&self) -> bool {
        self.inner.borrow().active
    }

    /// Идёт ли подтверждённая работа: кнопки недоступны, отмена молчит.
    pub fn is_busy(&self) -> bool {
        self.inner.borrow().busy
    }

    /// Отметить подтверждённую работу идущей (или кончившейся неудачей —
    /// тогда лучше [`DialogState::reset_answer`], он и занятость снимает,
    /// и ответ отпускает).
    pub fn set_busy(&self, busy: bool) {
        self.inner.borrow_mut().busy = busy;
    }

    /// Работа упала, диалог остался на экране: снова разрешить ответ
    /// (подтверждение и отмену) и снять занятость.
    pub fn reset_answer(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.answered = false;
        inner.busy = false;
        inner.closing = false;
        inner.restore_on_finalize = false;
    }

    /// Идёт уход диалога ([`motion::LEAVE`]): диалог ещё на экране, ответ
    /// уже получен — кнопки инертны, Esc и щелчок мимо молчат, фон по
    /// [`DialogState::is_open`] по-прежнему закрыт. Рендерить диалог стоит,
    /// пока это `true` (или пока показ включён вызывающим).
    pub fn is_closing(&self) -> bool {
        self.inner.borrow().closing
    }

    /// Завершить диалог извне (работа кончилась успешно в фоне, диалог
    /// закрывают программно): снять состояние и вернуть фокус на элемент,
    /// запомненный в [`DialogState::open`].
    pub fn complete(&self, window: &mut Window, cx: &mut App) {
        let return_focus = self.deactivate();
        if let Some(handle) = return_focus {
            handle.focus(window, cx);
        }
    }

    /// Снять активное состояние, вернув запомненный фокус.
    fn deactivate(&self) -> Option<FocusHandle> {
        let mut inner = self.inner.borrow_mut();
        inner.active = false;
        inner.answered = false;
        inner.busy = false;
        inner.pending_initial = false;
        inner.closing = false;
        inner.restore_on_finalize = false;
        inner.return_focus.take()
    }

    /// Забрать единственный ответ этого открытия. `false` — ответ уже был,
    /// диалог не открыт или идёт работа: вызывать обработчик нельзя.
    fn try_claim(&self) -> bool {
        let mut inner = self.inner.borrow_mut();
        if !inner.active || inner.answered || inner.busy {
            return false;
        }
        inner.answered = true;
        true
    }

    /// Просят ли первый рендер поставить начальный фокус (ставит ровно
    /// один раз после [`DialogState::open`]).
    fn take_initial_pending(&self) -> bool {
        let mut inner = self.inner.borrow_mut();
        let pending = inner.pending_initial;
        inner.pending_initial = false;
        pending
    }

    /// Сколько раз диалог открывали: анимация появления ключется этим
    /// номером, чтобы повторное открытие играло снова.
    fn generation(&self) -> u64 {
        self.inner.borrow().generation
    }

    /// Опубликовать клавишную обвязку свежего рендера для
    /// [`install_key_guard`]: цикл, ядра и правила prompt.
    fn publish_keys(&self, keys: KeySnapshot) {
        self.inner.borrow_mut().keys = Some(keys);
    }

    fn keys_snapshot(&self) -> Option<KeySnapshot> {
        self.inner.borrow().keys.clone()
    }

    /// Закрыть после обработчика ответа: если фокус обработчик не двигал
    /// (он всё ещё там, где был до него), вернуть запомненный; если
    /// обработчик сам увёл фокус куда нужно — не мешать.
    fn finish(&self, before: Option<FocusHandle>, window: &mut Window, cx: &mut App) {
        let return_focus = self.deactivate();
        if window.focused(cx) == before
            && let Some(handle) = return_focus
        {
            handle.focus(window, cx);
        }
    }

    /// Начать уход после обработчика ответа: вернуть поколение открытия
    /// для таймера. `None` — диалог уже закрыт обработчиком
    /// ([`DialogState::complete`]), занят или уход уже идёт.
    fn begin_close(&self, before: Option<FocusHandle>, window: &mut Window, cx: &mut App) -> Option<u64> {
        self.begin_close_inner(window.focused(cx) != before)
    }

    fn begin_close_inner(&self, focus_moved: bool) -> Option<u64> {
        let mut inner = self.inner.borrow_mut();
        if !inner.active || inner.busy || inner.closing {
            return None;
        }
        inner.closing = true;
        inner.restore_on_finalize = !focus_moved;
        Some(inner.generation)
    }

    /// Уход отменён: обработчик отметил работу занятой и диалог остался.
    fn cancel_closing(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.closing = false;
        inner.restore_on_finalize = false;
    }

    /// Кончить уход поколения `generation`: снять состояние и, если
    /// обработчик фокус не двигал, вернуть его инициатору. `false` —
    /// таймер устарел (диалог успели переоткрыть): трогать нечего.
    fn finalize_close(&self, generation: u64, window: &mut Window, cx: &mut App) -> bool {
        match self.finalize_close_inner(generation) {
            Some(Some(handle)) => {
                handle.focus(window, cx);
                true
            }
            Some(None) => true,
            None => false,
        }
    }

    fn finalize_close_inner(&self, generation: u64) -> Option<Option<FocusHandle>> {
        {
            let inner = self.inner.borrow();
            if !inner.closing || inner.generation != generation {
                return None;
            }
        }
        let restore = self.inner.borrow().restore_on_finalize;
        let return_focus = self.deactivate();
        Some(if restore { return_focus } else { None })
    }
}

/// Ядро обработчика диалога: событие клика ему не нужно (мышь, клавиши и
/// Invoke для программы одинаковы), и оно само держит защиту от повторов
/// и возврат фокуса.
type Core = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

type DirectHandler<V> = Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

/// Пара путей к одному обработчику диалога. `core` зовут панель и
/// перехватчик клавиш (вида у них нет — путь через `cx.listener`); кнопка
/// зовёт `direct` напрямую из своего обработчика. Второй путь обязателен:
/// кнопка уже внутри listener-обновления вида, и повторный `update` того
/// же вида из ядра паникует («already being updated») — проверено стендом.
struct HandlerEntry<V> {
    core: Core,
    direct: DirectHandler<V>,
}

/// Обернуть обработчик вида вызывающего в ядро диалога: первый ответ
/// забирает [`DialogState`], повторные тихие; после обработчика фокус
/// возвращается, если обработчик его не двигал и работа не идёт.
fn core_for<V>(
    cx: &Context<V>,
    state: DialogState,
    handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> HandlerEntry<V>
where
    V: 'static,
{
    let handler = Rc::new(RefCell::new(handler));
    let direct: DirectHandler<V> = {
        let handler = Rc::clone(&handler);
        let state = state.clone();
        Rc::new(move |view: &mut V, window: &mut Window, cx: &mut Context<V>| {
            if !state.try_claim() {
                return;
            }
            let before = window.focused(cx);
            handler.borrow_mut()(view, window, cx);
            if state.is_busy() {
                // Работа идёт: диалог остаётся, уход не начинается.
                state.cancel_closing();
                return;
            }
            if cx.reduce_motion() {
                // «Меньше движения»: уход мгновенный, как раньше.
                state.finish(before, window, cx);
                return;
            }
            // Уход за LEAVE: один таймер на это закрытие. Поколение в замыкании
            // защищает от устаревшего срабатывания: переоткрытый диалог за это
            // время таймер старого закрытия не тронет (поколения разные,
            // `closing` у нового открытия сброшен).
            if let Some(generation) = state.begin_close(before, window, cx) {
                let timer_state = state.clone();
                // AsyncApp без окна: финал ухода зовётся через его ручку окна.
                let handle = window.window_handle();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(motion::duration(motion::LEAVE)).await;
                    let _ = cx.update_window(handle, |_root, window, app| {
                        timer_state.finalize_close(generation, window, app);
                    });
                    let _ = this.update(cx, |_view, cx| cx.notify());
                })
                .detach();
            }
        })
    };
    let direct_for_core = Rc::clone(&direct);
    let core = cx.listener(move |view, _event, window, cx| {
        direct_for_core(view, window, cx);
    });
    HandlerEntry { core: Rc::new(core), direct }
}

/// Обработчик кнопки: прямой путь ядра без повторного обновления вида
/// (кнопка уже внутри listener-обновления — см. [`HandlerEntry`]).
fn delegated<V>(direct: DirectHandler<V>) -> impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static
where
    V: 'static,
{
    move |view, window, cx| direct(view, window, cx)
}

/// Общий каркас диалога: палитра обязательна в конструкторе, запасной темы
/// нет; имя — обязательный аргумент, подпись заголовка по умолчанию — оно.
struct Shell {
    palette: Palette,
    lang: Lang,
    id: ElementId,
    name: SharedString,
    title: SharedString,
    width: f32,
    state: DialogState,
    container_focus: Option<FocusHandle>,
}

impl Shell {
    fn new(palette: Palette, lang: Lang, id: ElementId, name: SharedString, width: f32) -> Shell {
        assert!(!name.is_empty(), "диалог без имени для диктора");
        assert!(width > 0.0 && width.is_finite(), "ширина диалога {width}");
        Shell { palette, lang, id, title: name.clone(), name, width, state: DialogState::new(), container_focus: None }
    }

    /// Производный `id` узла внутри диалога (заголовок, кнопки, прокрутка):
    /// стабилен между кадрами, пока стабилен `id` диалога.
    fn derived_id(&self, suffix: &str) -> ElementId {
        ElementId::from(format!("{}-{suffix}", self.id))
    }
}

/// Что оболочка рисует вокруг тела и подвала: кнопки и ядра собирает
/// конструктор вида диалога, оболочка даёт затемнение, панель, ловушку
/// клавиатуры и анимацию появления.
struct ShellRender {
    role: Role,
    /// Поля панели (слева, справа, сверху, снизу), px.
    padding: (f32, f32, f32, f32),
    close: Option<AnyElement>,
    body: AnyElement,
    footer: Option<AnyElement>,
    /// Все остановки Tab внутри диалога по порядку дерева, доступные.
    cycle: Vec<FocusHandle>,
    initial: Option<FocusHandle>,
    cancel: Option<Core>,
    confirm: Option<Core>,
    input_focus: Option<FocusHandle>,
    enter_confirms: bool,
    can_submit: bool,
    composing_probe: Option<ComposingProbe>,
}

fn render_shell(shell: Shell, render: ShellRender, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let palette = shell.palette;
    let reduced = cx.reduce_motion();
    let viewport_w: f32 = window.viewport_size().width / sizes::px(1.0);
    let viewport_h: f32 = window.viewport_size().height / sizes::px(1.0);

    if shell.state.take_initial_pending()
        && let Some(handle) = &render.initial
    {
        handle.focus(window, cx);
    }
    // Клавишная обвязка этого рендера — перехватчику ([`install_key_guard`]).
    shell.state.publish_keys(KeySnapshot {
        cycle: render.cycle.clone(),
        cancel: render.cancel.clone(),
        confirm: render.confirm.clone(),
        input_focus: render.input_focus.clone(),
        enter_confirms: render.enter_confirms,
        can_submit: render.can_submit,
        composing_probe: render.composing_probe.clone(),
    });

    let title_id = shell.derived_id("title");
    let scroll_id = shell.derived_id("scroll");
    let backdrop_id = shell.derived_id("backdrop");

    let mut header = div().flex().flex_row().items_center().justify_between().gap(sizes::px(sizes::GAP_X));
    header = header.child(Title::dialog_at(palette, title_id, shell.name.clone()).label(shell.title.clone()));
    if let Some(close) = render.close {
        header = header.child(close);
    }

    let mut column = div().flex().flex_col().gap(sizes::px(sizes::GAP_Y)).child(header).child(
        div()
            .id(scroll_id)
            .overflow_y_scroll()
            .max_h(sizes::px(scroll_max_h(viewport_h)))
            .flex()
            .flex_col()
            .child(render.body),
    );
    if let Some(footer) = render.footer {
        column = column.child(footer);
    }

    let cycle = Rc::new(render.cycle);
    let cancel = render.cancel.clone();
    let confirm = render.confirm.clone();
    let input_focus = render.input_focus;
    let enter_confirms = render.enter_confirms;
    let can_submit = render.can_submit;
    let composing_probe = render.composing_probe;

    let (pad_l, pad_r, pad_t, pad_b) = render.padding;
    let mut panel = div()
        .id(shell.id.clone())
        .role(render.role)
        .aria_label(shell.name.clone())
        .w(sizes::px(clamp_width(shell.width, viewport_w)))
        .max_h(sizes::px((viewport_h - HEIGHT_MARGIN).max(160.0)))
        .flex()
        .flex_col()
        .pl(sizes::px(pad_l))
        .pr(sizes::px(pad_r))
        .pt(sizes::px(pad_t))
        .pb(sizes::px(pad_b))
        .rounded(sizes::px(sizes::RADIUS_WINDOW))
        .border_1()
        .border_color(col(palette.border))
        .bg(col(palette.card))
        .shadow(vec![window_shadow(&palette)])
        .child(column);
    if let Some(handle) = &shell.container_focus {
        panel = panel
            .focusable()
            .track_focus(handle)
            .focus_visible(move |style| style.border_2().border_color(col(palette.accent_text)));
    }
    // Щелчок мимо панели — отмена; ядро само молчит при занятости и повторе.
    let cancel_out = cancel.clone();
    panel = panel.on_mouse_down_out(move |_event, window, cx| {
        if let Some(core) = &cancel_out {
            core(&ClickEvent::default(), window, cx);
        }
        cx.stop_propagation();
    });
    // Клавиатура внутри модального окна: Esc — отмена, Tab — ловушка,
    // Enter в поле prompt — подтверждение; прочее окно наружу не выходит
    // (кроме ввода в поле, которому клавиши нужны как есть).
    let cancel_key = cancel.clone();
    panel = panel.on_key_down(move |event: &KeyDownEvent, window, cx| {
        let keys = KeyContext {
            cancel: &cancel_key,
            confirm: &confirm,
            cycle: &cycle,
            input_focus: input_focus.as_ref(),
            enter_confirms,
            can_submit,
            composing_probe: composing_probe.as_ref(),
        };
        classify(event, &keys, window, cx);
    });

    // Приход — STATE наружу, уход — LEAVE внутрь; ключ анимации несёт фазу
    // и поколение открытия, чтобы повторное открытие играло приход заново.
    let panel: AnyElement = if reduced {
        panel.into_any_element()
    } else if shell.state.is_closing() {
        let anim_id = ElementId::from(format!("{}-leave-{}", shell.derived_id("panel"), shell.state.generation()));
        panel
            .with_animation(anim_id, motion::animation(motion::LEAVE, Curve::In), |this, delta| {
                this.opacity(1.0 - delta)
            })
            .into_any_element()
    } else {
        let anim_id = ElementId::from(format!("{}-enter-{}", shell.derived_id("panel"), shell.state.generation()));
        panel
            .with_animation(anim_id, motion::animation(motion::STATE, Curve::Out), |this, delta| this.opacity(delta))
            .into_any_element()
    };

    div()
        .id(backdrop_id)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(col(Rgba { r: 0.0, g: 0.0, b: 0.0, a: backdrop_alpha(palette.dark) }))
        .occlude()
        .child(panel)
}

/// Спрашивает ли поле сейчас IME-композицию (marked text): зовётся в
/// момент клавиши, не при рендере, — состояние композиции к этому моменту
/// уже актуально, а обновлять сущность поля при рендере нельзя.
type ComposingProbe = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

/// Можно ли подтвердить `prompt` клавишей Enter: диалог так устроен,
/// поле сфокусировано, сейчас можно подтвердить и НЕ идёт IME-композиция.
/// Во время композиции Enter сначала завершает композицию платформы —
/// подтверждением диалога он быть не должен.
fn prompt_enter_allowed(enter_confirms: bool, can_submit: bool, typing_in_field: bool, composing: bool) -> bool {
    enter_confirms && can_submit && typing_in_field && !composing
}

/// Отменяет ли Esc диалог: во время композиции в поле Esc сначала отменяет
/// саму композицию, а не диалог.
fn prompt_escape_cancels(typing_in_field: bool, composing: bool) -> bool {
    !(typing_in_field && composing)
}

/// Снимок клавишной обвязки диалога: то, что ставит рендер и читает
/// перехватчик клавиш ([`install_key_guard`]) в момент нажатия.
#[derive(Clone)]
struct KeySnapshot {
    cycle: Vec<FocusHandle>,
    cancel: Option<Core>,
    confirm: Option<Core>,
    input_focus: Option<FocusHandle>,
    enter_confirms: bool,
    can_submit: bool,
    composing_probe: Option<ComposingProbe>,
}

/// Следующая остановка цикла ДО того, как действие Tab увезло фокус:
/// `focused` — индекс текущего фокуса в цикле (`None` — фокус вне цикла).
/// Вперёд — следующий по кругу, назад — предыдущий; вне цикла — первый
/// (вперёд) или последний (назад). Пустой цикл — хода нет.
fn trap_step(focused: Option<usize>, count: usize, backwards: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match focused.filter(|index| *index < count) {
        Some(index) if backwards => Some((index + count - 1) % count),
        Some(index) => Some((index + 1) % count),
        None => Some(if backwards { count - 1 } else { 0 }),
    }
}

/// Поставить перехватчик клавиш модального диалога на всё приложение:
/// вернуть подписку, держать её в состоянии вида, пока диалог может
/// открываться. Перехватчик бежит *до* действий клавиш, поэтому ловушка
/// Tab честная: фокус ещё не шагнул, шаг делает перехватчик сам и
/// останавливает распространение — `FocusNext`/`FocusPrev` не срабатывают,
/// фокус на фон не уходит. Esc — отмена (во время IME-композиции в поле —
/// сначала она), Enter в поле prompt — подтверждение по тем же правилам,
/// что у панели. Остальные клавиши при открытом диалоге проходят только
/// сфокусированному элементу диалога (кнопке — синтезированный клик,
/// полю — ввод); всё прочее остановлено — фоновые сочетания молчат.
/// Закрыт диалог (`!is_open`) — перехватчик ничего не трогает.
pub fn install_key_guard(state: DialogState, cx: &mut App) -> gpui::Subscription {
    cx.intercept_keystrokes(move |event, window, cx| {
        if !state.is_open() {
            return;
        }
        let Some(keys) = state.keys_snapshot() else {
            return;
        };
        let focused = window.focused(cx);
        let in_cycle = focused.as_ref().and_then(|handle| keys.cycle.iter().position(|item| item == handle));
        let typing_in_field = keys.input_focus.as_ref().is_some_and(|handle| Some(handle) == focused.as_ref());
        let key = event.keystroke.key.as_str();
        let composing = typing_in_field
            && matches!(key, "enter" | "escape")
            && keys.composing_probe.as_ref().is_some_and(|probe| probe(window, cx));
        match key {
            "tab" => {
                cx.stop_propagation();
                if let Some(target) = trap_step(in_cycle, keys.cycle.len(), event.keystroke.modifiers.shift)
                    && let Some(handle) = keys.cycle.get(target)
                {
                    handle.focus(window, cx);
                }
            }
            "escape" => {
                cx.stop_propagation();
                if prompt_escape_cancels(typing_in_field, composing)
                    && let Some(core) = &keys.cancel
                {
                    core(&ClickEvent::default(), window, cx);
                }
            }
            "enter" if prompt_enter_allowed(keys.enter_confirms, keys.can_submit, typing_in_field, composing) => {
                cx.stop_propagation();
                if let Some(core) = &keys.confirm {
                    core(&ClickEvent::default(), window, cx);
                }
            }
            _ => {
                // Сфокусированному элементу диалога клавиши нужны как есть
                // (клик кнопки, ввод и стрелки поля); фону — ничего.
                if !typing_in_field && in_cycle.is_none() {
                    cx.stop_propagation();
                }
            }
        }
    })
}

/// Обвязка разбора клавиши: ядра отмены и подтверждения и правило пути.
struct KeyContext<'a> {
    cancel: &'a Option<Core>,
    confirm: &'a Option<Core>,
    cycle: &'a [FocusHandle],
    input_focus: Option<&'a FocusHandle>,
    enter_confirms: bool,
    can_submit: bool,
    composing_probe: Option<&'a ComposingProbe>,
}

/// Разбор клавиши на панели диалога (вынесен из замыкания ради читаемости
/// веток; поведение ловушки — в шапке модуля).
fn classify(event: &KeyDownEvent, keys: &KeyContext<'_>, window: &mut Window, cx: &mut App) {
    let KeyContext { cancel, confirm, cycle, input_focus, enter_confirms, can_submit, composing_probe } = *keys;
    let typing_in_field = input_focus.is_some_and(|handle| handle.is_focused(window));
    // Композицию спрашивают только в поле и только когда она может решить:
    // у Enter и Esc исход разный, у прочих клавиш вопроса нет.
    let composing = typing_in_field
        && matches!(
            classify_key(&event.keystroke.key, event.keystroke.modifiers.shift),
            DialogKey::Enter | DialogKey::Escape
        )
        && composing_probe.is_some_and(|probe| probe(window, cx));
    match classify_key(&event.keystroke.key, event.keystroke.modifiers.shift) {
        DialogKey::Escape => {
            cx.stop_propagation();
            if prompt_escape_cancels(typing_in_field, composing)
                && let Some(core) = cancel
            {
                core(&ClickEvent::default(), window, cx);
            }
        }
        DialogKey::Tab { backwards } => {
            cx.stop_propagation();
            let focused = window.focused(cx);
            let inside = focused.as_ref().and_then(|handle| cycle.iter().position(|item| item == handle));
            if let Some(target) = trap_wrap(inside, cycle.len(), backwards)
                && let Some(handle) = cycle.get(target)
            {
                handle.focus(window, cx);
            }
        }
        DialogKey::Enter if prompt_enter_allowed(enter_confirms, can_submit, typing_in_field, composing) => {
            cx.stop_propagation();
            if let Some(core) = confirm {
                core(&ClickEvent::default(), window, cx);
            }
        }
        // Прочее не трогаем и не останавливаем: Enter/Space на кнопке
        // синтезирует клик сам GPUI по паре keydown+keyup — остановка
        // распространения на keydown Панелью убивала бы активацию.
        // Щит от фона держит перехватчик, не панель (см. шапку).
        DialogKey::Enter | DialogKey::Other => {}
    }
}

/// Пункты «что произойдёт» подтверждения: короткое тире `weak` и текст, как
/// `point` у подтверждений Anvil. Каждая строка — именованный узел `Label`
/// с именем-текстом (без `id` GPUI строку в дерево не поставит).
fn lines_element(shell: &Shell, lines: &[SharedString]) -> AnyElement {
    let palette = shell.palette;
    let mut column = div().flex().flex_col().gap(sizes::px(sizes::GAP_Y));
    for (index, line) in lines.iter().enumerate() {
        let row = div()
            .id(shell.derived_id(&format!("line-{index}")))
            .role(Role::Label)
            .aria_label(line.clone())
            .flex()
            .flex_row()
            .gap(sizes::px(sizes::GAP_X))
            .font(BODY.font())
            .text_size(BODY.size_px())
            .child(div().flex_none().text_color(col(palette.weak)).child("–"))
            .child(div().min_w(sizes::px(0.0)).text_color(col(palette.text)).child(line.clone()));
        column = column.child(row);
    }
    column.into_any_element()
}

/// Кнопка закрытия диалога: [`IconButton`] с крестиком, имя — оно же
/// подсказка («Закрыть» из словаря набора, если вызывающий не переопределил).
fn close_button(palette: Palette, id: ElementId, name: SharedString) -> IconButton {
    IconButton::at(palette, id, Icon::Close, name.clone()).tooltip(name)
}

/// Обычный диалог: заголовок, крестик, прокручиваемая часть — как
/// `chrome::dialog` в egui-наборе (настройки, подробности, формы).
/// Собирается цепочкой; тело задаёт [`Dialog::child`], закрытие —
/// [`Dialog::on_close`].
#[derive(gpui::IntoElement)]
pub struct Dialog {
    shell: Shell,
    content: Option<AnyElement>,
    close: Option<IconButton>,
    close_core: Option<Core>,
    close_focus: Option<FocusHandle>,
    cycle: Vec<FocusHandle>,
    initial: Option<FocusHandle>,
    show_close: bool,
}

impl Dialog {
    /// Диалог: палитра, язык (для словаря «Закрыть»), `id`, имя для диктора
    /// и ширина обязательны. Ширина — наружная, как параметр `chrome::dialog`.
    pub fn new(palette: Palette, lang: Lang, id: &'static str, name: &'static str, width: f32) -> Dialog {
        Dialog::at(palette, lang, ElementId::from(id), name, width)
    }

    /// Диалог в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, lang: Lang, id: ElementId, name: impl Into<SharedString>, width: f32) -> Dialog {
        let name: SharedString = name.into();
        Dialog {
            shell: Shell::new(palette, lang, id, name, width),
            content: None,
            close: None,
            close_core: None,
            close_focus: None,
            cycle: Vec::new(),
            initial: None,
            show_close: true,
        }
    }

    /// Состояние диалога из вида программы (одно на диалог, между кадрами).
    pub fn state(mut self, state: DialogState) -> Dialog {
        self.shell.state = state;
        self
    }

    /// Наружная ширина, px (в конструкторе — обязательный параметр).
    pub fn width(mut self, width: f32) -> Dialog {
        assert!(width > 0.0 && width.is_finite(), "ширина диалога {width}");
        self.shell.width = width;
        self
    }

    /// Подпись заголовка; имя для диктора остаётся аргументом конструктора.
    pub fn title(mut self, title: impl Into<SharedString>) -> Dialog {
        self.shell.title = title.into();
        self
    }

    /// Ручка фокуса самой панели: запасная остановка, если останавливаться
    /// внутри негде; без неё панель нефокусируема, клавиши всё равно идут
    /// через сфокусированных потомков.
    pub fn focus(mut self, focus: FocusHandle) -> Dialog {
        self.shell.container_focus = Some(focus);
        self
    }

    /// Ручка крестика из состояния вида ([`crate::a11y::tab_stop_handle`]).
    pub fn focus_close(mut self, focus: FocusHandle) -> Dialog {
        self.close_focus = Some(focus);
        self
    }

    /// Все остановки Tab внутри тела по порядку дерева (без крестика и
    /// панели — их оболочка добавляет сама). Ловушка Tab опирается на этот
    /// список: пропущенный элемент фокус уведёт в фон мимо диалога.
    pub fn focus_cycle(mut self, handles: impl IntoIterator<Item = FocusHandle>) -> Dialog {
        self.cycle = handles.into_iter().collect();
        self
    }

    /// Начальный фокус при открытии (по умолчанию — крестик, затем панель).
    pub fn initial_focus(mut self, focus: FocusHandle) -> Dialog {
        self.initial = Some(focus);
        self
    }

    /// Не показывать крестик (Esc и щелчок мимо отменяют так же).
    pub fn hide_close(mut self, hide: bool) -> Dialog {
        self.show_close = !hide;
        self
    }

    /// Тело диалога: содержимое прокрутится, если не поместится по высоте.
    pub fn child(mut self, content: impl IntoElement) -> Dialog {
        self.content = Some(content.into_any_element());
        self
    }

    /// Закрытие крестиком, Esc и щелчком мимо — одно ядро: первый ответ,
    /// защита повторов и возврат фокуса держит [`DialogState`].
    pub fn on_close<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Dialog
    where
        V: 'static,
    {
        let entry = core_for(cx, self.shell.state.clone(), handler);
        let close_name = SharedString::from(tr(self.shell.lang, "Закрыть"));
        let button = close_button(self.shell.palette, self.shell.derived_id("close"), close_name)
            .on_click(cx, delegated(entry.direct.clone()));
        self.close_core = Some(entry.core.clone());
        self.close = Some(button);
        self
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Dialog { shell, content, close, close_core, close_focus, cycle: extra, initial, show_close } = self;
        let busy = shell.state.is_busy() || shell.state.is_closing(); // занят или уходит: инертно
        debug_assert!(!show_close || close.is_some(), "диалог {} без on_close: крестик некому закрывать", shell.id);
        debug_assert!(content.is_some(), "диалог {} без тела: передайте .child(…)", shell.id);

        let close_element = match (close, show_close) {
            (Some(button), true) => {
                let mut button = button.disabled(busy);
                if let Some(handle) = &close_focus {
                    button = button.focus(handle.clone());
                }
                // Правый отступ кнопки закрытия — как поле панели слева (20):
                // у обычного диалога поле справа 12, и крестик выглядел
                // прижатым к кромке панели (замечание владельца 15.12.2026).
                Some(
                    div()
                        .pr(sizes::px(8.0))
                        .child(button)
                        .into_any_element(),
                )
            }
            _ => None,
        };
        let mut pairs: Vec<(Option<FocusHandle>, bool)> = Vec::new();
        if show_close {
            pairs.push((close_focus.clone(), busy));
        }
        for handle in &extra {
            pairs.push((Some(handle.clone()), false));
        }
        let mut cycle = enabled_options(&pairs);
        if cycle.is_empty()
            && let Some(handle) = &shell.container_focus
        {
            cycle.push(handle.clone());
        }
        let initial = initial.or(close_focus).or_else(|| shell.container_focus.clone());

        render_shell(
            shell,
            ShellRender {
                role: Role::Dialog,
                padding: (20.0, 12.0, 14.0, 18.0),
                close: close_element,
                body: content.unwrap_or_else(|| div().into_any_element()),
                footer: None,
                cycle,
                initial,
                // Esc и щелчок мимо у обычного диалога — то же закрытие.
                cancel: close_core,
                confirm: None,
                input_focus: None,
                enter_confirms: false,
                can_submit: false,
                composing_probe: None,
            },
            window,
            cx,
        )
    }
}

/// Подтверждение необратимого: заголовок-вопрос, пункты «что произойдёт»,
/// кнопки «Отмена» и действие (опасное — [`Kind::Danger`], роль
/// [`Role::AlertDialog`]) — как `widgets::confirm` в egui-наборе. Вместе с
/// [`Dialog`] и [`PromptDialog`] — группа диалогов задачи 3.8.
#[derive(gpui::IntoElement)]
pub struct ConfirmDialog {
    shell: Shell,
    lines: Vec<SharedString>,
    confirm_label: SharedString,
    danger: bool,
    cancel_label: SharedString,
    cancel: Option<Button>,
    cancel_core: Option<Core>,
    confirm: Option<Button>,
    confirm_core: Option<Core>,
    close: Option<IconButton>,
    close_core: Option<Core>,
    close_focus: Option<FocusHandle>,
    cancel_focus: Option<FocusHandle>,
    confirm_focus: Option<FocusHandle>,
}

impl ConfirmDialog {
    /// Подтверждение: палитра, язык, `id`, имя-заголовок, подпись кнопки
    /// действия (глагол: «Удалить», не «OK») и опасность обязательны.
    /// Ширина — egui-`confirm`: 420 внутри, 460 снаружи.
    pub fn new(
        palette: Palette,
        lang: Lang,
        id: &'static str,
        name: &'static str,
        confirm_label: &'static str,
        danger: bool,
    ) -> ConfirmDialog {
        ConfirmDialog::at(palette, lang, ElementId::from(id), name, confirm_label, danger)
    }

    /// Подтверждение с составным `id` и владеющими именем и подписью.
    pub fn at(
        palette: Palette,
        lang: Lang,
        id: ElementId,
        name: impl Into<SharedString>,
        confirm_label: impl Into<SharedString>,
        danger: bool,
    ) -> ConfirmDialog {
        let confirm_label: SharedString = confirm_label.into();
        assert!(!confirm_label.is_empty(), "подтверждение без подписи кнопки действия");
        let cancel_label = SharedString::from(tr(lang, "Отмена"));
        ConfirmDialog {
            shell: Shell::new(palette, lang, id, name.into(), CONFIRM_OUTER_W),
            lines: Vec::new(),
            confirm_label,
            danger,
            cancel_label,
            cancel: None,
            cancel_core: None,
            confirm: None,
            confirm_core: None,
            close: None,
            close_core: None,
            close_focus: None,
            cancel_focus: None,
            confirm_focus: None,
        }
    }

    /// Состояние диалога из вида программы (одно на диалог, между кадрами).
    pub fn state(mut self, state: DialogState) -> ConfirmDialog {
        self.shell.state = state;
        self
    }

    /// Наружная ширина, px (по умолчанию — 460, как в egui).
    pub fn width(mut self, width: f32) -> ConfirmDialog {
        assert!(width > 0.0 && width.is_finite(), "ширина диалога {width}");
        self.shell.width = width;
        self
    }

    /// Подпись заголовка; имя для диктора остаётся аргументом конструктора.
    pub fn title(mut self, title: impl Into<SharedString>) -> ConfirmDialog {
        self.shell.title = title.into();
        self
    }

    /// Ручка фокуса самой панели (запасная остановка).
    pub fn focus(mut self, focus: FocusHandle) -> ConfirmDialog {
        self.shell.container_focus = Some(focus);
        self
    }

    /// Ручка крестика из состояния вида.
    pub fn focus_close(mut self, focus: FocusHandle) -> ConfirmDialog {
        self.close_focus = Some(focus);
        self
    }

    /// Ручка кнопки «Отмена» из состояния вида.
    pub fn focus_cancel(mut self, focus: FocusHandle) -> ConfirmDialog {
        self.cancel_focus = Some(focus);
        self
    }

    /// Ручка кнопки действия из состояния вида.
    pub fn focus_confirm(mut self, focus: FocusHandle) -> ConfirmDialog {
        self.confirm_focus = Some(focus);
        self
    }

    /// Пункт «что произойдёт» (поверх предыдущих). Что именно произойдёт —
    /// команды, версия, ветка — пишет вызывающий (`docs/STYLE.md` §3.3).
    pub fn line(mut self, text: impl Into<SharedString>) -> ConfirmDialog {
        self.lines.push(text.into());
        self
    }

    /// Несколько пунктов сразу.
    pub fn lines(mut self, texts: impl IntoIterator<Item = impl Into<SharedString>>) -> ConfirmDialog {
        self.lines.extend(texts.into_iter().map(Into::into));
        self
    }

    /// Подпись кнопки отмены (имя для диктора — та же подпись).
    pub fn cancel_label(mut self, label: impl Into<SharedString>) -> ConfirmDialog {
        self.cancel_label = label.into();
        self
    }

    /// Подтверждение: первое нажатие забирает ответ, повторные и возврат
    /// фокуса держит [`DialogState`]. В обработчике работу можно отметить
    /// занятой ([`DialogState::set_busy`]) и оставить диалог открытым.
    pub fn on_confirm<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> ConfirmDialog
    where
        V: 'static,
    {
        let entry = core_for(cx, self.shell.state.clone(), handler);
        let kind = if self.danger { Kind::Danger } else { Kind::Primary };
        let button = Button::at(kind, self.shell.palette, self.shell.derived_id("confirm"), self.confirm_label.clone())
            .label(self.confirm_label.clone())
            .on_click(cx, delegated(entry.direct.clone()));
        self.confirm_core = Some(entry.core.clone());
        self.confirm = Some(button);
        self
    }

    /// Отмена кнопкой: то же единственное ядро ответа, что у подтверждения.
    pub fn on_cancel<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> ConfirmDialog
    where
        V: 'static,
    {
        let entry = core_for(cx, self.shell.state.clone(), handler);
        let button =
            Button::secondary_at(self.shell.palette, self.shell.derived_id("cancel"), self.cancel_label.clone())
                .label(self.cancel_label.clone())
                .on_click(cx, delegated(entry.direct.clone()));
        self.cancel_core = Some(entry.core.clone());
        self.cancel = Some(button);
        // Крестик по умолчанию — та же отмена; свой on_close его заменит.
        if self.close.is_none() {
            let close_name = SharedString::from(tr(self.shell.lang, "Закрыть"));
            self.close = Some(
                close_button(self.shell.palette, self.shell.derived_id("close"), close_name)
                    .on_click(cx, delegated(entry.direct.clone())),
            );
            self.close_core = Some(self.cancel_core.clone().expect("ядро отмены только что поставлено"));
        }
        self
    }

    /// Крестик: по умолчанию отмена ядром кнопки «Отмена» (Esc и щелчок
    /// мимо — тем же); свой обработчик — только если закрытие отличается.
    pub fn on_close<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> ConfirmDialog
    where
        V: 'static,
    {
        let entry = core_for(cx, self.shell.state.clone(), handler);
        let close_name = SharedString::from(tr(self.shell.lang, "Закрыть"));
        let button = close_button(self.shell.palette, self.shell.derived_id("close"), close_name)
            .on_click(cx, delegated(entry.direct.clone()));
        self.close_core = Some(entry.core.clone());
        self.close = Some(button);
        self
    }
}

impl RenderOnce for ConfirmDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ConfirmDialog {
            shell,
            lines,
            danger,
            cancel,
            cancel_core,
            confirm,
            confirm_core,
            close,
            close_core,
            close_focus,
            cancel_focus,
            confirm_focus,
            ..
        } = self;
        let busy = shell.state.is_busy() || shell.state.is_closing(); // занят или уходит: инертно
        debug_assert!(confirm.is_some(), "подтверждение {} без on_confirm", shell.id);
        debug_assert!(cancel.is_some(), "подтверждение {} без on_cancel", shell.id);

        let has_close = close.is_some();
        let close_element = match close {
            Some(button) => {
                let mut button = button.disabled(busy);
                if let Some(handle) = &close_focus {
                    button = button.focus(handle.clone());
                }
                Some(button.into_any_element())
            }
            None => None,
        };
        let cancel_element = cancel.map(|button| {
            let mut button = button.disabled(busy);
            if let Some(handle) = &cancel_focus {
                button = button.focus(handle.clone());
            }
            button.into_any_element()
        });
        let confirm_element = confirm.map(|button| {
            let mut button = button.disabled(busy);
            if let Some(handle) = &confirm_focus {
                button = button.focus(handle.clone());
            }
            button.into_any_element()
        });
        let mut footer = div().flex().flex_row().justify_end().gap(sizes::px(sizes::GAP_X));
        if let Some(button) = cancel_element {
            footer = footer.child(button);
        }
        if let Some(button) = confirm_element {
            footer = footer.child(button);
        }

        let cycle = enabled_options(&[
            (close_focus.clone(), busy || !has_close),
            (cancel_focus.clone(), busy),
            (confirm_focus.clone(), busy),
        ]);
        let cycle = if cycle.is_empty() { shell.container_focus.clone().into_iter().collect() } else { cycle };
        // Начальный фокус — «Отмена»: опасное действие пальцем не подтверждают.
        let initial = cancel_focus.or(confirm_focus).or(close_focus);
        let body = lines_element(&shell, &lines);

        render_shell(
            shell,
            ShellRender {
                role: if danger { Role::AlertDialog } else { Role::Dialog },
                padding: (20.0, 20.0, 20.0, 20.0),
                close: close_element,
                body,
                footer: Some(footer.into_any_element()),
                cycle,
                initial,
                // Крестик без своего обработчика — та же отмена, что Esc.
                cancel: cancel_core.or(close_core),
                confirm: confirm_core,
                input_focus: None,
                enter_confirms: false,
                can_submit: false,
                composing_probe: None,
            },
            window,
            cx,
        )
    }
}

/// Диалог ввода: заголовок, пункты пояснения, поле вызывающего и кнопки —
/// `prompt` задачи 3.8 (в egui-наборе его нет: ввод собирался из строк и
/// кнопок вокруг `chrome::dialog`). Поле отдаёт вызывающий — готовый
/// `TextInput` набора приходит сущностью, диалогом не копируется. Enter
/// подтверждает ровно один раз и только из поля, когда
/// [`PromptDialog::can_submit`] истинен и IME-композиция не идёт
/// ([`PromptDialog::composing_probe`]): во время композиции Enter сначала
/// завершает её, а не диалог. Путь подтверждения один — диалог: своё
/// `on_submit` на поле при этом не вешают, иначе Enter сработает дважды.
#[derive(gpui::IntoElement)]
pub struct PromptDialog {
    shell: Shell,
    lines: Vec<SharedString>,
    input: Option<AnyElement>,
    input_focus: Option<FocusHandle>,
    can_submit: bool,
    composing_probe: Option<ComposingProbe>,
    confirm_label: SharedString,
    cancel_label: SharedString,
    cancel: Option<Button>,
    cancel_core: Option<Core>,
    confirm: Option<Button>,
    confirm_core: Option<Core>,
    close: Option<IconButton>,
    close_core: Option<Core>,
    close_focus: Option<FocusHandle>,
    cancel_focus: Option<FocusHandle>,
    confirm_focus: Option<FocusHandle>,
}

impl PromptDialog {
    /// Диалог ввода: палитра, язык, `id`, имя-заголовок и подпись кнопки
    /// действия обязательны; поле — [`PromptDialog::input`].
    pub fn new(
        palette: Palette,
        lang: Lang,
        id: &'static str,
        name: &'static str,
        confirm_label: &'static str,
    ) -> PromptDialog {
        PromptDialog::at(palette, lang, ElementId::from(id), name, confirm_label)
    }

    /// Диалог ввода с составным `id` и владеющими именем и подписью.
    pub fn at(
        palette: Palette,
        lang: Lang,
        id: ElementId,
        name: impl Into<SharedString>,
        confirm_label: impl Into<SharedString>,
    ) -> PromptDialog {
        let confirm_label: SharedString = confirm_label.into();
        assert!(!confirm_label.is_empty(), "prompt без подписи кнопки действия");
        let cancel_label = SharedString::from(tr(lang, "Отмена"));
        PromptDialog {
            shell: Shell::new(palette, lang, id, name.into(), CONFIRM_OUTER_W),
            lines: Vec::new(),
            input: None,
            input_focus: None,
            can_submit: true,
            composing_probe: None,
            confirm_label,
            cancel_label,
            cancel: None,
            cancel_core: None,
            confirm: None,
            confirm_core: None,
            close: None,
            close_core: None,
            close_focus: None,
            cancel_focus: None,
            confirm_focus: None,
        }
    }

    /// Состояние диалога из вида программы (одно на диалог, между кадрами).
    pub fn state(mut self, state: DialogState) -> PromptDialog {
        self.shell.state = state;
        self
    }

    /// Наружная ширина, px (по умолчанию — как у подтверждения, 460).
    pub fn width(mut self, width: f32) -> PromptDialog {
        assert!(width > 0.0 && width.is_finite(), "ширина диалога {width}");
        self.shell.width = width;
        self
    }

    /// Подпись заголовка; имя для диктора остаётся аргументом конструктора.
    pub fn title(mut self, title: impl Into<SharedString>) -> PromptDialog {
        self.shell.title = title.into();
        self
    }

    /// Ручка фокуса самой панели (запасная остановка).
    pub fn focus(mut self, focus: FocusHandle) -> PromptDialog {
        self.shell.container_focus = Some(focus);
        self
    }

    /// Ручка крестика из состояния вида.
    pub fn focus_close(mut self, focus: FocusHandle) -> PromptDialog {
        self.close_focus = Some(focus);
        self
    }

    /// Ручка кнопки «Отмена» из состояния вида.
    pub fn focus_cancel(mut self, focus: FocusHandle) -> PromptDialog {
        self.cancel_focus = Some(focus);
        self
    }

    /// Ручка кнопки действия из состояния вида.
    pub fn focus_confirm(mut self, focus: FocusHandle) -> PromptDialog {
        self.confirm_focus = Some(focus);
        self
    }

    /// Пункт пояснения над полем.
    pub fn line(mut self, text: impl Into<SharedString>) -> PromptDialog {
        self.lines.push(text.into());
        self
    }

    /// Несколько пунктов сразу.
    pub fn lines(mut self, texts: impl IntoIterator<Item = impl Into<SharedString>>) -> PromptDialog {
        self.lines.extend(texts.into_iter().map(Into::into));
        self
    }

    /// Поле ввода вызывающего и его ручка фокуса: начальный фокус диалога,
    /// остановка цикла и единственное место, откуда Enter подтверждает.
    pub fn input(mut self, input: impl IntoElement, focus: FocusHandle) -> PromptDialog {
        self.input = Some(input.into_any_element());
        self.input_focus = Some(focus);
        self
    }

    /// Можно ли подтвердить сейчас (например, [`prompt_text_ready`] по
    /// текущему тексту поля): ложь отключает кнопку действия и Enter.
    /// По умолчанию — можно; решает вызывающий по своему полю.
    pub fn can_submit(mut self, can: bool) -> PromptDialog {
        self.can_submit = can;
        self
    }

    /// Спросить у поля в момент клавиши, идёт ли IME-композиция: пока она
    /// идёт, Enter не подтверждает диалог (он завершает композицию), а Esc
    /// не отменяет диалог (он отменяет композицию). С `TextInput` набора:
    /// `move |window, cx| field.update(cx, |f, cx| f.marked_text_range(window, cx).is_some_and(|r| r.start != r.end))`
    /// (трейт `EntityInputHandler` — в области видимости вызывающего).
    /// Без пробы диалог ведёт себя как раньше: Enter в поле подтверждает.
    pub fn composing_probe(mut self, probe: impl Fn(&mut Window, &mut App) -> bool + 'static) -> PromptDialog {
        self.composing_probe = Some(Rc::new(probe));
        self
    }

    /// Подпись кнопки отмены.
    pub fn cancel_label(mut self, label: impl Into<SharedString>) -> PromptDialog {
        self.cancel_label = label.into();
        self
    }

    /// Подтверждение (кнопка или Enter из поля): одно ядро ответа, как у
    /// [`ConfirmDialog::on_confirm`].
    pub fn on_confirm<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> PromptDialog
    where
        V: 'static,
    {
        let entry = core_for(cx, self.shell.state.clone(), handler);
        let button =
            Button::primary_at(self.shell.palette, self.shell.derived_id("confirm"), self.confirm_label.clone())
                .label(self.confirm_label.clone())
                .on_click(cx, delegated(entry.direct.clone()));
        self.confirm_core = Some(entry.core.clone());
        self.confirm = Some(button);
        self
    }

    /// Отмена кнопкой, Esc и щелчком мимо.
    pub fn on_cancel<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> PromptDialog
    where
        V: 'static,
    {
        let entry = core_for(cx, self.shell.state.clone(), handler);
        let button =
            Button::secondary_at(self.shell.palette, self.shell.derived_id("cancel"), self.cancel_label.clone())
                .label(self.cancel_label.clone())
                .on_click(cx, delegated(entry.direct.clone()));
        self.cancel_core = Some(entry.core.clone());
        self.cancel = Some(button);
        // Крестик по умолчанию — та же отмена; свой on_close его заменит.
        if self.close.is_none() {
            let close_name = SharedString::from(tr(self.shell.lang, "Закрыть"));
            self.close = Some(
                close_button(self.shell.palette, self.shell.derived_id("close"), close_name)
                    .on_click(cx, delegated(entry.direct.clone())),
            );
            self.close_core = Some(self.cancel_core.clone().expect("ядро отмены только что поставлено"));
        }
        self
    }

    /// Крестик: без своего обработчика — та же отмена, что у кнопки.
    pub fn on_close<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> PromptDialog
    where
        V: 'static,
    {
        let entry = core_for(cx, self.shell.state.clone(), handler);
        let close_name = SharedString::from(tr(self.shell.lang, "Закрыть"));
        let button = close_button(self.shell.palette, self.shell.derived_id("close"), close_name)
            .on_click(cx, delegated(entry.direct.clone()));
        self.close_core = Some(entry.core.clone());
        self.close = Some(button);
        self
    }
}

impl RenderOnce for PromptDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let PromptDialog {
            shell,
            lines,
            input,
            input_focus,
            can_submit,
            composing_probe,
            cancel,
            cancel_core,
            confirm,
            confirm_core,
            close,
            close_core,
            close_focus,
            cancel_focus,
            confirm_focus,
            ..
        } = self;
        let busy = shell.state.is_busy() || shell.state.is_closing(); // занят или уходит: инертно
        debug_assert!(confirm.is_some(), "prompt {} без on_confirm", shell.id);
        debug_assert!(cancel.is_some(), "prompt {} без on_cancel", shell.id);
        debug_assert!(input.is_some(), "prompt {} без поля: передайте .input(…)", shell.id);

        let has_close = close.is_some();
        let close_element = match close {
            Some(button) => {
                let mut button = button.disabled(busy);
                if let Some(handle) = &close_focus {
                    button = button.focus(handle.clone());
                }
                Some(button.into_any_element())
            }
            None => None,
        };
        let cancel_element = cancel.map(|button| {
            let mut button = button.disabled(busy);
            if let Some(handle) = &cancel_focus {
                button = button.focus(handle.clone());
            }
            button.into_any_element()
        });
        let confirm_element = confirm.map(|button| {
            let mut button = button.disabled(busy || !can_submit);
            if let Some(handle) = &confirm_focus {
                button = button.focus(handle.clone());
            }
            button.into_any_element()
        });
        let mut footer = div().flex().flex_row().justify_end().gap(sizes::px(sizes::GAP_X));
        if let Some(button) = cancel_element {
            footer = footer.child(button);
        }
        if let Some(button) = confirm_element {
            footer = footer.child(button);
        }

        // Тело: пункты, затем поле. Поле рисует вызывающий — его ширина на нём же.
        let mut body = div().flex().flex_col().gap(sizes::px(sizes::GAP_Y));
        if !lines.is_empty() {
            body = body.child(lines_element(&shell, &lines));
        }
        if let Some(field) = input {
            body = body.child(field);
        }

        let cycle = enabled_options(&[
            (close_focus.clone(), busy || !has_close),
            (input_focus.clone(), busy),
            (cancel_focus.clone(), busy),
            (confirm_focus.clone(), busy || !can_submit),
        ]);
        let cycle = if cycle.is_empty() { shell.container_focus.clone().into_iter().collect() } else { cycle };
        // Начальный фокус — поле: диалог про ввод, а не про выбор кнопки.
        let initial = input_focus.clone().or_else(|| shell.container_focus.clone());

        render_shell(
            shell,
            ShellRender {
                role: Role::Dialog,
                padding: (20.0, 20.0, 20.0, 20.0),
                close: close_element,
                body: body.into_any_element(),
                footer: Some(footer.into_any_element()),
                cycle,
                initial,
                cancel: cancel_core.or(close_core),
                confirm: confirm_core,
                input_focus,
                enter_confirms: true,
                can_submit,
                composing_probe,
            },
            window,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;
    use crate::typography::DIALOG_TITLE;

    fn palette(dark: bool) -> Palette {
        Palette::new(dark, Accent::default())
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
    fn numbers_match_anvil_ui_and_style() {
        assert_eq!(sizes::RADIUS_WINDOW, 12.0, "радиус диалога");
        assert_eq!(DIALOG_TITLE.size, 17.0, "заголовок диалога");
        assert_eq!(MIN_W, 220.0);
        assert_eq!(CONFIRM_CONTENT_W, 420.0);
        assert_eq!(CONFIRM_OUTER_W, 460.0, "420 внутри + поля по 20");
        assert_eq!(motion::STATE, 0.18, "появление диалога — ступень STATE");
        assert_eq!(motion::LEAVE, 0.12, "уход диалога — ступень LEAVE");
    }

    #[test]
    fn width_clamps_to_window_like_egui_dialog() {
        assert_eq!(clamp_width(680.0, 1440.0), 680.0);
        assert_eq!(clamp_width(680.0, 1040.0), 680.0);
        assert_eq!(clamp_width(680.0, 400.0), 368.0, "окно минус 32");
        assert_eq!(clamp_width(100.0, 1440.0), MIN_W, "не уже 220");
        assert_eq!(clamp_width(680.0, 200.0), MIN_W, "крошечное окно — всё равно 220, как max(220) в egui");
    }

    #[test]
    fn scroll_height_matches_egui_dialog() {
        assert_eq!(scroll_max_h(900.0), 900.0 - 64.0 - 80.0);
        assert_eq!(scroll_max_h(640.0), 640.0 - 64.0 - 80.0, "минимальное окно");
        assert_eq!(scroll_max_h(200.0), 80.0, "высота не ниже 160 минус шапка 80");
        assert_eq!(scroll_max_h(100.0), 80.0);
    }

    #[test]
    fn backdrop_and_window_shadow_match_style() {
        assert!((backdrop_alpha(true) - 150.0 / 255.0).abs() < 1e-6);
        assert!((backdrop_alpha(false) - 90.0 / 255.0).abs() < 1e-6);
        for dark in [true, false] {
            let p = palette(dark);
            let shadow = window_shadow(&p);
            assert_eq!(shadow.offset.x, gpui::px(0.0), "dark {dark}");
            assert_eq!(shadow.offset.y, gpui::px(12.0), "dark {dark}");
            assert_eq!(shadow.blur_radius, gpui::px(36.0), "dark {dark}");
            assert!(!shadow.inset, "dark {dark}");
            let alpha = if dark { 140.0 } else { 45.0 } / 255.0;
            assert!((shadow.color.a - alpha).abs() < 1e-6, "dark {dark}: альфа тени");
            // Тень диалога глубже всплывающего слоя, но не иначе окрашена.
            assert!(shadow.blur_radius > p.popup_shadow().blur_radius, "dark {dark}");
            assert_eq!(shadow.color.h, 0.0, "dark {dark}");
            assert_eq!(shadow.color.s, 0.0, "dark {dark}");
        }
    }

    #[test]
    fn dialog_text_reads_on_card_in_both_themes() {
        // Панель диалога — card; текст и заголовок — text на нём, контраст держит палитра.
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                assert!(contrast(p.text, p.card) >= 4.5, "текст диалога / {} / dark {dark}", accent.name);
                assert!(contrast(p.weak, p.card) >= 4.5, "тире пунктов / {} / dark {dark}", accent.name);
            }
        }
    }

    #[test]
    fn trap_wraps_only_when_focus_left_the_dialog() {
        // Фокус остался внутри (шаг GPUI был верным) — не трогаем ни вперёд, ни назад.
        assert_eq!(trap_wrap(Some(0), 3, false), None);
        assert_eq!(trap_wrap(Some(2), 3, true), None);
        // Шаг увёл в фон: вперёд — на первый элемент цикла, назад — на последний.
        assert_eq!(trap_wrap(None, 3, false), Some(0));
        assert_eq!(trap_wrap(None, 3, true), Some(2));
        assert_eq!(trap_wrap(None, 1, false), Some(0));
        assert_eq!(trap_wrap(None, 1, true), Some(0));
        // Цикла нет (ни одной остановки) — хода нет вовсе.
        assert_eq!(trap_wrap(None, 0, false), None);
        assert_eq!(trap_wrap(None, 0, true), None);
    }

    #[test]
    fn trap_step_moves_before_the_action() {
        // Внутри цикла: вперёд и назад по кругу, концы заворачиваются.
        assert_eq!(trap_step(Some(0), 3, false), Some(1));
        assert_eq!(trap_step(Some(2), 3, false), Some(0));
        assert_eq!(trap_step(Some(0), 3, true), Some(2));
        assert_eq!(trap_step(Some(2), 3, true), Some(1));
        assert_eq!(trap_step(Some(0), 1, false), Some(0));
        // Вне цикла (фокус потерян до открытия): вперёд — первый, назад — последний.
        assert_eq!(trap_step(None, 3, false), Some(0));
        assert_eq!(trap_step(None, 3, true), Some(2));
        assert_eq!(trap_step(Some(9), 3, false), Some(0), "индекс вне цикла — как снаружи");
        assert_eq!(trap_step(None, 0, false), None);
    }

    #[test]
    fn enabled_options_skips_missing_and_disabled() {
        let items: Vec<(Option<i32>, bool)> = vec![(Some(1), false), (None, false), (Some(3), true), (Some(4), false)];
        assert_eq!(enabled_options(&items), [1, 4]);
        assert!(enabled_options(&[(None, false), (Some(2), true)]).is_empty());
    }

    #[test]
    fn keys_are_classified_by_platform_names() {
        assert_eq!(classify_key("escape", false), DialogKey::Escape);
        assert_eq!(classify_key("tab", false), DialogKey::Tab { backwards: false });
        assert_eq!(classify_key("tab", true), DialogKey::Tab { backwards: true });
        assert_eq!(classify_key("enter", false), DialogKey::Enter);
        assert_eq!(classify_key("a", false), DialogKey::Other);
        assert_eq!(classify_key("escape", true), DialogKey::Escape, "Shift не меняет Esc");
    }

    #[test]
    fn prompt_enter_needs_field_submit_and_no_composition() {
        // Разрешённый путь: в поле, подтвердить можно, композиции нет.
        assert!(prompt_enter_allowed(true, true, true, false));
        // Композиция блокирует подтверждение при всех прочих «да».
        assert!(!prompt_enter_allowed(true, true, true, true), "Enter в композиции завершает её, не диалог");
        // Фокус на кнопке, не в поле: Enter там — её собственное нажатие.
        assert!(!prompt_enter_allowed(true, true, false, false));
        assert!(!prompt_enter_allowed(true, false, true, false), "пустое поле не подтвердить");
        assert!(!prompt_enter_allowed(false, true, true, false), "обычный диалог Enter не подтверждает");
    }

    #[test]
    fn prompt_escape_during_composition_cancels_composition_not_dialog() {
        assert!(prompt_escape_cancels(false, true), "вне поля Esc отменяет диалог всегда");
        assert!(!prompt_escape_cancels(true, true), "в поле при композиции Esc — сначала ей");
        assert!(prompt_escape_cancels(true, false));
        assert!(prompt_escape_cancels(false, false));
    }

    #[test]
    fn prompt_readiness_needs_nonblank_text() {
        assert!(prompt_text_ready("проект"));
        assert!(prompt_text_ready("  x  "));
        assert!(!prompt_text_ready(""));
        assert!(!prompt_text_ready("   "));
        assert!(!prompt_text_ready("\t\n"));
    }

    #[test]
    fn claim_answers_once_and_busy_blocks_until_reset() {
        let state = DialogState::new();
        assert!(!state.is_open(), "свежее состояние закрыто");
        assert!(!state.try_claim(), "неоткрытый диалог ответ не берёт");

        state.activate(None);
        assert!(state.is_open());
        assert!(state.take_initial_pending(), "первый рендер ставит начальный фокус");
        assert!(!state.take_initial_pending(), "ровно один раз");

        assert!(state.try_claim(), "первый ответ");
        assert!(!state.try_claim(), "второй ответ в том же открытии запрещён");
        assert!(!state.try_claim(), "и третий");

        state.reset_answer();
        state.set_busy(true);
        assert!(state.is_busy());
        assert!(!state.try_claim(), "занятый диалог ответ не берёт: ни подтверждение, ни отмена");
        state.reset_answer();
        assert!(!state.is_busy(), "reset_answer занятость снимает");
        assert!(state.try_claim(), "после сброса ответ снова можно взять");

        assert!(state.deactivate().is_none());
        assert!(!state.is_open());
        assert!(!state.try_claim());
    }

    #[test]
    fn closing_blocks_answers_until_finalize() {
        let state = DialogState::new();
        state.activate(None);
        assert!(state.try_claim());
        assert!(!state.is_closing());
        let generation = state.begin_close_inner(false).expect("уход начинается");
        assert!(state.is_closing());
        assert!(state.is_open(), "фаза ухода ещё модальна: фон закрыт");
        assert!(!state.try_claim(), "в уходе повторный ответ запрещён");
        assert_eq!(state.begin_close_inner(false), None, "второй уход не начинается");

        // Чужое поколение не завершает чужой уход.
        assert_eq!(state.finalize_close_inner(generation + 1), None);
        assert!(state.is_closing());

        assert_eq!(state.finalize_close_inner(generation), Some(None));
        assert!(!state.is_closing());
        assert!(!state.is_open());
        assert_eq!(state.finalize_close_inner(generation), None, "повторный финал — тишина");
    }

    #[test]
    fn stale_close_timer_cannot_touch_reopened_dialog() {
        let state = DialogState::new();
        state.activate(None);
        assert!(state.try_claim());
        let stale = state.begin_close_inner(false).expect("первый уход");
        // Диалог открыли заново до срабатывания старого таймера.
        state.activate(None);
        assert!(!state.is_closing(), "новое открытие уход сбрасывает");
        assert_eq!(state.finalize_close_inner(stale), None, "старый таймер бессилен");
        assert!(state.is_open(), "новый диалог живёт дальше");
        assert!(state.try_claim(), "новый диалог отвечает снова");
    }

    #[test]
    fn busy_cancels_closing_and_reset_answer_reopens_the_question() {
        let state = DialogState::new();
        state.activate(None);
        assert!(state.try_claim());
        assert!(state.begin_close_inner(false).is_some());
        state.cancel_closing();
        assert!(!state.is_closing());
        assert!(!state.try_claim(), "ответ всё ещё забран, пока его не отпустили");
        state.reset_answer();
        assert!(state.try_claim());
        // Занятый диалог уход не начинает вовсе.
        let busy = DialogState::new();
        busy.activate(None);
        busy.set_busy(true);
        assert_eq!(busy.begin_close_inner(false), None);
        assert!(!busy.is_closing());
    }

    #[test]
    fn reopening_resets_answer_and_bumps_generation() {
        let state = DialogState::new();
        state.activate(None);
        let first = state.generation();
        assert!(state.try_claim());
        state.activate(None);
        assert_eq!(state.generation(), first + 1, "анимация появления переигрывает на новом открытии");
        assert!(state.try_claim(), "новое открытие — новый ответ");
        assert!(state.take_initial_pending(), "новое открытие снова ставит фокус");
    }

    #[test]
    fn constructors_keep_mandatory_names_labels_and_ids() {
        let p = palette(false);
        let dialog = Dialog::new(p, Lang::Ru, "settings", "Настройки", 680.0);
        assert_eq!(dialog.shell.name.as_ref(), "Настройки");
        assert_eq!(dialog.shell.title.as_ref(), "Настройки", "подпись по умолчанию — имя");
        assert_eq!(dialog.shell.id, ElementId::from("settings"));
        assert_eq!(dialog.shell.width, 680.0);
        assert!(dialog.show_close);
        assert!(!dialog.shell.palette.dark, "палитра конструктора — переданная светлая");

        let confirm = ConfirmDialog::new(palette(true), Lang::En, "delete", "Delete project?", "Delete", true);
        assert!(confirm.danger);
        assert_eq!(confirm.confirm_label.as_ref(), "Delete");
        assert_eq!(confirm.cancel_label.as_ref(), "Cancel", "отмена — словарь набора на языке конструктора");
        assert_eq!(confirm.shell.width, CONFIRM_OUTER_W);
        assert!(confirm.lines.is_empty());

        let prompt = PromptDialog::new(p, Lang::Ru, "rename", "Переименовать", "Сохранить");
        assert!(prompt.can_submit, "по умолчанию подтвердить можно; запрет ставит вызывающий по своему полю");
        assert_eq!(prompt.confirm_label.as_ref(), "Сохранить");
    }

    #[test]
    fn derived_ids_are_stable_and_distinct() {
        let dialog = Dialog::new(palette(false), Lang::Ru, "settings", "Настройки", 520.0);
        let shell = &dialog.shell;
        assert_eq!(shell.derived_id("close"), ElementId::from("settings-close"));
        assert_eq!(shell.derived_id("title"), ElementId::from("settings-title"));
        assert_ne!(shell.derived_id("close"), shell.derived_id("cancel"));
        let again = Dialog::new(palette(false), Lang::Ru, "settings", "Настройки", 520.0);
        assert_eq!(again.shell.derived_id("close"), shell.derived_id("close"), "id стабилен между кадрами");
    }

    #[test]
    #[should_panic(expected = "диалог без имени для диктора")]
    fn empty_dialog_name_panics() {
        let _ = Dialog::new(palette(false), Lang::Ru, "empty", "", 520.0);
    }

    #[test]
    #[should_panic(expected = "подтверждение без подписи кнопки действия")]
    fn empty_confirm_label_panics() {
        let _ = ConfirmDialog::new(palette(false), Lang::Ru, "confirm", "Удалить?", "", true);
    }

    #[test]
    fn dictionary_defaults_cover_ru_and_en() {
        // «Закрыть» и «Отмена» в словаре набора уже есть (lang.rs): диалог без
        // переопределений покажет их на обоих языках без новых ключей.
        assert_eq!(tr(Lang::Ru, "Закрыть"), "Закрыть");
        assert_eq!(tr(Lang::En, "Закрыть"), "Close");
        assert_eq!(tr(Lang::En, "Отмена"), "Cancel");
    }
}
