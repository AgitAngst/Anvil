# Tasks

- [x] 1.1 `wake.rs`: тип `Wake`; `app.rs` — один общий сигнал на `request_repaint_of(ROOT)`, клоны во все фоновые потоки
- [x] 1.2 `worker.rs`, `jobs.rs`, `runs.rs`, `tray.rs`: `Wake` вместо `egui::Context`, вызов после отправки события; тесты порядка «событие раньше пробуждения» в `jobs` и `runs`
- [x] 1.3 Совместимость остальных вызовов (`notify`, `hotkey`, `instance`, `servers`): `servers` приняла тот же `Arc`; трём с границей `impl Fn()` сигнатуры переведены на `Wake` (`Arc<dyn Fn()>` границу `Fn()` не удовлетворяет)
- [x] 2.1 Интеграция трёх веток (`gpui/wake`, `gpui/jobs`, `gpui/tray`) squash-коммитом на ветку `gpui/wake-ready` от `2975964`
- [x] 2.2 Версия приложения 1.3.0 (только `crates/anvil`), `docs/SERVERS.md`, `HANDOFF.md`, это изменение OpenSpec
- [x] 2.3 Полная проверка на ПК: `checks.py all -j 2` через heavy wait/claim — fmt, test (280 passed, в т.ч. оба `send_delivers_before_waking`), clippy по workspace зелёные; шаг zig в claim-окружении не нашёл zig в PATH, перезапущен тем же claim с явным PATH на scoop zig 0.16.0 — exit 0. `openspec validate decouple-ui-wake --strict` — valid
- [ ] 2.4 CI, тег и выпуск 1.3.0 — только по слову владельца

## Расширение объёма: кандидат `gpui/services-ready`

- [x] 3.1 Ветка `gpui/services-ready` от `e4d63f8` (кандидат первой поставки), перенос `58c6c02` (github/deps/sources на `Wake`), `App::new` проверен на use-after-move: все передачи — `wake.clone()`
- [x] 3.2 `github::spawn`, `deps::spawn`, `sources::clone` — `crate::wake::Wake` вместо `egui::Context`; дубль `servers::Wake` заменён на `crate::wake::Wake`
- [x] 3.3 `app.rs`: фоновые потоки парка (проверка и команда записи), ресурсов, «Хода работы», правил, порта и остановки запусков — на `App.wake`; таймеры, оконные команды, ввод и обновлятор не тронуты
- [x] 3.4 Документы: `HANDOFF.md`, это изменение (proposal, design, spec, tasks) — расширение объёма с сохранением истории первой поставки; версия 1.3.0 не меняется
- [x] 3.5 Проверка на ПК через heavy wait/claim (`checks.py ... -j 4 fmt test clippy zig -- -p anvil`, явный PATH на scoop zig): fmt exit 0, test 132 passed exit 0, clippy `-D warnings` exit 0, Linux-clippy `cargo-zigbuild … musl` exit 0; `openspec validate decouple-ui-wake --strict` — valid
- [ ] 3.6 Слияние кандидата и выпуск — по слову владельца; пуша не было
