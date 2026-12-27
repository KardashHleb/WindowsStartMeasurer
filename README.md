# WindowsStartMeasurer

Программа для разбора долгого входа в Windows. На любой обычной системе пишет лог: загрузка, экран входа, начало входа, последний ввод, старт сессии, Проводник, рабочий стол и панель задач. Если находятся WinRust или 360, добавляет и их метки. Свои программы можно перечислить в `watch.txt`. Отдельно сохраняет события журналов Windows за эту загрузку.

Логи:

- `%LOCALAPPDATA%\WindowsStartMeasurer\log.txt` — все запуски подряд
- `%LOCALAPPDATA%\WindowsStartMeasurer\last.txt` — последний отчёт
- `%LOCALAPPDATA%\WindowsStartMeasurer\boot-events.txt` — события Winlogon, профиля, политик, производительности загрузки, оболочки и системного журнала с момента старта Windows
- `%LOCALAPPDATA%\WindowsStartMeasurer\watch.txt` — дополнительные exe для слежения, по одному имени в строке

## Сборка

```powershell
cargo build --release
```

Готовый файл: `target\release\windows-start-measurer.exe`

## Как пользоваться

Откройте `windows-start-measurer.exe`. В окне можно:

- включить автозапуск при входе в Windows
- выключить автозапуск
- открыть последний отчёт, полный лог, события загрузки или папку логов

Для обычных меток времени права администратора не нужны. Часть журналов Windows без администратора может не открыться: тогда в `boot-events.txt` будет строка «нет доступа». После включения перезагрузитесь и войдите как обычно.

На обычной Windows программа ждёт появления рабочего стола и панели задач. WinRust она узнаёт сама, если его процессы запустились. Чтобы следить за Discord, Steam или любой другой программой, допишите exe в `watch.txt`.

Старые команды тоже работают:

```powershell
.\target\release\windows-start-measurer.exe --install
.\target\release\windows-start-measurer.exe --uninstall
.\target\release\windows-start-measurer.exe --measure
```

`--measure` только измеряет текущую сессию и ничего в автозагрузку не пишет.
