# Oxy-Mail

> **[Русский ↓](#русский)** | **[English ↓](#english)**

Нативный почтовый клиент, календарь, контакты и задачи на чистом **Rust + egui** (GPU-рендер без Electron и WebView), созданный **88** на базе открытого ядра **MailCraft** (`MIT OR Apache-2.0`).

---

<a id="русский"></a>
## Русский

### Почему Oxy-Mail (а не старый MailWing)

- **Нативное Rust-ядро без WebView2/Electron** — письма рендерятся напрямую в безопасные блоки отображения на GPU.
- **Отказоустойчивое хранилище** — append-only журнал (format 3) вместо единого синхронного `mailwing_store.json`, ленивая загрузка тел писем и фоновый поисковый индекс.
- **Строгие слои (`L0 → L6`) и zero-panic дисциплина** — протоколы (`IMAP`, `SMTP`, `JMAP`, `EWS/Graph`, `DAV`, `iCal`, `vCard`, `PST`, `OpenPGP`, `S/MIME`) изолированы от UI.

### Дорожная карта переноса функций из MailWing

1. **Windows Desktop + Android** — нативные сборки на одном Rust-ядре.
2. **Локальный ИИ (GGUF / Ollama / OpenAI-совместимые API)** — саммари, сортировка и черновики ответов (в отдельном модуле без блокировки UI).
3. **Мастер безопасной чистки и восстановление** — защита личных переписок и откат действий (`Undo`).
4. **Импорт/экспорт `.mwbackup`** — перенос ящиков, паролей/OAuth2-токенов и настроек из MailWing.
5. **Скорочтение (RSVP)** — на финальном этапе.

### Сборка (Windows)

```powershell
cargo build --release --package mailcraft
```

Исполняемый файл: `target\release\Oxy-Mail.exe`.

### Лицензия и атрибуция

- Автор сборки **Oxy-Mail**: **88**.
- Основано на **MailCraft** (`https://github.com/UCSLabs/mailcraft`, двойная лицензия `MIT OR Apache-2.0`). Оригинальные лицензии сохранены в `LICENSE-MIT`, `LICENSE-APACHE` и `NOTICE`.

### Обратная связь и другие проекты

Утилита бесплатна и с открытым исходным кодом:

- Поставьте звезду (`★ Star`) этому репозиторию — это помогает другим пользователям найти утилиту.
- Загляните в наш общий каталог релизов: [88888x88888x88888-ops/apps-catalog](https://github.com/88888x88888x88888-ops/apps-catalog) ([Веб-витрина](https://88888x88888x88888-ops.github.io/apps-catalog/))
- Нашли баг или есть идея для новой функции? Создайте [Issue](https://github.com/88888x88888x88888-ops/oxy-mail/issues).

---

<a id="english"></a>
## English

Native mail, calendar, contacts, and tasks client written in pure **Rust + egui** (GPU-rendered, no Electron, no WebView), developed by **88** and built on top of the open-source **MailCraft** core (`MIT OR Apache-2.0`).

### Migration Roadmap from MailWing

1. **Windows Desktop + Android**
2. **Local AI (GGUF / Ollama / OpenAI-compatible APIs)**
3. **Safe Mailbox Cleanup & Restore wizard**
4. **`.mwbackup` import/export** (accounts, credentials, settings)
5. **Speed Reader (RSVP)** — scheduled last

### Build (Windows)

```powershell
cargo build --release --package mailcraft
```

Binary output: `target\release\Oxy-Mail.exe`.

### License & Attribution

- **Oxy-Mail** by **88**.
- Based on **MailCraft** (`https://github.com/UCSLabs/mailcraft`, licensed under `MIT OR Apache-2.0`). See `LICENSE-MIT`, `LICENSE-APACHE`, and `NOTICE`.

### Feedback & Other Projects

- Give this repository a `★ Star` to help others discover the utility.
- Explore our catalog of other free releases: [88888x88888x88888-ops/apps-catalog](https://github.com/88888x88888x88888-ops/apps-catalog)
- Found a bug or have a feature idea? Open an [Issue](https://github.com/88888x88888x88888-ops/oxy-mail/issues).
