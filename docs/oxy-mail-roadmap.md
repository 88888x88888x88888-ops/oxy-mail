# Oxy-Mail — Архитектура и план переноса функций из MailWing

**Oxy-Mail** — нативный почтовый клиент на **Rust + egui** (GPU-рендер без WebView2/Electron), созданный **88** на базе открытого ядра **MailCraft** (`MIT OR Apache-2.0`).

## Приоритеты переноса (согласовано)

1. **Windows Desktop + Android**
   - Windows: `apps/mailcraft` (бинарник `oxy-mail.exe`) — нативная GPU-отрисовка через `wgpu`/`egui`, встроенная иконка и `VERSIONINFO` (`CompanyName = "88"`).
   - Android: `apps/mailcraft-android` (Kotlin + Gradle + `uniffi-bindgen` к крейту `crates/mobile`).
2. **Локальный ИИ (GGUF / Ollama / OpenAI-совместимые API)**
   - Целевой крейт: `crates/ai` (слой L4/L5, не зависит от `ui-egui`).
   - Три режима работы:
     1. Быстрый оффлайн-NLP (RU/EN) без загрузки весов — классификация (`Финансы`, `К действию`, `Рассылки`, `Уведомления`), извлечение сумм/дедлайнов, краткая выжимка.
     2. HTTP-бэкенды: **Ollama**, **OpenAI**, **Gemini**, **OpenRouter**, **DeepSeek** и любой OpenAI-совместимый endpoint.
     3. Локальный GGUF-рантайм (отдельным фоновым воркером / опциональной фичей `local-gguf`, чтобы не блокировать UI и не раздувать базовый бинарник).
3. **Мастер безопасной чистки и восстановление**
   - Целевой модуль: `crates/engine/src/cleanup.rs` (команды `cleanup.scan`, `cleanup.moveToTrash`, `cleanup.whitelistAdd`, `cleanup.restore`).
   - Группировка рассылок/уведомлений с защитой личных переписок, отвеченных тредов, помеченных писем, пользовательских ярлыков, финансов и документов.
   - Интеграция с нативным **Undo/Redo** ядра `engine`.
4. **Импорт/экспорт `.mwbackup`**
   - Целевой модуль: `crates/engine/src/mwbackup.rs` (команда `backup.importMw`, `backup.exportMw`).
   - Совместимый с MailWing формат: **PBKDF2-HMAC-SHA256 + Encrypt-then-MAC**.
   - Расшифровывает ящики (`IMAP/SMTP`, `OAuth2`, цвета и метки кружков, подписи) и сохраняет секреты напрямую в системное хранилище (`Windows Credential Manager` / `Android Keystore`) — никогда в открытом виде в файлах.
5. **Скорочтение (RSVP)** — последний этап (`crates/ui-egui/src/rsvp.rs`).

## Правила проекта

- Автор: **`88`** (без `DiM-SoTiS`).
- Лицензия и атрибуция: сохранять `LICENSE-MIT`, `LICENSE-APACHE` и `NOTICE` (атрибуция MailCraft / UCS Labs).
- Без донатов и спонсорских ссылок.
- Репозиторий по умолчанию приватный: `88888x88888x88888-ops/oxy-mail`.
- Изолированные слои: бизнес-логика ИИ, бэкапов и чистки живёт в крейтах ниже `ui-egui`, без `panic!` в рабочем коде.
