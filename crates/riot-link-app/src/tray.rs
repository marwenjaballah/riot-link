use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

use riot_link_core::AccountProfile;

pub enum TrayAction {
    ShowWindow,
    SwitchAccount(String),
    ExitApp,
}

pub struct TrayManager {
    _tray: TrayIcon,
    show_id: tray_icon::menu::MenuId,
    exit_id: tray_icon::menu::MenuId,
    account_items: Vec<(tray_icon::menu::MenuId, String)>,
}

impl TrayManager {
    pub fn new(accounts: &[AccountProfile], icon_png: &[u8]) -> Option<Self> {
        let img = image::load_from_memory(icon_png).ok()?.into_rgba8();
        let (w, h) = img.dimensions();
        let icon = Icon::from_rgba(img.into_raw(), w, h).ok()?;

        let (menu, show_id, exit_id, account_items) = Self::build_menu(accounts);

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Riot Link — 1-Click Account Switcher")
            .with_icon(icon)
            .build()
            .ok()?;

        Some(Self {
            _tray: tray,
            show_id,
            exit_id,
            account_items,
        })
    }

    fn build_menu(
        accounts: &[AccountProfile],
    ) -> (
        Menu,
        tray_icon::menu::MenuId,
        tray_icon::menu::MenuId,
        Vec<(tray_icon::menu::MenuId, String)>,
    ) {
        let menu = Menu::new();
        let show_item = MenuItem::new("Open Riot Link", true, None);
        let show_id = show_item.id().clone();
        let _ = menu.append(&show_item);
        let _ = menu.append(&PredefinedMenuItem::separator());

        let mut account_items = Vec::new();
        for acc in accounts.iter().take(8) {
            let label = format!("Switch -> {} [{}]", acc.name, acc.tag);
            let item = MenuItem::new(label, true, None);
            account_items.push((item.id().clone(), acc.id.clone()));
            let _ = menu.append(&item);
        }

        if !accounts.is_empty() {
            let _ = menu.append(&PredefinedMenuItem::separator());
        }

        let exit_item = MenuItem::new("Exit Riot Link", true, None);
        let exit_id = exit_item.id().clone();
        let _ = menu.append(&exit_item);

        (menu, show_id, exit_id, account_items)
    }

    pub fn update_accounts(&mut self, accounts: &[AccountProfile]) {
        let (menu, show_id, exit_id, account_items) = Self::build_menu(accounts);
        self.show_id = show_id;
        self.exit_id = exit_id;
        self.account_items = account_items;
        self._tray.set_menu(Some(Box::new(menu)));
    }

    pub fn poll_events(&self) -> Option<TrayAction> {
        if let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if matches!(
                event,
                TrayIconEvent::DoubleClick { .. } | TrayIconEvent::Click { .. }
            ) {
                return Some(TrayAction::ShowWindow);
            }
        }

        if let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.show_id {
                return Some(TrayAction::ShowWindow);
            }
            if event.id == self.exit_id {
                return Some(TrayAction::ExitApp);
            }
            for (menu_id, acc_id) in &self.account_items {
                if &event.id == menu_id {
                    return Some(TrayAction::SwitchAccount(acc_id.clone()));
                }
            }
        }

        None
    }
}
