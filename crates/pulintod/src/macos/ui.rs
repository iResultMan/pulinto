//! AppKit: the menu bar item, its menu, the permissions window and the
//! alerts. Draws what `menu` describes and hands chosen commands to `app`.

use std::cell::RefCell;
use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, sel, AllocAnyThread, MainThreadOnly};
use objc2_app_kit::{
    NSAboutPanelOptionApplicationName, NSAboutPanelOptionApplicationVersion,
    NSAboutPanelOptionCredits, NSAboutPanelOptionVersion, NSAlert, NSAlertFirstButtonReturn,
    NSAlertSecondButtonReturn, NSApplication, NSApplicationActivationPolicy, NSBackingStoreType,
    NSButton, NSCellImagePosition, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSFont,
    NSFontAttributeName, NSForegroundColorAttributeName, NSLinkAttributeName, NSMenu,
    NSMenuDelegate, NSMenuItem, NSMutableParagraphStyle, NSParagraphStyleAttributeName,
    NSImage, NSStatusBar, NSStatusItem, NSTextAlignment, NSTextField, NSVariableStatusItemLength, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{
    ns_string, MainThreadMarker, NSData, NSDictionary, NSMutableAttributedString, NSObject,
    NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSString, NSURL,
};
use pulinto_macos::perm::{self, SettingsPane};

use crate::i18n;

use super::app;
use super::menu::{self, Command, Entry};

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[name = "PuLinToTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(menuAction:))]
        fn menu_action(&self, sender: &NSMenuItem) {
            if let Some(command) = Command::from_tag(sender.tag()) {
                app::run_command(command);
            }
        }

        #[unsafe(method(openAccessibility:))]
        fn open_accessibility(&self, _sender: &AnyObject) {
            // Puts PuLinTo into the list (and shows macOS's own request once).
            perm::accessibility_trusted(true);
            perm::open_settings(SettingsPane::Accessibility);
        }

        #[unsafe(method(openInputMonitoring:))]
        fn open_input_monitoring(&self, _sender: &AnyObject) {
            perm::request_input_monitoring();
            perm::open_settings(SettingsPane::InputMonitoring);
        }
    }

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for Target {}

    // SAFETY: the signature matches `menuNeedsUpdate:`.
    unsafe impl NSMenuDelegate for Target {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            fill(menu, self);
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }
}

struct Ui {
    mtm: MainThreadMarker,
    item: Retained<NSStatusItem>,
    target: Retained<Target>,
    permissions: Option<Retained<NSWindow>>,
    /// The tray icon of Linux, working and off: `tools/gen-icons.py` draws both.
    icons: [Option<Retained<NSImage>>; 2],
}

fn icon(png: &[u8]) -> Option<Retained<NSImage>> {
    let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png))?;
    image.setSize(NSSize::new(18.0, 18.0));
    Some(image)
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

/// The menu bar item, before the run loop starts.
pub fn install(mtm: MainThreadMarker) {
    let application = NSApplication::sharedApplication(mtm);
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let target = Target::new(mtm);
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    let root = NSMenu::new(mtm);
    root.setAutoenablesItems(false);
    root.setDelegate(Some(ProtocolObject::from_ref(&*target)));
    item.setMenu(Some(&root));
    UI.with(|cell| {
        *cell.borrow_mut() = Some(Ui {
            mtm,
            item,
            target,
            permissions: None,
            icons: [
                icon(include_bytes!("../../assets/tray-off-mac.png")),
                icon(include_bytes!("../../assets/tray-on-mac.png")),
            ],
        })
    });
    refresh();
}

pub fn run(mtm: MainThreadMarker) {
    NSApplication::sharedApplication(mtm).run();
}

pub fn quit() {
    UI.with(|cell| {
        if let Ok(ui) = cell.try_borrow() {
            if let Some(ui) = ui.as_ref() {
                NSApplication::sharedApplication(ui.mtm).terminate(None);
            }
        }
    });
    // `terminate` returns only if something refused; quit anyway.
    std::process::exit(0);
}

/// The menu bar icon, its mark and the tooltip follow the status.
pub fn refresh() {
    let Some(snapshot) = app::snapshot() else {
        return;
    };
    UI.with(|cell| {
        let Ok(ui) = cell.try_borrow() else { return };
        let Some(ui) = ui.as_ref() else { return };
        if let Some(button) = ui.item.button(ui.mtm) {
            let (working, mark) = menu::status_icon(snapshot.status);
            match &ui.icons[usize::from(working)] {
                Some(image) => {
                    button.setImage(Some(image));
                    button.setImagePosition(NSCellImagePosition::ImageLeft);
                    button.setTitle(&NSString::from_str(mark));
                }
                // An image AppKit could not read: the text of the earlier builds.
                None => button.setTitle(&NSString::from_str(format!("PuL {mark}").trim_end())),
            }
            button.setToolTip(Some(&NSString::from_str(&menu::status_text(&snapshot))));
        }
    });
}

