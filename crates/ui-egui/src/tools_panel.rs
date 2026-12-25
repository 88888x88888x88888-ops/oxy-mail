// SPDX-FileCopyrightText: 88
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integrated Oxy-Tools window wiring all ported MailWing modules into the Oxy-Mail UI:
//! - Safe Cleanup & Sender Sorting (`mailcraft_engine::cleanup`)
//! - Offline Hybrid AI Assistant (`mailcraft_engine::ai`)
//! - ORP RSVP Speed Reader (`crate::rsvp`)
//! - Encrypted `.mwbackup` Export/Import (`mailcraft_engine::mwbackup`)

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use egui::{Color32, RichText, ScrollArea, Ui, vec2};
use mailcraft_engine::ai::{EmailAnalysis, ReplyTone, TriageCategory, analyze_offline, draft_reply};
use mailcraft_engine::cleanup::{CleanupOptions, CleanupWave, SenderGroup, normalize_email, scan_cleanup};
use mailcraft_engine::mwbackup::{BackupAccount, BackupPayload, DEFAULT_ITERATIONS, decrypt_payload, encrypt_payload, is_valid_envelope};
use mailcraft_model::{FolderKind, Id, Message};
use serde_json::json;

use crate::theme::{Tokens, regular};
use crate::{MailApp, rsvp};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ToolsTab {
    #[default]
    Cleanup,
    Ai,
    Rsvp,
    Backup,
}

pub(crate) struct ToolsState {
    pub open: bool,
    pub tab: ToolsTab,
    // Cleanup
    wave: CleanupWave,
    protect_starred: bool,
    protect_labeled: bool,
    protect_finance: bool,
    groups: Vec<SenderGroup>,
    scanned: bool,
    cleanup_status: String,
    // AI
    ai_analysis: Option<EmailAnalysis>,
    ai_tone: ReplyTone,
    ai_draft: String,
    ai_msg_id: Option<Id>,
    // RSVP
    rsvp_words: Vec<String>,
    rsvp_idx: usize,
    rsvp_wpm: u32,
    rsvp_playing: bool,
    rsvp_last_tick: Option<Instant>,
    rsvp_msg_id: Option<Id>,
    // Backup
    backup_pass: String,
    backup_path: String,
    backup_status: String,
}

impl Default for ToolsState {
    fn default() -> Self {
        Self {
            open: false,
            tab: ToolsTab::Cleanup,
            wave: CleanupWave::AllSafe,
            protect_starred: true,
            protect_labeled: true,
            protect_finance: true,
            groups: Vec::new(),
            scanned: false,
            cleanup_status: String::new(),
            ai_analysis: None,
            ai_tone: ReplyTone::Business,
            ai_draft: String::new(),
            ai_msg_id: None,
            rsvp_words: Vec::new(),
            rsvp_idx: 0,
            rsvp_wpm: 350,
            rsvp_playing: false,
            rsvp_last_tick: None,
            rsvp_msg_id: None,
            backup_pass: String::new(),
            backup_path: default_backup_path(),
            backup_status: String::new(),
        }
    }
}

fn default_backup_path() -> String {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.join("oxy-mail-backup.mwbackup").to_string_lossy().into_owned();
    }
    "oxy-mail-backup.mwbackup".to_string()
}

fn is_ru() -> bool {
    crate::i18n::current() == crate::i18n::Lang::Russian
}

fn tr(ru: &'static str, en: &'static str) -> &'static str {
    if is_ru() { ru } else { en }
}

