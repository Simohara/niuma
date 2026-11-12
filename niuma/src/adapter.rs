#[cfg(test)]
use crate::renderer;
use crate::runtime;
use niuma::salary::{Calendar, DateTime, Settings};
use niuma::widget::{TrayCommand, Widget, WindowOp};
use niuma::{platform, scene, widget};
use runtime::{App, Context, Key, MenuItem, Now, Op, Pointer, SystemEvent, TrayEvent};

#[cfg(test)]
pub(crate) const RENDERER_CONFIG: renderer::Config = renderer::Config {
    width: scene::WIDTH,
    height: scene::PANEL_HEIGHT,
    head: scene::HEAD,
    radius: 8.0,
};

pub(crate) fn measure(inner: Box<dyn kit::scene::TextMeasure>) -> Box<dyn scene::TextMeasure> {
    struct Measure(Box<dyn kit::scene::TextMeasure>);
    impl scene::TextMeasure for Measure {
        fn width(&self, text: &str, font: scene::Font, size: f32, weight: u16) -> f32 {
            use kit::scene::Look;
            self.0.width(text, scene::AppLook::face(font), size, weight)
        }
    }
    Box::new(Measure(inner))
}

pub(crate) fn widget_now(now: Now) -> widget::Now {
    let t = now.wall;
    widget::Now {
        wall: DateTime::new(t.year, t.month, t.day, t.hour, t.minute, t.second),
        mono: now.mono,
    }
}

pub(crate) struct Application {
    widget: Widget,
    updater: Option<platform::Updater>,
    stop_batch: bool,
    /// The calendar whose holidays the widget holds.
    calendar: Calendar,
}

#[allow(clippy::large_enum_variant)] // Keep snapshots by value, as in WindowOp.
pub(crate) enum Effect {
    SaveSettings(Settings),
    SetAutoStart(bool),
    UpdateHolidays,
}

impl Application {
    pub(crate) fn new(widget: Widget) -> Self {
        let calendar = widget.settings().calendar;
        Self {
            widget,
            updater: None,
            stop_batch: false,
            calendar,
        }
    }
}

