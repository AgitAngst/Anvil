# Proposal

## Why

В `anvil-gpui` уже есть полосы каркаса (`TopBar`, `StatusBar`, `SidePanel` из `chrome.rs`),
палитра, значки, диалог, сегменты и переключатели. Не хватает того, что egui-набор держит в
`crates/anvil-ui/src/{chrome,appicon,family}.rs` и без чего не собрать ни шапку программы, ни
«О программе», ни общие настройки, ни значок окна/exe: знака программы, бренда, диалога
«О программе», общих настроек семьи (`CommonSettings`), растеризованного значка приложения и
таблицы знаков семьи (`family::MARKS`).

## What Changes

- **`chrome` расширен** (существующий модуль, полосы не меняются): `AppMark` (квадрат акцента
  25 % скругления, значок утоплен на 21 %), `Brand` (знак 28 + название полужирным 16),
  `AppInfo`/`AboutAction`/`About` — диалог «О программе» шириной 400 поверх готового
  `crate::dialog::Dialog` (без дублирования механики диалога), `CommonSettings` и
  `CommonSettingsSection`/`SettingRow` — общие настройки семьи.
- **`CommonSettings` совместим с `KitSettings` ветки `gpui/bootstrap`**: поля `theme`
  ([`ThemeChoice`]), `language` ([`Lang`]) и `accent` ([`AccentChoice`]) — те же типы с теми же
  сериализованными именами; тройка переносится в настройки запуска без преобразований
  (`kit_triple()`). Сам bootstrap (глобальное состояние, запуск окна) не дублируется и не трогается:
  ветка идёт от актуального `main`, где `AccentChoice` добавлен в `palette.rs` тем же текстом,
  что в bootstrap, а `ThemeChoice`/`Lang` получили те же `serde`-атрибуты.
- **`appicon` новый модуль**: `rgba(accent, icon, size)` и `icon_data(..)` — перенос
  `appicon.rs:14,31` исходника. Формат образа тот же (RGBA без предумножения,
  `size`×`size`×4, тёмный свотч акцента, квадрат 22 % скругления, значок утоплен на 19 %);
  растеризация аналитическая по фигурам `crate::icons` с 4×4 выборками вместо epaint-треугольников.
- **`family` новый модуль**: `Mark`, `MARKS`, `mark_of`, `neutral` — перенос `family.rs:11-34`
  числами без правок (семь бинарников, акценты и значки те же).
- Свой `Cargo.toml` крейта: опциональная фича `serde` (как в bootstrap и в `anvil-ui`) для
  `CommonSettings`/`ThemeChoice`/`Lang`/`AccentChoice`; `Cargo.lock` обновлён под неё.
  Общие `Cargo.toml` workspace и `lib.rs` — минимальные дополнения (два модуля, реэкспорты).
- Документация: секция в `docs/GPUI-KIT.md` (§12) о перенесённых частях; числа — из
  `docs/STYLE.md`/`ICONS.md`/`MOTION.md` без новых цветов, размеров и ступеней движения.

## Capabilities

### New Capabilities

- `gpui-chrome-marks`: знак программы и бренд, диалог «О программе», общие настройки семьи,
  растеризованный значок приложения и таблица знаков семьи в наборе `anvil-gpui`.

### Modified Capabilities

Нет: опубликованные компоненты (`TopBar`/`StatusBar`/`SidePanel`, `Dialog`, `Button`,
`Segmented`, `Switch`, палитра) не меняются; в `palette.rs` только добавлен `AccentChoice`
(тот же, что в bootstrap), в `lang.rs` — пара «Акцент»/«Accent».

## Non-goals

- Экраны Anvil (`crates/anvil`), оболочка приложения, `crates/anvil-core`, витрина.
- Bootstrap из ветки `gpui/bootstrap` (запуск, `KitSettings` как глобальное состояние) — не трогаем
  и не дублируем; точка стыковки описана в `design.md` и в отчёте исполнителя.
- Значок окна в `WindowOptions` GPUI 0.3 (поля нет) — потребитель отдаёт те же RGBA-байты платформе.
- Версии (`gpui-kit-v*`), теги, `HANDOFF.md`, выпуск — только по команде владельца.

## Impact

- Добавляется: `crates/anvil-gpui/crates/anvil-gpui/src/{appicon,family}.rs`,
  `openspec/changes/gpui-chrome-marks/**`; расширяется `chrome.rs` того же крейта.
- Минимум в общих файлах: `lib.rs` крейта (модули/реэкспорты), `Cargo.toml` крейта (serde),
  `Cargo.lock`, `palette.rs` (`AccentChoice`), `lang.rs` (пара словаря), `types.rs`/`lang.rs` (serde-атрибуты).
- Не меняется: `crates/anvil-ui/**`, `crates/anvil/**`, `crates/anvil-core/**`, корневой workspace, версии, HANDOFF.
