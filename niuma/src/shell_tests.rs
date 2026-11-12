#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::{Application, RENDERER_CONFIG, measure, widget_now};
    use niuma::widget::Widget;
    type Renderer = crate::renderer::Renderer<niuma::scene::AppLook>;
    fn config() -> Config {
        Config {
            name: "牛马鼓励器",
            id: "NiuMaEncourager",
            width: niuma::scene::WIDTH,
            height: niuma::scene::PANEL_HEIGHT,
            head: niuma::scene::HEAD,
            radius: 8.0,
            position: None,
            keep_bottom: false,
            tray_icon: None,
            single_instance: false,
            instance_env: "NIUMA_INSTANCE",
        }
    }

    #[test]
    fn no_calendar_omits_only_the_holiday_update_tray_item() {
        use niuma::salary::{Calendar, DateTime, Settings};
        struct Half;
        impl niuma::scene::TextMeasure for Half {
            fn width(&self, text: &str, _: niuma::scene::Font, size: f32, _: u16) -> f32 {
                text.chars().count() as f32 * size * 0.5
            }
        }
        for calendar in [Calendar::CN, Calendar::JP, Calendar::None] {
            let widget = Widget::new(
                Settings {
                    calendar,
                    ..Settings::default()
                },
                Box::new(Half),
                niuma::widget::Now {
                    wall: DateTime::new(2027, 1, 8, 10, 0, 0.0),
                    mono: 0.0,
                },
            );
            let items = Application::new(widget).tray_menu();
            let ids: Vec<_> = items.iter().map(|item| item.id).collect();
            assert_eq!(
                ids,
                if calendar == Calendar::None {
                    vec![1, 2, 3]
                } else {
                    vec![1, 2, 4, 3]
                }
            );
            assert_eq!(
                items.iter().any(|item| item.label == "更新假期表"),
                calendar != Calendar::None
            );
            assert_eq!(items.last().map(|item| item.separator_before), Some(true));
        }
    }

    #[test]
    fn retry_blocks_rendering_but_advances_the_model_and_hidden_windows_never_present() -> Result<()> {
        use niuma::salary::Settings;
        // SAFETY: a test-owned zero-size window; showing it only exercises the visibility query.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )?;
            let result = (|| -> Result<()> {
                let started = Instant::now() - std::time::Duration::from_secs(1);
                let renderer = Renderer::new(hwnd, RENDERER_CONFIG)?;
                let initial = Now {
                    mono: 0.0,
                    ..now(started)
                };
                let mut widget = Widget::new(
                    Settings {
                        work_start: 0,
                        work_end: 86400,
                        lunch_enabled: false,
                        work_days: [true; 7],
                        is_expanded: true,
                        ..Default::default()
                    },
                    measure(renderer.measure()),
                    widget_now(initial),
                );
                widget.take_ops();
                widget.pointer(niuma::widget::Pointer::Down, 298.0, 440.0, widget_now(initial));
                widget.pointer(niuma::widget::Pointer::Up, 298.0, 440.0, widget_now(initial));
                let mut shell = Shell {
                    config: config(),
                    hwnd,
                    started,
                    widget: Application::new(widget),
                    renderer,
                    shown: None,
                    dirty: true,
                    tray: None,
                    show_message: 0,
                    tracking: false,
                    high_surrogate: None,
                    region: None,
                    refresh_text: false,
                    trim_at: None,
                    device_retry: false,
                    held: false,
                    blanks: 0,
                    locked: false,
                };
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                assert!(shell.animating());
                shell.retry_device();
                assert!(!shell.animating());
                shell.dirty = true;
                let ops = shell.frame()?;
                assert!(
                    ops.iter()
                        .any(|op| matches!(op, Op::SetRegion(Some(h)) if *h == niuma::scene::MINI_HEIGHT))
                );
                for _ in 0..100 {
                    shell.dirty = true;
                    shell.frame()?;
                }
                assert!(shell.device_retry);
                assert_eq!(shell.renderer.present_count()?, 0);
                shell.device_retry = false;
                shell.locked = true; // behind the lock screen a shown window is as good as hidden
                assert!(!shell.animating());
                shell.dirty = true;
                shell.frame()?;
                assert!(!shell.dirty);
                assert_eq!(shell.renderer.present_count()?, 0);
                shell.locked = false;
                assert!(shell.animating());
                let _ = ShowWindow(hwnd, SW_HIDE);
                assert!(!shell.animating());
                shell.dirty = true;
                shell.frame()?;
                assert_eq!(shell.renderer.present_count()?, 0);
                Ok(())
            })();
            DestroyWindow(hwnd)?;
            result
        }
    }
}
