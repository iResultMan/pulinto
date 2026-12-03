// PuLinTo focus: which application has the keyboard, for the PuLinTo daemon.
//
// Under Wayland the daemon cannot ask for it: the X server is Xwayland and
// knows only X windows, and GNOME Shell's own introspection is closed to
// ordinary clients. Per-application rules — off in password managers, Alt-only
// in terminals — would silently stop applying to every Wayland window. This
// publishes the focused window's class (the app id for Wayland clients,
// WM_CLASS for X11 ones) on the session bus and announces every change.
// Nothing about the text typed is visible here or sent anywhere.
//
// It also forwards the keyboard layout group as mutter switches it
// (`keymap-layout-group-changed`). The daemon otherwise learns of a switch
// from `mru-sources`, which the Shell writes through dconf — milliseconds on
// an idle machine, seconds when the disk is busy. The bus signal is not
// slowed by the disk.
//
// While the Shell itself takes the keyboard — the lock screen, a password
// prompt (polkit, keyring), the overview search — the window underneath still
// counts as focused, yet the keys go to the Shell. Those moments are reported
// as `gnome-shell`, which the daemon leaves alone: a password typed to unlock
// the screen must never be "corrected". That is also why the extension stays
// enabled on the lock screen (`session-modes` in metadata.json).
//
// Only the lock screen, the overview and a Shell text entry count: any other modal grab (an
// open menu, a switcher popup, or one that leaked and was never released)
// would otherwise switch the daemon off for every window, for minutes or
// hours. Each change of the answer and of its reason goes to the journal
// (`journalctl --user -t gnome-shell | grep 'PuLinTo focus'`).

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Keyboard from 'resource:///org/gnome/shell/ui/status/keyboard.js';

const BUS_NAME = 'ru.pulinto.Shell1';
const OBJECT_PATH = '/ru/pulinto/Shell1';
const INTERFACE = `
<node>
  <interface name="ru.pulinto.Shell1">
    <method name="FocusedApp">
      <arg type="s" direction="out" name="app"/>
    </method>
    <signal name="FocusChanged">
      <arg type="s" name="app"/>
    </signal>
    <method name="CurrentGroup">
      <arg type="u" direction="out" name="group"/>
    </method>
    <signal name="LayoutGroupChanged">
      <arg type="u" name="group"/>
    </signal>
  </interface>
</node>`;

export default class PulintoFocusExtension extends Extension {
    enable() {
        this._object = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._object.export(Gio.DBus.session, OBJECT_PATH);
        this._owner = Gio.bus_own_name(Gio.BusType.SESSION, BUS_NAME,
            Gio.BusNameOwnerFlags.NONE, null, null, null);
        this._focusId = global.display.connect('notify::focus-window',
            () => this._announce());
        // A modal dialog or the lock screen takes the stage's key focus.
        this._stageId = global.stage.connect('notify::key-focus',
            () => this._announce());
        this._modeId = Main.sessionMode.connect('updated', () => this._announce());
        // The overview counts as the Shell's own input from the moment it is
        // shown, which is not the moment the key focus moves.
        this._overviewIds = ['showing', 'shown', 'hiding', 'hidden']
            .map(name => Main.overview.connect(name, () => this._announce()));
        this._last = null;
        this._lastWindow = null;
        this._why = null;
        this._announce();
        this._group = this._currentSourceIndex();
        this._groupId = global.backend.connect('keymap-layout-group-changed',
            (_backend, group) => {
                this._group = group;
                this._object?.emit_signal('LayoutGroupChanged', new GLib.Variant('(u)', [group]));
            });
    }

    disable() {
        global.display.disconnect(this._focusId);
        global.stage.disconnect(this._stageId);
        Main.sessionMode.disconnect(this._modeId);
        this._overviewIds.forEach(id => Main.overview.disconnect(id));
        this._overviewIds = [];
        global.backend.disconnect(this._groupId);
        this._groupId = 0;
        this._focusId = this._stageId = this._modeId = 0;
        Gio.bus_unown_name(this._owner);
        this._object.unexport();
        this._object = null;
    }

    FocusedApp() {
        return this._state().app;
    }

    // Index of the active layout among GNOME's input sources: the group the
    // daemon numbers them by. Updated by mutter from then on.
    CurrentGroup() {
        return this._group;
    }

    _currentSourceIndex() {
        try {
            return Keyboard.getInputSourceManager().currentSource?.index ?? 0;
        } catch {
            return 0;
        }
    }

    // The answer and the reason for it, for the journal.
    _state() {
        const window = global.display.focus_window;
        const app = window ? (window.get_wm_class() ?? '') : '';
        if (Main.sessionMode.isLocked)
            return {app: 'gnome-shell', why: 'session locked'};
        // Typing in the overview searches; the entry only takes the focus
        // with the first key, so the overview itself counts.
        if (Main.overview.visible)
            return {app: 'gnome-shell', why: 'overview'};
        if (Main.modalCount === 0)
            return {app, why: ''};
        const focus = global.stage.key_focus;
        const chain = [];
        let inEntry = false;
        for (let actor = focus, i = 0; actor && i < 8; actor = actor.get_parent(), i++) {
            chain.push(actor.constructor.name);
            inEntry ||= actor instanceof St.Entry;
        }
        const detail = `modalCount ${Main.modalCount}, key focus ${chain.join(' < ') || 'none'}`;
        return inEntry
            ? {app: 'gnome-shell', why: `Shell text entry: ${detail}`}
            : {app, why: `modal without a text entry, left to the window: ${detail}`};
    }

    _announce() {
        const {app, why} = this._state();
        const window = global.display.focus_window;
        if (why !== this._why) {
            this._why = why;
            if (why)
                console.log(`PuLinTo focus: reporting '${app}' — ${why}`);
            else
                console.log(`PuLinTo focus: reporting '${app}' — no modal grab`);
        }
        // Key focus moves inside an application all the time; news is a
        // change of the answer — or of the window behind it: the daemon drops
        // the word it is holding when the focus moves to another window, and
        // two windows of one application (two terminals) are two windows.
        if (app === this._last && window === this._lastWindow)
            return;
        this._last = app;
        this._lastWindow = window;
        this._object?.emit_signal('FocusChanged', new GLib.Variant('(s)', [app]));
    }
}
