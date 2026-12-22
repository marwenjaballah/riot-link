use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use riot_link_core::AccountProfile;

#[derive(Debug, Clone)]
pub enum TrayAction {
    ShowWindow,
    SwitchAccount(String),
    ExitApp,
}

const ID_OPEN: &str = "tray_open";
const ID_EXIT: &str = "tray_exit";
const PREFIX_SWITCH: &str = "tray_switch:";

pub struct TrayManager {
    _tray: TrayIcon,
    last_signature: Vec<(String, String, String)>,
}

impl TrayManager {
    pub fn new(accounts: &[AccountProfile], icon_png: &[u8]) -> Option<Self> {
        let img = image::load_from_memory(icon_png).ok()?.into_rgba8();
        let (w, h) = img.dimensions();
        let icon = Icon::from_rgba(img.into_raw(), w, h).ok()?;

        let (menu, sig) = Self::build_menu(accounts);

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Riot Link — 1-Click Account Switcher")
            .with_icon(icon)
            .build()
            .ok()?;

        Some(Self {
            _tray: tray,
            last_signature: sig,
        })
    }

    fn build_menu(accounts: &[AccountProfile]) -> (Menu, Vec<(String, String, String)>) {
        let menu = Menu::new();
        let show_item = MenuItem::with_id(ID_OPEN, "Open Riot Link", true, None);
        let _ = menu.append(&show_item);
        let _ = menu.append(&PredefinedMenuItem::separator());

        let mut sig = Vec::new();
        for acc in accounts.iter().take(8) {
            let label = format!("Switch -> {} [{}]", acc.name, acc.tag);
            let item_id = format!("{PREFIX_SWITCH}{}", acc.id);
            let item = MenuItem::with_id(item_id, label, true, None);
            sig.push((acc.id.clone(), acc.name.clone(), acc.tag.clone()));
            let _ = menu.append(&item);
        }

        if !accounts.is_empty() {
            let _ = menu.append(&PredefinedMenuItem::separator());
        }

        let exit_item = MenuItem::with_id(ID_EXIT, "Exit Riot Link", true, None);
        let _ = menu.append(&exit_item);

        (menu, sig)
    }

    /// Only rebuilds the native HMENU when the account list actually changed,
    /// preventing Win32 menu invalidation while the user is interacting with the tray.
    pub fn update_accounts(&mut self, accounts: &[AccountProfile]) {
        let new_sig: Vec<(String, String, String)> = accounts
            .iter()
            .take(8)
            .map(|a| (a.id.clone(), a.name.clone(), a.tag.clone()))
            .collect();

        if new_sig == self.last_signature {
            return;
        }

        let (menu, sig) = Self::build_menu(accounts);
        self.last_signature = sig;
        self._tray.set_menu(Some(Box::new(menu)));
    }

    pub fn poll_events(&self) -> Option<TrayAction> {
        if let Ok(event) = MenuEvent::receiver().try_recv() {
            if let Some(action) = Self::parse_menu_id(event.id()) {
                return Some(action);
            }
        }

        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if matches!(
                event,
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } | TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                return Some(TrayAction::ShowWindow);
            }
        }

        None
    }

    pub fn parse_menu_id(id: &MenuId) -> Option<TrayAction> {
        let s = id.as_ref();
        if s == ID_OPEN {
            Some(TrayAction::ShowWindow)
        } else if s == ID_EXIT {
            Some(TrayAction::ExitApp)
        } else if let Some(acc_id) = s.strip_prefix(PREFIX_SWITCH) {
            Some(TrayAction::SwitchAccount(acc_id.to_string()))
        } else {
            None
        }
    }
}
