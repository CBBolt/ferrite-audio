#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug)]
pub struct AppTheme {
    pub mode: ThemeMode,
    pub card_fill: egui::Color32,
    pub row_hover_fill: egui::Color32,
    pub row_selected_fill: egui::Color32,
    pub text_primary: egui::Color32,
    pub text_muted: egui::Color32,
    pub icon_default: egui::Color32,
    pub icon_hover: egui::Color32,
    pub active_green: egui::Color32,
    pub inactive_red: egui::Color32,
}

impl AppTheme {
    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            card_fill: egui::Color32::from_rgb(24, 24, 27),          // Zinc 900
            row_hover_fill: egui::Color32::from_rgb(63, 63, 70),    // Zinc 700
            row_selected_fill: egui::Color32::from_rgb(39, 39, 42), // Zinc 800
            text_primary: egui::Color32::from_rgb(244, 244, 245),   // Zinc 100
            text_muted: egui::Color32::from_rgb(161, 161, 170),     // Zinc 400
            icon_default: egui::Color32::from_rgb(161, 161, 170),
            icon_hover: egui::Color32::from_rgb(244, 244, 245),
            active_green: egui::Color32::from_rgb(52, 235, 91),
            inactive_red: egui::Color32::from_rgb(239, 68, 68),
        }
    }

    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            card_fill: egui::Color32::from_rgb(244, 244, 245),       // Zinc 100
            row_hover_fill: egui::Color32::from_rgb(212, 212, 216),  // Zinc 300
            row_selected_fill: egui::Color32::from_rgb(228, 228, 231), // Zinc 200
            text_primary: egui::Color32::from_rgb(24, 24, 27),       // Zinc 900
            text_muted: egui::Color32::from_rgb(113, 113, 122),      // Zinc 500
            icon_default: egui::Color32::from_rgb(82, 82, 91),       // Zinc 600
            icon_hover: egui::Color32::from_rgb(24, 24, 27),         // Zinc 900
            active_green: egui::Color32::from_rgb(22, 163, 74),
            inactive_red: egui::Color32::from_rgb(220, 38, 38),
        }
    }

    pub fn visuals(&self) -> egui::Visuals {
        match self.mode {
            ThemeMode::Dark => egui::Visuals::dark(),
            ThemeMode::Light => egui::Visuals::light(),
        }
    }

    pub fn is_dark(&self) -> bool {
        self.mode == ThemeMode::Dark
    }
}

const THEME_ID: &str = "app_theme_state";

pub fn set_app_theme(ctx: &egui::Context, mode: ThemeMode) {
    let theme = match mode {
        ThemeMode::Dark => AppTheme::dark(),
        ThemeMode::Light => AppTheme::light(),
    };
    ctx.set_visuals(theme.visuals());
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new(THEME_ID), theme);
    });
}

pub fn app_theme(ctx: &egui::Context) -> AppTheme {
    let fallback_dark = ctx.style().visuals.dark_mode;

    ctx.data_mut(|d| {
        *d.get_temp_mut_or_insert_with(egui::Id::new(THEME_ID), || {
            if fallback_dark {
                AppTheme::dark()
            } else {
                AppTheme::light()
            }
        })
    })
}

pub fn is_dark(ctx: &egui::Context) -> bool {
    app_theme(ctx).is_dark()
}