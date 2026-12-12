<img width="914" height="630" alt="Screenshot_1" src="https://github.com/user-attachments/assets/a5dddc8d-b9f0-4a94-bead-6a8435d440bb" />
<img width="915" height="628" alt="Screenshot_2" src="https://github.com/user-attachments/assets/6df1478b-f0a6-4734-84ff-2513304b75eb" />
<img width="915" height="629" alt="Screenshot_3" src="https://github.com/user-attachments/assets/5609b78c-8897-49e0-a6f0-630c23ef58eb" />

# Zapret 2 GUI для Windows

Нативный графический клиент на **Rust + Dioxus Desktop** для управления **Zapret 2** (`winws2.exe`) и пресетами **Flowseal 2.0.0** на Windows. Приложение работает поверх оригинального дистрибутива Flowseal: использует его `bin/`, `lists/`, `lua/`, `utils/` и файлы стратегий `general*.bat`, но избавляет от необходимости вручную запускать `.bat`-скрипты и редактировать служебные файлы.

## Возможности

**Совместимость с `service.bat`** — GUI понимает те же placeholder-ы (`%BIN%`, `%LISTS%`, `%LUA%`, `%GameFilter%`, `%YoutubeWSOptions%` и т. д.) и синхронизирует флаги `utils/game_filter.enabled` и `utils/youtube_ws.enabled`. Оригинальные скрипты и пользовательские списки остаются рабочими.
- **Управление службой `zapret`** — установка, переустановка с другой стратегией, удаление и контроль состояния службы Windows. Переустановка автоматически применяет выбранную стратегию, настройки Game Filter, портов и YouTube WS.
- **Game Filter** — режимы `Выключен`, `TCP + UDP`, `TCP`, `UDP` с редактируемыми диапазонами портов (по умолчанию `1024-65535`).
- **YouTube WS** — профили `disabled`, `ws-fake`, `ws-disorder`, `ws-disorder2`; параметры формируются так же, как в `service.bat`.
- **IPSet** — режимы `Загруженный список` (`lists/ipset-all.txt`), `Выключен` и `Все адреса`.
- **Активные фейки** — замена `bin/ACTIVE_DISCORD_UDP.bin` и `bin/ACTIVE_GAME_UDP.bin` файлами из папки `bin/` прямо из интерфейса.
- **Сворачивание в трей** — окно можно закрывать в системный трей; меню иконки позволяет открыть окно, запустить/остановить службу или выйти.
- **Тесты и диагностика** — автоматический перебор стратегий по `utils/targets.txt`, DPI-тест, проверка BFE, TCP timestamps, системного прокси и конфликтующих служб, обновление списков и файла hosts, очистка кэша Discord.

## Установка

### Требования

- Windows 10/11 x64.
- Установленный дистрибутив **Flowseal 2.0.0** (папки `bin`, `lists`, `lua`, `utils`, файлы `general*.bat` и `service.bat`).
- Компонент **Microsoft Edge WebView2 Runtime** — на актуальных сборках Windows 10/11 он уже установлен.
- Прав администратора для установки и запуска службы.

### Порядок действий

1. Скачайте `zapret2-gui.zip` из раздела **Releases** этого репозитория.
2. Распакуйте архив с дистрибутивом Flowseal 2.0.0, если он ещё не распакован.
3. Скопируйте `zapret2-gui.exe` и `WebView2Loader.dll` в папку дистрибутива Flowseal — туда, где находятся `bin/`, `lists/`, `lua/`, `utils/` и `general*.bat`. Можно просто распаковать `zapret2-gui.zip` в эту папку.
4. Запустите `zapret2-gui.exe`

> **Важно:** `zapret2-gui.exe` и `WebView2Loader.dll` должны лежать рядом друг с другом. DLL необходима GNU-сборке для запуска WebView2.

Если Windows SmartScreen покажет предупреждение, нажмите «Подробнее» → «Выполнить в любом случае». WinDivert, который использует Zapret, некоторые антивирусы могут помечать как рискованный инструмент — это особенность самого WinDivert, а не GUI.

## Сборка из исходников

### Что понадобится

- [Rust](https://rustup.rs/) 1.83 или новее.
- GNU-тулчейн для Windows и линкер MinGW-w64:

  ```powershell
  rustup toolchain install stable-x86_64-pc-windows-gnu
  ```

  Если при сборке не находится линкер, установите MinGW-w64 (например, через MSYS2) и добавьте его `bin` в `PATH`.

- Исходники Flowseal 2.0.0 рядом с проектом не обязательны для компиляции, но нужны для запуска и тестов GUI.

### Сборка

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release
```

Готовые файлы появятся здесь:

```text
target/release/zapret2-gui.exe
target/release/WebView2Loader.dll
```

`build.rs` сам копирует `WebView2Loader.dll` рядом с исполняемым файлом для GNU-сборки и встраивает иконку в `.exe`. Для запуска скопируйте оба файла в папку дистрибутива Flowseal.

Запуск в режиме разработки:

```powershell
cargo +stable-x86_64-pc-windows-gnu run --release
```

Для проверки интерфейса без повышения прав можно задать переменную окружения `ZAPRET2_NO_ELEVATE=1`, но установка службы и изменение сетевых настроек в этом режиме работать не будут.

## Совместимость с `service.bat`

GUI не заменяет и не изменяет оригинальные `.bat`-файлы:

- стратегии читаются из `general*.bat` в корне дистрибутива или из необязательной папки `strategies/`;
- параметры Game Filter, YouTube WS и IPSet передаются в `winws2.exe` через те же placeholder-ы, что использует `service.bat`;
- выбранные режимы сохраняются в `gui_data/settings.json` и дублируются в `utils/game_filter.enabled` / `utils/youtube_ws.enabled`;
- служба устанавливается под именем `zapret`; оставшаяся от старых версий служба `zapret2` при переустановке удаляется автоматически;
- пользовательские файлы `*-user.txt` и остальные списки не перезаписываются без необходимости.

Не запускайте GUI и `service.bat` одновременно для одной и той же службы — используйте что-то одно.

## Структура проекта

```text
src/
  core/          работа со службой, стратегиями, настройками, списками и тестами
  ui/            интерфейс Dioxus, стили и интеграция с системным треем
  main.rs        точка входа
build.rs         встраивание иконки и копирование WebView2Loader.dll
Cargo.toml       зависимости и профиль release-сборки
```

## Примечания

- Настройки и результаты тестов хранятся в `gui_data/` и не попадают в git.
- Для работы нужны права администратора: без них доступен только ограниченный режим просмотра.
- Если стратегия не работает, попробуйте другую из списка: работоспособность зависит от провайдера и региона. Оригинальные инструкции Flowseal по диагностике и добавлению доменов/IP остаются актуальными.
- Перед публикацией релиза проверяйте, что в `zapret2-gui.zip` попали только `zapret2-gui.exe` и `WebView2Loader.dll`.

## Лицензия

Проект распространяется под лицензией [MIT](./LICENSE.txt). Zapret 2 и дистрибутив Flowseal имеют собственных авторов и собственную документацию:

- [bol-van/zapret2](https://github.com/bol-van/zapret2)
- [Flowseal/zapret-discord-youtube](https://github.com/Flowseal/zapret-discord-youtube)
