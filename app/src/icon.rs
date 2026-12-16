//! The window icon, drawn from `design/icons/app-icon.svg`.

pub fn icon_data() -> egui::IconData {
    const SIZE: u32 = 128;
    egui::IconData {
        rgba: crate::theme::app_icon_rgba(SIZE)
            .unwrap_or_else(|| vec![0; (SIZE * SIZE * 4) as usize]),
        width: SIZE,
        height: SIZE,
    }
}
