PuLinTo 1.0.2: окно настроек на Linux Mint.

- Установка одной командой и из архива сама ставит библиотеки окна настроек (GTK 4 и libadwaita), если их нет. Раньше, например на Linux Mint, окно настроек не открывалось.
- В инструкциях появилась команда с `wget` для систем без `curl` (так на свежей Ubuntu).

Сама программа и словари не менялись: если окно настроек у вас открывается, обновляться не обязательно.

Чтобы обновиться, повторите установку одним из способов ниже: правила и настройки сохранятся.

PuLinTo 1.0.2. Один из трёх способов установки (подробно: https://github.com/iResultMan/pulinto#установка-одной-командой).

**Одной командой в терминале:**

```sh
curl -fsSL https://iresultman.github.io/pulinto/install.sh | bash
```

Если в системе нет `curl` (так на свежей Ubuntu), то же самое через `wget`:

```sh
wget -qO- https://iresultman.github.io/pulinto/install.sh | bash
```

**Установочным файлом:**

- Debian, Ubuntu, Mint: `pulinto-x86_64.deb` (двойной щелчок или `sudo apt install ./pulinto-x86_64.deb`);
- Fedora, RHEL, AlmaLinux, Rocky: `pulinto-x86_64.rpm` (`sudo dnf install ./pulinto-x86_64.rpm`);
- любой дистрибутив: `pulinto-x86_64.tar.gz`, внутри `./install.sh`.

Больше ничего делать не нужно. Контрольные суммы: `SHA256SUMS`.

Проверено на Ubuntu: XFCE (X11) и GNOME 50 (Wayland); в виртуальных машинах также на Linux Mint 22.3, AlmaLinux 10.3 и Fedora 45. На самом Red Hat и на настоящих компьютерах с этими системами не проверялось: нужны тестировщики ([как помочь](https://github.com/iResultMan/pulinto/blob/main/docs/TESTING.md)).

---

PuLinTo 1.0.2: the settings window on Linux Mint.

- Installing with one command or from the archive now brings the libraries of the settings window (GTK 4 and libadwaita) when they are missing. Before, for example on Linux Mint, the window did not open.
- The instructions have a `wget` command for systems without `curl` (a fresh Ubuntu has none).

The program itself and the dictionaries have not changed: if the settings window opens for you, there is no need to update.

To update, install again in any of the ways below: your rules and settings are kept.

PuLinTo 1.0.2. One of three ways to install (details: https://github.com/iResultMan/pulinto/blob/main/README_EN.md#install-with-one-command).

**With one command in a terminal:**

```sh
curl -fsSL https://iresultman.github.io/pulinto/install.sh | bash
```

If there is no `curl` (a fresh Ubuntu has none), the same with `wget`:

```sh
wget -qO- https://iresultman.github.io/pulinto/install.sh | bash
```

**With an installer file:**

- Debian, Ubuntu, Mint: `pulinto-x86_64.deb` (double click or `sudo apt install ./pulinto-x86_64.deb`);
- Fedora, RHEL, AlmaLinux, Rocky: `pulinto-x86_64.rpm` (`sudo dnf install ./pulinto-x86_64.rpm`);
- any distribution: `pulinto-x86_64.tar.gz`, with `./install.sh` inside.

There is nothing more to do. Checksums: `SHA256SUMS`.

Tested on Ubuntu: XFCE (X11) and GNOME 50 (Wayland); in virtual machines also on Linux Mint 22.3, AlmaLinux 10.3 and Fedora 45. Not tried on Red Hat itself or on real computers with these systems: testers are needed ([how to help](https://github.com/iResultMan/pulinto/blob/main/docs/TESTING.md)).
