<div align="center">

# PuLinTo

### Typed in the wrong layout? The word fixes itself.

`ghbdtn` → **привет** &nbsp;·&nbsp; `руддщ` → **hello** &nbsp;·&nbsp; `ghbdtn vbh` → **привет мир**

The cursor stays where it is, the layout is already the right one, and you keep typing.

[Install](#install-with-one-command) · [Mac](#install-on-a-mac) · [Hotkeys](#hotkeys) · [Tell the author](#feedback-and-wishes) · [Website](https://iresultman.github.io/pulinto/) · **English** · [Русский](README.md)

</div>

---

## It feels like magic, and you get used to it in a day

For the first half hour you notice how it works. By the evening you have forgotten that the layout ever needed switching. Then you sit down at someone else's computer, type `ghbdtn`, and it stays `ghbdtn`. That is when you see how much it was doing.

- **You stop thinking about the layout.** Type the way you type. Forgot to switch? The word is fixed.
- **Fixed before Enter.** The word is corrected at the space or punctuation mark, before it reaches the window. A chat message goes out already correct: during a live test the author typed `ujnjdj` into a chat field and what was sent was "готово".
- **More careful than you are.** Passwords, addresses, commands, code and mixed-alphabet words are left alone. When it is not sure it keeps the word as it is: a missed word is one key press away from fixed, a ruined message cannot be taken back.
- **Missed a word? One key.** (`Alt` on an Apple keyboard, `Pause/Break` on others.) It fixes the word, undoes the last replacement or converts the selected text; pressing it again gives the next reading.
- **It does not spy.** There is no typing log and nothing you type is stored. Only your own rules go to disk; a bug report is written only when you press the key for it.
- **It adapts to you.** Your own autocorrections (`ещ\` → `ещё`), words it must never touch, a mode for each application.
- **An Apple keyboard that feels like a Mac.** When an Apple keyboard is connected, PuLinTo offers the layout you are used to: comma and full stop on Shift+6 and Shift+7, the letter ё on the `\` key. It is one switch on the "Apple keyboard" page.

On 21,300 words (20,000 words of real news text and 1,300 traps: URLs, identifiers, version strings) PuLinTo reaches **99.38% accuracy with 0.06% of words ruined**. [How this was measured and what it does not prove.](docs/MEASUREMENTS.md)

Works on **Linux** (X11 and GNOME with Wayland) and on the **Mac** ([macOS 10.15 and later](#install-on-a-mac)). Typing languages: Russian and English. The interface (settings window, tray menu) speaks Russian and English and follows your system language by default; you can switch it at any time from the tray icon menu or the settings window.

## Install with one command

```sh
curl -fsSL https://iresultman.github.io/pulinto/install.sh | bash
```

If there is no `curl` (a fresh Ubuntu has none), the same with `wget`:

```sh
wget -qO- https://iresultman.github.io/pulinto/install.sh | bash
```

The command downloads a ready build, verifies its checksum and installs it for your user. It asks for the administrator password once: that installs the rule that lets the program read the keyboard. You can read the script at the same link before running it.

**Or with an installer file:** download it and open it with a double click.

| System | File | From a terminal |
|---|---|---|
| Ubuntu, Debian, Mint | [pulinto-x86_64.deb](https://github.com/iResultMan/pulinto/releases/latest/download/pulinto-x86_64.deb) | `sudo apt install ./pulinto-x86_64.deb` |
| Fedora, RHEL, AlmaLinux, Rocky | [pulinto-x86_64.rpm](https://github.com/iResultMan/pulinto/releases/latest/download/pulinto-x86_64.rpm) | `sudo dnf install ./pulinto-x86_64.rpm` |
| Any Linux | [pulinto-x86_64.tar.gz](https://github.com/iResultMan/pulinto/releases/latest/download/pulinto-x86_64.tar.gz) | unpack and run `./install.sh` |

**After installing** there is nothing to do: corrections work right away. GNOME must have a layout-switching shortcut enabled, for example Alt+Shift: that is what the program uses to switch the layout. A "PuLinTo" launcher (the settings) appears in the application menu and an icon in the tray: an orange space bar means working, grey means off. The icon menu lets you pause the corrections, restart the helper or quit it.

**Uninstall:** `./uninstall.sh` from the archive, `sudo apt remove pulinto` or `sudo dnf remove pulinto`. Your rules stay.

**If the keyboard stops responding:** press `Backspace`, `Esc` and `Enter` together. The grab is released.

## Install on a Mac

**macOS 10.15 Catalina or later (11 Big Sur or later on Apple Silicon), Intel and Apple Silicon.** PuLinTo lives in the menu bar and fixes words the same way the Linux version does: on a space or a punctuation mark, before they reach the window, and it switches to the right layout at once (Russian, Russian - PC, ABC or U.S.). One key, a single Option tap, fixes the word, undoes the last replacement or translates the selected text. The rules (autocorrections, "never change", "always change", per-app mode) are kept in the same files as on Linux; there is no settings window on the Mac yet.

Download [pulinto-macos.dmg](https://github.com/iResultMan/pulinto/releases/latest/download/pulinto-macos.dmg), open it and follow these steps:

### How to open PuLinTo

PuLinTo for Mac is signed with its own (ad-hoc) signature and has not been notarised by Apple: the author has no Apple Developer Program membership. So on the first launch macOS says it cannot verify the app. That is expected, and there is a way past that window.

1. Drag PuLinTo to the Applications folder and eject the PuLinTo disk (the ⏏ button in the Finder sidebar): otherwise, when granting a permission, it is easy to pick the copy on the disk instead of the app in Applications, and the permission does not take effect.
2. macOS 10.15–14: open Applications, right-click PuLinTo (or Control-click it) and choose Open. The first time, macOS may show a window saying "PuLinTo" can't be opened because Apple cannot check it for malicious software, with no Open button, only Show in Finder and OK. That is not a failure: click OK and right-click PuLinTo → Open once more. This time the window has an Open button; click it.
3. macOS 15 and later: try to open PuLinTo once and close the warning. Then open System Settings → Privacy & Security, scroll down to the message about PuLinTo, click Open Anyway and confirm with your password or Touch ID.
4. The same with one command in Terminal (instead of steps 2 and 3): `xattr -dr com.apple.quarantine /Applications/PuLinTo.app`
5. PuLinTo asks for the Accessibility permission and adds itself to that list in System Settings → Privacy & Security (on macOS 12 and older: System Preferences → Security & Privacy): turn PuLinTo's switch on. Without that the app cannot see the keys or type. Input Monitoring is usually not needed: turn PuLinTo on there only if the app's window asks for it.
6. Turn the permission on again after every update: the build is not signed with an Apple Developer ID certificate, and macOS treats an updated app as a new one. PuLinTo removes its old entry and adds itself to the list again by itself; only the switch is left to turn on. If the icon still shows "!" while PuLinTo is on in the Accessibility list, select it, click "−", then "+", pick PuLinTo in Applications and turn it on.
7. PuLinTo lives in the menu bar (a keyboard icon at the top right); it has no window and no Dock icon. Pause, rules, start at login and quit are in the icon's menu.
8. Uninstall: the "Uninstall PuLinTo…" item in the icon's menu. By hand: choose Quit in the icon's menu, drag PuLinTo from Applications to the Trash and delete the file ~/Library/LaunchAgents/ru.pulinto.agent.plist. Your rules in `~/Library/Application Support/PuLinTo` stay.

The build contains code for both Apple Silicon (M1 and later) and Intel, but so far it has only been tested on an Intel Mac.

More about the Mac version: [docs/MACOS.md](docs/MACOS.md).

## Hotkeys

Each keyboard gets its own set: an Apple keyboard uses the Apple set, any other keyboard uses the PC set. Any shortcut can be reassigned in the settings window, on the "Hotkeys" page.

| What it does | Apple | PC |
|---|---|---|
| **Fix the word.** The word being typed, then the last replacement, then the selection; repeating cycles the readings | a lone `Alt`, `Pause/Break` | `Pause/Break` or a lone right `Ctrl` |
| Convert only the selected text | `Shift+Pause/Break` | `Shift+Pause/Break` |
| Mode for the focused window, in a loop: automatic, hotkey only, off | `Ctrl+Alt+P` | `Ctrl+Alt+P` |
| Write a bug report (only when you press it) | `Ctrl+Alt+\` | `Ctrl+Alt+\` |
| **Turn the Apple layout on or off.** With an Apple and an ordinary keyboard connected the Apple layout applies to both: this key brings back the one you know | `Ctrl+Alt+'` | `Ctrl+Pause/Break` |
| **Release the keyboard** (emergency) | `Backspace+Esc+Enter` together | same |

In the PC set a lone `Alt` is left to applications: it opens the menu in GTK, Qt, LibreOffice and Firefox. You can turn it back on from the Hotkeys page if you want it.

**The tray icon** shows the state and lets you pause the program, choose the mode for the focused window and open the settings. **The settings window** (application menu, "PuLinTo"): autocorrections, "never change", "always change", per-application mode, the Apple layout, hotkeys. Rules can be exported to and imported from a file.

More: [manual](docs/MANUAL.md), [FAQ](docs/FAQ.md).

## Feedback and wishes

I want to hear where the program got it wrong and what you are missing. Any of these works:

- **Telegram support [@pulinto_bot](https://t.me/pulinto_bot):** write what went wrong or what you want. An AI assistant that knows the documentation answers first; if it cannot, or you send `/human`, the author joins. Do not send passwords or private text;
- **Email:** [i.result.man@gmail.com](mailto:i.result.man@gmail.com);
- **GitHub:** [issues](https://github.com/iResultMan/pulinto/issues) for bugs and suggestions.

If a word was fixed wrongly, press `Ctrl+Alt+\` right after the mistake: the program writes the last eight decisions to `~/.local/share/pulinto/reports.jsonl`. The file contains the words you typed, so it appears only on your command and is never sent anywhere by itself. Attach the lines that matter to your message.

Please report security problems by email, not as a public issue: [SECURITY.md](SECURITY.md).

## Help wanted

- **Testers on other systems.** Especially Red Hat Enterprise Linux, Rocky, openSUSE, Arch and other Linux builds, and real computers with Fedora, AlmaLinux and Linux Mint: there the program has only been tested in virtual machines so far. What to check and how to send the result: [docs/TESTING.md](docs/TESTING.md).
- **Mac owners.** Especially Apple Silicon Macs (M1 and later) and macOS 14 and later: the Mac version has not been tried on a real machine there.
- **Hard words and other languages.** Send me a word the program got wrong and I will improve the dictionaries. Need another language? Write which language you would like to see in the program and agree to be a tester: we will build the dictionaries ourselves, and what we need from you is to try the language on a real keyboard and tell us how it works. Can you build dictionaries? Join in, the format is described in [docs/LANGUAGE_PACK.md](docs/LANGUAGE_PACK.md). Details: [docs/LANGUAGES.md](docs/LANGUAGES.md).

## State of the project, honestly

Version 1.1.0. The Mac version is new: tested on macOS 10.15 and 13.7 on Intel Macs; never run on Apple Silicon. The Linux version is tested on Ubuntu: X11 (XFCE) and GNOME 50 on Wayland; in virtual machines also on Linux Mint 22.3 (Cinnamon, X11), AlmaLinux 10.3 and Fedora 45 (GNOME, Wayland). It has not yet run a full working day in grab mode on every setup; so far it has been checked on a test stand and in live tests. The main open debt: short English words typed in the Russian layout. About twenty of them (`on`, `at`, `it`, `to`…) are fixed on their own, but `in`, `by` and `he` look like Russian abbreviations (`шт.` means "pieces") and are settled only by the words around them. KDE, Sway and other Wayland desktops besides GNOME are not supported yet.

## For developers and licences

Sources and building: [CONTRIBUTING.md](CONTRIBUTING.md). How it works: [the user manual](docs/MANUAL.md), [how to add a language](docs/LANGUAGES.md), [measurements](docs/MEASUREMENTS.md).

Author: Yury ResultMan. Code: MIT or Apache-2.0, your choice (`LICENSE-MIT`, `LICENSE-APACHE`; attribution notice: `NOTICE`). Language data in `data/`: CC BY 4.0 (`LICENSE-CC-BY-4.0`); sources and attribution in `data/ATTRIBUTION.md`.

The project is not affiliated with Yandex and is not a product of Punto Switcher. The idea comes from Punto Switcher; the code, the detection algorithm and the dictionaries are written from scratch.
