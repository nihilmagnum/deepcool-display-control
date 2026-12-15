use std::rc::Rc;

use anyhow::{Context, Result};
use gtk::glib;
use gtk::prelude::*;

use crate::domain::metrics::{Frequency, Percentage, SystemMetrics, Temperature};
use crate::domain::rotation::Rotation;
use crate::domain::settings::{RefreshInterval, ScreenSettings};
use crate::ui::screen_state::{Link, ScreenState};

/// Подписи с показаниями системы.
struct Readings {
    cpu_temperature: gtk::Label,
    cpu_load: gtk::Label,
    cpu_frequency: gtk::Label,
    memory_usage: gtk::Label,
    gpu_temperature: gtk::Label,
}

impl Readings {
    const UNKNOWN: &'static str = "—";

    fn new() -> Self {
        Self {
            cpu_temperature: Self::value(),
            cpu_load: Self::value(),
            cpu_frequency: Self::value(),
            memory_usage: Self::value(),
            gpu_temperature: Self::value(),
        }
    }

    fn grid(&self) -> gtk::Grid {
        let grid = gtk::Grid::builder().row_spacing(6).column_spacing(24).build();
        let rows = [
            ("Температура процессора", &self.cpu_temperature),
            ("Загрузка процессора", &self.cpu_load),
            ("Частота процессора", &self.cpu_frequency),
            ("Занятая память", &self.memory_usage),
            ("Температура видеокарты", &self.gpu_temperature),
        ];
        for (row, (title, value)) in (0..).zip(rows) {
            grid.attach(&gtk::Label::builder().label(title).xalign(0.0).hexpand(true).build(), 0, row, 1, 1);
            grid.attach(value, 1, row, 1, 1);
        }
        grid
    }

    fn show(&self, metrics: Option<&SystemMetrics>) {
        let temperature =
            |temperature: Option<Temperature>| Self::shown(temperature, |t| format!("{} °C", t.celsius()));
        let percentage = |percentage: Percentage| format!("{} %", percentage.value());
        self.cpu_temperature.set_label(&temperature(metrics.and_then(|metrics| metrics.cpu_temperature)));
        self.cpu_load.set_label(&Self::shown(metrics.and_then(|metrics| metrics.cpu_load), percentage));
        self.cpu_frequency.set_label(&Self::shown(metrics.and_then(|metrics| metrics.cpu_frequency), Self::frequency));
        self.memory_usage.set_label(&Self::shown(metrics.and_then(|metrics| metrics.memory_usage), percentage));
        self.gpu_temperature.set_label(&temperature(metrics.and_then(|metrics| metrics.gpu_temperature)));
    }

    fn frequency(frequency: Frequency) -> String {
        format!("{:.2} ГГц", f64::from(frequency.megahertz()) / 1000.0).replace('.', ",")
    }

    fn shown<T>(reading: Option<T>, format: impl Fn(T) -> String) -> String {
        reading.map_or_else(|| Self::UNKNOWN.to_owned(), format)
    }

    fn value() -> gtk::Label {
        gtk::Label::builder().label(Self::UNKNOWN).xalign(1.0).css_classes(["numeric"]).build()
    }
}

/// Окно с состоянием экрана, показаниями и настройками.
pub struct MonitorWindow {
    window: gtk::ApplicationWindow,
    link: gtk::Label,
    readings: Readings,
}

impl MonitorWindow {
    const ROTATIONS: [&'static str; 4] = ["0°", "90°", "180°", "270°"];

    pub fn new(
        app: &gtk::Application,
        settings: ScreenSettings,
        on_change: impl Fn(ScreenSettings) -> Result<()> + 'static,
    ) -> Self {
        let link = gtk::Label::builder().xalign(0.0).wrap(true).build();
        let readings = Readings::new();
        let rotation = gtk::DropDown::from_strings(&Self::ROTATIONS);
        rotation.set_selected(u32::from(settings.rotation.quarter_turns()));
        let minimum = RefreshInterval::MIN.as_secs_f64();
        let seconds = settings.interval.duration().as_secs_f64();
        let interval = gtk::SpinButton::with_range(minimum, RefreshInterval::MAX_SECONDS, 0.1);
        interval.set_width_chars(5);
        interval.set_digits(1);
        interval.set_value(seconds);
        let settings_error = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["error"]).build();
        let retry = gtk::Button::with_label("Повторить сохранение");
        retry.set_visible(false);

        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(20)
            .margin_bottom(20)
            .margin_start(24)
            .margin_end(24)
            .build();
        body.append(&link);
        body.append(&Self::heading("Показания"));
        body.append(&readings.grid());
        body.append(&Self::heading("Настройки"));
        body.append(&Self::row("Поворот экрана", &rotation));
        body.append(&Self::row("Интервал обновления, с", &interval));
        body.append(&settings_error);
        body.append(&retry);
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("DeepCool Display")
            .default_width(400)
            .resizable(false)
            .hide_on_close(true)
            .child(&body)
            .build();

        let changed = glib::clone!(
            #[weak]
            rotation,
            #[weak]
            interval,
            #[weak]
            settings_error,
            #[weak]
            retry,
            move || {
                match Self::settings(&rotation, &interval) {
                    Ok(settings) => {
                        let error = on_change(settings).err();
                        retry.set_visible(error.is_some());
                        let message = error.map(|error| format!("Не удалось сохранить настройки: {error:#}"));
                        settings_error.set_label(message.as_deref().unwrap_or_default());
                    }
                    Err(error) => {
                        retry.set_visible(false);
                        settings_error.set_label(&format!("Не удалось применить настройки: {error:#}"));
                    }
                }
            }
        );
        let changed = Rc::new(changed);
        rotation.connect_selected_notify(glib::clone!(
            #[strong]
            changed,
            move |_| changed()
        ));
        interval.connect_value_changed(glib::clone!(
            #[strong]
            changed,
            move |_| changed()
        ));
        retry.connect_clicked(move |_| changed());

        let monitor_window = Self { window, link, readings };
        monitor_window.show_state(&ScreenState::default());
        monitor_window
    }

    pub fn present(&self) {
        self.window.present();
    }

    pub fn show_state(&self, state: &ScreenState) {
        let (text, style) = match &state.link {
            Link::Connecting => ("Подключение к экрану…".to_owned(), "dim-label"),
            Link::Connected { confirmed: true } => ("Экран подключён".to_owned(), "success"),
            Link::Connected { confirmed: false } => {
                ("Экран подключён, но не подтвердил режим вывода показаний".to_owned(), "warning")
            }
            Link::Failed(error) => (format!("Нет связи с экраном: {error}"), "error"),
        };
        self.link.set_label(&text);
        self.link.set_css_classes(&[style]);
        self.readings.show(state.metrics.as_ref());
    }

    fn settings(rotation: &gtk::DropDown, interval: &gtk::SpinButton) -> Result<ScreenSettings> {
        let degrees = u16::try_from(rotation.selected()).ok().and_then(|turns| turns.checked_mul(90));
        let degrees = degrees.context("no rotation is selected")?;
        Ok(ScreenSettings {
            rotation: Rotation::from_degrees(degrees)?,
            interval: RefreshInterval::from_seconds(interval.value())?,
        })
    }

    fn row(title: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.append(&gtk::Label::builder().label(title).xalign(0.0).hexpand(true).build());
        row.append(control);
        row
    }

    fn heading(title: &str) -> gtk::Label {
        gtk::Label::builder().label(title).xalign(0.0).css_classes(["heading"]).margin_top(8).build()
    }
}
