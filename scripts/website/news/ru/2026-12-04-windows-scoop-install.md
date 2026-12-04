---
title: MyXterm в Windows теперь ставится через Scoop
slug: windows-scoop-install
publish: 2026-12-04
kind: announcement
summary: У MyXterm появился собственный бакет Scoop: две команды ставят релиз-кандидат в Windows, загрузка проверяется, а данные сохраняются при обновлениях.
source: e53cd93dee50
---

С 4 декабря 2026 г. у MyXterm есть собственный бакет [Scoop](https://scoop.sh/) — [adramelech/scoop-bucket](https://github.com/adramelech/scoop-bucket). Если вы уже пользуетесь Scoop в Windows, текущий релиз-кандидат ставится двумя командами в PowerShell:

```
scoop bucket add myxterm https://github.com/adramelech/scoop-bucket
scoop install myxterm/myxterm-rc
```

## Добавлено

- **Пакет `myxterm-rc`.** Это переносимый `.zip` с [GitHub Releases](https://github.com/adramelech/MyXterm/releases), который Scoop распаковывает сам и добавляет ярлык в меню «Пуск». Права администратора не нужны. Релиз-кандидаты пока не подписаны.
- **Проверка загрузки.** Scoop сверяет файл с SHA-256, опубликованным вместе с релизом, и отказывается от него, если они не совпадают.
- **Данные переживают обновления.** Настройки, сессии, журналы и доверенные SSH-хосты лежат в папке persist самого Scoop, `~\scoop\persist\myxterm-rc\data`, поэтому остаются на месте при обновлении и переустановке. `scoop uninstall --purge myxterm-rc` удаляет и их. Сохранённые пароли, как и раньше, хранятся в диспетчере учётных данных Windows.
- **Новые релизы появляются сами.** Бакет раз в четыре часа проверяет GitHub Releases и подхватывает новый релиз-кандидат без чьего-либо участия.
- **MyXterm знает, что его поставил Scoop.** Начиная со следующего релиз-кандидата такая копия больше не заменяет собственные файлы, когда её проверка обновлений находит новую версию. Вместо этого страница Updates показывает команду: `scoop update myxterm-rc`. Так версия, которую запомнил Scoop, остаётся верной. А пока, в 0.1.0-rc.5, обновляйтесь этой командой, а не из самого приложения.

Подробности — на [странице загрузки для Windows](/download-windows) и в документе [«Где MyXterm хранит ваши данные»](https://github.com/adramelech/MyXterm/blob/main/docs/user/DATA_LOCATIONS.md) (на английском).

## Исправлено

В этой публикации ничего.

## Не проверено

- Установка проходит на раннере `windows-latest` в GitHub Actions, в [проверках](https://github.com/adramelech/scoop-bucket/actions) самого бакета. Вручную на настольной Windows 10 или 11 её пока никто не пробовал.
- То, как MyXterm распознаёт установку через Scoop, покрыто автоматическими тестами структуры папок, но ещё не запуском внутри настоящей установки Scoop.

Если попробуете, расскажите, как всё прошло, в [GitHub Discussions](https://github.com/adramelech/MyXterm/discussions).
