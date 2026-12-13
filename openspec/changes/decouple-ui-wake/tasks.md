# Tasks

- [x] 1.1 `wake.rs`: тип `Wake`; `app.rs` — один общий сигнал на `request_repaint_of(ROOT)`, клоны во все фоновые потоки
- [x] 1.2 `worker.rs`, `jobs.rs`, `runs.rs`, `tray.rs`: `Wake` вместо `egui::Context`, вызов после отправки события; тесты порядка «событие раньше пробуждения» в `jobs` и `runs`
- [x] 1.3 Совместимость остальных вызовов (`notify`, `hotkey`, `instance`, `servers`): `servers` приняла тот же `Arc`; трём с границей `impl Fn()` сигнатуры переведены на `Wake` (`Arc<dyn Fn()>` границу `Fn()` не удовлетворяет)
- [x] 2.1 Интеграция трёх веток (`gpui/wake`, `gpui/jobs`, `gpui/tray`) squash-коммитом на ветку `gpui/wake-ready` от `2975964`
- [x] 2.2 Версия приложения 1.3.0 (только `crates/anvil`), `docs/SERVERS.md`, `HANDOFF.md`, это изменение OpenSpec
- [x] 2.3 Полная проверка на ПК: `checks.py all -j 2` через heavy wait/claim — fmt, test (280 passed, в т.ч. оба `send_delivers_before_waking`), clippy по workspace зелёные; шаг zig в claim-окружении не нашёл zig в PATH, перезапущен тем же claim с явным PATH на scoop zig 0.16.0 — exit 0. `openspec validate decouple-ui-wake --strict` — valid
- [ ] 2.4 CI, тег и выпуск 1.3.0 — только по слову владельца