pub(crate) fn show(app: &mut MailApp, ctx: &egui::Context) {
    if !app.tools.open {
        return;
    }
    let t = Tokens::get(ctx);
    let mut open = app.tools.open;
    egui::Window::new(tr("Инструменты Oxy-Mail", "Oxy-Mail Tools"))
        .id(egui::Id::unique("oxy_tools_window"))
        .open(&mut open)
        .default_size(vec2(680.0, 520.0))
        .min_size(vec2(480.0, 340.0))
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.tools.tab, ToolsTab::Cleanup, tr("Очистка", "Cleanup"));
                ui.selectable_value(&mut app.tools.tab, ToolsTab::Ai, tr("ИИ-помощник", "AI Assistant"));
                ui.selectable_value(&mut app.tools.tab, ToolsTab::Rsvp, tr("Скорочтение", "Speed Reader"));
                ui.selectable_value(&mut app.tools.tab, ToolsTab::Backup, tr("Бэкап .mwbackup", "Backup .mwbackup"));
            });
            ui.separator();
            match app.tools.tab {
                ToolsTab::Cleanup => draw_cleanup(app, ui, &t),
                ToolsTab::Ai => draw_ai(app, ui, &t),
                ToolsTab::Rsvp => draw_rsvp(app, ui, ctx, &t),
                ToolsTab::Backup => draw_backup(app, ui, &t),
            }
        });
    app.tools.open = open;
}

fn run_cleanup_scan(app: &mut MailApp) {
    let personal_contacts: BTreeSet<String> = app
        .session
        .mailbox
        .contacts
        .values()
        .flat_map(|c| c.emails.iter().map(|e| normalize_email(&e.value)))
        .filter(|s| !s.is_empty())
        .collect();
    let opts = CleanupOptions {
        wave: app.tools.wave,
        protect_starred: app.tools.protect_starred,
        protect_labeled: app.tools.protect_labeled,
        protect_finance_and_docs: app.tools.protect_finance,
        whitelisted_senders: BTreeSet::new(),
        personal_contacts,
        replied_senders: BTreeSet::new(),
    };
    let msgs: Vec<Message> = app
        .session
        .mailbox
        .messages
        .values()
        .filter(|m| {
            !m.draft
                && app
                    .session
                    .mailbox
                    .folder(m.folder)
                    .is_some_and(|f| !matches!(f.kind, FolderKind::Deleted | FolderKind::Junk | FolderKind::Sent | FolderKind::Drafts | FolderKind::Archive))
        })
        .map(|m| (**m).clone())
        .collect();
    app.tools.groups = scan_cleanup(&msgs, &opts);
    app.tools.scanned = true;
    app.tools.cleanup_status = format!(
        "{}: {} ({}: {})",
        tr("Найдено отправителей", "Senders found"),
        app.tools.groups.len(),
        tr("писем", "messages"),
        app.tools.groups.iter().map(|g| g.message_ids.len()).sum::<usize>()
    );
}

