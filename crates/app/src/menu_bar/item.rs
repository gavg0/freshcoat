//! The item in the menu bar and its menu, which is built anew each time it opens.

use std::cell::RefCell;

use freshcoat_model::HomeText;
use freshcoat_render::Drawn;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSInteger, NSString};

use super::{glyph, thumb};
use crate::ask::Ask;

/// One line of the menu.
#[derive(Clone)]
pub struct Row {
    pub title: String,
    pub detail: Option<String>,
    pub picture: Option<Drawn>,
    /// The name of an SF Symbol.
    pub symbol: Option<&'static str>,
    pub is_on: bool,
    /// None: only says something.
    pub act: Option<Ask>,
}

impl Row {
    pub fn new(title: impl Into<String>, act: impl Into<Option<Ask>>) -> Self {
        // A menu gets as wide as its longest line.
        Self { title: HomeText::short(&title.into(), 40), detail: None, picture: None, symbol: None, is_on: false, act: act.into() }
    }
}

#[derive(Clone)]
pub enum Entry {
    Row(Row),
    /// Opens beside it.
    More(Row, Vec<Row>),
    Heading(String),
    Line,
}

struct Held {
    entries: RefCell<Vec<Entry>>,
    acts: RefCell<Vec<Option<Ask>>>,
    pick: Box<dyn Fn(Ask)>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and nothing here implements Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FreshcoatMenu"]
    #[ivars = Held]
    struct Keeper;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for Keeper {}

    // SAFETY: the signature is the protocol's.
    unsafe impl NSMenuDelegate for Keeper {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.fill(menu);
        }
    }

    impl Keeper {
        #[unsafe(method(pick:))]
        fn pick(&self, item: &NSMenuItem) {
            let act = usize::try_from(item.tag()).ok().and_then(|at| self.ivars().acts.borrow().get(at).cloned().flatten());
            if let Some(act) = act {
                (self.ivars().pick)(act);
            }
        }
    }
);

impl Keeper {
    fn fill(&self, menu: &NSMenu) {
        let main = self.mtm();
        menu.removeAllItems();
        let mut acts = Vec::new();
        for entry in self.ivars().entries.borrow().iter() {
            let item = match entry {
                Entry::Line => NSMenuItem::separatorItem(main),
                Entry::Heading(text) => NSMenuItem::sectionHeaderWithTitle(&NSString::from_str(text), main),
                Entry::Row(row) => {
                    let item = self.row(row, acts.len() as NSInteger);
                    acts.push(row.act.clone());
                    item
                }
                Entry::More(row, rows) => {
                    let item = self.row(row, acts.len() as NSInteger);
                    acts.push(None);
                    let more = NSMenu::new(main);
                    more.setAutoenablesItems(false);
                    for row in rows {
                        more.addItem(&self.row(row, acts.len() as NSInteger));
                        acts.push(row.act.clone());
                    }
                    item.setEnabled(true);
                    item.setSubmenu(Some(&more));
                    item
                }
            };
            menu.addItem(&item);
        }
        *self.ivars().acts.borrow_mut() = acts;
    }

    fn row(&self, row: &Row, tag: NSInteger) -> Retained<NSMenuItem> {
        let item = NSMenuItem::new(self.mtm());
        item.setTitle(&NSString::from_str(&row.title));
        if let Some(detail) = &row.detail {
            item.setSubtitle(Some(&NSString::from_str(detail)));
        }
        if let Some(picture) = &row.picture {
            item.setImage(thumb::image(picture).as_deref());
        } else if let Some(symbol) = row.symbol {
            item.setImage(NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(symbol), None).as_deref());
        }
        if row.is_on {
            item.setState(NSControlStateValueOn);
        }
        item.setTag(tag);
        item.setEnabled(row.act.is_some());
        // SAFETY: the keeper has the method, and it lives as long as the menu's item in the menu bar.
        unsafe {
            item.setTarget(Some(self));
            item.setAction(Some(sel!(pick:)));
        }
        item
    }
}

pub struct MenuBarItem {
    item: Retained<NSStatusItem>,
    keeper: Retained<Keeper>,
}

impl MenuBarItem {
    /// `pick` gets what was chosen, on the main thread.
    pub fn new(pick: impl Fn(Ask) + 'static) -> Option<Self> {
        let main = MainThreadMarker::new()?;
        let keeper = Keeper::alloc(main).set_ivars(Held { entries: RefCell::default(), acts: RefCell::default(), pick: Box::new(pick) });
        // SAFETY: NSObject's init has this signature.
        let keeper: Retained<Keeper> = unsafe { msg_send![super(keeper), init] };
        let menu = NSMenu::new(main);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*keeper)));
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        item.setAutosaveName(Some(&NSString::from_str("Freshcoat")));
        let button = item.button(main)?;
        button.setImage(Some(&glyph::image()));
        button.setToolTip(Some(&NSString::from_str("Freshcoat")));
        item.setMenu(Some(&menu));
        // macOS remembers one that was taken away under this name as hidden.
        item.setVisible(true);
        Some(Self { item, keeper })
    }

    /// What the menu shows the next time it opens.
    pub fn show(&self, entries: Vec<Entry>) {
        *self.keeper.ivars().entries.borrow_mut() = entries;
    }
}

impl Drop for MenuBarItem {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}
