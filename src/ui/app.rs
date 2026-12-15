use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};

use anyhow::Result;
use gtk::prelude::*;
use gtk::{gio, glib};
use ksni::TrayMethods;

use crate::application::desktop::LoginAutostart;
use crate::application::monitoring::{Monitoring, ScreenSettingsRepository, Wait};
use crate::domain::settings::ScreenSettings;
use crate::ui::monitor_window::MonitorWindow;
use crate::ui::screen_state::ScreenState;
use crate::ui::tray::{TrayAction, TrayIcon};

/// Сценарий и возможности рабочего стола, с которыми работает приложение.
pub struct Features {
    pub monitoring: Monitoring,
    pub settings: Arc<dyn ScreenSettingsRepository>,
    pub autostart: Arc<dyn LoginAutostart>,
}

/// Фоновое приложение со значком на панели.
pub struct App {
    application: gtk::Application,
    settings: Arc<dyn ScreenSettingsRepository>,
    current_settings: Cell<ScreenSettings>,
    /// Через этот канал поток вывода узнаёт о новых настройках; когда канал закрывается, поток завершается.
    settings_updates: Sender<ScreenSettings>,
    state: RefCell<ScreenState>,
    window: OnceCell<MonitorWindow>,
}

impl App {
    pub const ID: &str = "io.github.nihilmagnum.DeepcoolDisplay";

    /// Повторный запуск открывает окно первого экземпляра, а в фоновом режиме ничего не делает.
    pub fn run(background: bool, features: impl FnOnce() -> Result<Features>) -> glib::ExitCode {
        let application = gtk::Application::builder().application_id(Self::ID).build();
        if let Err(error) = application.register(gio::Cancellable::NONE) {
            eprintln!("deepcool-display: {error}");
            return glib::ExitCode::FAILURE;
        }
        if application.is_remote() {
            return if background { glib::ExitCode::SUCCESS } else { application.run_with_args::<&str>(&[]) };
        }
        let Features { monitoring, settings, autostart } = match features() {
            Ok(features) => features,
            Err(error) => {
                eprintln!("deepcool-display: {error:#}");
                return glib::ExitCode::FAILURE;
            }
        };
        let (settings_updates, received_settings) = mpsc::channel();
        let app = Rc::new(Self {
            application: application.clone(),
            settings,
            current_settings: Cell::new(monitoring.settings()),
            settings_updates,
            state: RefCell::default(),
            window: OnceCell::new(),
        });
        // Приложение остаётся в фоне и после закрытия окна: экран обновляется, пока оно работает.
        let _hold = application.hold();
        app.start_monitoring(monitoring, received_settings);
        app.show_tray_icon(autostart);
        // run() активирует первый экземпляр сразу, а из автозапуска окно открываться не должно.
        let skip_activation = Cell::new(background);
        application.connect_activate(move |_| {
            if !skip_activation.replace(false) {
                app.open_window();
            }
        });
        application.run_with_args::<&str>(&[])
    }

    fn open_window(self: &Rc<Self>) {
        let window = self.window.get_or_init(|| {
            let app = Rc::downgrade(self);
            let window = MonitorWindow::new(&self.application, self.current_settings.get(), move |settings| {
                Weak::upgrade(&app).map_or(Ok(()), |app| app.change_settings(settings))
            });
            window.show_state(&self.state.borrow());
            window
        });
        window.present();
    }

    /// Новые настройки применяются, даже если сохранить их не удалось.
    fn change_settings(&self, settings: ScreenSettings) -> Result<()> {
        if settings == self.current_settings.replace(settings) {
            return Ok(());
        }
        // Поток вывода завершается только вместе с приложением.
        let _ = self.settings_updates.send(settings);
        self.settings.save(&settings)
    }

    /// USB-обмен блокирует поток, поэтому вывод идёт в отдельном потоке, а события передаются в главный поток GTK.
    fn start_monitoring(self: &Rc<Self>, mut monitoring: Monitoring, received_settings: Receiver<ScreenSettings>) {
        let (events, received_events) = async_channel::unbounded();
        std::thread::spawn(move || {
            let wait = |delay| match received_settings.recv_timeout(delay) {
                Ok(settings) => Wait::Changed(settings),
                Err(RecvTimeoutError::Timeout) => Wait::Elapsed,
                Err(RecvTimeoutError::Disconnected) => Wait::Stop,
            };
            monitoring.run(wait, |event| {
                // Канал закрыт, только когда приложение уже завершается.
                let _ = events.send_blocking(event);
            });
        });
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            while let Ok(event) = received_events.recv().await {
                app.state.borrow_mut().observe(event);
                if let Some(window) = app.window.get() {
                    window.show_state(&app.state.borrow());
                }
            }
        });
    }

    fn show_tray_icon(self: &Rc<Self>, autostart: Arc<dyn LoginAutostart>) {
        let (actions, received_actions) = async_channel::unbounded();
        let tray = TrayIcon::new(Self::ID, autostart, actions);
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let _tray = match tray.assume_sni_available(true).spawn().await {
                Ok(tray) => tray,
                Err(error) => return eprintln!("deepcool-display: cannot show tray icon: {error}"),
            };
            while let Ok(action) = received_actions.recv().await {
                match action {
                    TrayAction::OpenWindow => app.open_window(),
                    TrayAction::Quit => app.application.quit(),
                }
            }
        });
    }
}
