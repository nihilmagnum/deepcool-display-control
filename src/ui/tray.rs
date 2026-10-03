use std::sync::Arc;

use async_channel::Sender;
use ksni::MenuItem;
use ksni::menu::{CheckmarkItem, StandardItem};

use crate::application::desktop::LoginAutostart;

/// Действие из меню значка.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    OpenWindow,
    Quit,
}

/// Значок приложения в области индикаторов верхней панели.
pub struct TrayIcon {
    icon_name: String,
    autostart: Arc<dyn LoginAutostart>,
    actions: Sender<TrayAction>,
}

impl TrayIcon {
    pub fn new(icon_name: &str, autostart: Arc<dyn LoginAutostart>, actions: Sender<TrayAction>) -> Self {
        Self { icon_name: icon_name.to_owned(), autostart, actions }
    }

    fn send(&self, action: TrayAction) {
        // Канал закрыт, только когда приложение уже завершается.
        let _ = self.actions.try_send(action);
    }

    fn toggle_autostart(&mut self) {
        if let Err(error) = self.autostart.set_enabled(!self.autostart.is_enabled()) {
            eprintln!("deepcool-display: {error:#}");
        }
    }
}

impl ksni::Tray for TrayIcon {
    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").into()
    }

    fn title(&self) -> String {
        "DeepCool Display".into()
    }

    fn icon_name(&self) -> String {
        self.icon_name.clone()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayAction::OpenWindow);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Открыть".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::OpenWindow)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            CheckmarkItem {
                label: "Запускать при входе".into(),
                checked: self.autostart.is_enabled(),
                activate: Box::new(|tray: &mut Self| tray.toggle_autostart()),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Выйти".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}
