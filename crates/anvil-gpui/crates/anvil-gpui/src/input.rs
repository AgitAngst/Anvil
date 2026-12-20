//! Однострочный текстовый ввод и поиск: поле на штатном обработчике GPUI
//! ([`EntityInputHandler`] поверх [`ElementInputHandler`]) — текст, выделение,
//! курсор, IME-композиция (кириллица и любой другой ввод с клавиатуры), вставка из
//! буфера, очистка, фокус и доступность.
//!
//! Числа и цвета — те же, что у `search_field`/`search_field_with_id` и полей ввода
//! в `anvil-ui` (`crates/anvil-ui/src/widgets.rs`) и в `docs/STYLE.md`: высота 30
//! ([`sizes::CONTROL_H`]), радиус 6 ([`sizes::RADIUS_CONTROL`]), фон `field`, рамка
//! `border`, текст 14 ([`BODY`]; `.mono(..)` — моноширинный 13, как поле с
//! `mono` в egui-наборе, рамка ошибки `.error(..)` — 1 px `danger` старше
//! фокуса), подсказка `faint`; у поиска слева лупа 16 цвета
//! `faint`, поля по краям 8/6 — как `inner_margin` в egui-поиске. Видимая рамка
//! фокуса — 2 px `accent_text` ([`sizes::FOCUS_RING_W`]), общее правило набора
//! (`docs/GPUI-KIT.md` §3.2); в egui поиске в фокусе рамка 1 px цвета `accent`,
//! здесь рамка фокуса приводит к общему виду набора.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): имя для диктора —
//! обязательный аргумент конструктора, оно же база `ElementId` элемента (имена
//! полей одного экрана должны различаться; другой стабильный `id` ставит
//! `.element_id(..)`). Конструктор сам ставит роль `TextInput`, имя, значение и
//! подсказку (`aria_value`/`aria_placeholder`), фокус и остановку Tab.
//! Палитра — обязательный аргумент: без неё поле не собирается, тёмной
//! подстановки нет, как у кнопок набора. Ручку фокуса с остановкой Tab
//! ([`crate::a11y::tab_stop_handle`]) создаёт и хранит вид программы; поле —
//! [`Focusable`]-сущность, получить ручку обратно можно [`TextInput::focus_handle`].
//!
//! Поле — сущность (view), а не `RenderOnce`: [`EntityInputHandler`] в GPUI
//! работает только с сущностью — [`Window::handle_input`] регистрирует
//! [`ElementInputHandler`] с `Entity<V>` во время отрисовки, и все события IME
//! приходят методами треита в `Context<Self>`. Поэтому состояние (текст,
//! выделение, композиция) живёт в сущности, а программу о сменах уведомляют
//! обработчики `.on_change(..)`/`.on_submit(..)`; обратная связь «программа
//! задала текст» — [`TextInput::set_value`]/[`TextInput::clear`] из любого
//! `update` сущности (платформе сообщается через
//! [`Window::notify_text_input_changed`]).
//!
//! Клавиатура: печатные символы (включая кириллицу раскладки) приходят от
//! платформы через `replace_text_in_range` — собственного обработчика
//! печатных клавиш здесь нет, поэтому IME работает штатными средствами GPUI.
//! Бэкенды GPUI (Windows IMM, X11, Wayland) зовут `replace_and_mark_text_in_range`
//! и commit/отмену композиции через `replace_text_in_range` с `range=None`:
//! `None` тогда означает живой marked-диапазон, а без композиции — выделение.
//! Редактирующие клавиши обрабатываются своим `on_key_down`: Backspace/Delete
//! (с Ctrl/Alt — по словам), ←/→ (с Ctrl/Alt — по словам, с Shift — выделение),
//! Home/End, Ctrl/Cmd+A/C/X/V, Enter — submit; Ctrl+X/C без выделения ничего
//! не делают (буфер обмена пустым не затирается, символ слева не удаляется);
//! Esc схлопывает выделение, а в
//! поле поиска дополнительно очищает текст. Мышь: клик ставит курсор,
//! перетаскивание выделяет, двойной клик выделяет слово, тройной — всё.
//! Длинный текст прокручивается за курсором внутри поля.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod input;
//! pub use input::TextInput;
//!
//! // в состоянии вида программы — сущность поля создаётся один раз:
//! //   search: Entity<TextInput> = cx.new(|cx| {
//! //       TextInput::search(palette, tr(lang, "Поиск проектов"),
//! //           tr(lang, "Найти проект или действие…"), tr(lang, "Очистить поиск"),
//! //           tab_stop_handle(cx))
//! //       .shortcut(&["Ctrl", "K"])
//! //       .on_change(move |value, _window, _cx| { /* фильтр */ })
//! //   })
//! // отрисовка: поле — сущность, в дерево вставляется как есть:
//! cx.entity(self.search.clone())
//! ```
//!
//! Парольное поле (`.password(true)`): видимый текст — по одному
//! маркеру `•` на каждый символ (не байт и не юнит UTF-16: астральный
//! символ — один маркер), но значение программы (`text_value`/`on_change`/
//! `on_submit`) остаётся настоящим. Платформе и дикторам поле отдаёт
//! замаскированный вид согласованно: длины и диапазоны в единицах UTF-16
//! в парольном режиме — индексы символов замаскированной строки
//! (`text_for_range` возвращает маркеры, а не буквы), `aria_value` —
//! маркеры; курсор, выделение, IME-подстановка и мышь пересчитываются
//! между настоящими байтами UTF-8 и замаскированными координатами в
//! единственном месте — помощниках `password_*` ниже. Копирование в
//! буфер обмена в парольном режиме ничего не пишет; вырезание (Ctrl+X)
//! удаляет выделение локально, тоже не трогая буфер. Ограничение GPUI:
//! окно кандидатов IME платформа рисует из собственной композиции, поэтому
//! строку композиции (`replace_and_mark_text_in_range`) скрыть из
//! кандидат-окна отсюда нельзя — скрыты вид, `text_for_range` и a11y.
//!
//! Ограничения: одна строка (переводы строки и табы при вставке вырезаются),
//! нет автодополнения — оно не из `anvil-ui`;
//! `bounds_for_range`/`character_index_for_point` опираются на последний
//! отрисованный кадр (до первого кадра — `None`/границы элемента);
//! отключённое поле в UIA показывает `IsEnabled=True` — GPUI 0.3 не отдаёт
//! свойство `disabled` узла (fluent-API дива его не выставляет), недоступность
//! держит само поле, а не дерево.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, AnimationExt, App, BorderStyle, Bounds, ClipboardItem, Context, Corners, Edges, ElementId,
    ElementInputHandler, EntityInputHandler, FocusHandle, Focusable, Hsla, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, Role, ShapedLine, SharedString, TextInputAction,
    TextInputConfiguration, TextRun, UTF16Selection, UnderlineStyle, Window, canvas, div, point, px,
};

use crate::icons::Icon;
use crate::kbd::KbdCombo;
use crate::motion::{Curve, Motion};
use crate::palette::Palette;
use crate::sizes;
use crate::typography::{BODY, Role as TextRole};

/// Стоимость: поля внутри кадра, px (`inner_margin` поиска в egui: слева 8, справа 6).
const PAD_LEFT: f32 = 8.0;
const PAD_RIGHT: f32 = 6.0;
/// Зазор между значком лупы и текстом, px (`GAP_Y`).
const ICON_GAP: f32 = sizes::GAP_Y;
/// Зазор между текстом и правым слотом (клавиши/кнопка очистки), px.
const RIGHT_GAP: f32 = sizes::GAP_X;
/// Толщина курсора, px (`FOCUS_RING_W` у рамки фокуса — тот же масштаб, 2).
const CARET_W: f32 = sizes::FOCUS_RING_W;
/// Запас под курсор при прокрутке, px.
const CARET_PAD: f32 = 2.0;
/// Кнопка очистки внутри поля: квадрат, px (значок 16 внутри).
const CLEAR_SIZE: f32 = 22.0;

/// Обработчик смены текста: новое значение целиком (поле однострочное).
type ValueHandler = Rc<dyn Fn(&str, &mut Window, &mut App) + 'static>;

// ─── UTF-16 ↔ UTF-8 ──────────────────────────────────────────────────────────
// Платформа GPUI говорит со вводом только в единицах UTF-16
// (`UTF16Selection`, `text_for_range`, `bounds_for_range`,
// `character_index_for_point`), а строка Rust — в байтах UTF-8. Ядро хранит
// смещения в байтах UTF-8 и всегда на границах символов; эти три функции —
// единственное место пересчёта, и все они тестируются на кириллице и эмодзи.

/// Длина строки в единицах UTF-16 (суррогатная пара астрального символа — 2).
pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Байтовое смещение UTF-8 → смещение в UTF-16. Смещение внутри символа
/// (не на границе) прижимается вниз к началу этого символа.
pub fn utf8_offset_to_utf16(text: &str, byte_offset: usize) -> usize {
    let byte_offset = snap_boundary_down(text, byte_offset);
    text[..byte_offset].encode_utf16().count()
}

/// Смещение в UTF-16 → байтовое смещение UTF-8. Смещение, попавшее внутрь
/// символа (между суррогатами пары), прижимается к концу этого символа:
/// курсор после символа однозначнее, чем перед ним, для IME и дикторов.
pub fn utf16_offset_to_utf8(text: &str, utf16_offset: usize) -> usize {
    let mut units = 0usize;
    for (byte, ch) in text.char_indices() {
        if units >= utf16_offset {
            return byte;
        }
        units += ch.len_utf16();
        if units >= utf16_offset {
            return byte + ch.len_utf8();
        }
    }
    text.len()
}

/// Прижать байтовое смещение вниз к границе символа (не дальше конца строки).
fn snap_boundary_down(text: &str, byte_offset: usize) -> usize {
    let mut offset = byte_offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

/// Диапазон UTF-16 → диапазон байтов UTF-8 с прижатием концов к границам.
fn utf16_range_to_utf8(text: &str, range: Range<usize>) -> Range<usize> {
    let start = utf16_offset_to_utf8(text, range.start);
    let end = utf16_offset_to_utf8(text, range.end);
    start.min(end)..start.max(end)
}

/// Диапазон байтов UTF-8 → диапазон в UTF-16 (для `adjusted_range` и IME).
fn utf8_range_to_utf16(text: &str, range: Range<usize>) -> Range<usize> {
    utf8_offset_to_utf16(text, range.start)..utf8_offset_to_utf16(text, range.end)
}

/// Однострочность: переводы строки, возврат каретки, табуляция и прочие
/// управляющие символы вставки вырезаются. Пробелы не трогаются.
fn sanitize_single_line(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_control()).collect()
}

