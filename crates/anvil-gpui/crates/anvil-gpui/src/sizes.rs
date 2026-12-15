//! Размеры: скругления, высоты, отступы и окно. Числа — `docs/STYLE.md` §4:
//! новых «почти таких же» значений не заводим, берём ближайшее из таблиц.
//! Размеры кратны 2, крупные — 4.

/// Длина точек в пиксели GPUI одним именем для всех вызовов.
pub const fn px(value: f32) -> gpui::Pixels {
    gpui::px(value)
}

// Скругления (`theme::radius` в egui-наборе).

/// Клавиши, мелкие детали.
pub const RADIUS_SMALL: f32 = 4.0;
/// Кнопки, поля, сегменты, строки списка, пункты меню.
pub const RADIUS_CONTROL: f32 = 6.0;
/// Карточки, баннеры, меню, уведомления.
pub const RADIUS_CARD: f32 = 10.0;
/// Диалоги.
pub const RADIUS_WINDOW: f32 = 12.0;

/// Радиусы egui-набора (`theme::radius::{SMALL, CONTROL, CARD, WINDOW}`) —
/// модуль-алиас на константы выше для программ-мигрантов; числа те же, тип
/// `f32` (пиксели GPUI в отличие от `u8` egui).
pub mod radius {
    /// Клавиши, мелкие детали.
    pub const SMALL: f32 = super::RADIUS_SMALL;
    /// Кнопки, поля, сегменты, строки списка, пункты меню.
    pub const CONTROL: f32 = super::RADIUS_CONTROL;
    /// Карточки, баннеры, меню, уведомления.
    pub const CARD: f32 = super::RADIUS_CARD;
    /// Диалоги.
    pub const WINDOW: f32 = super::RADIUS_WINDOW;
}

// Высоты.

/// Шапка окна.
pub const TOP_BAR_H: f32 = 56.0;
/// Алиас [`TOP_BAR_H`] под имя egui-набора (`chrome::TOP_BAR`): программы-мигранты
/// меняют только префикс модуля.
pub const TOP_BAR: f32 = TOP_BAR_H;
/// Строка состояния.
pub const STATUS_BAR_H: f32 = 38.0;
/// Алиас [`STATUS_BAR_H`] под имя egui-набора (`chrome::STATUS_BAR`).
pub const STATUS_BAR: f32 = STATUS_BAR_H;
/// Строка навигации.
pub const NAV_BAR_H: f32 = 34.0;
/// Кнопка, кнопка-значок, сегменты, пункт меню, выпадающий выбор.
pub const CONTROL_H: f32 = 30.0;
/// Сегмент столбиком (`segmented_full`, когда подписи не помещаются).
pub const SEGMENT_STACKED_H: f32 = 26.0;
/// Строка-переход (`nav_rows`).
pub const NAV_ROW_H: f32 = 40.0;
/// Алиас [`NAV_ROW_H`] под имя egui-набора (`widgets::NAV_ROW`).
pub const NAV_ROW: f32 = NAV_ROW_H;
/// Строка списка (Пульт, страница предмета, палитра).
pub const LIST_ROW_H: f32 = 44.0;
/// Ползунок: дорожка 4, ручка 14.
pub const SLIDER_H: f32 = 24.0;
/// Вкладки.
pub const TABS_H: f32 = 32.0;
/// Бейдж.
pub const BADGE_H: f32 = 20.0;
/// Клавиша (`kbd`).
pub const KBD_H: f32 = 19.0;
/// Дорожка переключателя.
pub const SWITCH_TRACK_H: f32 = 20.0;
/// Полоса прогресса.
pub const PROGRESS_TRACK_H: f32 = 6.0;

// Ширины деталей.

/// Боковая панель.
pub const SIDE_PANEL_W: f32 = 260.0;
/// Дорожка переключателя.
pub const SWITCH_TRACK_W: f32 = 34.0;
/// Подпись «ключ — значение» внутри карточки (`field_row`).
pub const FIELD_LABEL_W: f32 = 110.0;

// Значки.

