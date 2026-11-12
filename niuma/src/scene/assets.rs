use super::{AppLook, Font, Icon, Id, Image};
use kit::scene::{Face, IconStyle, Look};

/// The embedded fonts, cut down to the interface's characters by `tools/subset-fonts.py`.
/// MiSans is one variable font holding the weights 400 to 600: three files of one weight each were twice its size.
static FONT_FILES: [&[u8]; 3] = [
    include_bytes!("../../assets/MiSans-VF.ttf"),
    include_bytes!("../../assets/JetBrainsMonoNL-Regular.ttf"),
    include_bytes!("../../assets/JetBrainsMonoNL-Medium.ttf"),
];
/// The number characters: MiSans is embedded without them, and text set in it takes them from JetBrains Mono.
// Same set as NUMERIC in tools/subset-fonts.py.
fn numeric(c: char) -> bool {
    c.is_ascii_digit() || ".:%¥".contains(c)
}

impl AppLook {
    /// Characters held by every embedded interface weight, including its numeric fallback.
    pub(crate) fn has_interface_character(c: char) -> bool {
        include_str!("../../assets/interface-chars.txt").contains(c)
    }
}

impl Look for AppLook {
    type Id = Id;
    type Font = Font;
    type Icon = Icon;
    type Image = Image;

    fn floats(id: Id) -> bool {
        id.floats()
    }

    fn font_files() -> &'static [&'static [u8]] {
        &FONT_FILES
    }

    // shortcut: digits inside MiSans text of weight 600 ask JetBrains Mono for 600 and may be emboldened
    // artificially; no bold interface text holds a number today, give such a text its own Mono item.
    fn face(font: Font) -> Face {
        match font {
            Font::Ui => Face {
                family: "MiSans",
                max_weight: 600,
                fallback: Some((numeric, "JetBrains Mono NL")),
            },
            Font::Mono => Face {
                family: "JetBrains Mono NL",
                max_weight: 500,
                fallback: None,
            },
            Font::Typed => Face {
                family: "Microsoft YaHei UI",
                max_weight: u16::MAX,
                fallback: None,
            },
        }
    }

    fn icon(icon: Icon) -> &'static str {
        match icon {
            Icon::Pin => "M10 1.5l4.5 4.5M11.5 3L8 6.5 4.5 6l-1 1 5.5 5.5 1-1L9.5 8 13 4.5M6 10l-4.5 4.5",
            // The two-point figures enclose nothing, so filling the whole path fills the head alone.
            Icon::PinFilled => "M10 1.5l4.5 4.5M6 10l-4.5 4.5M11.5 3L8 6.5 4.5 6l-1 1 5.5 5.5 1-1L9.5 8 13 4.5z",
            Icon::Gear => "M1.5 4h13M1.5 8h13M1.5 12h13",
            Icon::Close => "M2.5 2.5l11 11M13.5 2.5l-11 11",
            Icon::Expand => "M9.5 2.5h4v4M13.5 2.5L9 7M6.5 13.5h-4v-4M2.5 13.5L7 9",
            Icon::Collapse => "M13.5 6.5h-4v-4M9.5 6.5l4.5-4.5M2.5 9.5h4v4M6.5 9.5L2 14",
            Icon::ClockOut => "M9.5 2.5h-6v11h6M6.5 8h8M11.5 5l3 3-3 3",
            Icon::ClockIn => {
                "M3 5h10a1.5 1.5 0 0 1 1.5 1.5v5.5a1.5 1.5 0 0 1-1.5 1.5h-10a1.5 1.5 0 0 1-1.5-1.5v-5.5a1.5 1.5 0 0 1 1.5-1.5z\
             M5.5 5V3.6c0-.6.4-1.1 1-1.1h3c.6 0 1 .5 1 1.1V5M1.5 9h13M8 8.2v1.6"
            }
            Icon::Lunch => "M1.5 8.5h13a6.5 5.5 0 0 1-13 0zM5.5 14.5h5M9 1.5L6.5 6M13.5 2.5L9 6.5",
            Icon::Gift => {
                "M2.6 5.5h10.8a.8 .8 0 0 1 .8 .8v1.6a.8 .8 0 0 1-.8 .8h-10.8a.8 .8 0 0 1-.8-.8v-1.6a.8 .8 0 0 1 .8-.8z\
             M3 8.7v5.8h10V8.7M8 5.5v9M8 5.5C6.6 2.6 3.9 2.7 4.3 4.4 4.6 5.5 8 5.5 8 5.5zM8 5.5c1.4-2.9 4.1-2.8 3.7-1.1C11.4 5.5 8 5.5 8 5.5z"
            }
            Icon::Flag => {
                "M1 14.5 V1.6 C3 0.4 5 0.8 7 1.8 C9 2.8 11 3 12.5 2.2 V9.4 C11 10.2 9 10 7 9 C5 8 3 7.6 1 8.8 Z"
            }
            Icon::Info => "M1.5 8a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0-13 0zM8 7.2v4M8 4.8v.1",
            Icon::Hourly => "M2.2 9a5.8 5.8 0 1 0 11.6 0a5.8 5.8 0 1 0-11.6 0zM8 6v3l2 1.5M6.5 1.8h3M8 1.8v1.4",
            Icon::Back => "M10 3.5L5.5 8l4.5 4.5",
            Icon::Down => "M4 6l4 4 4-4",
            Icon::DailyFull => {
                "M4 2.5h8a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM2 6h12M5.5 9.5l1.7 1.7 3.3-3.3"
            }
        }
    }

    fn icon_style(icon: Icon) -> IconStyle {
        match icon {
            Icon::Flag => IconStyle {
                view_box: (14.0, 15.0),
                stroke: 1.2,
                filled: true,
                miter: true,
            },
            Icon::PinFilled => IconStyle {
                filled: true,
                ..IconStyle::default()
            },
            _ => IconStyle::default(),
        }
    }

    fn image(image: Image) -> &'static [u8] {
        match image {
            Image::AppIcon => include_bytes!("../../assets/app-icon.png"),
            Image::Coin => include_bytes!("../../assets/coin.png"),
            Image::CoinGrey => include_bytes!("../../assets/coin-grey.png"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_styles_preserve_the_flag_and_filled_pin() {
        let flag = AppLook::icon_style(Icon::Flag);
        assert_eq!(flag.view_box, (14.0, 15.0));
        assert_eq!(flag.stroke, 1.2);
        assert!(flag.filled && flag.miter);
        assert_eq!(AppLook::icon_style(Icon::Pin), IconStyle::default());
        assert_eq!(
            AppLook::icon_style(Icon::PinFilled),
            IconStyle {
                filled: true,
                ..IconStyle::default()
            }
        );
    }
}