fn draw_cleanup(app: &mut MailApp, ui: &mut Ui, t: &Tokens) {
    ui.horizontal_wrapped(|ui| {
        let mut changed = false;
        for (wave, ru, en) in [
            (CleanupWave::AllSafe, "Все безопасные", "All Safe"),
            (CleanupWave::Newsletters, "Рассылки", "Newsletters"),
            (CleanupWave::Alerts, "Уведомления", "Alerts"),
            (CleanupWave::UnreadOnly, "Непрочитанные", "Unread"),
            (CleanupWave::Large, "Крупные", "Large"),
        ] {
            if ui.selectable_label(app.tools.wave == wave, tr(ru, en)).clicked() {
                app.tools.wave = wave;
                changed = true;
            }
        }
        if ui.button(tr("Сканировать", "Scan")).clicked() || changed {
            run_cleanup_scan(app);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut app.tools.protect_starred, tr("Защищать помеченные", "Protect starred"));
        ui.checkbox(&mut app.tools.protect_labeled, tr("Защищать с метками", "Protect labeled"));
        ui.checkbox(&mut app.tools.protect_finance, tr("Защищать чеки и счета", "Protect invoices/receipts"));
    });
    if !app.tools.cleanup_status.is_empty() {
        ui.label(RichText::new(&app.tools.cleanup_status).font(regular(12.0)).color(t.text_dim));
    }
    ui.add_space(6.0);
    if !app.tools.scanned {
        ui.label(tr(
            "Нажмите «Сканировать», чтобы сгруппировать рассылки и уведомления по отправителям. Личные контакты, помеченные письма и чеки защищены автоматически.",
            "Click \"Scan\" to group newsletters and notifications by sender. Personal contacts, starred messages, and invoices are shielded automatically.",
        ));
        return;
    }
    let mut action: Option<(String, bool, Vec<Id>)> = None;
    ScrollArea::vertical().id_salt("cleanup_groups_scroll").show(ui, |ui| {
        for g in &app.tools.groups {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&g.display_name).strong());
                        let kb = g.total_bytes / 1024;
                        let meta = format!(
                            "{} · {} {} · {} KB",
                            g.sender_email,
                            g.message_ids.len(),
                            tr("писем", "msgs"),
                            kb
                        );
                        ui.label(RichText::new(meta).font(regular(11.5)).color(t.text_dim));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("В корзину", "Trash")).clicked() {
                            action = Some((g.sender_email.clone(), false, g.message_ids.clone()));
                        }
                        if ui.button(tr("В архив", "Archive")).clicked() {
                            action = Some((g.sender_email.clone(), true, g.message_ids.clone()));
                        }
                    });
                });
            });
        }
        if app.tools.groups.is_empty() {
            ui.label(tr("Безопасных групп для очистки не найдено.", "No safe sender groups found for cleanup."));
        }
    });
    if let Some((email, to_archive, ids)) = action {
        let cmd = if to_archive { "mail.archive" } else { "mail.delete" };
        let res = app.run(cmd, json!({"ids": ids}));
        if res.is_ok() {
            app.tools.groups.retain(|g| g.sender_email != email);
            app.tools.cleanup_status = format!(
                "{}: {email} ({})",
                if to_archive { tr("Архивировано", "Archived") } else { tr("В корзине", "Moved to Trash") },
                ids.len()
            );
        } else if let Err(e) = res {
            app.tools.cleanup_status = format!("{}: {e}", tr("Ошибка", "Error"));
        }
    }
}

fn selected_message(app: &MailApp) -> Option<Message> {
    let id = *app.session.sel.messages.first()?;
    app.session.mailbox.messages.get(&id).map(|m| (**m).clone())
}

fn draw_ai(app: &mut MailApp, ui: &mut Ui, t: &Tokens) {
    let Some(msg) = selected_message(app) else {
        ui.label(tr("Выберите письмо в списке, чтобы проанализировать его.", "Select a message in the list to analyze it."));
        return;
    };
    if app.tools.ai_msg_id != Some(msg.id) {
        let has_unsub = msg.header("List-Unsubscribe").is_some();
        let analysis = analyze_offline(&msg.subject, &msg.body.text, has_unsub, is_ru());
        app.tools.ai_draft = draft_reply(app.tools.ai_tone, &msg.from.name, is_ru());
        app.tools.ai_analysis = Some(analysis);
        app.tools.ai_msg_id = Some(msg.id);
    }
    ui.label(RichText::new(&msg.subject).strong());
    ui.label(RichText::new(&msg.from.email).font(regular(12.0)).color(t.text_dim));
    ui.add_space(6.0);
    if let Some(a) = &app.tools.ai_analysis {
        let cat = match a.category {
            TriageCategory::Priority => tr("Важное", "Priority"),
            TriageCategory::Action => tr("Требует действия", "Action Required"),
            TriageCategory::Finance => tr("Финансы / чек", "Finance / Receipt"),
            TriageCategory::Updates => tr("Уведомление", "Update"),
            TriageCategory::Newsletters => tr("Рассылка", "Newsletter"),
        };
        ui.label(format!("{}: {cat}", tr("Категория", "Category")));
        if !a.summary.is_empty() {
            ui.label(RichText::new(&a.summary).font(regular(12.5)));
        }
        if !a.amounts.is_empty() {
            ui.label(format!("{}: {}", tr("Суммы", "Amounts"), a.amounts.join(", ")));
        }
        if !a.deadlines.is_empty() {
            ui.label(format!("{}: {}", tr("Сроки", "Deadlines"), a.deadlines.join(", ")));
        }
        if let Some(ev) = &a.event_suggestion {
            ui.label(
                RichText::new(format!("{}: {} ({})", tr("Похоже на событие", "Event hint"), ev.title, ev.raw_when)).color(t.accent_text),
            );
        }
    }
    ui.separator();
    ui.label(RichText::new(tr("Черновик ответа:", "Reply draft:")).strong());
    ui.horizontal_wrapped(|ui| {
        for (tone, ru, en) in [
            (ReplyTone::Business, "Деловой", "Business"),
            (ReplyTone::Friendly, "Дружелюбный", "Friendly"),
            (ReplyTone::Brief, "Краткий", "Brief"),
            (ReplyTone::PoliteDecline, "Вежливый отказ", "Polite decline"),
        ] {
            if ui.selectable_label(app.tools.ai_tone == tone, tr(ru, en)).clicked() {
                app.tools.ai_tone = tone;
                app.tools.ai_draft = draft_reply(tone, &msg.from.name, is_ru());
            }
        }
    });
    ui.add(egui::TextEdit::multiline(&mut app.tools.ai_draft).desired_rows(5).desired_width(f32::INFINITY));
    if ui.button(tr("Копировать ответ", "Copy reply")).clicked() {
        ui.ctx().copy_text(app.tools.ai_draft.clone());
    }
}