// ─── Парольная маска: настоящий текст ↔ замаскированный вид ─────────────────
// Маска — один маркер на Unicode-символ настоящего текста: экран, платформа
// (IME) и дикторы видят только маркеры, а ядро (`Core`) хранит настоящий
// текст и байтовые смещения в нём. Все пересчёты между двумя мирами —
// только здесь: настоящая байтовая граница ↔ индекс символа ↔ байтовое
// смещение в замаскированной строке ↔ юнит UTF-16 замаскированной строки
// (маркер — BMP, один юнит, поэтому UTF-16-индекс маски равен индексу
// символа). Обычный режим везде тождественен прежним пересчётам.

/// Маркер пароля на экране и в платформенном виде.
const PASSWORD_MASK: char = '•';

/// Замаскированный вид текста: маркер на каждый символ (астральный —
/// один, буквенно-цифровой длины маркеров не выдают).
fn password_mask(text: &str) -> String {
    text.chars().map(|_| PASSWORD_MASK).collect()
}

/// Байтовое смещение начала символа с индексом `char_index` (за концом —
/// конец строки). Индекс символа — единственная мера длины маски.
fn password_char_byte(text: &str, char_index: usize) -> usize {
    text.char_indices().nth(char_index).map_or(text.len(), |(byte, _)| byte)
}

/// Индекс символа настоящего текста для настоящей байтовой границы
/// (смещение внутри символа прижимается вниз к его началу).
fn password_char_index(text: &str, real_byte: usize) -> usize {
    let byte = snap_boundary_down(text, real_byte);
    text[..byte].chars().count()
}

/// Настоящая граница → смещение в замаскированной строке (байты):
/// индекс символа × длина маркера; обычный режим — смещение как есть.
fn password_display_offset(text: &str, real_byte: usize, password: bool) -> usize {
    if password {
        password_char_index(text, real_byte) * PASSWORD_MASK.len_utf8()
    } else {
        snap_boundary_down(text, real_byte)
    }
}

/// Диапазон настоящего текста → диапазон замаскированной строки (байты
/// маркеров) для прогонов отрисовки: выделение и IME-подчёркивание.
fn password_display_range(text: &str, range: Range<usize>, password: bool) -> Range<usize> {
    let start = password_display_offset(text, range.start, password);
    let end = password_display_offset(text, range.end, password);
    start.min(end)..start.max(end)
}

/// Смещение в замаскированной строке (байт нарисованной линии) →
/// настоящая байтовая граница: по индексу символа в маске; обычный
/// режим — как есть, с прижатием к границе символа.
fn password_real_byte_for_display_offset(text: &str, display_byte: usize, password: bool) -> usize {
    if password {
        let char_index = display_byte / PASSWORD_MASK.len_utf8();
        password_char_byte(text, char_index)
    } else {
        snap_boundary_down(text, display_byte)
    }
}

/// Настоящий диапазон → диапазон в единицах UTF-16 платформенного вида:
/// в парольном режиме это индексы символов маски, иначе — прежний
/// пересчёт по настоящему тексту.
fn password_platform_range(text: &str, range: &Range<usize>, password: bool) -> Range<usize> {
    if password {
        let start = password_char_index(text, range.start);
        let end = password_char_index(text, range.end);
        start.min(end)..start.max(end)
    } else {
        utf8_range_to_utf16(text, range.clone())
    }
}

/// Диапазон в единицах UTF-16 платформенного вида → настоящий диапазон
/// в байтах: обратный к [`password_platform_range`]; концы прижимаются
/// к длине и упорядочиваются, как в `utf16_range_to_utf8`.
fn password_real_range_for_platform(text: &str, range: Range<usize>, password: bool) -> Range<usize> {
    if password {
        let count = text.chars().count();
        let start = password_char_byte(text, range.start.min(count));
        let end = password_char_byte(text, range.end.min(count));
        start.min(end)..start.max(end)
    } else {
        utf16_range_to_utf8(text, range)
    }
}

/// Текст для платформы по диапазону платформенного вида и его же
/// подтверждённый диапазон: в парольном режиме — только маркеры
/// (настоящие символы IME и дикторам не уходят), иначе — прежний путь.
fn password_platform_text(text: &str, range_utf16: Range<usize>, password: bool) -> (String, Range<usize>) {
    if password {
        let masked = password_real_range_for_platform(text, range_utf16, true);
        let adjusted = password_platform_range(text, &masked, true);
        let shown = PASSWORD_MASK.to_string().repeat(adjusted.end - adjusted.start);
        (shown, adjusted)
    } else {
        let range = utf16_range_to_utf8(text, range_utf16);
        let adjusted = utf8_range_to_utf16(text, range.clone());
        (text[range].to_owned(), adjusted)
    }
}

/// Что копирование кладёт в буфер: в парольном режиме — ничего
/// (`None` и для пустого выделения, и для полного), иначе — выделенное.
fn password_clipboard_text(text: &str, range: Range<usize>, password: bool) -> Option<String> {
    if password {
        return None;
    }
    let selected = text.get(range)?;
    (!selected.is_empty()).then(|| selected.to_owned())
}

// ─── Ядро редактирования (чистая логика, без GPUI) ───────────────────────────

/// Класс символа для границ слов: пробел, слово (буквы — включая кириллицу —
// цифры и `_`) или пунктуация. Граница слова — смена класса по правилам
/// стандартных редакторов: сначала пропускаются пробелы, потом символы
/// того же класса, что у первого непробельного.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Space,
    Word,
    Punct,
}

fn char_class(ch: char) -> CharClass {
    if ch == '_' || ch.is_alphanumeric() {
        CharClass::Word
    } else if ch.is_whitespace() {
        CharClass::Space
    } else {
        CharClass::Punct
    }
}

/// Граница слова слева от `byte`: пропустить пробелы, затем — символы класса
/// первого непробельного символа.
fn prev_word_boundary(text: &str, mut byte: usize) -> usize {
    byte = snap_boundary_down(text, byte);
    let mut class: Option<CharClass> = None;
    for (offset, ch) in text[..byte].char_indices().rev() {
        let cls = char_class(ch);
        match class {
            None if cls == CharClass::Space => {}
            None => class = Some(cls),
            Some(found) if cls == found => {}
            Some(_) => return offset + ch.len_utf8(),
        }
        if offset == 0 {
            return 0;
        }
    }
    0
}

/// Граница слова справа от `byte`: пропустить пробелы, затем — символы класса
/// первого непробельного символа.
fn next_word_boundary(text: &str, byte: usize) -> usize {
    let start = snap_boundary_down(text, byte);
    let mut class: Option<CharClass> = None;
    for (offset, ch) in text[start..].char_indices() {
        let cls = char_class(ch);
        match class {
            None if cls == CharClass::Space => {}
            None => class = Some(cls),
            Some(found) if cls == found => {}
            Some(_) => return start + offset,
        }
    }
    text.len()
}

/// Диапазон непрерывного прогона одного класса вокруг `byte` (двойной клик).
fn class_run_around(text: &str, byte: usize) -> Range<usize> {
    if text.is_empty() {
        return 0..0;
    }
    let byte = snap_boundary_down(text, byte.min(text.len()));
    let byte = if byte == text.len() { prev_word_boundary(text, byte) } else { byte };
    let Some(ch) = text[byte..].chars().next() else {
        return byte..byte;
    };
    let cls = char_class(ch);
    let start = {
        let mut at = byte;
        for (offset, prev) in text[..byte].char_indices().rev() {
            if char_class(prev) != cls {
                break;
            }
            at = offset;
        }
        at
    };
    let mut end = text.len();
    for (offset, next) in text[byte..].char_indices() {
        if char_class(next) != cls {
            end = byte + offset;
            break;
        }
    }
    start..end
}

/// Состояние текста: строка, выделение (якорь+голова в байтах UTF-8, всегда
/// на границах символов), IME-композиция (`marked`). Все методы возвращают,
/// изменился ли текст — по этому полю зовут `on_change` и уведомляют платформу.
#[derive(Debug, Default)]
struct Core {
    text: String,
    anchor: usize,
    head: usize,
    /// Диапазон IME-композиции в байтах UTF-8; `None` — композиции нет.
    marked: Option<Range<usize>>,
}

impl Core {
    #[allow(dead_code)] // конструктор для тестов ядра; рабочее ядро собирает `Default` + `set_value`
    fn new(text: String) -> Core {
        let end = text.len();
        Core { text, anchor: end, head: end, marked: None }
    }

    /// Каретка (голова выделения) в байтах UTF-8.
    fn caret(&self) -> usize {
        self.head
    }

    /// Выделение диапазоном, начало не позже конца.
    fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    /// Диапазон, который платформа подразумевает под `None`: живая
    /// IME-композиция важнее выделения — повторные обновления композиции
    /// и её commit/отмена с `None` обязаны заменить именно её, иначе
    /// старая композиция дублируется в тексте.
    fn platform_range(&self) -> Range<usize> {
        self.marked.clone().unwrap_or_else(|| self.range())
    }

    /// Курсор «развёрнут»: голова в начале диапазона (выделение ← Shift).
    fn reversed(&self) -> bool {
        self.head < self.anchor
    }

    fn set_caret(&mut self, byte: usize) {
        let byte = snap_boundary_down(&self.text, byte);
        self.anchor = byte;
        self.head = byte;
    }

    fn set_selection(&mut self, anchor: usize, head: usize) {
        self.anchor = snap_boundary_down(&self.text, anchor);
        self.head = snap_boundary_down(&self.text, head);
    }

    fn select_all(&mut self) {
        self.anchor = 0;
        self.head = self.text.len();
    }

