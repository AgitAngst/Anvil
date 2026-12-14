# Tasks

- [x] `src/motion/effects.rs`: математика (`blink`, `shake_offset`, `flash`, `enter`) и
      рисование (`arc`, `ring`, `spin_arc`, `gather_rings`, `Settle`/`settle`, `check_mark`,
      `cross_mark`, `ping`, `typing_dots`, `shimmer`, `filled_circle`) числами egui-набора.
- [x] `src/motion/machine.rs`: `Phase`, `Pulse`, `Hold`, `Badge`, `Follow`, `Script`,
      `window`, `Scene`, `Show`, `Presenter` дословно + тесты egui-набора.
- [x] `src/motion/widgets.rs`: `Skeleton`, `LiveDot`, `TypingDots`, `ResultMark`, `Shake`,
      `Enter`, `ChangedHighlight`, `Reveal` на `MotionDriver` (`once`/`cycle`/`toggle` +
      `request_animation_frame`), палитра обязательна, именованные/`decorative`/`at`.
- [x] `motion/mod.rs` → каталог `src/motion/`; `lib.rs` — одна строка реэкспорта виджетов.
- [x] Пример `examples/motion_effects.rs`: обе темы × RU/EN, флаги `--reduced`/`--ru`/`--en`/
      `--light`/`--dark`, кнопки повтора, счётчик кадров; ключи словаря в `lang.rs`.
- [x] Документация: раздел GPUI в `docs/MOTION.md`, это изменение OpenSpec.
- [x] Проверки через heavy wait/claim из папки крейта: `fmt --check`, `clippy -D warnings`,
      `test`, `build` (примеры) — все exit 0, 292 теста; exit и SHA в отчёте исполнителя.
- [x] Живой прогон примера: снимки тёмной RU и светлой EN `--reduced`; счётчик кадров в покое
      стоит (2 кадра), циклы неподвижны.