/// Rebuilt every time the menu opens, so it always shows the program in front.
fn fill(root: &NSMenu, target: &Target) {
    root.removeAllItems();
    let Some(snapshot) = app::snapshot() else {
        return;
    };
    let mtm = target.mtm();
    for entry in menu::entries(&snapshot) {
        root.addItem(&menu_item(&entry, target, mtm));
    }
}

fn menu_item(entry: &Entry, target: &Target, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let titled = |title: &str| {
        // SAFETY: a plain item; the action, if any, is set below with its target.
        unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                None,
                ns_string!(""),
            )
        }
    };
    match entry {
        Entry::Separator => NSMenuItem::separatorItem(mtm),
        Entry::Label(text) => {
            let item = titled(text);
            item.setEnabled(false);
            item
        }
        Entry::Item {
            title,
            command,
            checked,
        } => {
            let item = titled(title);
            // SAFETY: `target` lives as long as the app (kept in `UI`), and
            // `menuAction:` takes the sending item.
            unsafe {
                item.setAction(Some(sel!(menuAction:)));
                item.setTarget(Some(target));
            }
            item.setTag(command.tag());
            item.setState(if *checked {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            item.setEnabled(true);
            item
        }
        Entry::Submenu { title, entries } => {
            let item = titled(title);
            let submenu = NSMenu::new(mtm);
            submenu.setAutoenablesItems(false);
            for entry in entries {
                submenu.addItem(&menu_item(entry, target, mtm));
            }
            item.setSubmenu(Some(&submenu));
            item
        }
    }
}

/// The first-start window: what the permissions are for, and a button for
/// each pane of System Settings that is still missing something.
pub fn show_permissions(accessibility: bool, input: bool) {
    UI.with(|cell| {
        let Ok(mut ui) = cell.try_borrow_mut() else {
            return;
        };
        let Some(ui) = ui.as_mut() else { return };
        let mtm = ui.mtm;
        // Built anew: which buttons it has depends on what is missing now.
        let window = permissions_window(&ui.target, mtm, accessibility, input);
        if let Some(old) = ui.permissions.replace(window.clone()) {
            old.orderOut(None);
        }
        window.center();
        // An accessory app is not frontmost: activate first, or the window opens behind other programs.
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        window.makeKeyAndOrderFront(None);
        window.orderFrontRegardless();
    });
}

pub fn hide_permissions() {
    UI.with(|cell| {
        let Ok(ui) = cell.try_borrow() else { return };
        if let Some(window) = ui.as_ref().and_then(|ui| ui.permissions.as_ref()) {
            window.orderOut(None);
        }
    });
}

fn permissions_window(
    target: &Target,
    mtm: MainThreadMarker,
    accessibility_missing: bool,
    input_missing: bool,
) -> Retained<NSWindow> {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(520.0, 290.0));
    // SAFETY: a plain titled window; released-when-closed is turned off below
    // because `UI` keeps it.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: the window is owned by `UI`, not by AppKit.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str(i18n::tr(
        "PuLinTo needs permission",
    )));

    let text = NSTextField::wrappingLabelWithString(
        &NSString::from_str(i18n::tr(
            "To fix words as you type, PuLinTo must see the keys and type the corrected word. Turn PuLinTo on in Accessibility (System Settings → Privacy & Security; on macOS 12 and older: System Preferences → Security & Privacy). That is usually all it needs; only if this window asks for Input Monitoring, turn PuLinTo on there too. PuLinTo starts working by itself as soon as what is needed is on. If PuLinTo is on in the list and this window still shows, the entry is from an older copy: remove it with “−” and add PuLinTo again with “+”.",
        )),
        mtm,
    );
    text.setFrame(NSRect::new(
        NSPoint::new(20.0, 70.0),
        NSSize::new(480.0, 200.0),
    ));
    text.setSelectable(false);

    // SAFETY: `target` outlives the window (both kept in `UI`); the actions
    // take the sender.
    let (accessibility, input) = unsafe {
        (
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(i18n::tr("Open Accessibility")),
                Some(target),
                Some(sel!(openAccessibility:)),
                mtm,
            ),
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(i18n::tr("Open Input Monitoring")),
                Some(target),
                Some(sel!(openInputMonitoring:)),
                mtm,
            ),
        )
    };
    accessibility.setFrame(NSRect::new(
        NSPoint::new(20.0, 20.0),
        NSSize::new(230.0, 32.0),
    ));
    input.setFrame(NSRect::new(
        NSPoint::new(270.0, 20.0),
        NSSize::new(230.0, 32.0),
    ));

    if let Some(view) = window.contentView() {
        view.addSubview(&text);
        if accessibility_missing {
            view.addSubview(&accessibility);
        }
        if input_missing {
            view.addSubview(&input);
        }
    }
    window
}