impl App for Application {
    type Look = scene::AppLook;
    type Effect = Effect;
    fn tick(&mut self, now: Now) {
        self.widget.tick(widget_now(now));
    }
    fn scene(&self, now: Now) -> scene::Scene {
        self.widget.scene(widget_now(now))
    }
    fn height(&self, now: Now) -> f32 {
        self.widget.height(widget_now(now))
    }
    fn animating(&self, now: Now) -> bool {
        self.widget.animating(widget_now(now))
    }
    fn ambient(&self, now: Now) -> Option<u32> {
        self.widget.ambient(widget_now(now)).then_some(widget::AMBIENT_FRAME)
    }
    fn pointer(&mut self, kind: Pointer, x: f32, y: f32, now: Now) {
        let kind = match kind {
            Pointer::Down => widget::Pointer::Down,
            Pointer::Move => widget::Pointer::Move,
            Pointer::Up => widget::Pointer::Up,
            Pointer::Leave => widget::Pointer::Leave,
        };
        self.widget.pointer(kind, x, y, widget_now(now));
    }
    fn double_click(&mut self, x: f32, y: f32, now: Now) {
        self.widget.double_click(x, y, widget_now(now));
    }
    fn is_drag_area(&self, x: f32, y: f32, now: Now) -> bool {
        self.widget.is_drag_area(x, y, widget_now(now))
    }
    fn key(&mut self, key: Key, now: Now) {
        let key = match key {
            Key::Backspace => widget::Key::Backspace,
            Key::Delete => widget::Key::Delete,
            Key::Left => widget::Key::Left,
            Key::Right => widget::Key::Right,
            Key::Home => widget::Key::Home,
            Key::End => widget::Key::End,
            Key::SelectAll => widget::Key::SelectAll,
            Key::Tab => widget::Key::Tab,
            Key::BackTab => widget::Key::BackTab,
            Key::Enter => widget::Key::Enter,
            Key::Escape => widget::Key::Escape,
        };
        self.widget.key(key, widget_now(now));
    }
    fn text(&mut self, text: &str, now: Now) {
        self.widget.text(text, widget_now(now));
    }
    fn caret_rect(&self, now: Now) -> Option<scene::Rect> {
        self.widget.caret_rect(widget_now(now))
    }
    fn moved(&mut self, left: f64, top: f64, now: Now) {
        self.widget.moved(left, top, widget_now(now));
    }
    fn system(&mut self, event: SystemEvent, now: Now) {
        let event = match event {
            SystemEvent::Locked => widget::SystemEvent::Locked,
            SystemEvent::Unlocked => widget::SystemEvent::Unlocked,
            SystemEvent::Suspend => widget::SystemEvent::Suspend,
            SystemEvent::Resume => widget::SystemEvent::Resume,
            SystemEvent::Exit => widget::SystemEvent::Exit,
        };
        self.widget.system(event, widget_now(now));
    }
    fn close(&mut self, _now: Now) {
        self.widget.hide();
    }
    fn show(&mut self, now: Now) {
        self.widget.tray(TrayCommand::Show, widget_now(now));
    }
    fn tray_menu(&self) -> Vec<MenuItem> {
        let language = self.widget.settings().language;
        let mut items = vec![
            MenuItem {
                id: 1,
                label: language.text("tray.show"),
                checked: false,
                separator_before: false,
            },
            MenuItem {
                id: 2,
                label: language.text("set.autostart"),
                checked: self.widget.settings().auto_start,
                separator_before: false,
            },
            MenuItem {
                id: 4,
                label: language.text("tray.update"),
                checked: false,
                separator_before: false,
            },
            MenuItem {
                id: 3,
                label: language.text("tray.quit"),
                checked: false,
                separator_before: true,
            },
        ];
        if self.widget.settings().calendar == Calendar::None {
            items.retain(|item| item.id != 4);
        }
        items
    }
    fn tray(&mut self, event: TrayEvent, now: Now) {
        let command = match event {
            TrayEvent::Click | TrayEvent::Command(1) => TrayCommand::Show,
            TrayEvent::Command(2) => TrayCommand::ToggleAutoStart,
            TrayEvent::Command(3) => TrayCommand::Exit,
            TrayEvent::Command(4) => TrayCommand::UpdateHolidays,
            _ => return,
        };
        self.widget.tray(command, widget_now(now));
    }
    fn second(&mut self, now: Now) {
        // The settings page picked another calendar: its holidays replace the old ones.
        // shortcut: noticed here, up to a second after the save; pass it as an operation if that shows.
        let calendar = self.widget.settings().calendar;
        if calendar != self.calendar {
            self.calendar = calendar;
            let holidays = platform::settings_dir().map_or_else(
                |_| platform::builtin_holidays(calendar),
                |dir| platform::load_holidays(&dir, calendar),
            );
            self.widget.set_holidays(holidays, widget_now(now));
        }
        if let Some(updated) = self.updater.as_ref().and_then(platform::Updater::finished) {
            self.updater = None;
            if let Ok(dir) = platform::settings_dir() {
                self.widget.set_holidays(
                    platform::load_holidays(&dir, self.widget.settings().calendar),
                    widget_now(now),
                );
            }
            self.widget.update_finished(updated, widget_now(now));
        }
    }
    fn continue_ops(&mut self) -> bool {
        !std::mem::take(&mut self.stop_batch)
    }
    fn take_ops(&mut self) -> Vec<Op<Effect>> {
        self.widget
            .take_ops()
            .into_iter()
            .map(|op| match op {
                WindowOp::SetRegion(height) => Op::SetRegion(height),
                WindowOp::SetTopmost(on) => Op::SetTopmost(on),
                WindowOp::Hide => Op::Hide,
                WindowOp::Show => Op::Show,
                WindowOp::Quit => Op::Quit,
                WindowOp::SaveSettings(settings) => Op::Effect(Effect::SaveSettings(settings)),
                WindowOp::SetAutoStart(on) => Op::Effect(Effect::SetAutoStart(on)),
                WindowOp::UpdateHolidays => Op::Effect(Effect::UpdateHolidays),
            })
            .collect()
    }
    fn effect(effect: Effect, cx: &Context<Self>) {
        match effect {
            Effect::SaveSettings(settings) => save(settings, cx),
            Effect::SetAutoStart(on) => {
                if let Err(error) = platform::set_autostart(on) {
                    let actual = platform::autostart_enabled();
                    let rollback = cx
                        .with(|app, now| {
                            if app.widget.settings().auto_start != actual {
                                app.widget.tray(TrayCommand::ToggleAutoStart, widget_now(now));
                            }
                            app.widget.take_ops()
                        })
                        .unwrap_or_default();
                    for op in rollback {
                        if let WindowOp::SaveSettings(settings) = op {
                            save(settings, cx);
                        }
                    }
                    if let Some(language) = cx.with(|app, _| app.widget.settings().language) {
                        cx.report_error(language.text("dlg.autostart_failed"), error);
                    }
                    // Set this after modal dialogs, whose nested batches may call continue_ops too.
                    cx.with(|app, _| app.stop_batch = true);
                }
            }
            Effect::UpdateHolidays => {
                let Some(calendar) = cx.with(|app, _| app.widget.settings().calendar) else {
                    return;
                };
                let country = match calendar {
                    Calendar::CN => "CN",
                    Calendar::JP => "JP",
                    Calendar::None => return,
                };
                let child = platform::Updater::start(country);
                cx.with(|app, now| match child {
                    Ok(child) => app.updater = Some(child),
                    Err(_) => app.widget.update_finished(false, widget_now(now)),
                });
            }
        }
    }
}

