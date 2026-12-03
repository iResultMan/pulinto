PuLinTo 1.0.1: исправления и доработки.

- Окно настроек: в диалогах добавления приложения и слова можно нормально печатать (раньше каждая буква заменяла предыдущую).
- Домены и почтовые адреса, набранные не в той раскладке, переводятся целиком (`нфтвучюкг` → `yandex.ru`).
- Обучение на Alt: учитывается, на чём закончилась серия нажатий, а порог для запоминания слова поднят с трёх до пяти.
- Русский словарь: около тысячи форм глаголов (первое и второе лицо, повелительное наклонение).
- GNOME на Wayland: раскладку сообщает расширение PuLinTo, поэтому под нагрузкой меньше задержек при замене; расширение выключает PuLinTo только на экране блокировки, в обзоре и в полях ввода самой оболочки. Новая версия расширения заработает после выхода из сеанса и нового входа.
- Журнал: если нажатие Alt пропущено, потому что PuLinTo в этом окне выключен, названо окно и причина.

Чтобы обновиться, повторите установку одним из способов ниже: правила и настройки сохранятся.

PuLinTo 1.0.1. Один из трёх способов установки (подробно: https://github.com/iResultMan/pulinto#установка-одной-командой).

**Одной командой в терминале:**

```sh
curl -fsSL https://iresultman.github.io/pulinto/install.sh | bash
```

**Установочным файлом:**

- Debian, Ubuntu, Mint: `pulinto-x86_64.deb` (двойной щелчок или `sudo apt install ./pulinto-x86_64.deb`);
- Fedora, RHEL, AlmaLinux, Rocky: `pulinto-x86_64.rpm` (`sudo dnf install ./pulinto-x86_64.rpm`);
- любой дистрибутив: `pulinto-x86_64.tar.gz`, внутри `./install.sh`.

Больше ничего делать не нужно. Контрольные суммы: `SHA256SUMS`.

Проверено на Ubuntu: XFCE (X11) и GNOME 50 (Wayland). Сборки для Red Hat и родственных систем не проверялись на живых машинах: нужны тестировщики ([как помочь](https://github.com/iResultMan/pulinto/blob/main/docs/TESTING.md)).

---

PuLinTo 1.0.1: fixes and improvements.

- Settings window: typing works in the dialogs that add an application or a word (each letter used to replace the previous one).
- Domains and mail addresses typed in the wrong layout are converted as a whole (`нфтвучюкг` → `yandex.ru`).
- Learning from Alt: what counts is where a series of presses ends, and a word is remembered after five such signals instead of three.
- Russian dictionary: about a thousand verb forms (first and second person, imperative).
- GNOME on Wayland: the PuLinTo extension reports the layout, so replacements stall less under load; the extension switches PuLinTo off only on the lock screen, in the overview and in the Shell's own text entries. The new extension takes effect after logging out and in.
- Log: when an Alt press is passed through because PuLinTo is off in that window, the window and the reason are named.

To update, install again in any of the ways below: your rules and settings are kept.

PuLinTo 1.0.1. One of three ways to install (details: https://github.com/iResultMan/pulinto/blob/main/README_EN.md#install-with-one-command).

**With one command in a terminal:**

```sh
curl -fsSL https://iresultman.github.io/pulinto/install.sh | bash
```

**With an installer file:**

- Debian, Ubuntu, Mint: `pulinto-x86_64.deb` (double click or `sudo apt install ./pulinto-x86_64.deb`);
- Fedora, RHEL, AlmaLinux, Rocky: `pulinto-x86_64.rpm` (`sudo dnf install ./pulinto-x86_64.rpm`);
- any distribution: `pulinto-x86_64.tar.gz`, with `./install.sh` inside.

There is nothing more to do. Checksums: `SHA256SUMS`.

Tested on Ubuntu: XFCE (X11) and GNOME 50 (Wayland). The builds for Red Hat and related systems have not been tried on live machines: testers are needed ([how to help](https://github.com/iResultMan/pulinto/blob/main/docs/TESTING.md)).
