# GameJetty

<!-- web-only -->
<p>
  <a href="https://github.com/Waytemlolka/GameJetty/releases/latest"><img src="docs/images/download-ru.png" alt="Скачать для Windows" height="30"></a>
  &nbsp;
  <img src="docs/images/platform.svg" alt="v1.0.2 · Windows x64 · MIT" height="23">
  <a href="https://github.com/Waytemlolka/GameJetty/releases"><img src="https://img.shields.io/github/downloads/Waytemlolka/GameJetty/total?label=%D0%97%D0%B0%D0%B3%D1%80%D1%83%D0%B7%D0%BA%D0%B8%20%D1%84%D0%B0%D0%B9%D0%BB%D0%BE%D0%B2&amp;labelColor=1d1d1f&amp;color=404044&amp;style=flat&amp;cacheSeconds=300" alt="Загрузки файлов" height="23"></a>
</p>
<!-- /web-only -->

**Все аккаунты Steam в одной библиотеке.** Найдите игру один раз, посмотрите, у кого есть личная копия или семейный доступ, и выберите аккаунт прямо под обложкой.

[English](README.md) · [Скачать для Windows](https://github.com/Waytemlolka/GameJetty/releases/latest) · [Руководство](docs/GUIDE.ru.md) · [Планы](ROADMAP.md)

Чтобы посмотреть интерфейс без входа в Steam, откройте PowerShell в папке с программой и запустите деморежим.

```powershell
.\GameJetty.exe --demo
```

![Чёрная тема GameJetty, четыре вымышленных профиля и 24 игры](docs/images/library-ru.png)

## Зачем нужен GameJetty

- **Одна карточка на игру.** В ней видны все доступные аккаунты, даже если игра ещё не установлена.
- **Отдельные фильтры.** Выберите профиль слева и найдите, например, все неустановленные игры из семейной библиотеки. В остальных разделах фильтры останутся прежними.
- **Запуск через Steam.** GameJetty попросит подтверждение перед сменой аккаунта. Пароль и код Steam Guard вы вводите только в Steam.
- **Локальные данные.** Для библиотек, избранного и коллекций не нужна отдельная регистрация. В GameJetty нет телеметрии.

## Установка

Для Windows 10 и 11 x64. Чтобы импортировать лицензии и запускать игры Steam, установите клиент Steam.

1. Скачайте [установщик или переносную версию](https://github.com/Waytemlolka/GameJetty/releases/latest). Сборки без цифровой подписи. [Сверьте SHA-256](docs/GUIDE.ru.md) с `SHA256SUMS.txt`, затем запустите `GameJetty-v1.0.2-Setup.exe` или распакуйте `GameJetty-v1.0.2-portable.zip` в отдельную папку.
2. На последнем экране оставьте **Запустить GameJetty**. При первом открытии нажмите **Подключить Steam**. GameJetty запустит Steam, проверит сохранённые профили по очереди и попробует вернуть исходный. Если вы уже пользовались приложением, откройте **Аккаунты → Загрузить все библиотеки**.
3. В разделе **Все игры** выберите аккаунт под обложкой и нажмите **Играть**.

**Мастер установки не появился?** Если Windows не выдала предупреждение, скачайте из того же выпуска `GameJetty-v1.0.2-Setup-Check.exe`. Откройте его рядом с установщиком. Помощник проверит файл и предложит открыть мастер. [Как проверить установщик](docs/GUIDE.ru.md)

**Программа уже установлена, но окно не открывается?** Запустите `GameJetty.exe`, удерживая **Shift**, или выполните `.\GameJetty.exe --software` в PowerShell из распакованной папки.

## Выбор аккаунта

В демобиблиотеке North и Echo могут играть в Northfall. Нажмите на имя рядом с кнопкой **Играть**, чтобы выбрать профиль для следующего запуска.

![Выбор аккаунта для Northfall](docs/images/accounts.gif)

## Сборка и обратная связь

[Сборка из исходников](CONTRIBUTING.md) · [Проверка производительности](PERF.md) · [Приватность](PRIVACY.md) · [Безопасность](SECURITY.md)

[Сообщить об ошибке](https://github.com/Waytemlolka/GameJetty/issues/new?template=bug.md) · [Предложить функцию](https://github.com/Waytemlolka/GameJetty/issues/new?template=feature.md)

Для снимков используйте деморежим. Не прикладывайте к обращениям журналы Steam или сведения о реальных аккаунтах.

## Лицензия

GameJetty распространяется бесплатно по [лицензии MIT](LICENSE). © 2026 [Waytemlolka](https://github.com/Waytemlolka). Проект независим от Valve. Лицензии сторонних компонентов приведены в [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Для шрифтов Geist и Inter действует SIL Open Font License 1.1.