fn save(settings: Settings, cx: &Context<Application>) {
    if let Err(error) = platform::settings_dir().and_then(|dir| platform::save_settings(&dir, &settings)) {
        cx.report_error(settings.language.text("dlg.save_failed"), error);
    }
}

pub fn run() -> windows::core::Result<()> {
    let Some(_single_instance) = platform::SingleInstance::acquire() else {
        return Ok(());
    };
    platform::remove_stub();
    // SAFETY: Establish awareness before querying monitor positions, in the original startup order.
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
    }
    let first_run = platform::settings_dir().is_ok_and(|dir| platform::first_run(&dir));
    let mut settings = platform::settings_dir()
        .map(|dir| platform::load_settings(&dir))
        .unwrap_or_default();
    if first_run {
        settings.language = platform::display_language();
    }
    settings.auto_start = platform::autostart_enabled();
    let (areas, primary) = platform::work_areas();
    let mut position = platform::restore_position(&settings, &areas, primary);
    let legacy = !settings.panel_left.is_finite() || !settings.panel_top.is_finite();
    if !legacy {
        position = (settings.panel_left, settings.panel_top);
    }
    let config = runtime::Config {
        name: settings.language.text("app.name"),
        id: "NiuMaEncourager",
        width: scene::WIDTH,
        height: scene::PANEL_HEIGHT,
        head: scene::HEAD,
        radius: 8.0,
        position: Some(position),
        keep_bottom: legacy,
        tray_icon: Some(include_bytes!("../assets/app-icon.png")),
        single_instance: false,
        instance_env: "NIUMA_INSTANCE",
    };
    runtime::run(config, |start| {
        let now = widget_now(start.now);
        let calendar = settings.calendar;
        let mut widget = Widget::new(settings, measure(start.measure), now);
        let holidays = platform::settings_dir().map_or_else(
            |_| platform::builtin_holidays(calendar),
            |dir| platform::load_holidays(&dir, calendar),
        );
        widget.set_holidays(holidays, now);
        if first_run {
            widget.start_guide(now);
        }
        Application::new(widget)
    })
}
