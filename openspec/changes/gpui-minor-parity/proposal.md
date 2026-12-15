# Proposal

## Why

После публикации полного набора `anvil-gpui` (main `8cfeb05`) системная сверка публичного API
`anvil-ui` против `anvil-gpui` показала оставшиеся мелкие недопереносы: методы палитры
`Palette::{of, of_ctx, danger_line, mark}`, глобалы `accent`/`set_accent`/`choose`,
`set_language`/`language`, `clear_color`/`clear_color_of`, константы полос и радиусов под именами
egui-набора, свободная `semibold(size)` и `MotionPref`. Крупные модули (`appicon`, `taskbar`,
`wallpaper`, `family`, `chrome`, `slider`, движение с машиной и эффектами) уже на месте.

## What Changes

- `palette`: `Palette::of`/`of_ctx` поверх настроек приложения и подмены палитры;
  `accent`/`set_accent`/`choose` на `KitSettings`; `danger_line()` (Danger ×0.5 по каналам);
  `mark(accent)` — цвета знака предмета, `chips::mark_colors` становится делегатом.
- `lang`: `set_language(cx, ..)`/`language(cx)`/`tr_ctx(cx, ..)` на поле
  `KitSettings::language` — без второго хранилища языка.
- `chrome`/`sizes`: `clear_color`/`clear_color_of`/`clear_color_in`; алиасы `TOP_BAR`/
  `STATUS_BAR`/`NAV_ROW` и `sizes::radius` на существующие числа.
- `typography`: `semibold(size) -> Role` и константа `SEMIBOLD` (вес роли, не новое семейство).
- `motion`: публичный `MotionPref` (порт `motion::pref`: перечитывание при фокусе и раз в 3 с).
- Бенчмарки чистой процессорной части: `benches/kit_parity.rs` (`cargo bench -p anvil-gpui`,
  без новых зависимостей).
- `docs/GPUI-KIT.md` §14: перечень перенесённого, осознанно не перенесённого (`demo` заменён
  галереей `gpui-kit-gallery`; `first_seen`/`SplitResponse` — сантехника egui) и бенчмарков.

## Capabilities

### New Capabilities

- `gpui-minor-parity`: мелкие недопереносы палитры, языка, каркаса, типографики и движения
  с паритетом чисел, RU/EN и обеих тем egui-набора.

### Modified Capabilities

Нет: опубликованные компоненты, `anvil-ui`, оболочка приложения и версии не меняются.

## Non-goals

- Перенос `demo` как фичи библиотеки: витрина GPUI-набора — отдельный крейт `gpui-kit-gallery`.
- `crates/anvil`, `anvil-core`, оболочка, версии, HANDOFF, теги и push — не трогаем.

## Impact

- Добавляется: `benches/kit_parity.rs`, это изменение OpenSpec.
- Дополняется: `src/{palette,lang,chrome,sizes,typography,motion/mod,chips,lib}.rs`,
  `Cargo.toml` крейта (только секция `[[bench]]`), `docs/GPUI-KIT.md`.
- Не меняется: `crates/anvil-ui/**`, `crates/anvil/**`, `crates/anvil-core/**`, версии.
