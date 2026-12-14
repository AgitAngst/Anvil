# Proposal

## Why

В `anvil-gpui` перенесены компоненты первого этапа (`docs/GPUI-KIT.md` §6), но словарь Пульта и
строк полей из `crates/anvil-ui/src/widgets.rs` ещё отсутствует: знак предмета (`paint_mark`/
`item_mark`/`mark_stack`), чипы (`source_chip`, `running_chip`), цепочка состояний (`ChainNode`/
`chain`), строка «ключ — значение» (`field_row`), подсказки клавиш (`key_hints`) и поле сочетания
(`hotkey_field`). В `docs/GPUI-KIT.md` §6 они прямо названы «не в этапе» и отнесены к следующим
этапам — этот следующий этап здесь и делается, до переносa экранов Пульта им нечем заменить egui-вызовы.

## What Changes

- Новый модуль `chips` в `anvil-gpui`: `ItemMark`, `MarkStack`, `SourceChip`, `RunningChip`,
  `Chain`/`ChainNode`, плюс канвасные помощники `fill_rect` и `paint_mark` и цвета знака
  `mark_colors` (тот же расчёт, что `Palette::mark` в `anvil-ui`, без правки опубликованной
  `palette.rs`).
- Новый модуль `fields`: `FieldRow`, `KeyHints`, `HotkeyField` поверх готовых `KbdCombo`,
  `Dot` и тихой кнопки. У `HotkeyField` кнопка — настоящий узел с именем, фокусом и обработчиком
  (в egui функция возвращала `Response` кнопки).
- Числа, цвета, обе темы и RU/EN — как в egui-наборе и в `docs/STYLE.md` §9a; доступность — по
  построению (`docs/GPUI-KIT.md` §3.1): имя обязательно, декоративность — явный `::decorative`.
- Пример-страница `examples/chips.rs` (тема/язык на ходу, кликабельные чип и поле сочетания,
  дамп дерева в `ANVIL_GPUI_A11Y_DUMP` — как у страницы индикаторов).
- Новые строки примера (`Чипы и поля`, «установлена», «Изменить…» и др.) — в словаре `lang.rs`
  парой DICTIONARY+REQUIRED, как у предыдущих страниц.
- Дополнение в `docs/STYLE.md` (§7, GPUI-подраздел) и запись о партии в `docs/GPUI-KIT.md` §12.

## Capabilities

### New Capabilities

- `gpui-widgets-chips`: знаки предметов, чипы Пульта, цепочка, строки полей и поле сочетания
  в `anvil-gpui` с паритетом egui-набора.

### Modified Capabilities

Нет: опубликованные компоненты, `anvil-ui`, экраны приложения и версии не меняются.

## Non-goals

- Перенос экранов Пульта/настроек, строки состояния приложения и оболочек (`crates/anvil-gpui-shell`,
  `crates/gpui-kit-gallery`): интегратор подключает страницу позже своим изменением.
- Правки опубликованных модулей набора (`palette`, `buttons`, `text`, `kbd`): недостающие цвета
  знака живут в новом `chips::mark_colors`; `lib.rs` и `lang.rs` дополнены минимально.
- Теги `gpui-kit-v*`, выпуск, CI — только по команде владельца.

## Impact

- Добавляется: `crates/anvil-gpui/crates/anvil-gpui/src/{chips,fields}.rs`,
  `examples/chips.rs`, `openspec/changes/gpui-widgets-chips/**`.
- Минимально дополняется: `src/lib.rs` (два модуля и реэкспорты), `src/lang.rs` (ключи примера),
  `docs/STYLE.md`, `docs/GPUI-KIT.md`.
- Не меняется: `crates/anvil-ui/**`, `crates/anvil/**`, `crates/anvil-core/**`, версии, `Cargo.toml` обоих workspace.

## Точки стыковки для интегратора

- `lib.rs`: реэкспорты `Chain, ChainNode, ItemMark, MarkStack, RunningChip, SourceChip, fill_rect,
  mark_colors, paint_mark, running_chip_name` и `FieldRow, HotkeyField, KeyHints, key_hints_name`.
- Витрина/оболочка: подключить `examples/chips.rs` как сцену после слияния веток исполнителей
  (общие файлы не тронуты, кроме минимальных дополнений выше); живой стенд дерева — дамп из примера.
