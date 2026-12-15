# Tasks

## 1. Перенос

- [x] 1.1 `src/palette.rs`: `Palette::{of, of_ctx, danger_line, mark}`,
  `accent`/`set_accent`/`choose` на `KitSettings`; `chips::mark_colors` — делегат в `mark`
- [x] 1.2 `src/lang.rs`: `set_language`/`language`/`tr_ctx` на `KitSettings::language`
- [x] 1.3 `src/chrome.rs` + `src/sizes.rs`: `clear_color`/`clear_color_of`/`clear_color_in`,
  алиасы `TOP_BAR`/`STATUS_BAR`/`NAV_ROW`, модуль `sizes::radius`
- [x] 1.4 `src/typography.rs`: `semibold(size) -> Role`, константа `SEMIBOLD`
- [x] 1.5 `src/motion/mod.rs`: публичный `MotionPref` с троттлингом `RECHECK` и фокусом
- [x] 1.6 `src/lib.rs`: реэкспорты новых имён; `benches/kit_parity.rs` + `[[bench]]` в манифесте

## 2. Проверки

- [x] 2.1 Тесты паритета в модулях: `danger_line`/`mark`, глобалы акцента/темы/языка на
  `TestAppContext`, `clear_color`, алиасы sizes, `semibold`, `MotionPref`
- [x] 2.2 Полный гейт через heavy последовательно, target и журналы на E:, exit-коды в файлы:
  metadata, fmt, clippy, test workspace (423 passed), serde (414), wallpaper (413), build,
  bench, openspec validate, diff --check — все exit=0 (3-й прогон; журналы
  `logs-minor-parity/summary.txt` вне репозитория)
- [ ] 2.3 Живой дымовой стенд существующей витрины не гонялся: новые имена — библиотечные
  помощники без рендер-пути, сцены витрины не меняются (делегат `mark_colors` покрыт тестом
  равенства `Palette::mark`)

## 3. Документы

- [x] 3.1 `docs/GPUI-KIT.md` §14: перенесённое, осознанно не перенесённое (`demo` -> галерея),
  бенчмарки
- [x] 3.2 Это изменение OpenSpec: proposal/design/tasks/spec

## 4. Не в этой ветке

- [ ] 4.1 Версии, HANDOFF, теги, push — только по команде владельца
