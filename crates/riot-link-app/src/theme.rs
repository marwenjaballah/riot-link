use iced::Color;

/// Overwolf-inspired dark esports palette matching Riot Link's design tokens.
pub struct Palette;

impl Palette {
    pub const BG_DARK: Color = Color::from_rgb(0.051, 0.075, 0.102); // #0d131a
    pub const RAIL_BG: Color = Color::from_rgb(0.039, 0.059, 0.082); // #0a0f15
    pub const SURFACE: Color = Color::from_rgb(0.082, 0.118, 0.157); // #151e28
    pub const SURFACE_HOVER: Color = Color::from_rgb(0.110, 0.157, 0.212); // #1c2836
    pub const CARD_BG: Color = Color::from_rgb(0.075, 0.106, 0.141); // #131b24
    pub const CARD_BORDER: Color = Color::from_rgb(0.133, 0.192, 0.259); // #223142

    pub const ACCENT_RED: Color = Color::from_rgb(1.0, 0.275, 0.333); // #ff4655
    pub const ACCENT_RED_HOVER: Color = Color::from_rgb(0.878, 0.231, 0.286); // #e03b49
    pub const ACCENT_CYAN: Color = Color::from_rgb(0.039, 0.784, 0.725); // #0ac8b9
    pub const ACCENT_CYAN_HOVER: Color = Color::from_rgb(0.094, 0.875, 0.816); // #18dfd0

    pub const TEXT_PRIMARY: Color = Color::from_rgb(0.976, 0.980, 0.984); // #f9fafb
    pub const TEXT_SECONDARY: Color = Color::from_rgb(0.580, 0.639, 0.722); // #94a3b8
    pub const TEXT_MUTED: Color = Color::from_rgb(0.392, 0.455, 0.545); // #64748b

    pub const SUCCESS: Color = Color::from_rgb(0.063, 0.725, 0.506); // #10b981
    pub const SUCCESS_BG: Color = Color::from_rgb(0.024, 0.306, 0.231); // #064e3b
    pub const WARNING: Color = Color::from_rgb(0.984, 0.749, 0.141); // #fbbf24
    pub const WARNING_BG: Color = Color::from_rgb(0.271, 0.102, 0.012); // #451a03
    pub const DANGER: Color = Color::from_rgb(0.937, 0.267, 0.267); // #ef4444
}

pub const AVATAR_COLORS: &[(&str, &str)] = &[
    ("#ff4655", "Riot Red"),
    ("#0ac8b9", "Hextech Cyan"),
    ("#c89b3c", "League Gold"),
    ("#8b5cf6", "Astral Violet"),
    ("#3b82f6", "Cobalt Blue"),
    ("#10b981", "Emerald Green"),
    ("#f59e0b", "Amber Orange"),
];

pub const TAG_OPTIONS: &[&str] = &[
    "Main",
    "Alt",
    "Ranked",
    "Practice",
    "Casual",
    "Tournament",
    "Shared",
];

pub fn parse_hex_color(hex: &str) -> Color {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Color::from_rgb8(r, g, b);
        }
    }
    Palette::ACCENT_RED
}

pub fn tag_colors(tag: &str) -> (Color, Color) {
    match tag {
        "Main" => (Color::from_rgb8(223, 176, 77), Color::from_rgb8(45, 36, 21)),
        "Ranked" => (Color::from_rgb8(255, 107, 120), Color::from_rgb8(56, 24, 31)),
        "Practice" => (Color::from_rgb8(167, 139, 250), Color::from_rgb8(38, 29, 59)),
        "Casual" => (Color::from_rgb8(45, 212, 191), Color::from_rgb8(17, 46, 48)),
        "Tournament" => (Color::from_rgb8(251, 191, 36), Color::from_rgb8(54, 38, 16)),
        "Shared" => (Color::from_rgb8(96, 165, 250), Color::from_rgb8(21, 36, 56)),
        _ => (Color::from_rgb8(148, 163, 184), Color::from_rgb8(30, 41, 59)),
    }
}