fn draw_rsvp(app: &mut MailApp, ui: &mut Ui, ctx: &egui::Context, t: &Tokens) {
    let Some(msg) = selected_message(app) else {
        ui.label(tr("Выберите письмо для скорочтения.", "Select a message for speed reading."));
        return;
    };
    if app.tools.rsvp_msg_id != Some(msg.id) {
        app.tools.rsvp_words = rsvp::tokenize(&msg.body.text);
        app.tools.rsvp_idx = 0;
        app.tools.rsvp_playing = false;
        app.tools.rsvp_last_tick = None;
        app.tools.rsvp_msg_id = Some(msg.id);
    }
    if app.tools.rsvp_words.is_empty() {
        ui.label(tr("В тексте письма нет слов для показа.", "No plain text words in this message."));
        return;
    }
    if app.tools.rsvp_playing {
        let word = app.tools.rsvp_words.get(app.tools.rsvp_idx).map(String::as_str).unwrap_or("");
        let delay = Duration::from_millis(rsvp::word_delay_ms(word, app.tools.rsvp_wpm));
        let now = Instant::now();
        let due = app.tools.rsvp_last_tick.is_none_or(|prev| now.duration_since(prev) >= delay);
        if due {
            app.tools.rsvp_last_tick = Some(now);
            if app.tools.rsvp_idx + 1 < app.tools.rsvp_words.len() {
                app.tools.rsvp_idx += 1;
            } else {
                app.tools.rsvp_playing = false;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }
    let current = app.tools.rsvp_words.get(app.tools.rsvp_idx).map(String::as_str).unwrap_or("");
    let (pre, piv, suf) = rsvp::split_orp(current);
    ui.add_space(28.0);
    ui.vertical_centered(|ui| {
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() * 0.25).max(0.0));
            ui.label(RichText::new(pre).size(34.0).color(t.text));
            ui.label(RichText::new(piv).size(34.0).color(Color32::from_rgb(218, 82, 52)).strong());
            ui.label(RichText::new(suf).size(34.0).color(t.text));
        });
    });
    ui.add_space(28.0);
    let total = app.tools.rsvp_words.len();
    ui.label(format!("{}: {} / {total}", tr("Слово", "Word"), app.tools.rsvp_idx + 1));
    ui.add(egui::Slider::new(&mut app.tools.rsvp_wpm, 150..=900).text(tr("слов/мин", "WPM")));
    ui.horizontal(|ui| {
        let play_label = if app.tools.rsvp_playing { tr("Пауза", "Pause") } else { tr("Старт", "Start") };
        if ui.button(play_label).clicked() {
            app.tools.rsvp_playing = !app.tools.rsvp_playing;
            app.tools.rsvp_last_tick = Some(Instant::now());
        }
        if ui.button(tr("Сначала", "Reset")).clicked() {
            app.tools.rsvp_idx = 0;
            app.tools.rsvp_playing = false;
        }
    });
}

