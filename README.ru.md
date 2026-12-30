<p align="center"><a href="README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.ca.md">Català</a> · <b>Русский</b></p>

<div align="center">

# Don Verifactu

Скажите ИИ-агенту, кому и за что выставить счёт. Он сделает испанскую factura: с номером, в PDF с QR-кодом,<br>
с записью в VERI\*FACTU и отправкой в налоговую (AEAT) с вашего компьютера и с вашим сертификатом.

Для autónomo и небольших компаний в Испании и для тех, кто делает бухгалтерского агента.<br>
Без подписки, без наших серверов, код открыт.

[![Release](https://img.shields.io/github/v/release/denya/don-verifactu?style=flat-square&color=163d35&labelColor=0e2a24&label=%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8F)](https://github.com/denya/don-verifactu/releases/latest) [![Checks](https://img.shields.io/github/actions/workflow/status/denya/don-verifactu/ci.yml?branch=main&style=flat-square&labelColor=0e2a24&label=%D0%BF%D1%80%D0%BE%D0%B2%D0%B5%D1%80%D0%BA%D0%B8)](https://github.com/denya/don-verifactu/actions/workflows/ci.yml?query=branch%3Amain) [![Lean 4 + Kani](https://img.shields.io/badge/Lean%204%20%2B%20Kani-%D0%B4%D0%BE%D0%BA%D0%B0%D0%B7%D0%B0%D1%82%D0%B5%D0%BB%D1%8C%D1%81%D1%82%D0%B2%D0%B0-163d35?style=flat-square&color=163d35&labelColor=0e2a24)](formal/README.md) [![Apple](https://img.shields.io/badge/Apple-%D0%BF%D1%80%D0%BE%D0%B2%D0%B5%D1%80%D0%B5%D0%BD%D0%BE-163d35?style=flat-square&color=163d35&labelColor=0e2a24&logo=apple&logoColor=white)](https://github.com/denya/don-verifactu/releases/latest) [![Apache-2.0](https://img.shields.io/badge/%D0%BB%D0%B8%D1%86%D0%B5%D0%BD%D0%B7%D0%B8%D1%8F-Apache--2.0-163d35?style=flat-square&color=163d35&labelColor=0e2a24)](LICENSE)

[Начать](#начните-с-одного-сообщения) · [Примеры счетов](#что-получится) · [Проверить QR-код](#отсканируйте-сами) · [Настоящие счета](#настоящие-счета-за-3-шага) · [Справочник](docs/reference.md) · [Для агентов](AGENTS.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/hero-ru-dark.png">
  <img src="assets/hero-ru-light.png" alt="Попросите агента, получите счёт: сообщение ИИ-агенту и три тестовых счёта, которые сделал Don Verifactu">
</picture>

### Скачать

<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-aarch64-apple-darwin.tar.gz"><img src="https://img.shields.io/badge/macOS-Apple%20silicon-163d35?style=for-the-badge&labelColor=0e2a24&logo=apple&logoColor=white" alt="macOS Apple silicon"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-x86_64-apple-darwin.tar.gz"><img src="https://img.shields.io/badge/macOS-Intel-163d35?style=for-the-badge&labelColor=0e2a24&logo=apple&logoColor=white" alt="macOS Intel"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-x86_64-pc-windows-msvc.zip"><img src="https://img.shields.io/badge/Windows-x64-163d35?style=for-the-badge&labelColor=0e2a24&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0iI2ZmZiI%2BPHBhdGggZD0iTTEgMy42IDEwLjMgMi4zdjkuMUgxek0xMS40IDIuMiAyMyAuNnYxMC44SDExLjR6TTEgMTIuNmg5LjN2OS4xTDEgMjAuNHpNMTEuNCAxMi42SDIzdjEwLjhsLTExLjYtMS42eiIvPjwvc3ZnPg%3D%3D" alt="Windows x64"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-x86_64-unknown-linux-musl.tar.gz"><img src="https://img.shields.io/badge/Linux-x64-163d35?style=for-the-badge&labelColor=0e2a24&logo=linux&logoColor=white" alt="Linux x64"></a>
<a href="https://github.com/denya/don-verifactu/releases/latest/download/verifactu-aarch64-unknown-linux-musl.tar.gz"><img src="https://img.shields.io/badge/Linux-arm64-163d35?style=for-the-badge&labelColor=0e2a24&logo=linux&logoColor=white" alt="Linux arm64"></a>

[Что нового](https://github.com/denya/don-verifactu/releases/latest) · [Все версии](https://github.com/denya/don-verifactu/releases) · [SHA256SUMS](https://github.com/denya/don-verifactu/releases/latest/download/SHA256SUMS)

Агент сам выберет нужный файл: достаточно [одного сообщения](#начните-с-одного-сообщения).

</div>

## Начните с одного сообщения

Вставьте это в Claude Code, Codex, Claude Desktop или приложение ChatGPT для компьютера:

```text
Установи https://github.com/denya/don-verifactu на этот компьютер,
подключи к себе, как написано в его AGENTS.md, и сделай мне тестовый счёт.
```

Агент установит программу (`verifactu`), подключит её и спросит, от чьего имени выставлять счета. Дальше просто говорите:

- «Выставь Cliente de Prueba счёт за 2,5 часа консультаций по 80 € плюс 21 % IVA. Сначала покажи сумму».
- «В F2026-0007 я взял на 100 € больше. Сделай rectificativa».
- «F2026-0008 выставлен по ошибке, клиенту я его не отдавал. Аннулируй».
- «Покажи счета за этот год. Всё ли отправлено?»

## Что получится

Четыре тестовых счёта с вымышленными данными. Нажмите на любой, откроется PDF.

<table>
  <tr>
    <td width="25%"><a href="assets/showcase/F2026-0001.pdf"><img src="assets/showcase/F2026-0001.png" alt="Счёт с логотипом, IBAN и IRPF"></a></td>
    <td width="25%"><a href="assets/showcase/S2026-0001.pdf"><img src="assets/showcase/S2026-0001.png" alt="Упрощённый счёт"></a></td>
    <td width="25%"><a href="assets/showcase/R2026-0001.pdf"><img src="assets/showcase/R2026-0001.png" alt="Исправительный счёт"></a></td>
    <td width="25%"><a href="assets/showcase/F2026-0002.pdf"><img src="assets/showcase/F2026-0002.png" alt="Счёт с собственным дизайном"></a></td>
  </tr>
  <tr>
    <td align="center">Ваш логотип, цвет, IBAN и IRPF</td>
    <td align="center">Упрощённый счёт (simplificada), две ставки IVA</td>
    <td align="center">Исправительный счёт (rectificativa)</td>
    <td align="center">Нарисовал агент, проверил <code>check-pdf</code></td>
  </tr>
</table>

[Запросы к ним](assets/showcase/samples) — короткие файлы JSON, их пишет агент.

## Отсканируйте сами

<a href="https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=Y5209123M&numserie=DEMO-0001&fecha=30-12-2026&importe=399.30"><img src="assets/showcase/scan.png" alt="Счёт DEMO-0001 с крупным QR-кодом и телефон с ответом тестового сервиса AEAT: Encontrada"></a>

Наведите телефон на QR-код или [откройте страницу AEAT, на которую он ведёт](https://prewww2.aeat.es/wlpl/TIKE-CONT/ValidarQR?nif=Y5209123M&numserie=DEMO-0001&fecha=30-12-2026&importe=399.30). Don Verifactu сделал этот [демонстрационный счёт](assets/showcase/DEMO-0001.pdf) и отправил запись в тестовый сервис AEAT. Сервис принял её 30 декабря 2026 года и отвечает «Encontrada» — «найдена».

## Что умеет

- **Работает с любым агентом и бухгалтерской программой** через MCP или командную строку с JSON. Если программа сама нумерует и печатает счета, ей нужна команда `seal`: она записывает счёт и возвращает QR-код.
- **Каждый настоящий счёт утверждаете вы.** Агент показывает номер, клиента, строки и сумму. При работе через MCP программа ещё раз спросит в своём окне.
- **PDF на ваш вкус.** Добавьте логотип, цвет и IBAN. Или пусть агент нарисует свой макет, а `check-pdf` сверит его с записью.
- **Упрощённые счета, удержание IRPF (подоходный налог), IVA на стороне клиента (reverse charge), освобождение от IVA, клиенты из других стран.**
- **macOS, Linux и Windows.** Программа для macOS подписана и проверена Apple.

### Проверено доказательствами, а не только тестами

Цепочка записей, очередь отправки и нумерация описаны моделью на [Lean 4](formal/README.md), её теоремы проверил компьютер. Две из них: ни один номер не повторится и не пропадёт; ничего не уйдёт в настоящий сервис без вашей декларации, принятого теста и вашего «да». Тесты запускают программу и модель рядом и сравнивают их после каждого шага. [Kani](core/src/proofs.rs) доказывает 4 свойства самого кода: суммы, IVA 21 %, даты и разбор налогового номера.

Это не доказывает, что программа соответствует закону.

## Попробуйте без последствий

Тестовому счёту сертификат не нужен, на нём стоит пометка «prueba». Если сделать его без сертификата или сказать «не отправляй», он не покинет ваш компьютер. Следующий уровень — тестовый сервис AEAT, уже с вашим сертификатом. Третий — настоящий.

## Настоящие счета за 3 шага

Скажите: «Хочу выставлять настоящие счета». Агент поведёт по шагам, а там, где нужны вы, программа откроет окно.

1. **Сертификат.** Выберите файл `.p12` или `.pfx` и введите его пароль. [Где взять файл](docs/certificate.md) (на английском).
2. **Декларация.** Программа заполнит *declaración responsable*, вы подпишете её в окне. [Что в ней сказано](docs/reference.md#who-signs-the-declaración-responsable) (на английском).
3. **Включение.** Программа проверит себя на тестовом сервисе AEAT, вы подтвердите, и следующий счёт может быть настоящим.

До 6 октября 2028 года можно прекратить в любой момент: AEAT называет это время [пробным периодом](docs/reference.md#the-commitment). После этой даты VERI\*FACTU действует до 31 декабря каждого года, в котором вы им пользуетесь.

**Чтобы обновить,** скажите: «Обнови Don Verifactu». Агент поставит новую версию, вы один раз подтвердите в окне.

## Где хранятся счета

В одной папке лежат записи, ответы AEAT и PDF. Тестовые и настоящие счета — в разных подпапках.

| Система | Папка |
|---|---|
| macOS | `~/Library/Application Support/verifactu` |
| Linux | `~/.local/share/verifactu` |
| Windows | `%USERPROFILE%\.verifactu` |

Там же живут нумерация и цепочка записей, поэтому:

- **Делайте резервную копию.** Не продолжайте со старой копии: номера повторятся. Перед каждым настоящим счётом программа спрашивает AEAT, свободен ли номер.
- **Одна папка на одном компьютере для каждого налогоплательщика.** Синхронизация папки создаст две цепочки.
- **Не правьте в ней ничего вручную.**

В каждой серии номера идут подряд. По умолчанию это `F2026-0001`, `S2026-…` для упрощённых, `R2026-…` для исправительных и `RS2026-…` для исправлений упрощённых. Год берётся из даты счёта: 2027-й начнётся с `F2027-0001`. Такой вид выбрала программа, закон его не требует.

## Если вы уже выставляете счета в другой программе

Don Verifactu не видит тех счетов, а номер нельзя использовать дважды. Есть два варианта:

- **Отдельная серия.** Проще всего, пока работают обе программы. Если другая никогда не нумерует `F2026-…`, делать ничего не нужно. Иначе назовите свою: «Нумеруй здесь счета как DV2026-, а исправительные как DVR2026-». Исправительным счетам нужна собственная серия.
- **Продолжить вашу серию.** Скажите один раз: «Продолжай мою серию A2026-. Последний номер — A2026-0041». Программа продолжит с `A2026-0042`. Другая программа больше не должна использовать эту серию.

Программа не запоминает, какая серия вам нужна: её называют для каждого счёта. Попросите агента записать серию и проверяйте номер перед тем, как сказать «да». Порядковый номер стоит в конце: `2026/15`, а не `15/2026`.

## Что знать заранее

- Всё, что читает агент (клиенты, налоговые номера, суммы), попадает к его провайдеру.
- Никогда не пишите пароль сертификата в чат.
- Программа работает на вашем компьютере. ChatGPT в браузере её не запустит, а облачная машина годится [только для тестовых счетов](docs/cloud.md).
- Она не подойдёт, если вы ведёте книги IVA через SII (электронный учёт, обязательный для крупных компаний) или платите налоги в Стране Басков, Наварре, на Канарах, в Сеуте или Мелилье.
- Она не делает счета с recargo de equivalencia (надбавка к IVA для розничных магазинов) и для особых режимов IVA, например criterio de caja (IVA после оплаты).
- Если AEAT недоступна, запись ждёт, и сама она потом не уйдёт. Попросите агента отправить всё, что осталось.

## Подробнее

- [Справочник](docs/reference.md): команды вручную, статусы, ошибки, выход из VERI\*FACTU, как проверяется программа.
- [Для агентов](AGENTS.md) и [скилл](skills/verifactu/SKILL.md): чему следует ваш агент.
- [Безопасность](SECURITY.md): что защищено, а что нет.
- [CONFORMITY.md](CONFORMITY.md): каждое требование закона и где оно выполнено (на испанском).
- [Закон построчно](formal/TRACEABILITY.md), вместе с пробелами.
- [Релизы](https://github.com/denya/don-verifactu/releases).

Документы на английском, CONFORMITY.md на испанском. Агент перескажет их по-русски.

Apache-2.0.