    /// Заменить `range` текстом `replacement`: возвращает вставленный диапазон
    /// и `true`, если строка после замены другая. Каретка — за вставкой.
    fn replace(&mut self, range: Range<usize>, replacement: &str) -> (Range<usize>, bool) {
        let start = snap_boundary_down(&self.text, range.start.min(self.text.len()));
        let end = snap_boundary_down(&self.text, range.end.min(self.text.len())).max(start);
        let changed = self.text[start..end] != *replacement;
        self.text.replace_range(start..end, replacement);
        let inserted = start..start + replacement.len();
        self.set_caret(inserted.end);
        (inserted, changed)
    }

    /// Вставка в текущее выделение (или взамен `None`-диапазона платформы).
    #[allow(dead_code)] // путь тестов ядра; рабочая вставка — `replace` через UTF-16
    fn insert(&mut self, replacement: &str) -> bool {
        let range = self.range();
        self.replace(range, replacement).1
    }

    fn delete_backward(&mut self) -> bool {
        let range = self.range();
        if !range.is_empty() {
            return self.replace(range, "").1;
        }
        if self.head == 0 {
            return false;
        }
        let prev = self.text[..self.head].chars().next_back().map_or(0, |ch| self.head - ch.len_utf8());
        self.replace(prev..self.head, "").1
    }

    fn delete_forward(&mut self) -> bool {
        let range = self.range();
        if !range.is_empty() {
            return self.replace(range, "").1;
        }
        if self.head >= self.text.len() {
            return false;
        }
        let next = self.head + self.text[self.head..].chars().next().map_or(0, char::len_utf8);
        self.replace(self.head..next, "").1
    }

    fn delete_word_backward(&mut self) -> bool {
        let range = self.range();
        if !range.is_empty() {
            return self.replace(range, "").1;
        }
        let start = prev_word_boundary(&self.text, self.head);
        self.replace(start..self.head, "").1
    }

    fn delete_word_forward(&mut self) -> bool {
        let range = self.range();
        if !range.is_empty() {
            return self.replace(range, "").1;
        }
        let end = next_word_boundary(&self.text, self.head);
        self.replace(self.head..end, "").1
    }

    /// Движение каретки; `extend` (Shift) двигает голову, якорь остаётся.
    fn move_to(&mut self, target: usize, extend: bool) {
        if extend {
            self.head = snap_boundary_down(&self.text, target);
        } else {
            self.set_caret(target);
        }
    }

    fn move_left(&mut self, extend: bool) {
        if !extend && !self.range().is_empty() {
            self.set_caret(self.range().start);
            return;
        }
        let target = if self.head == 0 {
            0
        } else {
            self.text[..self.head].chars().next_back().map_or(0, |ch| self.head - ch.len_utf8())
        };
        self.move_to(target, extend);
    }

    fn move_right(&mut self, extend: bool) {
        if !extend && !self.range().is_empty() {
            self.set_caret(self.range().end);
            return;
        }
        let target = if self.head >= self.text.len() {
            self.text.len()
        } else {
            self.head + self.text[self.head..].chars().next().map_or(0, char::len_utf8)
        };
        self.move_to(target, extend);
    }

    fn move_word_left(&mut self, extend: bool) {
        let target = prev_word_boundary(&self.text, self.head);
        self.move_to(target, extend);
    }

    fn move_word_right(&mut self, extend: bool) {
        let target = next_word_boundary(&self.text, self.head);
        self.move_to(target, extend);
    }

    fn move_home(&mut self, extend: bool) {
        self.move_to(0, extend);
    }

    fn move_end(&mut self, extend: bool) {
        let end = self.text.len();
        self.move_to(end, extend);
    }

    fn clear(&mut self) -> bool {
        let changed = !self.text.is_empty();
        self.text.clear();
        self.anchor = 0;
        self.head = 0;
        self.marked = None;
        changed
    }

    fn set_value(&mut self, text: &str) -> bool {
        let clean = sanitize_single_line(text);
        let changed = self.text != clean;
        self.text = clean;
        let end = self.text.len();
        self.anchor = end;
        self.head = end;
        self.marked = None;
        changed
    }
}

// ─── Поле ────────────────────────────────────────────────────────────────────

/// Кадр, который рисовка оставляет для мыши и IME: последняя сформированная
/// строка, её начало в оконных координатах и горизонтальная прокрутка.
/// Живёт в общей ячейке сущности и замыкания `canvas`.
#[derive(Default)]
struct PaintState {
    line: Option<ShapedLine>,
    /// Начало текста в окне (уже со сдвигом прокрутки).
    origin: Point<Pixels>,
    bounds: Bounds<Pixels>,
    scroll_x: f32,
}

impl PaintState {
    /// Байтовый индекс в тексте под точкой окна (ближайшая граница символа).
    fn byte_index_for_point(&self, point_in_window: Point<Pixels>) -> Option<usize> {
        let line = self.line.as_ref()?;
        let local_x = point_in_window.x - self.origin.x;
        Some(line.closest_index_for_x(local_x))
    }
}

/// Однострочное поле ввода / поле поиска. Сущность: создаётся один раз в
/// `cx.new`, в дерево вставляется клоном сущности; пары «текст в программе» —
/// через `on_change` наружу и [`TextInput::set_value`] внутрь.
pub struct TextInput {
    palette: Palette,
    /// Имя для диктора; база `ElementId`, пока не задан `.element_id(..)`.
    name: SharedString,
    element_id: Option<ElementId>,
    focus_handle: FocusHandle,
    placeholder: SharedString,
    /// Поле поиска: лупа слева, кнопка очистки справа, `EnterKeyHint::Search`.
    search: bool,
    /// Моноширинный текст 13 (`text_field_named` с `mono` в egui-наборе: пути,
    /// правила, команды), иначе обычный текст 14 ([`BODY`]).
    mono: bool,
    /// Парольное поле: вид, платформа и a11y — только маркеры (см. шапку
    /// модуля); значение программы остаётся настоящим.
    password: bool,
    /// Ошибка поля: рамка 1 px `danger` старше фокуса (как `text_field` с
    /// `error` в egui-наборе); пару к полю рисует вызывающий (`ErrorLine`).
    error: bool,
    clear_name: SharedString,
    clearable: bool,
    shortcut_keys: Vec<String>,
    disabled: bool,
    core: Core,
    paint: Rc<RefCell<PaintState>>,
    drag_anchor: Option<usize>,
    on_change: Option<ValueHandler>,
    on_submit: Option<ValueHandler>,
}

impl TextInput {
    /// Обычное однострочное поле: палитра, имя для диктора и ручка фокуса
    /// с остановкой Tab — обязательны. Подсказку ставят `.placeholder(..)`.
    pub fn new(palette: Palette, name: impl Into<SharedString>, focus_handle: FocusHandle) -> TextInput {
        TextInput::build(palette, name.into(), focus_handle, false, SharedString::default())
    }

    /// Поле поиска со значком лупы и кнопкой очистки: имя поля, подсказка
    /// (`hint` в `anvil-ui`) и имя кнопки очистки для диктора — обязательны.
    pub fn search(
        palette: Palette,
        name: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        clear_name: impl Into<SharedString>,
        focus_handle: FocusHandle,
    ) -> TextInput {
        TextInput {
            clear_name: clear_name.into(),
            ..TextInput::build(palette, name.into(), focus_handle, true, placeholder.into())
        }
    }

    fn build(
        palette: Palette,
        name: SharedString,
        focus_handle: FocusHandle,
        search: bool,
        placeholder: SharedString,
    ) -> TextInput {
        debug_assert!(!name.is_empty(), "поле ввода без имени для диктора");
        TextInput {
            palette,
            name,
            element_id: None,
            focus_handle,
            placeholder,
            search,
            mono: false,
            password: false,
            error: false,
            clear_name: SharedString::default(),
            clearable: search,
            shortcut_keys: Vec::new(),
            disabled: false,
            core: Core::default(),
            paint: Rc::new(RefCell::new(PaintState::default())),
            drag_anchor: None,
            on_change: None,
            on_submit: None,
        }
    }

    /// Стабильный `id` элемента, если имя не годится его базой (одинаковые
    /// имена полей на экране) или поле — строка списка. Роль, имя и фокус
    /// ставит конструктор при отрисовке, как у кнопок набора.
    pub fn element_id(mut self, id: ElementId) -> TextInput {
        self.element_id = Some(id);
        self
    }

    fn id(&self) -> ElementId {
        self.element_id.clone().unwrap_or_else(|| ElementId::from(format!("text-input-{}", self.name)))
    }

