# Tasks

## 1. Компоненты

- [x] 1.1 `src/chips.rs`: `fill_rect`/`paint_mark` (canvas), `mark_colors`, `ItemMark`,
  `MarkStack`, `SourceChip`, `RunningChip` (клик одним ядром, фокус, Invoke), `ChainNode`/`Chain`
  с геометрией egui-набора (узлы 22, звено 12×2, дуга `Starting`)
- [x] 1.2 `src/fields.rs`: `FieldRow` (подпись 110×22), `KeyHints` + `key_hints_name`,
  `HotkeyField` (кнопка с именем/фокусом/обработчиком, статус точка+текст)
- [x] 1.3 `src/lib.rs`: только два модуля и реэкспорты; `src/lang.rs`: только ключи примера chips
- [x] 1.4 Пример `examples/chips.rs`: обе темы × RU/EN на ходу, кликабельные чип запущенного
  и кнопка поля сочетания, дамп дерева через `ANVIL_GPUI_A11Y_DUMP`

## 2. Проверки

- [x] 2.1 Тесты модулей: числа и геометрия против egui, контраст обеих тем/всех акцентов,
  конструкторы и паники в release, имена RU/EN (`ChainNode::name`, `key_hints_name`)
- [x] 2.2 `cargo fmt --check`, `clippy --workspace --all-targets -D warnings`,
  `test --workspace`, `build --workspace --examples` из папки крейта через heavy, target на E:
  (`port-chips-target`), `-j 2` — все шаги exit 0, 280 библиотечных тестов + 1 тест примера;
  журнал `port-chips-logs/checks.log` (SHA256 в отчёте исполнителя)
- [ ] 2.3 Живой стенд примера (интегратор после слияния): снимок RU/EN × обе темы,
  UIA/Tab по чипу и полю сочетания, дамп дерева чекером витрины

## 3. Документы

- [x] 3.1 `docs/STYLE.md`: GPUI-подраздел про чипы, знаки и поля в том же шаге
- [x] 3.2 `docs/GPUI-KIT.md` §12: запись о партии компонентов Пульта и полей
- [x] 3.3 Это изменение OpenSpec: proposal/design/tasks/spec, validate по возможности

## 4. Не в этой ветке

- [ ] 4.1 Подключение сцены в витрину и оболочку приложения — интегратор после слияния
      параллельных веток (общие файлы здесь не тронуты, кроме минимальных дополнений)
- [ ] 4.2 Версии, HANDOFF, теги, пуш — только по команде владельца