pub fn about() {
    UI.with(|cell| {
        let Ok(ui) = cell.try_borrow() else { return };
        let Some(ui) = ui.as_ref() else { return };
        let application = NSApplication::sharedApplication(ui.mtm);
        #[allow(deprecated)]
        application.activateIgnoringOtherApps(true);
        let credits = about_credits();
        let version = NSString::from_str(env!("CARGO_PKG_VERSION"));
        // Shown in brackets after the version: when make-dmg.sh built it.
        let build = NSString::from_str(option_env!("PULINTO_BUILD").unwrap_or(""));
        let copyright = NSString::from_str("© 2026 Yury ResultMan and PuLinTo contributors\nMIT or Apache 2.0");
        // SAFETY: the keys are AppKit's own; the values are of the types they
        // document (strings, an attributed string). "Copyright" has no
        // constant in AppKit, the string is the documented key.
        unsafe {
            let options = NSDictionary::<NSString, AnyObject>::from_slices(
                &[
                    NSAboutPanelOptionApplicationName,
                    NSAboutPanelOptionApplicationVersion,
                    NSAboutPanelOptionVersion,
                    NSAboutPanelOptionCredits,
                    ns_string!("Copyright"),
                ],
                &[
                    ns_string!("PuLinTo").as_ref(),
                    version.as_ref(),
                    build.as_ref(),
                    credits.as_ref(),
                    copyright.as_ref(),
                ],
            );
            application.orderFrontStandardAboutPanelWithOptions(&options);
        }
    });
}

/// What PuLinTo does, its keys, privacy, licence and site: centred, in the
/// system font and label colour so it reads in dark mode too.
fn about_credits() -> Retained<NSMutableAttributedString> {
    const SITE: &str = "https://iresultman.github.io/pulinto/";
    const SHOWN: &str = "iresultman.github.io/pulinto";
    // Short lines: the panel shows about nine of them without scrolling.
    let text = [
        i18n::tr("Automatic RU ↔ EN layout switcher"),
        "",
        i18n::tr("Option: fix a word or undo"),
        i18n::tr("Shift+Option: convert the selection"),
        i18n::tr("Ctrl+Option+P: mode for this app"),
        "",
        i18n::tr("No text leaves your Mac."),
        SHOWN,
    ]
    .join("\n");
    let style = NSMutableParagraphStyle::new();
    style.setAlignment(NSTextAlignment::Center);
    let font = NSFont::systemFontOfSize(11.0);
    let color = NSColor::labelColor();
    // SAFETY: each attribute gets the value type AppKit documents for it
    // (NSFont, NSColor, NSParagraphStyle, NSURL); the link range is the site
    // at the very end, counted in UTF-16 units as NSString counts.
    unsafe {
        let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
            &[
                NSFontAttributeName,
                NSForegroundColorAttributeName,
                NSParagraphStyleAttributeName,
            ],
            &[font.as_ref(), color.as_ref(), style.as_ref()],
        );
        let credits = NSMutableAttributedString::initWithString_attributes(
            NSMutableAttributedString::alloc(),
            &NSString::from_str(&text),
            Some(&attributes),
        );
        let length = SHOWN.encode_utf16().count();
        let start = text.encode_utf16().count() - length;
        if let Some(url) = NSURL::URLWithString(&NSString::from_str(SITE)) {
            credits.addAttribute_value_range(
                NSLinkAttributeName,
                url.as_ref(),
                NSRange::new(start, length),
            );
        }
        credits
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstallChoice {
    Trash,
    Keep,
}

/// Asks before uninstalling; `None` = cancelled. Holds no state while the
/// alert is up: keys keep flowing through the tap meanwhile.
pub fn confirm_uninstall(rules_dir: &Path, has_bundle: bool) -> Option<UninstallChoice> {
    let mtm = UI.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|ui| ui.as_ref().map(|ui| ui.mtm))
    })?;
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(i18n::tr("Uninstall PuLinTo?")));
    alert.setInformativeText(&NSString::from_str(
        &i18n::tr("Start at login is turned off and PuLinTo quits. Your rules stay in {dir}.")
            .replace("{dir}", &rules_dir.display().to_string()),
    ));
    if has_bundle {
        alert.addButtonWithTitle(&NSString::from_str(i18n::tr("Move the app to the Trash")));
    }
    alert.addButtonWithTitle(&NSString::from_str(i18n::tr("Keep the app")));
    alert.addButtonWithTitle(&NSString::from_str(i18n::tr("Cancel")));
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    let answer = alert.runModal();
    match (has_bundle, answer) {
        (true, a) if a == NSAlertFirstButtonReturn => Some(UninstallChoice::Trash),
        (true, a) if a == NSAlertSecondButtonReturn => Some(UninstallChoice::Keep),
        (false, a) if a == NSAlertFirstButtonReturn => Some(UninstallChoice::Keep),
        _ => None,
    }
}

pub fn move_to_trash(bundle: &Path) -> Result<(), String> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&bundle.to_string_lossy()));
    objc2_foundation::NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|error| error.localizedDescription().to_string())
}
