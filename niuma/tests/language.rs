use niuma::salary::{Date, DateTime, Holidays, Settings};
use niuma::scene::{Font, Id, Kind, TextMeasure};
use niuma::strings::Language;
use niuma::widget::{Now, Pointer, Widget};

struct Half;
impl TextMeasure for Half {
    fn width(&self, text: &str, _: Font, size: f32, _: u16) -> f32 {
        text.chars().count() as f32 * size * 0.5
    }
}

fn now(mono: f64) -> Now {
    Now {
        wall: DateTime::new(2026, 11, 10, 14, 0, 0.0),
        mono,
    }
}

#[test]
fn selected_language_reaches_panel_settings_and_first_run_sample() {
    for language in [Language::Zh, Language::Ja, Language::En] {
        let mut widget = Widget::new(
            Settings {
                language,
                is_expanded: true,
                ..Settings::default()
            },
            Box::new(Half),
            now(0.0),
        );
        let scene = widget.scene(now(1.0));
        assert!(
            scene
                .find(Id::AppName)
                .any(|item| matches!(&item.kind, Kind::Text { text, .. } if text == language.text("app.name")))
        );
        let rect = scene.rect(Id::Gear).expect("settings button");
        for pointer in [Pointer::Down, Pointer::Up] {
            widget.pointer(pointer, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, now(1.0));
        }
        widget.tick(now(2.0));
        assert!(
            widget
                .scene(now(2.0))
                .find(Id::SaveButton)
                .any(|item| matches!(&item.kind, Kind::Text { text, .. } if text == language.text("btn.save")))
        );

        let mut widget = Widget::new(
            Settings {
                language,
                ..Settings::default()
            },
            Box::new(Half),
            now(0.0),
        );
        widget.start_guide(now(0.0));
        assert_eq!(widget.settings().language, language);
        assert_eq!(widget.settings().goal_name, language.text("tour.sample_wish"));
        assert!(
            widget
                .scene(now(1.0))
                .find(Id::Guide)
                .any(|item| matches!(&item.kind, Kind::Text { text, .. } if text == language.text("tour.1")))
        );
    }
}

#[test]
fn dates_durations_and_holiday_word_order_follow_the_language() {
    assert_eq!(Language::Zh.date(Date::new(2026, 11, 10)), "2026.11.10 周二");
    assert_eq!(Language::Ja.date(Date::new(2026, 11, 10)), "2026.11.10 火");
    assert_eq!(Language::En.date(Date::new(2026, 11, 10)), "2026.11.10 Tue");
    assert_eq!(Language::En.remaining(7810), "2h 10m 10s");
    let mut holidays = Holidays::default();
    holidays.set(Date::new(2026, 11, 12), Some("文化の日".into()));
    let (_, name) = holidays.upcoming(Date::new(2026, 11, 10)).expect("upcoming holiday");
    assert_eq!(
        Language::Ja.format("hol.soon", &[("days", "2".into()), ("name", name.into())]),
        "文化の日まであと2日"
    );
    assert_eq!(
        Language::En.format("hol.soon", &[("days", "2".into()), ("name", name.into())]),
        "文化の日 in 2d"
    );
}