/// Сетка значка.
pub const ICON_GRID: f32 = 24.0;
/// Толщина линии значка от сетки.
pub const ICON_STROKE: f32 = 1.7;
/// Линия значка не тоньше этого, в px.
pub const ICON_STROKE_MIN_PX: f32 = 1.2;
/// Значок в кнопках, меню, строках.
pub const ICON_IN_CONTROL: f32 = 16.0;
/// Значок в кнопке-значке.
pub const ICON_BUTTON: f32 = 17.0;
/// Значок в баннере.
pub const ICON_IN_BANNER: f32 = 18.0;
/// Значок в пустом состоянии.
pub const ICON_IN_EMPTY: f32 = 22.0;

// Отступы.

/// Основная область: по бокам.
pub const CONTENT_PAD_X: f32 = 28.0;
/// Основная область: сверху и снизу.
pub const CONTENT_PAD_Y: f32 = 22.0;
/// Боковая панель: по бокам.
pub const SIDE_PAD_X: f32 = 10.0;
/// Боковая панель: сверху и снизу.
pub const SIDE_PAD_Y: f32 = 14.0;
/// Шапка и строка состояния: по бокам.
pub const BAR_PAD_X: f32 = 16.0;
/// Внутри карточки.
pub const CARD_PAD: f32 = 16.0;
/// Внутри баннера и уведомления: по горизонтали.
pub const BANNER_PAD_X: f32 = 14.0;
/// Внутри баннера и уведомления: по вертикали.
pub const BANNER_PAD_Y: f32 = 10.0;
/// Внутри подтверждения.
pub const DIALOG_PAD: f32 = 20.0;
/// Между элементами: по горизонтали.
pub const GAP_X: f32 = 8.0;
/// Между элементами: по вертикали.
pub const GAP_Y: f32 = 6.0;
/// Между карточками.
pub const GAP_CARDS: f32 = 12.0;
/// Между разделами экрана.
pub const GAP_SECTIONS: f32 = 18.0;

/// Рамка видимого фокуса, px (`focus_ring`).
pub const FOCUS_RING_W: f32 = 2.0;

// Окно (окно Anvil; у других программ свои размеры, числа здесь — по умолчанию).

/// Ширина окна по умолчанию.
pub const WINDOW_W: f32 = 1440.0;
/// Высота окна по умолчанию.
pub const WINDOW_H: f32 = 900.0;
/// Наименьшая ширина окна.
pub const WINDOW_MIN_W: f32 = 1040.0;
/// Наименьшая высота окна.
pub const WINDOW_MIN_H: f32 = 640.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_is_even() {
        // Сетка набора: значения кратны 2, крупные — 4 (STYLE.md §4.3).
        let values = [
            RADIUS_SMALL,
            RADIUS_CONTROL,
            RADIUS_CARD,
            RADIUS_WINDOW,
            TOP_BAR_H,
            STATUS_BAR_H,
            NAV_BAR_H,
            CONTROL_H,
            SEGMENT_STACKED_H,
            NAV_ROW_H,
            LIST_ROW_H,
            SLIDER_H,
            TABS_H,
            BADGE_H,
            SWITCH_TRACK_H,
            PROGRESS_TRACK_H,
            SWITCH_TRACK_W,
            SIDE_PANEL_W,
            CONTENT_PAD_X,
            CONTENT_PAD_Y,
            SIDE_PAD_X,
            SIDE_PAD_Y,
            BAR_PAD_X,
            CARD_PAD,
            BANNER_PAD_X,
            BANNER_PAD_Y,
            DIALOG_PAD,
            GAP_X,
            GAP_Y,
            GAP_CARDS,
            GAP_SECTIONS,
            WINDOW_W,
            WINDOW_H,
            WINDOW_MIN_W,
            WINDOW_MIN_H,
        ];
        for v in values {
            assert!(v % 2.0 == 0.0, "размер {v} не кратен 2");
        }
        assert_eq!(px(30.0), gpui::px(30.0));
    }

    /// Имена egui-набора — алиасы тех же чисел, своего значения не заводят.
    #[test]
    fn egui_name_aliases_match() {
        assert_eq!((TOP_BAR, STATUS_BAR, NAV_ROW), (TOP_BAR_H, STATUS_BAR_H, NAV_ROW_H));
        assert_eq!(
            (radius::SMALL, radius::CONTROL, radius::CARD, radius::WINDOW),
            (RADIUS_SMALL, RADIUS_CONTROL, RADIUS_CARD, RADIUS_WINDOW)
        );
        assert_eq!((TOP_BAR, STATUS_BAR, NAV_ROW), (56.0, 38.0, 40.0));
    }
}
