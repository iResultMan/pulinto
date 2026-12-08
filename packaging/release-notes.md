PuLinTo 1.1.0: теперь и для Mac.

- Новое: версия для macOS 10.15 и новее, `pulinto-macos.dmg`. Программа живёт в строке меню и исправляет слова так же, как на Linux; одиночный Option исправляет слово, откатывает замену или переводит выделенное.
- Сборка для Mac подписана своей подписью и не нотаризована Apple, поэтому при первом запуске нужно разрешить её открытие: [пошаговая инструкция](https://github.com/iResultMan/pulinto#установка-на-mac).
- Проверена на macOS 10.15 и 13.7 на процессоре Intel. Код для Apple Silicon в сборке есть, но на живой машине не запускался.
- Linux: работает так же, как 1.0.3. Обновляться с 1.0.3 не обязательно.

## Mac

Скачайте `pulinto-macos.dmg`, перетащите PuLinTo в «Программы», откройте по инструкции выше и включите разрешение «Универсальный доступ».

## Linux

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

Linux-версия проверена на Ubuntu: XFCE (X11) и GNOME 50 (Wayland); в виртуальных машинах также на Linux Mint 22.3, AlmaLinux 10.3 и Fedora 45. На самом Red Hat и на настоящих компьютерах с этими системами не проверялось: нужны тестировщики ([как помочь](https://github.com/iResultMan/pulinto/blob/main/docs/TESTING.md)).

---

PuLinTo 1.1.0: now for the Mac too.

- New: a version for macOS 10.15 and later, `pulinto-macos.dmg`. It lives in the menu bar and fixes words the same way as on Linux; a single Option tap fixes a word, undoes a replacement or converts the selection.
- The Mac build is self-signed and not notarised by Apple, so the first launch has to be allowed by hand: [step by step](https://github.com/iResultMan/pulinto/blob/main/README_EN.md#install-on-a-mac).
- Tested on macOS 10.15 and 13.7 on Intel. The build contains Apple Silicon code, but it has never been run on such a machine.
- Linux: behaves like 1.0.3. There is no need to update from 1.0.3.

## Mac

Download `pulinto-macos.dmg`, drag PuLinTo to Applications, open it as described above and turn on the Accessibility permission.

## Linux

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

The Linux version is tested on Ubuntu: XFCE (X11) and GNOME 50 (Wayland); in virtual machines also on Linux Mint 22.3, AlmaLinux 10.3 and Fedora 45. Not tried on Red Hat itself or on real computers with these systems: testers are needed ([how to help](https://github.com/iResultMan/pulinto/blob/main/docs/TESTING.md)).
