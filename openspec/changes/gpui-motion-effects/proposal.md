# Proposal

## Why

В GPUI-наборе `anvil-gpui` уже есть шкала движения, кривые, «меньше движения» и драйвер
(`motion::MotionDriver`, адаптеры `Motion::{value, toggle, once, cycle}`), полоса прогресса и
крутилка. Нет самого словаря эффектов и готовых анимированных виджетов (`docs/GPUI-KIT.md` §6:
«анимированные виджеты движения (`skeleton`, `live_dot`, `typing_dots`) входят в следующие
этапы»), а экраны переезда на них местами опираются (скелетоны загрузки, живая точка связи,
«печатает…», знак результата, встряска поля, появление строк, вспышка изменившегося,
раскрытие). Рисовать их каждый экран заново — значит разойтись в числах.

## What Changes

- **`crates/anvil-gpui/crates/anvil-gpui/src/motion/{effects,machine,widgets}.rs`** — перенос
  из egui-набора `crates/anvil-ui/src/motion/` с теми же числами, кривыми и длительностями:
  - `effects`: чистая математика (`blink`, `shake_offset`, `flash`, `enter`) и рисование в
    `canvas` GPUI (`arc`, `ring` + пунктир `dash_array`, `spin_arc`, `gather_rings`,
    `Settle`/`settle`, `check_mark`, `cross_mark`, `ping`, `typing_dots`, `shimmer`,
    `filled_circle`);
  - `machine`: чистая машина состояний анимированного значка (`Phase`, `Pulse`, `Hold`,
    `Badge`, `Follow`, `Script`, `window`, `Scene`, `Show`, `Presenter`) — дословно;
  - `widgets`: готовые виджеты `Skeleton`, `LiveDot`, `TypingDots`, `ResultMark`, `Shake`,
    `Enter`, `ChangedHighlight`, `Reveal` как `RenderOnce`-структуры на `MotionDriver`.
- `motion.rs` становится каталогом `src/motion/mod.rs` (шкала, кривые, драйвер — без изменений
  поведения) с тремя подмодулями; в `lib.rs` — одна строка реэкспорта виджетов. Больше ничего
  общего (`Cargo.toml` не тронут: зависимости не понадобились).
- Пример-витрина `examples/motion_effects.rs` (обе темы × RU/EN × `--reduced`, счётчик кадров).
- Документация: раздел про GPUI-движение в `docs/MOTION.md`; словарь `lang.rs` дополнен ключами
  примера (пары RU/EN + REQUIRED).

## Capabilities

### New Capabilities

- `gpui-motion-effects`: эффекты, машина состояний значка и готовые виджеты движения
  GPUI-набора с теми же числами, что у egui-набора, и правилом «в покое кадров нет» уже на
  уровне GPUI (`request_animation_frame` только пока идёт ход).

### Modified Capabilities

Нет: поведение шкалы/драйвера (`motion/mod.rs`) и остальных компонентов не меняется;
`anvil-ui` не тронут.

## Non-goals

- Перенос экранов приложения, значка окна/трея и его растеризатора (машина — только ход).
- Новые ступени шкалы, цвета, кривые и размеры; тег `gpui-kit-v*` и версии — по команде.
- `cargo`-зависимости крейта; правки `crates/anvil`, `crates/anvil-core`, оболочки.

## Impact

- Добавляется: `src/motion/{effects,machine,widgets}.rs`, `examples/motion_effects.rs`,
  `openspec/changes/gpui-motion-effects/**`, раздел в `docs/MOTION.md`, ключи в `lang.rs`.
- Меняется минимально: `src/motion/mod.rs` (файл→каталог, `pub mod` + путь в тесте шкалы),
  `src/lib.rs` (одна строка реэкспорта).
- Не меняется: `anvil-ui`, шкала и драйвер по поведению, `Cargo.toml`/`Cargo.lock`, версии.
