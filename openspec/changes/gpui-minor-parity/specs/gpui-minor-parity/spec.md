# Spec Delta

## Purpose

Мелкие недопереносы `anvil-ui` -> `anvil-gpui` после публикации полного набора: палитра,
язык, каркас, типографика и движение — с паритетом чисел egui-набора, в обеих темах и на RU/EN.

## ADDED Requirements

### Requirement: Palette of and of_ctx

`Palette::of_ctx(cx)` SHALL отдавать палитру настроек приложения с подменой палитры старше
настроек; `Palette::of(cx, window)` SHALL делать то же для окна.

#### Scenario: Override wins in of_ctx

- **WHEN** подмена палитры задана, а тема и акцент в настройках другие
- **THEN** `Palette::of_ctx(cx).bg` — фон подмены

### Requirement: Accent and theme globals

`accent(cx)` SHALL отдавать акцент настроек (`BLUE` без настроек). `set_accent` SHALL ставить
пресет выбором со снятием произвольного акцента, акцент вне пресетов — как `CustomAccent` с
сохранением заливок. `choose(cx, choice)` SHALL писать тему в настройки.

#### Scenario: Preset clears custom accent

- **WHEN** сначала задан произвольный акцент, затем `set_accent(cx, Accent::AMBER)`
- **THEN** `accent(cx)` — `AMBER`, а `custom_accent` в настройках — `None`

### Requirement: Danger line and mark colours

`danger_line()` SHALL быть `danger` с каналами ×0.5 и прежней прозрачностью.
`Palette::mark(accent)` SHALL совпадать с egui: нейтральный знак — `raised`/`text`/
`border_strong`, акцентный — свотч темы, янтарь в светлой теме — кромка `black 89/255`.
`chips::mark_colors` SHALL делегировать в `mark`.

#### Scenario: Amber mark edge

- **WHEN** знак — `AMBER` в светлой теме
- **THEN** кромка есть и равна чёрному с прозрачностью 89/255; в тёмной теме кромки нет

### Requirement: Language globals on the same settings

`set_language(cx, lang)` SHALL писать язык в настройки приложения, `language(cx)` SHALL читать
оттуда же (без настроек — язык системы), `tr_ctx(cx, key)` SHALL переводить как `tr` на текущем
языке с откатом на русский ключ.

#### Scenario: Language follows the setter

- **WHEN** зовут `set_language(cx, Lang::En)`, затем `tr_ctx(cx, "Отмена")`
- **THEN** результат — `"Cancel"`, а `KitSettings::of(cx).language` — `En`

### Requirement: Frame colours and egui names

`clear_color(&Palette)` SHALL отдавать `[bg.r, bg.g, bg.b, bg.a]`; `clear_color_of` и
`clear_color_in` SHALL брать палитру сейчас из окна и приложения. Константы `TOP_BAR`,
`STATUS_BAR`, `NAV_ROW` и `sizes::radius::{SMALL, CONTROL, CARD, WINDOW}` SHALL быть алиасами
существующих `*_H`/`RADIUS_*` без своих значений. Свободная `semibold(size)` SHALL давать ту же
роль, что `Role::semibold(size)`; `SEMIBOLD` SHALL равняться `FONT_UI_SEMIBOLD`.

#### Scenario: Aliases carry no new numbers

- **WHEN** сравнивают алиасы с каноническими константами
- **THEN** `TOP_BAR == TOP_BAR_H == 56.0`, `radius::CARD == RADIUS_CARD == 10.0`

### Requirement: MotionPref and parity benches

`MotionPref::new()` SHALL читать системный флаг анимации; `enabled(focused)` SHALL
перечитывать его при возврате фокуса и не чаще раза в `RECHECK` (3 с), иначе отдавать
последнее значение. Бенчмарк `kit_parity` SHALL собираться `cargo bench -p anvil-gpui` без
новых зависимостей и мерять палитру, контрасты, словарь и кривые движения.

#### Scenario: Pref rechecks on focus

- **WHEN** окно снова активно после неактивности
- **THEN** флаг перечитывается сразу, а внутри окна между кадрами — не чаще `RECHECK`