    /// Подсказка пустого поля (`faint`, как `hint_text` в `anvil-ui`);
    /// в дерево уходит `aria_placeholder`.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> TextInput {
        self.placeholder = placeholder.into();
        self
    }

    /// Начальное значение; каретка — в конец.
    pub fn value(self, text: impl Into<String>) -> TextInput {
        let mut this = self;
        this.core.set_value(&text.into());
        this
    }

    /// Моноширинный текст 13 вместо обычного 14: технические значения
    /// (путь, правило), как поле с `mono` в egui-наборе.
    pub fn mono(mut self, mono: bool) -> TextInput {
        self.mono = mono;
        self
    }

    /// Парольное поле: на экране, платформе (IME-диапазоны и длины — в
    /// индексах символов маски) и в `aria_value` — только маркеры `•`,
    /// по одному на символ; копирование в буфер отключено, вырезание не
    /// пишет в буфер. `text_value`/`on_change`/`on_submit` отдают
    /// настоящее значение — оно нужно вызывающему для входа.
    pub fn password(mut self, password: bool) -> TextInput {
        self.password = password;
        self
    }

    /// Ошибка поля: рамка `danger` старше рамки фокуса, как поле с `error`
    /// в egui-наборе. Текст ошибки под полем (`ErrorLine`) ставит вызывающий.
    pub fn error(mut self, error: bool) -> TextInput {
        self.error = error;
        self
    }

    /// Кнопка очистки в поле (у поиска включена по умолчанию).
    pub fn clearable(mut self, clearable: bool) -> TextInput {
        self.clearable = clearable;
        self
    }

    /// Имя кнопки очистки для диктора. У обычного поля кнопка очистки без
    /// имени не появляется: имя задаётся здесь явно, как семантика вообще.
    pub fn clear_name(mut self, name: impl Into<SharedString>) -> TextInput {
        self.clear_name = name.into();
        self.clearable = true;
        self
    }

    /// Подсказка сочетания вызова поля справа (`Ctrl K` в `anvil-ui`):
    /// декоративные чипы [`KbdCombo`], пока поле пустое; с текстом на их
    /// месте — кнопка очистки, если она включена. Имя сочетания для диктора
    /// несёт `aria_keyshortcuts` не ставится: поле уже названо своим именем.
    pub fn shortcut(mut self, keys: &[&str]) -> TextInput {
        self.shortcut_keys = keys.iter().map(|key| (*key).to_owned()).collect();
        self
    }

    /// Отключённое поле: текст `faint`, без фокуса, остановки Tab, мыши и
    /// IME (`accepts_text_input = false`); узел с ролью, именем и значением
    /// в дереве остаётся — как отключённая кнопка набора.
    pub fn disabled(mut self, disabled: bool) -> TextInput {
        self.disabled = disabled;
        self
    }

    /// Обработчик смены текста: зовётся один раз на каждую правку (печать,
    /// IME, вставка, удаление, очистка, программный `set_value`) с новым
    /// значением целиком. Замыкание не получает вид поля — значение уже в
    /// аргументе; вид программы захватывают сами, как в `on_click` кнопок.
    pub fn on_change(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> TextInput {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// Обработчик Enter: значение целиком, как есть на момент нажатия.
    pub fn on_submit(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> TextInput {
        self.on_submit = Some(Rc::new(handler));
        self
    }

    /// Текущий текст.
    pub fn text_value(&self) -> &str {
        &self.core.text
    }

    /// Ручка фокуса поля (ту же передали в конструктор).
    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    /// Выделение в байтах UTF-8 (для тестов программы и своих действий).
    pub fn selection(&self) -> Range<usize> {
        self.core.range()
    }

    /// Программно задать текст: одна строка (управляющие символы вырезаются),
    /// каретка в конец, композиция сброшена; платформе — уведомление о смене.
    /// `on_change` при этом зовётся, если текст на самом деле изменился.
    pub fn set_value(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if self.core.set_value(text) {
            self.after_text_change(window, cx);
        } else {
            cx.notify();
        }
    }

    /// Очистить поле (тот же контракт, что у [`TextInput::set_value`]).
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if self.core.clear() {
            self.after_text_change(window, cx);
        } else {
            cx.notify();
        }
    }

    /// Сменить палитру на ходу (тема/акцент программы): текст, выделение и
    /// композиция при этом не трогаются — поле перекрашивается целиком.
    pub fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        cx.notify();
    }

    /// Перелокализовать имя и подсказку на ходу (смена языка окна): текст,
    /// выделение и композиция не трогаются; `id` элемента при смене имени
    /// не меняется, если задан `.element_id(..)`, — иначе он выводится из
    /// имени, и перестройка с новым именем даст новый узел дерева.
    pub fn set_localization(
        &mut self,
        name: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.name = name.into();
        self.placeholder = placeholder.into();
        cx.notify();
    }

    /// Моноширинный ли текст сейчас (после `.mono(..)`/`.set_mono(..)`).
    pub fn is_mono(&self) -> bool {
        self.mono
    }

    /// Парольное ли поле сейчас (после `.password(..)`/`.set_password(..)`).
    pub fn is_password(&self) -> bool {
        self.password
    }

    /// Сменить парольный режим на ходу: текст, выделение и композиция не
    /// трогаются — меняется только вид, платформенные координаты и a11y.
    pub fn set_password(&mut self, password: bool, cx: &mut Context<Self>) {
        if self.password != password {
            self.password = password;
            cx.notify();
        }
    }

    /// Ошибка ли поля сейчас (после `.error(..)`/`.set_error(..)`).
    pub fn has_error(&self) -> bool {
        self.error
    }

    /// Сменить моноширинность на ходу (текст и выделение не трогаются).
    pub fn set_mono(&mut self, mono: bool, cx: &mut Context<Self>) {
        if self.mono != mono {
            self.mono = mono;
            cx.notify();
        }
    }

    /// Сменить ошибку поля на ходу: рамка `danger` старше фокуса.
    pub fn set_error(&mut self, error: bool, cx: &mut Context<Self>) {
        if self.error != error {
            self.error = error;
            cx.notify();
        }
    }

    /// Сменить подсказку пустого поля на ходу (имя для диктора не трогается).
    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    /// Перелокализовать имя кнопки очистки (поиск).
    pub fn set_clear_name(&mut self, name: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.clear_name = name.into();
        cx.notify();
    }

    /// Выделить весь текст.
    pub fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.core.select_all();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    /// Текст изменился: платформе — о содержимом, программе — `on_change`,
    /// виду — перерисовку. Обработчик клонируем из-под мутабельного доступа.
    fn after_text_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus_handle);
        if let Some(handler) = self.on_change.clone() {
            let value = self.core.text.clone();
            handler(&value, window, cx);
        }
        cx.notify();
    }

    /// Вставить текст вместо диапазона UTF-16 (путь IME/платформы и paste):
    /// диапазон `None` — живая композиция, без неё — текущее выделение
    /// (контракт бэкендов GPUI: commit и отмена композиции приходят с `None`
    /// и обязаны заменить marked, а не вставить рядом с ним); композиция
    /// сбрасывается. Возвращает, изменился ли текст. Платформу уведомляет
    /// вызывающий путь.
    fn replace_utf16(&mut self, range: Option<Range<usize>>, text: &str) -> bool {
        let byte_range = match range {
            Some(range) => password_real_range_for_platform(&self.core.text, range, self.password),
            None => self.core.platform_range(),
        };
        let clean = sanitize_single_line(text);
        let (_, changed) = self.core.replace(byte_range, &clean);
        self.core.marked = None;
        changed
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let keystroke = &event.keystroke;
        let key = keystroke.key.as_str();
        let mods = &keystroke.modifiers;
        let word = mods.control || mods.alt;
        let extend = mods.shift;
        let shortcut = mods.control || mods.platform;

        let before_text = self.core.text.clone();
        let before_selection = (self.core.anchor, self.core.head);

        match key {
            "backspace" if word => {
                self.core.delete_word_backward();
            }
            "backspace" => {
                self.core.delete_backward();
            }
            "delete" if word => {
                self.core.delete_word_forward();
            }
            "delete" => {
                self.core.delete_forward();
            }
            "left" | "arrowleft" if word => self.core.move_word_left(extend),
            "left" | "arrowleft" => self.core.move_left(extend),
            "right" | "arrowright" if word => self.core.move_word_right(extend),
            "right" | "arrowright" => self.core.move_right(extend),
            "home" => self.core.move_home(extend),
            "end" => self.core.move_end(extend),
            "escape" => {
                if self.core.range().is_empty() && self.search {
                    self.core.clear();
                } else {
                    self.core.set_caret(self.core.caret());
                }
            }
            "enter" => {
                if let Some(handler) = self.on_submit.clone() {
                    let value = self.core.text.clone();
                    handler(&value, window, cx);
                }
            }
            _ if shortcut => match key.to_ascii_lowercase().as_str() {
                "a" => self.core.select_all(),
                "c" => self.copy_selection(cx),
                "x" => {
                    // Без выделения вырезать нечего: delete_backward здесь
                    // удалил бы символ слева, а copy_selection пустым
                    // выделением буфер не трогает — остаётся полное бездействие.
                    // Парольное поле: copy_selection ничего не пишет, а
                    // выделение удаляется локально.
                    if !self.core.range().is_empty() {
                        self.copy_selection(cx);
                        self.core.delete_backward();
                    }
                }
                "v" => {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(text) = item.text()
                    {
                        let text = text.clone();
                        self.replace_utf16(None, &text);
                    }
                }
                _ => {}
            },
            // Печатные символы не здесь: их вставляет платформа через
            // `replace_text_in_range` (IME решает, что и когда), иначе
            // кириллица раскладки и композиции ломались бы своим путём.
            _ => {}
        }

        if self.core.text != before_text {
            self.after_text_change(window, cx);
        } else if (self.core.anchor, self.core.head) != before_selection {
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
        }
    }

    fn copy_selection(&self, cx: &mut Context<Self>) {
        // Парольное поле в буфер ничего не пишет (ни копированием, ни
        // вырезанием выше) — настоящее значение наружу не уходит.
        if let Some(selected) = password_clipboard_text(&self.core.text, self.core.range(), self.password) {
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
        }
    }

    fn handle_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || event.button != MouseButton::Left {
            return;
        }
        self.focus_handle.focus(window, cx);
        let Some(byte) = self.paint.borrow().byte_index_for_point(event.position) else {
            return;
        };
        // Нарисованная линия в парольном поле — маска: её байты пересчитываются
        // в настоящие границы по индексу символа-маркера.
        let byte = password_real_byte_for_display_offset(&self.core.text, byte, self.password);
        let byte = snap_boundary_down(&self.core.text, byte);
        match event.click_count {
            0 | 1 => {
                self.core.set_caret(byte);
                self.drag_anchor = Some(byte);
            }
            2 => {
                let word = class_run_around(&self.core.text, byte);
                self.core.set_selection(word.start, word.end);
                self.drag_anchor = Some(word.start);
            }
            _ => self.core.select_all(),
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn handle_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.disabled || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Some(anchor) = self.drag_anchor else {
            return;
        };
        let Some(byte) = self.paint.borrow().byte_index_for_point(event.position) else {
            return;
        };
        let byte = password_real_byte_for_display_offset(&self.core.text, byte, self.password);
        self.core.set_selection(anchor, snap_boundary_down(&self.core.text, byte));
        cx.notify();
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

// ─── Отрисовка ───────────────────────────────────────────────────────────────

/// Цвет GPUI из канала палитры.
fn col(color: gpui::Rgba) -> Hsla {
    color.into()
}

/// Рамка поля `(толщина, цвет)`: ошибка — 1 px `danger` и она старше фокуса
/// (как рамка `text_field` с `error` в egui-наборе), фокус — 2 px
/// `accent_text` (общее правило набора, см. шапку модуля), покой — 1 px
/// `border`. Чистая функция: её проверяет тест без окна.
pub(crate) fn field_border(palette: &Palette, focused: bool, error: bool) -> (f32, gpui::Rgba) {
    if error {
        (1.0, palette.danger)
    } else if focused {
        (sizes::FOCUS_RING_W, palette.accent_text)
    } else {
        (1.0, palette.border)
    }
}

/// Прямоугольник одним цветом для выделения и каретки.
fn paint_rect(window: &mut Window, bounds: Bounds<Pixels>, color: Hsla) {
    window.paint_quad(PaintQuad {
        bounds,
        corner_radii: Corners::all(px(0.0)),
        background: color.into(),
        border_widths: Edges::all(px(0.0)),
        border_color: color,
        border_style: BorderStyle::default(),
    });
}

/// Строить прогоны строки: обычный текст одним цветом; IME-композиция —
/// тем же цветом, но с подчёркиванием (стандартный вид marked text).
fn shaped_runs(text: &str, marked: &Option<Range<usize>>, font: gpui::Font, color: Hsla) -> Vec<TextRun> {
    let run = |len: usize, underline: bool| TextRun {
        len,
        font: font.clone(),
        color,
        underline: underline.then_some(UnderlineStyle { thickness: px(1.0), color: Some(color), wavy: false }),
        ..Default::default()
    };
    match marked {
        Some(marked) if !marked.is_empty() => {
            let mut runs = Vec::new();
            if marked.start > 0 {
                runs.push(run(marked.start, false));
            }
            runs.push(run(marked.end - marked.start, true));
            if marked.end < text.len() {
                runs.push(run(text.len() - marked.end, false));
            }
            runs
        }
        _ => vec![run(text.len(), false)],
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let focused = !self.disabled && self.focus_handle.is_focused(window);
        let entity = cx.entity();
        let weak = entity.downgrade();

        // Снапшот для отрисовки кадра: текст, выделение, композиция.
        // Парольное поле рисуется маской, поэтому каретка, выделение и
        // marked в снапшоте — уже смещения в нарисованной строке (байты
        // маркеров), а ядро хранит настоящие; пересчёт — `password_*`.
        let text = self.core.text.clone();
        let has_text = !text.is_empty();
        let aria_text: SharedString = if self.password { password_mask(&text).into() } else { text.clone().into() };
        let selection = password_display_range(&text, self.core.range(), self.password);
        let marked = self.core.marked.clone().map(|marked| password_display_range(&text, marked, self.password));
        let caret_byte = password_display_offset(&text, self.core.caret(), self.password);
        let display_text: SharedString = if text.is_empty() {
            self.placeholder.clone()
        } else if self.password {
            password_mask(&text).into()
        } else {
            text.clone().into()
        };
        let text_color = if self.disabled { palette.faint } else { palette.text };
        // Моноширинное поле — роль 13, обычное — основной текст 14.
        let role: TextRole = if self.mono { TextRole::mono(13.0) } else { BODY };
        let paint_state = Rc::clone(&self.paint);
        let blink = Rc::new(Cell::new(0.0_f32));
        let paint_blink = Rc::clone(&blink);
        let focus_handle = self.focus_handle.clone();
        let paint_entity = entity.clone();
        let draw = canvas(
            move |_bounds, _window, _cx| {},
            move |bounds, _state, window, cx| {
                let runs = if text.is_empty() {
                    vec![TextRun {
                        len: display_text.len(),
                        font: role.font(),
                        color: col(palette.faint),
                        ..Default::default()
                    }]
                } else {
                    // Прогоны — по нарисованной строке: в парольном поле это
                    // маска, а marked/снапшот выше уже в её байтовых смещениях.
                    shaped_runs(&display_text, &marked, role.font(), col(text_color))
                };
                let line = window.text_system().shape_line(display_text.clone(), role.size_px(), &runs, None);

                // Прокрутка за кареткой: сначала верхняя граница по длине,
                // затем каретка обязана быть видна целиком.
                let caret = if text.is_empty() { 0 } else { caret_byte.min(display_text.len()) };
                let caret_x = f32::from(line.x_for_index(caret));
                let width = f32::from(bounds.size.width);
                let mut state = paint_state.borrow_mut();
                let max_scroll = (f32::from(line.width) - width).max(0.0);
                let mut scroll = state.scroll_x.min(max_scroll);
                if caret_x < scroll {
                    scroll = caret_x;
                } else if caret_x > scroll + width - CARET_PAD {
                    scroll = (caret_x - width + CARET_PAD).max(0.0);
                }
                state.scroll_x = scroll;

                let line_height = line.ascent + line.descent;
                let origin = point(bounds.origin.x - px(scroll), bounds.center().y - line_height / 2.0);
                state.line = Some(line.clone());
                state.origin = origin;
                state.bounds = bounds;
                drop(state);

                // Выделение — под текстом, мягкий акцент поверх `field`.
                if !selection.is_empty() {
                    let x0 = (f32::from(origin.x + line.x_for_index(selection.start))).max(f32::from(bounds.origin.x));
                    let x1 = (f32::from(origin.x + line.x_for_index(selection.end)))
                        .min(f32::from(bounds.origin.x + bounds.size.width));
                    if x1 > x0 {
                        paint_rect(
                            window,
                            Bounds::new(
                                point(px(x0), origin.y - px(2.0)),
                                gpui::size(px(x1 - x0), line_height + px(4.0)),
                            ),
                            col(palette.soft(palette.accent)),
                        );
                    }
                }

                let _ = line.paint(origin, line_height, gpui::TextAlign::Left, None, window, cx);

                // Каретка: фаза мигания < 1/2 — видна; при reduced motion
                // анимации нет, фаза остаётся 0 — каретка видна всегда.
                if focused && paint_blink.get() < 0.5 {
                    let x = f32::from(origin.x + line.x_for_index(caret));
                    paint_rect(
                        window,
                        Bounds::new(point(px(x), origin.y - px(2.0)), gpui::size(px(CARET_W), line_height + px(4.0))),
                        col(palette.accent_text),
                    );
                }

                if focused {
                    window.handle_input(&focus_handle, ElementInputHandler::new(bounds, paint_entity), cx);
                }
            },
        )
        .w_full()
        .h_full();

        let text_area = div().id(ElementId::from(format!("{}-text", self.id()))).flex_1().h_full().relative();
        let text_area = if self.disabled {
            text_area.child(draw)
        } else {
            let weak_down = weak.clone();
            let weak_move = weak.clone();
            let weak_up = weak.clone();
            let animated = if focused && !Motion::reduced(cx) {
                let phase = Rc::clone(&blink);
                div()
                    .w_full()
                    .h_full()
                    .child(draw)
                    .with_animation(
                        ElementId::from(format!("{}-caret-blink", self.id())),
                        crate::motion::repeat_synced_animation(crate::motion::BLINK, Curve::Standard),
                        move |this, delta| {
                            phase.set(delta);
                            this
                        },
                    )
                    .into_any_element()
            } else {
                div().w_full().h_full().child(draw).into_any_element()
            };
            text_area
                .cursor_text()
                .child(animated)
                .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                    if let Some(entity) = weak_down.upgrade() {
                        entity.update(cx, |this, cx| this.handle_mouse_down(event, window, cx));
                    }
                })
                .on_mouse_move(move |event: &MouseMoveEvent, _window, cx| {
                    if let Some(entity) = weak_move.upgrade() {
                        entity.update(cx, |this, cx| this.handle_mouse_move(event, cx));
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_event: &MouseUpEvent, _window, cx| {
                    if let Some(entity) = weak_up.upgrade() {
                        entity.update(cx, |this, cx| {
                            this.drag_anchor = None;
                            cx.notify();
                        });
                    }
                })
        };

        // Правый слот: очистка с текстом, иначе клавиши вызова (как в egui —
        // резерв под `Ctrl K` справа); оба — только у включённого поля.
        let show_clear = !self.disabled && self.clearable && has_text && !self.clear_name.is_empty();
        let show_shortcut = !show_clear && !self.shortcut_keys.is_empty();
        let mut row = div()
            .id(self.id())
            .key_context("TextInput")
            .h(sizes::px(sizes::CONTROL_H))
            .flex()
            .flex_row()
            .items_center()
            .pl(sizes::px(PAD_LEFT))
            .pr(sizes::px(PAD_RIGHT))
            .rounded(sizes::px(sizes::RADIUS_CONTROL))
            .bg(col(palette.field));
        // Рамка: ошибка (1 px danger) старше фокуса (2 px accent_text).
        let (border_w, border_c) = field_border(&palette, focused, self.error);
        row = if border_w >= sizes::FOCUS_RING_W {
            row.border_2().border_color(col(border_c))
        } else {
            row.border_1().border_color(col(border_c))
        };
        row = row.role(Role::TextInput).aria_label(self.name.clone()).aria_value(aria_text);
        if !self.placeholder.is_empty() {
            row = row.aria_placeholder(self.placeholder.clone());
        }
        if !self.disabled {
            let focus = self.focus_handle.clone();
            row = row
                .focusable()
                .track_focus(&self.focus_handle)
                .on_a11y_action(AccessibleAction::Focus, move |_data, window, cx| {
                    focus.focus(window, cx);
                })
                .on_a11y_action(AccessibleAction::ReplaceSelectedText, {
                    let weak_replace = weak.clone();
                    move |data, window, cx| {
                        let Some(gpui::accesskit::ActionData::Value(value)) = data else {
                            return;
                        };
                        let value = value.to_string();
                        if let Some(entity) = weak_replace.upgrade() {
                            entity.update(cx, |this, cx| {
                                // Явный диапазон выделения: у a11y-действия своя
                                // семантика, marked-подстановка пути IME здесь не нужна.
                                // Координаты — платформенные (в парольном поле
                                // это индексы символов маски, см. `replace_utf16`).
                                let selected =
                                    password_platform_range(&this.core.text, &this.core.range(), this.password);
                                if !this.disabled && this.replace_utf16(Some(selected), &value) {
                                    this.after_text_change(window, cx);
                                }
                            });
                        }
                    }
                })
                // UIA ValuePattern.SetValue приходит действием SetValue, а не
                // ReplaceSelectedText: значение заменяется целиком.
                .on_a11y_action(AccessibleAction::SetValue, {
                    let weak_set = weak.clone();
                    move |data, window, cx| {
                        let Some(gpui::accesskit::ActionData::Value(value)) = data else {
                            return;
                        };
                        let value = value.to_string();
                        if let Some(entity) = weak_set.upgrade() {
                            entity.update(cx, |this, cx| {
                                if this.disabled {
                                    return;
                                }
                                let whole = 0..password_platform_range(
                                    &this.core.text,
                                    &(0..this.core.text.len()),
                                    this.password,
                                )
                                .end;
                                if this.replace_utf16(Some(whole), &value) {
                                    this.after_text_change(window, cx);
                                }
                            });
                        }
                    }
                });
        }

        if self.search {
            row = row.child(
                div()
                    .flex_none()
                    .w(sizes::px(sizes::ICON_IN_CONTROL))
                    .h(sizes::px(sizes::ICON_IN_CONTROL))
                    .mr(sizes::px(ICON_GAP))
                    .child(Icon::Search.element(sizes::px(sizes::ICON_IN_CONTROL), col(palette.faint))),
            );
        }

        row = row.child(text_area);

        if show_clear {
            let weak_clear = weak.clone();
            let clear_id = ElementId::from(format!("{}-clear", self.id()));
            let group = format!("text-clear-{clear_id}");
            row = row.child(
                div()
                    .id(clear_id)
                    .role(Role::Button)
                    .aria_label(self.clear_name.clone())
                    .flex_none()
                    .w(sizes::px(CLEAR_SIZE))
                    .h(sizes::px(CLEAR_SIZE))
                    .ml(sizes::px(RIGHT_GAP))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .group(group.clone())
                    .child(
                        div()
                            .relative()
                            .w(sizes::px(sizes::ICON_IN_CONTROL))
                            .h(sizes::px(sizes::ICON_IN_CONTROL))
                            .child(Icon::Close.element(sizes::px(sizes::ICON_IN_CONTROL), col(palette.weak)))
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .opacity(0.0)
                                    .group_hover(group, |style| style.opacity(1.0))
                                    .child(Icon::Close.element(sizes::px(sizes::ICON_IN_CONTROL), col(palette.text))),
                            ),
                    )
                    .on_click(move |_event, window, cx| {
                        if let Some(entity) = weak_clear.upgrade() {
                            entity.update(cx, |this, cx| this.clear(window, cx));
                        }
                    }),
            );
        } else if show_shortcut {
            let keys: Vec<&str> = self.shortcut_keys.iter().map(String::as_str).collect();
            row = row.child(div().flex_none().ml(sizes::px(RIGHT_GAP)).child(KbdCombo::decorative(palette, keys)));
        }

        let weak_key = weak.clone();
        row.on_key_down(move |event: &KeyDownEvent, window, cx| {
            if let Some(entity) = weak_key.upgrade() {
                entity.update(cx, |this, cx| this.handle_key_down(event, window, cx));
            }
        })
    }
}

