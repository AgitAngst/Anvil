# Tasks

## 1. Перенос типов и данных

- [x] 1.1 `family.rs`: `Mark`, `MARKS`, `mark_of`, `neutral` числами из `anvil-ui/src/family.rs:11-34`, тест исходника перенесён
- [x] 1.2 `palette.rs`: `AccentChoice` тем же текстом, что в ветке `gpui/bootstrap` (без самого bootstrap); `ThemeChoice`/`Lang` — те же serde-атрибуты; пара «Акцент» в словаре `lang.rs`
- [x] 1.3 `Cargo.toml` крейта: опциональная фича `serde` + dev `serde_json`, `Cargo.lock` обновлён

## 2. Знак, бренд и «О программе»

- [x] 2.1 `AppMark`/`Brand` в `chrome.rs`: радиус 25 %, утопление 21 %, бренд 28 + полужирный 16 через 2 px; тесты чисел
- [x] 2.2 `AppInfo`/`AboutAction`/`About` поверх `crate::dialog::Dialog` (400): знак 56, название 20, версия 13, кнопка проверки, статус, ссылка при непустом репозитории, «Часть семьи Anvil»
- [x] 2.3 Без значка у кнопки проверки (у GPUI-`Button` нет слота значка) — зафиксировано в rustdoc; опубликованные компоненты не тронуты

## 3. Общие настройки

- [x] 3.1 `CommonSettings`: поля `theme`/`language`/`accent` типами `KitSettings`, умолчания egui + `Blue`, `kit_triple()`, `palette_dark`/`palette`/`palette_in`, serde-кружок тестом
- [x] 3.2 `SettingRow` (подпись слева, управление справа, мин. 36) и `CommonSettingsSection`: сегменты темы с значками, языка самоназваниями, акцента шестью цветами; переключатели обновлений с отключённым пред-выпуском; пояснение `Note`

## 4. Значок приложения

- [x] 4.1 `appicon.rs`: `rgba` аналитической растеризацией фигур `crate::icons` (4×4 выборки, квадрат 22 %, значок утоплен на 19 %, тёмный свотч) и `icon_data` 64×64; тесты формата и цветов перенесены и расширены

## 5. Подключение, документы, проверки

- [x] 5.1 `lib.rs` крейта: модули `appicon`/`family` и реэкспорты минимально; `docs/GPUI-KIT.md` §12 — секция о перенесённых частях и точках стыковки с bootstrap
- [x] 5.2 Проверки своим toolchain 1.100.1 через heavy, последовательно, target и логи на E::
  `fmt --check`, `clippy --locked --workspace --all-targets -- -D warnings`, `test --locked --workspace --all-targets`
  (и с фичей `serde`), `build --locked --workspace` — код выхода каждой в отчёт
  (все 0; повторный fmtcheck после последней правки — напрямую, постановка в heavy дважды умерла в очереди)
- [x] 5.3 `openspec validate gpui-chrome-marks --strict` и `git diff --check` — код 0; коммит в ветке `gpui/port-chrome` без push
- [x] 5.4 Отчёт исполнителя приложен к задаче: ветка, SHA, проверки с кодами, стыки с bootstrap и интегратором, что не проверено (живой стенд окна)
