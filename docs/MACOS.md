# PuLinTo для macOS

Версия для Mac: программа в строке меню, те же решения о слове, что в версии для Linux. Этот файл описывает, что она делает, где хранит файлы, чего не умеет и как собрать установочный файл. English: the instruction in the section "How to open PuLinTo (English)" below; the rest of this page is in Russian.

## Требования

- macOS 10.15 Catalina или новее; на Apple Silicon — macOS 11 Big Sur или новее (эти Mac вышли сразу с 11).
- Intel или Apple Silicon: в сборке один универсальный файл с обеими архитектурами. Проверена пока только на Mac с процессором Intel; на Apple Silicon сборка есть, но живой проверки на ней не было.
- В «Системных настройках» включены русская («Русская» или «Русская — ПК») и английская («ABC» или «U.S.») раскладки. Если какой-то из пар нет, исправления выключены, а в меню об этом сказано.

## Как открыть PuLinTo

PuLinTo для Mac подписана своей (ad-hoc) подписью и не проходила нотаризацию Apple: у автора нет членства в Apple Developer Program. Поэтому при первом запуске macOS скажет, что не может проверить программу. Это ожидаемо, и из этого окна выход есть.

1. Перетащите PuLinTo в папку «Программы» и извлеките диск PuLinTo (кнопка ⏏ в боковой панели Finder): иначе при выдаче разрешения легко выбрать копию на диске вместо программы из «Программ», и разрешение не подействует.
2. macOS 10.15–14: откройте «Программы», щёлкните PuLinTo правой кнопкой мыши (или с нажатым Control) и выберите «Открыть». Первый раз macOS может показать окно, что не может проверить программу на вредоносное ПО (по-английски: "PuLinTo" can't be opened because Apple cannot check it for malicious software), и в нём не будет кнопки «Открыть», только «Показать в Finder» и «OK». Это не поломка: нажмите «OK» и ещё раз щёлкните правой кнопкой → «Открыть». Теперь в окне появится кнопка «Открыть», нажмите её.
3. macOS 15 и новее: один раз попробуйте открыть PuLinTo и закройте предупреждение. Затем откройте «Системные настройки» → «Конфиденциальность и безопасность», прокрутите вниз до сообщения о PuLinTo, нажмите «Всё равно открыть» и подтвердите паролем или Touch ID.
4. То же самое одной командой в Терминале (вместо шагов 2 и 3): `xattr -dr com.apple.quarantine /Applications/PuLinTo.app`
5. PuLinTo попросит разрешение «Универсальный доступ» и сама добавит себя в этот список в «Системных настройках» → «Конфиденциальность и безопасность» (в macOS 12 и старше — «Системные настройки» → «Защита и безопасность»): включите ползунок PuLinTo. Без этого программа не видит клавиши и не может печатать. «Мониторинг ввода» обычно не нужен: включите PuLinTo и там, только если окно программы об этом попросит.
6. После каждого обновления включите разрешение заново: сборка не подписана сертификатом Apple Developer ID, и macOS считает обновлённую программу новой. PuLinTo сама удаляет свою старую запись и добавляет себя в список заново, остаётся включить ползунок. Если значок всё равно с «!», а PuLinTo в списке «Универсального доступа» включена, выделите её, нажмите «−», затем «+», выберите PuLinTo в «Программах» и включите.
7. PuLinTo живёт в строке меню (значок клавиатуры справа вверху), окна и значка в Dock у неё нет. Пауза, правила, автозапуск и выход — в меню значка.
8. Удаление: пункт «Удалить PuLinTo…» в меню значка. Вручную: выберите «Выйти» в меню значка, перетащите PuLinTo из «Программ» в Корзину и удалите файл ~/Library/LaunchAgents/ru.pulinto.agent.plist. Ваши правила в `~/Library/Application Support/PuLinTo` остаются.

В сборку включён код и для Apple Silicon (M1 и новее), и для Intel, но проверена она пока только на Mac с процессором Intel.

## How to open PuLinTo (English)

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

## Что переносится из Linux

| Linux | macOS |
|---|---|
| Исправление на пробеле или знаке до того, как они дойдут до окна | то же |
| Осторожность: пароли, адреса, команды, код не трогаются | то же решение ядра; при включённом защищённом вводе (поля паролей, `sudo` в Терминале) программа ничего не видит и не печатает |
| Одна клавиша: слово, откат, выделение; повтор даёт следующее прочтение | одиночный Option |
| Shift+Pause/Break, Ctrl+Alt+P, Ctrl+Alt+\ | Shift+Option, Ctrl+Option+P, Ctrl+Option+\ |
| Раскладка Apple ru(mac) | родная «Русская» на Mac и есть ru(mac); отдельного переключателя нет |
| Журнала набора нет, отчёт только по нажатию | то же |
| Автозамены, «не менять», «всегда менять», режим по программам, импорт и экспорт | тот же формат файлов; окна настроек нет, файлы открываются из меню («Правила…») |
| Значок в трее: состояние, пауза, режим, настройки, перезапуск, выход | значок в строке меню: состояние, пауза, режим для активной программы, правила, отчёт, автозапуск, язык, «О программе», «Удалить PuLinTo…», «Выйти» |
| Установка одной командой, deb, rpm | установочный файл DMG |
| Аварийное Backspace+Esc+Enter | то же; перехват снимается, вернуть его можно перезапуском из меню |
| Интерфейс на русском и английском по языку системы | то же, язык переключается в меню |
| Удаление скриптом, правила остаются | пункт меню «Удалить PuLinTo…», правила остаются |

Режим по программам на Mac определяет программу по идентификатору пакета (bundle id), например `com.apple.TextEdit`; в файлах он пишется строчными буквами.

## Горячие клавиши

На Mac всегда действует набор Apple.

| Что сделать | Сочетание |
|---|---|
| Исправить слово: слово в наборе, затем последняя замена, затем выделение; повтор даёт следующее прочтение | одиночное нажатие Option |
| Перевести только выделенный текст | Shift+Option |
| Режим для активной программы по кругу: автоматически, только по клавише, выключено | Ctrl+Option+P |
| Записать отчёт об ошибке (только по вашему нажатию) | Ctrl+Option+\ |
| Снять перехват клавиатуры (аварийно) | Backspace+Esc+Enter |

## Разрешения

PuLinTo нужно разрешение в «Системных настройках» → «Конфиденциальность и безопасность»:

- **Универсальный доступ** (Accessibility): чтобы видеть нажатия клавиш, печатать исправленное слово и читать выделенный текст;
- **Мониторинг ввода** (Input Monitoring): обычно не нужен, программа просит его, только если одного «Универсального доступа» не хватило.

Нужен только «Универсальный доступ»: активный перехват клавиш работает с ним одним (проверено на 10.15.7 и 13.7). При первом запуске без него PuLinTo сама добавляет себя в этот список, macOS показывает свой запрос, открывается окно с кнопкой в «Системные настройки»; значок в строке меню серый. Как только ползунок включён, программа начинает работать сама, без перезапуска. «Мониторинг ввода» PuLinTo просит, только если «Универсальный доступ» включён, а клавиши всё равно не видны. После каждого обновления разрешение включается заново: PuLinTo при запуске удаляет свою запись там, где доступа нет (запись от прежней копии стоит с галочкой, но не действует), командой `tccutil reset <служба> ru.pulinto.app`, и добавляет себя заново, остаётся включить ползунок (см. шаг 6 выше). Чужие записи и действующие разрешения не трогаются; проверено на 10.15.7 и 13.7.

## Где что лежит

| Что | Где |
|---|---|
| Программа | `/Applications/PuLinTo.app` (языки и словари: `Contents/Resources`) |
| Настройки и правила: `config.conf`, `replacements.tsv`, `never.txt`, `always.txt`, списки режимов по программам, `reports.jsonl` | `~/Library/Application Support/PuLinTo/` |
| Журнал программы (без набранного текста) | `~/Library/Logs/PuLinTo/pulintod.log` |
| Автозапуск при входе | `~/Library/LaunchAgents/ru.pulinto.agent.plist` |

Правила перечитываются сами, когда вы сохраняете файл. Строка с ошибкой пропускается, об этом сказано в журнале и в меню. Формат файлов описан в [руководстве](MANUAL.md).

## Ограничения

- Сборка подписана ad-hoc подписью, без Apple Developer ID и без нотаризации. Из-за этого нужен обход Gatekeeper (см. выше), а разрешение выдаётся заново после каждого обновления.
- Apple Silicon: код в сборке есть, живой проверки не было.
- Окна настроек нет: правила редактируются файлами через пункт «Правила…» в меню.
- Нет автообновления.
- Раскладка «Русская — Транслитерация» (фонетическая) не поддерживается.
- Итальянский пакет в сборку не входит.

## Как собрать установочный файл

Нужен Mac с Xcode Command Line Tools (`xcode-select --install`) и rustup. Из корня репозитория:

```sh
rustup target add x86_64-apple-darwin aarch64-apple-darwin
packaging/macos/make-dmg.sh
```

Скрипт собирает `pulintod` под обе архитектуры, склеивает их `lipo`, собирает `PuLinTo.app` (русский и английский языковые пакеты в `Contents/Resources`), подписывает ad-hoc и кладёт в `target/macos-dist/PuLinTo-<версия>.dmg` вместе со ссылкой на «Программы» и файлом «Как открыть PuLinTo.txt». Если чего-то не хватает, он говорит чего, и ничего не собирает. Проверка результата: `lipo -info` показывает `x86_64 arm64`, `codesign -dv` показывает `Signature=adhoc`. Версия берётся из `Cargo.toml`. Текст инструкции лежит в `packaging/macos/how-to-open.txt`; тест `python3 -I -m unittest discover -s packaging/macos` следит, чтобы он совпадал с README, README_EN и этим файлом.
