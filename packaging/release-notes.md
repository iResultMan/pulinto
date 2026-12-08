PuLinTo 1.0.3: два важных исправления для Linux Mint.

- Linux Mint: после выхода из системы или перезагрузки программа не запускалась сама. Так было во всех прежних версиях. Исправлено.
- Linux Mint 22.3 (Cinnamon): во время замены слова рабочий стол мог замереть, а буквы пропасть. Исправлено. Если у вас Mint, обновитесь. Mint 22.2 и старше это исправление не охватывает, на них программа не проверялась.
- Русские слова после английских снова исправляются: `tot` → `еще`, `dct` → `всех`.
- Короткое слово перед исправленным переходит вместе с ним: `lf ns ghfd` → `да ты прав`.
- Исправлены `GPT-4`, `Edit2:` и кавычка перед словом, набранные не в той раскладке.

Чтобы обновиться, повторите установку одним из способов ниже: правила и настройки сохранятся.

PuLinTo 1.0.3. Один из трёх способов установки (подробно: https://github.com/iResultMan/pulinto#установка-одной-командой).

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

PuLinTo 1.0.3: two important fixes for Linux Mint.

- Linux Mint: after logging out or rebooting the program did not start by itself. All earlier versions had this. Fixed.
- Linux Mint 22.3 (Cinnamon): replacing a word could freeze the desktop and lose letters. Fixed. If you use Mint, please update. Mint 22.2 and older are not covered by this fix and have not been tested.
- Russian words typed after English ones are corrected again: `tot` → `еще`, `dct` → `всех`.
- A short word before a corrected one moves with it: `lf ns ghfd` → `да ты прав`.
- `GPT-4`, `Edit2:` and an opening quote typed on the wrong layout are handled.

To update, install again in any of the ways below: your rules and settings are kept.

PuLinTo 1.0.3. One of three ways to install (details: https://github.com/iResultMan/pulinto/blob/main/README_EN.md#install-with-one-command).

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