// ─── EntityInputHandler (штатный путь IME платформы) ─────────────────────────

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        // Парольное поле отдаёт платформе только маску: настоящие символы
        // в IME/дикторы не уходят, а координаты согласованы с длиной и
        // выделениями ниже (индексы символов маски, не юниты настоящего).
        let (shown, adjusted) = password_platform_text(&self.core.text, range_utf16, self.password);
        *adjusted_range = Some(adjusted);
        Some(shown)
    }

    fn selected_text_range(
        &mut self,
        ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if self.disabled && ignore_disabled_input {
            return None;
        }
        Some(UTF16Selection {
            range: password_platform_range(&self.core.text, &self.core.range(), self.password),
            reversed: self.core.reversed(),
        })
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.core.marked.as_ref().map(|marked| password_platform_range(&self.core.text, marked, self.password))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(marked) = self.core.marked.take() {
            self.core.set_caret(marked.end);
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        if self.replace_utf16(range, text) {
            self.after_text_change(window, cx);
        } else {
            cx.notify();
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        // `None` — повторное обновление идущей композиции (Windows IMM,
        // X11 preedit, Wayland set_marked_text зовут именно так): заменить
        // marked целиком, иначе каждое обновление дописывает композицию
        // к предыдущей. Без композиции `None` — текущее выделение.
        let byte_range = match range {
            Some(range) => password_real_range_for_platform(&self.core.text, range, self.password),
            None => self.core.platform_range(),
        };
        let clean = sanitize_single_line(new_text);
        let (inserted, changed) = self.core.replace(byte_range, &clean);
        self.core.marked = (!clean.is_empty()).then(|| inserted.clone());
        // `new_selected_range` — в UTF-16 от начала вставленного текста
        // (контракт NSTextInputClient/TSF): пересчитать в байты вставки.
        match new_selected_range {
            Some(selected) => {
                let sub = utf16_range_to_utf8(&clean, selected);
                self.core.set_selection(inserted.start + sub.start, inserted.start + sub.end);
            }
            None => self.core.set_caret(inserted.end),
        }
        if changed {
            self.after_text_change(window, cx);
        } else {
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
        }
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let state = self.paint.borrow();
        let Some(line) = state.line.as_ref() else {
            return Some(element_bounds);
        };
        // Диапазон платформы — в её координатах; линия нарисована из
        // платформенного вида (маски в парольном поле), поэтому в линию
        // идут смещения нарисованной строки.
        let range = password_real_range_for_platform(&self.core.text, range_utf16, self.password);
        let start = password_display_offset(&self.core.text, range.start, self.password);
        let end = password_display_offset(&self.core.text, range.end, self.password);
        let x0 = state.origin.x + line.x_for_index(start);
        let x1 = state.origin.x + line.x_for_index(end);
        let height = line.ascent + line.descent;
        Some(Bounds::new(point(x0, state.origin.y), gpui::size(x1 - x0, height)))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        match self.bounds_for_range(range_utf16, element_bounds, window, cx) {
            Some(bounds) => vec![bounds],
            None => Vec::new(),
        }
    }

    fn character_index_for_point(
        &mut self,
        point_in_window: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let byte = self.paint.borrow().byte_index_for_point(point_in_window)?;
        if self.password {
            // Платформенный индекс — в координатах маски: символ = маркер,
            // пустое поле рисует подсказку, и его индекс всегда 0.
            if self.core.text.is_empty() {
                return Some(0);
            }
            let real = password_real_byte_for_display_offset(&self.core.text, byte, true);
            return Some(password_char_index(&self.core.text, real));
        }
        Some(utf8_offset_to_utf16(&self.core.text, snap_boundary_down(&self.core.text, byte)))
    }

    fn set_selected_text_range(&mut self, range_utf16: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let range = password_real_range_for_platform(&self.core.text, range_utf16, self.password);
        self.core.set_selection(range.start, range.end);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        // Длина платформенного вида: в парольном поле — число маркеров
        // (символов), а не юнитов UTF-16 настоящего текста.
        Some(password_platform_range(&self.core.text, &(0..self.core.text.len()), self.password).end)
    }

    fn accepts_text_input(&self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        !self.disabled
    }

    fn text_input_configuration(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> TextInputConfiguration {
        TextInputConfiguration {
            autocorrect: false,
            autocapitalize: Default::default(),
            suggestions: false,
            input_action: if self.search { TextInputAction::Search } else { TextInputAction::Done },
        }
    }

    fn text_input_editable_range(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        Some(0..password_platform_range(&self.core.text, &(0..self.core.text.len()), self.password).end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    fn core(text: &str) -> Core {
        Core::new(text.to_owned())
    }

    fn contrast(a: gpui::Rgba, b: gpui::Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: gpui::Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Кириллица — один юнит UTF-16 на символ; смещения по обе стороны прямых.
    #[test]
    fn utf16_math_handles_cyrillic() {
        let text = "Привет, Anvil";
        assert_eq!(utf16_len(text), 13);
        assert_eq!(utf8_offset_to_utf16(text, 0), 0);
        assert_eq!(utf8_offset_to_utf16(text, "Привет".len()), 6);
        assert_eq!(utf16_offset_to_utf8(text, 6), "Привет".len());
        assert_eq!(utf16_offset_to_utf8(text, 13), text.len());
        assert_eq!(utf16_offset_to_utf8(text, 999), text.len());
        assert_eq!(utf8_offset_to_utf16(text, 999), 13);
        // Внутри двухбайтного символа — прижатие вниз к его началу.
        assert_eq!(utf8_offset_to_utf16(text, 1), 0);
        assert_eq!(utf8_offset_to_utf16(text, 2), 1);
    }

    /// Астральные символы — суррогатная пара: 2 юнита. Смещение между
    /// суррогатами прижимается к концу символа, а не рвёт пару.
    #[test]
    fn utf16_math_handles_astral_and_mid_pair() {
        let text = "a🚀б";
        assert_eq!(utf16_len(text), 4);
        assert_eq!(utf8_offset_to_utf16(text, 1), 1);
        assert_eq!(utf8_offset_to_utf16(text, 5), 3);
        assert_eq!(utf16_offset_to_utf8(text, 1), 1);
        assert_eq!(utf16_offset_to_utf8(text, 2), 5, "между суррогатами пара не рвётся");
        assert_eq!(utf16_offset_to_utf8(text, 3), 5);
        assert_eq!(utf16_offset_to_utf8(text, 4), text.len());
        let range = utf16_range_to_utf8(text, 1..3);
        assert_eq!(&text[range.clone()], "🚀");
        assert_eq!(utf8_range_to_utf16(text, range), 1..3);
    }

    #[test]
    fn sanitize_keeps_single_line_only() {
        assert_eq!(sanitize_single_line("поиск\nпо\tпроекту\r\n"), "поискпопроекту");
        assert_eq!(sanitize_single_line("обычный текст"), "обычный текст");
        assert_eq!(sanitize_single_line(""), "");
    }

    #[test]
    fn insert_replaces_selection_and_moves_caret() {
        let mut c = core("Собрать проект");
        c.set_selection(0, "Собрать".len());
        assert!(c.insert("Тесты"));
        assert_eq!(c.text, "Тесты проект");
        assert_eq!(c.caret(), "Тесты".len());
        assert!(c.range().is_empty());

        // Вставка того же текста поверх того же выделения — без смены.
        c.set_selection(0, "Тесты".len());
        assert!(!c.insert("Тесты"));
        assert_eq!(c.text, "Тесты проект");
    }

    #[test]
    fn delete_backward_and_forward_respect_edges() {
        let mut c = core("абв");
        c.set_caret(0);
        assert!(!c.delete_backward(), "в начале удалять нечего");
        assert!(c.delete_forward());
        assert_eq!(c.text, "бв");

        c.set_caret(c.text.len());
        assert!(!c.delete_forward(), "в конце удалять нечего");
        assert!(c.delete_backward());
        assert_eq!(c.text, "б");

        // С выделением удаление — выделение, а не соседний символ.
        let mut c = core("один два три");
        c.set_selection(0, "один ".len());
        assert!(c.delete_backward());
        assert_eq!(c.text, "два три");
        assert_eq!(c.caret(), 0);
    }

    #[test]
    fn word_boundaries_cover_cyrillic_and_punctuation() {
        let text = "найти проект: anvil-42 готово";
        let at = text.find("anvil").unwrap();
        // От начала слова влево класс-алгоритм берёт прогон предыдущего класса:
        // пробел пропущен, дальше пунктуация «:» — граница у её начала.
        assert_eq!(prev_word_boundary(text, at), text.find(':').unwrap());
        assert_eq!(next_word_boundary(text, at), text.find("-42").unwrap());

        let cyrillic = "поиск по проекту";
        let at_word = cyrillic.find("проекту").unwrap();
        assert_eq!(prev_word_boundary(cyrillic, at_word + 2), at_word);
        assert_eq!(next_word_boundary(cyrillic, at_word), cyrillic.len());

        // Из начала слова влево: пробел пропущен, граница — начало «по».
        assert_eq!(prev_word_boundary(cyrillic, cyrillic.find("проекту").unwrap()), cyrillic.find("по ").unwrap());
    }

    #[test]
    fn word_delete_and_moves() {
        let mut c = core("собери проект");
        c.set_caret(c.text.len());
        assert!(c.delete_word_backward());
        assert_eq!(c.text, "собери ");
        assert!(c.delete_word_backward());
        assert_eq!(c.text, "");

        let mut c = core("один два три");
        c.set_caret(0);
        c.move_word_right(false);
        assert_eq!(c.caret(), "один".len());
        // С Shift якорь остаётся на месте первого движения (конец «один»).
        c.move_word_right(true);
        assert_eq!(c.range(), "один".len().."один два".len());
        assert!(!c.reversed());
        // Обратно с Shift: голова встаёт сразу за пробелом после «два».
        c.move_word_left(true);
        assert_eq!(c.range(), "один".len().."один ".len());
    }

    #[test]
    fn arrows_collapse_selection_and_extend_with_shift_model() {
        // Байты UTF-8: а=0, б=2, в=4, г=6, д=8.
        let mut c = core("абвгд");
        c.set_selection(2, 6);
        c.move_left(false);
        assert_eq!(c.caret(), 2, "← без Shift схлопывает к началу выделения");
        c.set_selection(2, 6);
        c.move_right(false);
        assert_eq!(c.caret(), 6, "→ без Shift схлопывает к концу выделения");

        c.set_caret(4);
        c.move_left(true);
        assert_eq!(c.range(), 2..4);
        assert!(c.reversed(), "голова слева — выделение развёрнуто");
        c.move_home(true);
        assert_eq!(c.range(), 0..4);
        c.move_end(false);
        assert_eq!(c.caret(), c.text.len());
        assert!(c.range().is_empty());
    }

    #[test]
    fn class_run_selects_word_for_double_click() {
        let text = "открыть проект";
        assert_eq!(class_run_around(text, text.find("проект").unwrap() + 2), text.find("проект").unwrap()..text.len());
        assert_eq!(class_run_around(text, 0), 0.."открыть".len());
        assert_eq!(class_run_around("a+b", 2), 2..3, "пунктуация — свой прогон");
        assert_eq!(class_run_around("", 0), 0..0);
    }

    #[test]
    fn replace_and_mark_model_marks_inserted() {
        // Ядро пути IME: замена диапазона с пометкой вставленного.
        let mut c = core("привет");
        let (inserted, changed) = c.replace(0..0, "печатается");
        assert!(changed);
        c.marked = Some(inserted.clone());
        assert_eq!(&c.text[c.marked.clone().unwrap()], "печатается");
        // Композиция принята: marked снята, текст остался.
        let taken = c.marked.take();
        c.set_caret(taken.unwrap().end);
        assert_eq!(c.text, "печатаетсяпривет");
        assert_eq!(c.caret(), "печатается".len());
    }

    #[test]
    fn clear_and_set_value_reset_state() {
        let mut c = core("запрос");
        c.set_selection(0, 3);
        c.marked = Some(0..3);
        assert!(c.clear());
        assert_eq!(c.text, "");
        assert_eq!(c.caret(), 0);
        assert_eq!(c.marked, None);
        assert!(!c.clear(), "пустое поле не «меняется» повторно");

        assert!(c.set_value("новый\nтекст"));
        assert_eq!(c.text, "новыйтекст", "программная установка — тоже одна строка");
        assert_eq!(c.caret(), c.text.len());
        assert!(!c.set_value("новыйтекст"));
    }

    #[test]
    fn selection_utf16_roundtrip_for_platform() {
        let text = "поиск 🚀 проекта";
        let mut c = Core::new(text.to_owned());
        let rocket = text.find('🚀').unwrap();
        c.set_selection(rocket, rocket + "🚀".len());
        let utf16 = utf8_range_to_utf16(text, c.range());
        assert_eq!(utf16, utf16_offset_to_utf8_roundtrip(text));
        let back = utf16_range_to_utf8(text, utf16);
        assert_eq!(back, c.range());
        fn utf16_offset_to_utf8_roundtrip(text: &str) -> Range<usize> {
            let rocket16 = utf8_offset_to_utf16(text, text.find('🚀').unwrap());
            rocket16..rocket16 + 2
        }
    }

    /// Контраст пар поля: текст на `field`, текст на выделении (мягкий акцент
    /// поверх `field`) — не ниже 4.5:1 во всех темах и акцентах; каретка
    /// `accent_text` на `field` — не ниже 3:1 (нетекстовый индикатор).
    /// Подсказка `faint` — плейсхолдер, порог 4.5 к ней `STYLE.md` не ставит.
    #[test]
    fn field_text_reads_on_field_and_selection() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                assert!(contrast(p.text, p.field) >= 4.5, "текст/{}: {:.2}:1", accent.name, contrast(p.text, p.field));
                let soft = p.soft(p.accent);
                let a = soft.a;
                let blended = gpui::Rgba {
                    r: p.field.r * (1.0 - a) + soft.r * a,
                    g: p.field.g * (1.0 - a) + soft.g * a,
                    b: p.field.b * (1.0 - a) + soft.b * a,
                    a: 1.0,
                };
                assert!(
                    contrast(p.text, blended) >= 4.5,
                    "выделение/{}: {:.2}:1",
                    accent.name,
                    contrast(p.text, blended)
                );
                assert!(
                    contrast(p.accent_text, p.field) >= 3.0,
                    "каретка/{}: {:.2}:1",
                    accent.name,
                    contrast(p.accent_text, p.field)
                );
                assert_eq!(p.field, Palette::new(dark, accent).field, "поле — токен палитры, своих цветов нет");
            }
        }
    }

    #[test]
    fn sizes_match_style_field_search() {
        assert_eq!(sizes::CONTROL_H, 30.0);
        assert_eq!(sizes::RADIUS_CONTROL, 6.0);
        assert_eq!(sizes::FOCUS_RING_W, 2.0);
        assert_eq!(PAD_LEFT, 8.0);
        assert_eq!(PAD_RIGHT, 6.0);
        assert_eq!(BODY.size, 14.0);
        assert_eq!(Icon::Search.name(), "search");
    }

    #[test]
    fn utf16_range_clamps_to_text_and_orders_ends() {
        // Платформа может прислать диапазон за концом и наоборот — ядро
        // обязано прижать и не паниковать на срезе.
        let text = "Anvil";
        assert_eq!(utf16_range_to_utf8(text, 3..999), 3..5);
        assert_eq!(utf16_range_to_utf8(text, Range { start: 4, end: 1 }), 1..4);
        assert_eq!(utf16_range_to_utf8(text, 0..0), 0..0);
        let mut c = Core::new(text.to_owned());
        assert!(!c.set_value("Anvil"), "то же значение — без смены");
        assert_eq!(c.caret(), "Anvil".len());
        assert_eq!(utf16_len("Очистить"), 8);
    }

    #[test]
    fn shaped_runs_split_marked_range() {
        let font = BODY.font();
        let color: Hsla = gpui::Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }.into();
        let text = "привет мир";
        let mid = "привет ".len();
        let runs = shaped_runs(text, &Some(mid..mid + "мир".len()), font.clone(), color);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].len, mid);
        assert!(runs[0].underline.is_none());
        assert_eq!(runs[1].len, "мир".len());
        assert!(runs[1].underline.is_some(), "композиция подчёркнута");

        let plain = shaped_runs(text, &None, font, color);
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].len, text.len());
    }

    #[test]
    fn password_mask_is_one_bullet_per_char() {
        assert_eq!(password_mask(""), "");
        assert_eq!(password_mask("пароль"), "••••••");
        // Астральный символ — один маркер, а не суррогатная пара и не байты.
        assert_eq!(password_mask("a🚀б"), "•••");
        assert_eq!(password_mask("a🚀б").chars().count(), 3);
        // Маркер BMP: длина маски в юнитах UTF-16 равна числу символов.
        assert_eq!(utf16_len(&password_mask("a🚀б")), 3);
    }

    #[test]
    fn password_offsets_roundtrip_unicode_and_astral() {
        // Байты: a=0..1, 🚀=1..5, б=5..7, в=7..9; символы: 0,1,2,3.
        let text = "a🚀бв";
        for (real, display) in [(0, 0), (1, 3), (5, 6), (7, 9), (9, 12)] {
            assert_eq!(password_display_offset(text, real, true), display, "real {real}");
            assert_eq!(password_real_byte_for_display_offset(text, display, true), real, "display {display}");
        }
        // Смещение внутри настоящего символа и внутри маркера не рвёт их.
        assert_eq!(password_display_offset(text, 2, true), 3);
        assert_eq!(password_real_byte_for_display_offset(text, 4, true), 1);
        assert_eq!(password_real_byte_for_display_offset(text, 999, true), text.len());
        assert_eq!(password_display_range(text, 1..5, true), 3..6);
        // Обычный режим — тождество с прижатием к границе.
        assert_eq!(password_display_offset(text, 5, false), 5);
        assert_eq!(password_real_byte_for_display_offset(text, 2, false), 1);
    }

    #[test]
    fn password_platform_view_hides_real_text() {
        let text = "a🚀бв";
        // Настоящие байты «🚀» (1..5) в платформенных координатах — 1..2:
        // индекс символа, а не пара суррогатов настоящего текста.
        assert_eq!(password_platform_range(text, &(1..5), true), 1..2);
        assert_eq!(password_real_range_for_platform(text, 1..2, true), 1..5);
        // За концом и наоборот — прижатие без паники и без настоящего текста.
        let (shown, adjusted) = password_platform_text(text, 0..999, true);
        assert_eq!(shown, "••••");
        assert_eq!(adjusted, 0..4);
        assert!(!shown.contains('🚀') && !shown.contains('б') && !shown.contains('a'));
        let (shown, adjusted) = password_platform_text(text, std::ops::Range { start: 3, end: 1 }, true);
        assert_eq!(shown, "••");
        assert_eq!(adjusted, 1..3);
        // Обычный режим не изменился: настоящий UTF-16 и настоящий текст.
        let (shown, adjusted) = password_platform_text(text, 0..4, false);
        assert_eq!(shown, "a🚀б");
        assert_eq!(adjusted, 0..4);
    }

    #[test]
    fn password_clipboard_helper_never_leaks() {
        let text = "секрет";
        assert_eq!(password_clipboard_text(text, 0..text.len(), true), None);
        assert_eq!(password_clipboard_text(text, 0..2, true), None);
        assert_eq!(password_clipboard_text(text, 0.."се".len(), false).as_deref(), Some("се"));
        assert_eq!(password_clipboard_text(text, 1..1, false), None);
    }

    // ─── Настоящий путь обработки: клавиши идут через dispatch окна в
    // `on_key_down`, IME — методами `EntityInputHandler`, которые зовёт
    // платформа (а не напрямую в `Core`, как тесты выше). ───────────────────

    /// Окно с настоящим полем (фокус поставлен): `simulate_keystrokes`
    /// проходит тот же путь, что физическая клавиша.
    fn gpui_input<'a>(
        cx: &'a mut gpui::TestAppContext,
        value: &str,
    ) -> (gpui::Entity<TextInput>, &'a mut gpui::VisualTestContext) {
        let value = value.to_owned();
        let (view, cx) = cx.add_window_view(|_, cx| {
            TextInput::new(Palette::new(true, Accent::ALL[0]), "Поле", cx.focus_handle()).value(value)
        });
        let handle = cx.update(|_, app| view.read(app).focus_handle());
        cx.update(|window, cx| {
            window.focus(&handle, cx);
            window.activate_window();
        });
        (view, cx)
    }

    /// Парольное поле настоящим путём: фокус поставлен, маска включена.
    fn gpui_password_input<'a>(
        cx: &'a mut gpui::TestAppContext,
        value: &str,
    ) -> (gpui::Entity<TextInput>, &'a mut gpui::VisualTestContext) {
        let value = value.to_owned();
        let (view, cx) = cx.add_window_view(|_, cx| {
            TextInput::new(Palette::new(true, Accent::ALL[0]), "Пароль", cx.focus_handle()).password(true).value(value)
        });
        let handle = cx.update(|_, app| view.read(app).focus_handle());
        cx.update(|window, cx| {
            window.focus(&handle, cx);
            window.activate_window();
        });
        (view, cx)
    }

    fn clipboard_text(cx: &gpui::VisualTestContext) -> Option<String> {
        cx.read_from_clipboard().and_then(|item| item.text().map(|t| t.to_string()))
    }

    /// Регрессия: Ctrl+X без выделения удалял символ слева от каретки.
    /// Текст и буфер обмена обязаны остаться как были (кириллица, каретка в конце).
    #[gpui::test]
    fn ctrl_x_without_selection_keeps_text_and_clipboard(cx: &mut gpui::TestAppContext) {
        let (view, cx) = gpui_input(cx, "проект");
        cx.write_to_clipboard(ClipboardItem::new_string("исходный буфер".to_owned()));
        let no_selection = cx.update(|_, app| view.read(app).selection().is_empty());
        assert!(no_selection, "исходно выделения нет, каретка в конце");

        cx.simulate_keystrokes("ctrl-x");

        let text = cx.update(|_, app| view.read(app).text_value().to_owned());
        assert_eq!(text, "проект", "Ctrl+X без выделения ничего не вырезает");
        assert_eq!(clipboard_text(cx).as_deref(), Some("исходный буфер"), "буфер не затёрт пустым");
    }

    /// Позитивный контроль той же клавиши: с выделением Ctrl+X вырезает
    /// выделенное в буфер (UTF-16 диапазон ставит платформа).
    #[gpui::test]
    fn ctrl_x_with_selection_cuts_cyrillic_to_clipboard(cx: &mut gpui::TestAppContext) {
        let (view, cx) = gpui_input(cx, "абвгд");
        view.update_in(cx, |v, window, cx| v.set_selected_text_range(0..2, window, cx));

        cx.simulate_keystrokes("ctrl-x");

        let text = cx.update(|_, app| view.read(app).text_value().to_owned());
        assert_eq!(text, "вгд");
        assert_eq!(clipboard_text(cx).as_deref(), Some("аб"));
    }

    /// Регрессии `None` по контракту бэкендов GPUI (Windows IMM, X11,
    /// Wayland): повторный `replace_and_mark(None, ..)` заменяет marked,
    /// commit `replace_text_in_range(None, ..)` заменяет marked без дубля,
    /// отмена (`None` + "") убирает marked; без композиции `None` — выделение.
    #[gpui::test]
    fn ime_repeat_and_commit_with_none_replace_marked(cx: &mut gpui::TestAppContext) {
        let (view, cx) = gpui_input(cx, "аб");
        view.update_in(cx, |v, window, cx| {
            // Без композиции None — как раньше: в точке вставки.
            v.replace_text_in_range(None, "!", window, cx);
            assert_eq!(v.text_value(), "аб!");

            // Повторные обновления композиции приходят с None.
            v.replace_and_mark_text_in_range(None, "при", Some(3..3), window, cx);
            assert_eq!(v.text_value(), "аб!при");
            v.replace_and_mark_text_in_range(None, "привет", Some(6..6), window, cx);
            assert_eq!(v.text_value(), "аб!привет", "повторная композиция заменяет marked, не дописывает");
            let marked = v.core.marked.clone().expect("композиция активна");
            assert_eq!(&v.core.text[marked], "привет", "marked — целиком новая композиция");

            // Commit тем же текстом: без дубля, композиция закрыта.
            v.replace_text_in_range(None, "привет", window, cx);
            assert_eq!(v.text_value(), "аб!привет", "commit при None заменяет marked, а не вставляет рядом");
            assert_eq!(v.core.marked, None);

            // Отмена (Windows шлёт replace(None, "") при пустой композиции):
            // marked уходит, остальной текст цел.
            v.replace_and_mark_text_in_range(None, "мир", Some(3..3), window, cx);
            assert_eq!(v.text_value(), "аб!приветмир");
            v.replace_text_in_range(None, "", window, cx);
            assert_eq!(v.text_value(), "аб!привет");
            assert_eq!(v.core.marked, None);
        });
    }

    /// Парольное поле: Ctrl+C и Ctrl+X настоящего значения в буфер не
    /// пишут (буфер как был), а вырезание с выделением удаляет только
    /// локально; значение программы при этом остаётся настоящим.
    #[gpui::test]
    fn password_copy_and_cut_never_write_clipboard(cx: &mut gpui::TestAppContext) {
        let (view, cx) = gpui_password_input(cx, "секрет");
        assert!(cx.update(|_, app| view.read(app).is_password()));
        cx.write_to_clipboard(ClipboardItem::new_string("исходный буфер".to_owned()));
        // Платформенное выделение в координатах маски: 6 символов.
        view.update_in(cx, |v, window, cx| v.set_selected_text_range(0..6, window, cx));

        cx.simulate_keystrokes("ctrl-c");
        assert_eq!(clipboard_text(cx).as_deref(), Some("исходный буфер"), "Ctrl+C в буфер не пишет");
        assert_eq!(cx.update(|_, app| view.read(app).text_value().to_owned()), "секрет");

        cx.simulate_keystrokes("ctrl-x");
        assert_eq!(clipboard_text(cx).as_deref(), Some("исходный буфер"), "Ctrl+X в буфер не пишет");
        assert_eq!(
            cx.update(|_, app| view.read(app).text_value().to_owned()),
            "",
            "вырезание удаляет выделение локально"
        );
    }

    /// Парольное поле настоящим путём IME: платформа видит только маску
    /// (длина и диапазоны — индексы символов, `text_for_range` — маркеры),
    /// а подстановки по маскированным диапазонам попадают в настоящие
    /// байты, включая астральный символ и живую композицию.
    #[gpui::test]
    fn password_ime_sees_only_masked_coordinates(cx: &mut gpui::TestAppContext) {
        // Байты настоящего текста: а=0..2, б=2..4, 🚀=4..8; символов 3,
        // настоящих юнитов UTF-16 было бы 4.
        let (view, cx) = gpui_password_input(cx, "аб🚀");
        view.update_in(cx, |v, window, cx| {
            let mut adjusted = None;
            let shown = v.text_for_range(0..3, &mut adjusted, window, cx).expect("текст для платформы");
            assert_eq!(shown, "•••", "платформе — только маркеры");
            assert_eq!(adjusted, Some(0..3));
            assert_eq!(v.text_length_utf16(window, cx), Some(3), "длина маски в символах");

            // Маскированный диапазон 2..3 — целый астральный символ.
            v.set_selected_text_range(2..3, window, cx);
            assert_eq!(v.selection(), 4..8, "выделение в настоящих байтах");
            let selected = v.selected_text_range(false, window, cx).expect("выделение платформы");
            assert_eq!(selected.range, 2..3);

            // Замена по маскированному диапазону бьёт настоящий символ.
            v.replace_text_in_range(Some(2..3), "!", window, cx);
            assert_eq!(v.text_value(), "аб!");

            // Живая композиция: marked в настоящих байтах, платформе — маской.
            v.replace_and_mark_text_in_range(None, "ж", Some(1..1), window, cx);
            assert_eq!(v.text_value(), "аб!ж");
            let marked = v.core.marked.clone().expect("композиция активна");
            assert_eq!(&v.core.text[marked], "ж");
            assert_eq!(v.marked_text_range(window, cx), Some(3..4));
        });
    }
}
