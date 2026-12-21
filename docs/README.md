# Документация Anvil

Windows с 2.0.0: `anvil.exe` — GPUI, `anvil-egui.exe` — резерв.
[Сборка, установка и возврат](RELEASES.md#anvil-для-windows).

| Файл | Что это |
|---|---|
| [GPUI-START.md](GPUI-START.md) | Первая программа на `anvil-gpui`, перенос с egui и возврат |
| [PLATFORM.md](PLATFORM.md) | Границы ядра, экранов, виджетов и системных интеграций; поддержка ОС |
| [ui-guideline.md](ui-guideline.md) | Гайдлайн интерфейса Anvil — эталон при переезде окна на GPUI |
| [GPUI-MIGRATION.md](GPUI-MIGRATION.md) | Карта переезда окна на GPUI: что в коде зависит от egui, что переносить и в каком порядке |
| [GPUI-ACCEPTANCE.md](GPUI-ACCEPTANCE.md) | Приёмка оболочки: 24 экрана, доступность, сравнение release-сборок, совместимость и возврат |
| [GPUI.md](GPUI.md) | Стенд `tools/gpui-pilot`: две пробы одного экрана (GPUI и eframe), методика замеров, результаты внешнего замера скриптом `tools/measure_gpui.ps1` и ограничения |
| [GPUI-WINDOWS.md](GPUI-WINDOWS.md) | Стенд `tools/gpui-windows` на Windows: скрытый старт, пробуждение по внешнему сигналу без опроса и доступность через UIA |
| [GPUI-KIT.md](GPUI-KIT.md) | Замысел набора `anvil-gpui` для GPUI: границы крейта, публичный API, палитра и движение, первый этап |
| [STYLE.md](STYLE.md) | Внешний вид программ семьи Anvil: палитра, размеры, компоненты набора `anvil-ui` |
| [MOTION.md](MOTION.md) | Движение в наборе `anvil-ui`: шкала, кривые, «меньше движения» |
| [ICONS.md](ICONS.md) | Значки программ: как делаются и внедряются |
| [RELEASES.md](RELEASES.md) | Соглашение о выпусках |
| [ANDROID.md](ANDROID.md) | Программы под Android (набор `android/`) |
| [SERVERS.md](SERVERS.md) | Серверы: установка и управление модулями |
| [WALLPAPERS.md](WALLPAPERS.md) | Узоры обоев в наборе (`anvil-wallpaper`) |
| [D3D.md](D3D.md) | `anvil-d3d` — окно egui на Direct3D 11 |
