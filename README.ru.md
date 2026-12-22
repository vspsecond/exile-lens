# Exile Lens

[English](README.md) · Русский

Оверлей для проверки цен в Path of Exile 1 и Path of Exile 2 на Windows.
Наведите курсор на предмет, нажмите горячую клавишу, и рядом появятся лоты с
сайта торговли и цены poe.ninja. Exile Lens сам определяет, какая игра сейчас
открыта, поэтому одного приложения хватает на обе.

- Проверка цен по официальному сайту торговли и poe.ninja
- Сохранённые поиски: отметьте поиск звездой и проверьте цену позже
- Горячие клавиши для чата (убежище, канал торговли, свои команды)
- Кнопки и горячие клавиши для поиска по тайнику
- Проверка карт и путевых камней: опасные и полезные свойства отмечены цветом; быстрые ссылки на предмет: вики, poedb и другие
- Экспедиция: цены всех наград на странице книги рун (Runeshape Tome) сразу, каждая рядом со своей строкой (PoE 2)
- Таймер карт поверх игры, стиль, цвета и строки выбираете вы, и статистика карт: время на карту, карты в час, смерти, АФК (выключен, пока вы его не включите)
- Прокрутка вкладок тайника через Ctrl + колесо мыши
- Маленький и быстрый: ядро на Rust и системный WebView2

<table>
<tr>
<td rowspan="2"><img src="site/screenshots/price-check-poe2.ru.webp" width="320" alt="Проверка цены редкого лука: фильтры по урону в секунду, обычная цена продажи и лоты"></td>
<td><img src="site/screenshots/map-timer.ru.webp" width="440" alt="Таймер карт поверх игры в шести стилях: блок, крупное время, рамка, цвет по темпу и другие"></td>
</tr>
<tr>
<td><img src="site/screenshots/map-stats.ru.webp" width="440" alt="Статистика карт: карты в час, среднее время, смерти и таблица пройденных карт"></td>
</tr>
</table>

Больше картинок: [vspsecond.github.io/exile-lens/ru](https://vspsecond.github.io/exile-lens/ru/).

Не связано с Grinding Gear Games и не одобрено этой компанией.

## Скачать

Windows 10/11, 64 бита: **[vspsecond.github.io/exile-lens/ru](https://vspsecond.github.io/exile-lens/ru/)**
или [последний релиз](https://github.com/vspsecond/exile-lens/releases/latest).

- **Установщик**: ставится для вашего пользователя и обновляется сам (когда
  выйдет новая версия, в меню трея появится *Install update*).
- **Без установки** (portable): распакуйте архив куда угодно и запустите
  `Exile Lens.exe`.

У установщика нет цифровой подписи, поэтому Windows SmartScreen может
предупредить: выберите *Подробнее → Выполнить в любом случае*.

### Проверить загрузку

Каждый релиз собирает GitHub Actions из этого репозитория, контрольные суммы
SHA-256 лежат в `SHA256SUMS.txt`. Убедиться, что файл собран именно здесь:

```
gh attestation verify "Exile.Lens_<version>_x64-setup.exe" -R vspsecond/exile-lens
```

## Конфиденциальность

Нет ни учётных записей, ни аналитики, ни слежки, а нажатия клавиш никогда не
записываются и не отправляются. Подробнее: [политика конфиденциальности](PRIVACY.ru.md).

## Сообщить о проблеме

Что-то не работает, или предмет ищется неправильно?
[Создайте обращение](https://github.com/vspsecond/exile-lens/issues/new/choose)
на русском или английском. Если дело в предмете, добавьте его текст (Ctrl+Alt+C
в игре).

## Сборка из исходников

Нужны Windows 10/11, [Rust](https://rustup.rs) (stable),
[Node.js](https://nodejs.org) 24 и среда WebView2 (входит в Windows 11).

```
git clone --recursive https://github.com/vspsecond/exile-lens.git
cd exile-lens
./scripts/build.ps1
```

Установщик и папка portable появятся в `../exile-lens-build`. Для разработки
один раз соберите интерфейсы (`npm ci && npm run build` в
`frontends/poe1/renderer` и `frontends/poe2/renderer`), после этого
`cargo run` в `src-tauri` запускает приложение с ними. Как всё устроено:
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (на английском).

Интерфейсы живут в своих репозиториях:
[awakened-poe-trade](https://github.com/vspsecond/awakened-poe-trade) (PoE 1) и
[exiled-exchange-2](https://github.com/vspsecond/exiled-exchange-2) (PoE 2).

## Безопасность

Об уязвимостях сообщайте, пожалуйста, непублично, как описано в
[SECURITY.md](SECURITY.md) (на английском).

## Лицензия

MIT, см. [LICENSE](LICENSE). Интерфейсы основаны на
[Awakened PoE Trade](https://github.com/SnosMe/awakened-poe-trade) (автор SnosMe) и
[Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2) (автор kvan7), оба
под MIT. Лицензии остальных компонентов: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
