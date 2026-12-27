# WindowsStartMeasurer

Программа для разбора долгого входа в Windows. При входе пишет лог: загрузка системы, экран входа, начало входа, последний ввод, старт сессии, появление Проводника, WinRust и рабочего стола, процессы 360. Отдельно сохраняет события журналов Windows за эту загрузку.

Логи:

- `%LOCALAPPDATA%\WindowsStartMeasurer\log.txt` — все запуски подряд
- `%LOCALAPPDATA%\WindowsStartMeasurer\last.txt` — последний отчёт
- `%LOCALAPPDATA%\WindowsStartMeasurer\boot-events.txt` — события Winlogon, профиля, политик, производительности загрузки, оболочки и системного журнала с момента старта Windows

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

Старые команды тоже работают:

```powershell
.\target\release\windows-start-measurer.exe --install
.\target\release\windows-start-measurer.exe --uninstall
.\target\release\windows-start-measurer.exe --measure
```

`--measure` только измеряет текущую сессию и ничего в автозагрузку не пишет.
