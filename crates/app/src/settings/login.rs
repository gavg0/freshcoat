use freshcoat_desktop::{LoginItem, LoginItemStatus, RealMac};

/// Whether Freshcoat opens at login. The lab brings one that only pretends.
pub trait Login {
    fn status(&self) -> LoginItemStatus;
    fn set(&self, on: bool) -> Result<(), String>;
    /// macOS's list of login items.
    fn open_list(&self);
}

pub struct MacLogin;

impl Login for MacLogin {
    fn status(&self) -> LoginItemStatus {
        if RealMac::claim().is_some() { LoginItem::status() } else { LoginItemStatus::Unknown }
    }

    fn set(&self, on: bool) -> Result<(), String> {
        let mac = RealMac::claim().ok_or("Only the installed app can do that.")?;
        if on { LoginItem::register(mac) } else { LoginItem::unregister(mac) }
    }

    fn open_list(&self) {
        if let Some(mac) = RealMac::claim() {
            LoginItem::open_settings(mac);
        }
    }
}