fn draw_backup(app: &mut MailApp, ui: &mut Ui, t: &Tokens) {
    ui.label(tr(
        "Совместимый зашифрованный архив MailWing (.mwbackup — PBKDF2-HMAC-SHA256 + Encrypt-then-MAC).",
        "MailWing-compatible encrypted backup (.mwbackup — PBKDF2-HMAC-SHA256 + Encrypt-then-MAC).",
    ));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(tr("Файл:", "File:"));
        ui.add(egui::TextEdit::singleline(&mut app.tools.backup_path).desired_width(420.0));
    });
    ui.horizontal(|ui| {
        ui.label(tr("Пароль:", "Passphrase:"));
        ui.add(egui::TextEdit::singleline(&mut app.tools.backup_pass).password(true).desired_width(260.0));
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button(tr("Экспортировать аккаунты", "Export accounts")).clicked() {
            if app.tools.backup_pass.trim().is_empty() {
                app.tools.backup_status = tr("Введите пароль шифрования.", "Enter a passphrase.").to_string();
            } else {
                let accounts: Vec<BackupAccount> = app
                    .session
                    .mailbox
                    .accounts
                    .iter()
                    .map(|a| BackupAccount {
                        id: a.id.to_string(),
                        name: a.name.clone(),
                        email: a.email.clone(),
                        imap_host: a.incoming.as_ref().map(|s| s.host.clone()).unwrap_or_default(),
                        imap_port: a.incoming.as_ref().map_or(993, |s| s.port),
                        smtp_host: a.outgoing.as_ref().map(|s| s.host.clone()).unwrap_or_default(),
                        smtp_port: a.outgoing.as_ref().map_or(465, |s| s.port),
                        username: a.username.clone(),
                        ..BackupAccount::default()
                    })
                    .collect();
                let payload = BackupPayload { accounts, ..BackupPayload::default() };
                match encrypt_payload(&payload, &app.tools.backup_pass, DEFAULT_ITERATIONS) {
                    Ok(enc) => match std::fs::write(&app.tools.backup_path, enc) {
                        Ok(()) => {
                            app.tools.backup_status = format!("{}: {}", tr("Сохранено", "Saved"), app.tools.backup_path);
                        }
                        Err(e) => app.tools.backup_status = format!("{}: {e}", tr("Ошибка записи", "Write error")),
                    },
                    Err(e) => app.tools.backup_status = format!("{}: {e}", tr("Ошибка шифрования", "Encrypt error")),
                }
            }
        }
        if ui.button(tr("Проверить файл", "Verify file")).clicked() {
            match std::fs::read_to_string(&app.tools.backup_path) {
                Ok(raw) if is_valid_envelope(&raw) => match decrypt_payload(&raw, &app.tools.backup_pass) {
                    Ok(p) => {
                        app.tools.backup_status = format!(
                            "{}: {} ({})",
                            tr("OK, аккаунтов", "OK, accounts"),
                            p.accounts.len(),
                            p.accounts.iter().map(|a| a.email.as_str()).collect::<Vec<_>>().join(", ")
                        );
                    }
                    Err(e) => app.tools.backup_status = format!("{}: {e}", tr("Ошибка расшифровки", "Decrypt error")),
                },
                Ok(_) => app.tools.backup_status = tr("Файл не является корректным .mwbackup.", "Invalid .mwbackup envelope.").to_string(),
                Err(e) => app.tools.backup_status = format!("{}: {e}", tr("Ошибка чтения", "Read error")),
            }
        }
    });
    if !app.tools.backup_status.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(&app.tools.backup_status).font(regular(12.0)).color(t.text_dim));
    }
}
