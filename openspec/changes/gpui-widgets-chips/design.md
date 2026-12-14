# Design

## Источник чисел

Единственный источник — `crates/anvil-ui/src/widgets.rs` (`field_row` 1354, `fill_rect` 1370,
`paint_mark` 1378, `item_mark` 1389, `mark_stack` 1396, `source_chip` 1477, `running_chip` 1496,
`ChainNode`/`chain` 1522/1530, `key_hints` 1580, `hotkey_field` 1603), `Palette::mark` в
`theme.rs:233` и `docs/STYLE.md` §7/§9a. Ни одного нового размера или цвета: высота чипа
источника 20, запущенного 22, знака-стопки 28/18, цепочки 20, подписи поля 110×22, ряда
подсказок от 30, кнопка поля 30 — все из egui-кода или таблиц `STYLE.md`.

## Соответствие egui → GPUI

| egui | GPUI | Чем заменено |
|---|---|---|
| `fill_rect(ui, rect, color, corner)` | `chips::fill_rect(window, bounds, color, corner)` | `Window::paint_quad` внутри canvas вызывающего |
| `paint_mark(ui, rect, accent, icon)` | `chips::paint_mark(window, bounds, palette, accent, icon)` | `paint_quad` (заливка, кромка 1 px внутри) + `icons::paint` в квадрате 0.58 |
| `item_mark` → `Response` | `ItemMark` (`RenderOnce`) | именованный `Label` или `::decorative`; размер — аргумент, паника на неположительном в release |
| `mark_stack` | `MarkStack` | `relative`-контейнер, кольца абсолютными детьми; `under` — токен палитры вызывающего |
| `source_chip(word, mono)` | `SourceChip::new/at/decorative` | слово 12 и моно 12.5 `weak`, рамка `border_strong`, без заливки; не интерактивен |
| `running_chip` → кликабелен | `RunningChip` | как кнопка набора: `button_semantics`, фокус-ручка вызывающего, одно ядро клика (мышь/Enter/Space GPUI/Invoke), `focus_ring` 2 px |
| `chain(nodes, text)` | `Chain` + `ChainNode::name(lang)` | узлы — `div`-круги и canvas-кольца/дуга/крест с той же геометрией; смысл — имя узла целиком |
| `field_row(key, value_closure)` | `FieldRow::child(value)` | подпись 110×22 `weak` 13 с обрезкой многоточием; значение — готовый элемент вызывающего |
| `key_hints(groups)` | `KeyHints` + `key_hints_name(lang, groups)` | группы на готовых `KbdCombo::decorative`; имя ряду собирает хэлпер на языке вида |
| `hotkey_field` → `Response` кнопки | `HotkeyField` | кнопка `Ghost` собирается в модуле (у `Button` обработчик приватный, новый API опубликованному компоненту не добавляем) |

## Решения

- **Цвета знака — в новом модуле.** `Palette::mark` в GPUI-наборе не портирован;
  `chips::mark_colors` повторяет расчёт `anvil-ui` (включая кромку янтаря 89/255) и экспортируется,
  чтобы будущий перенос `Palette::mark` не ломал вызывающих со своим именем.
- **Имена вместо ответов.** Где egui возвращал `Response`, GPUI-вариант принимает `id` + имя в
  конструктор и обработчик через `cx.listener` (как `Button`/`Switch`): интерактивного узла без
  имени получить нельзя, пустое имя паникует в release для текстовых конструкторов, как в `text`/`kbd`.
- **`Node::name(lang)` мимо словаря.** Имена узлов цепочки (`работает`/`running`…) — закрытый
  список словаря компонента, а не строки программы: словарь `lang.rs` ради них не расширяется,
  перевод держит тест в `chips.rs`.
- **Словарь примера — минимальный.** Новые ключи `examples/chips.rs` добавлены в `lang.rs`
  парой DICTIONARY+REQUIRED в конце списков (иначе EN показал бы русские ключи, а тест
  `dictionary_has_no_duplicates_or_gaps` отклоняет лишнее вне REQUIRED).
- **Движения нет.** Ни один компонент партии не анимируется: `Starting` в egui — статичная дуга,
  а не крутилка; при «меньше движения» вид тот же, кадров в покое не просится по построению.

## Проверки

Тесты в модулях держат числа egui (геометрия знака/стопки/цепочки, дуга `Starting`, ширина
подписи 110), контраст пар на своих фонах обеих тем и всех акцентов, конструкторы
(имя/палитра/декоративность) и паники в release. Живой стенд: пример `chips.rs` — снимок в
обеих темах × RU/EN и дамп дерева (`ANVIL_GPUI_A11Y_DUMP`) интегратором после слияния;
в этой ветке подтверждены только сборкой, тестами и осмотром примера.
