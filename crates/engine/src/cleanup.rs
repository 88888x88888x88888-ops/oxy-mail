// SPDX-FileCopyrightText: 88
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Safe Mailbox Cleanup analyzer ported from MailWing.
//!
//! Groups newsletters and automated notifications by normalized sender address while protecting
//! personal contacts, replied threads, starred/flagged messages, user categories, and
//! financial/document correspondence.

use std::collections::{BTreeMap, BTreeSet};

use mailcraft_model::{FlagStatus, Id, Message};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CleanupWave {
    #[default]
    AllSafe,
    Newsletters,
    Alerts,
    UnreadOnly,
    Large,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShieldReason {
    PersonalContact,
    RepliedThread,
    ManualWhitelist,
    Starred,
    UserLabeled,
    FinanceOrDocs,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SenderGroup {
    pub sender_email: String,
    pub display_name: String,
    pub message_ids: Vec<Id>,
    pub total_bytes: u64,
    pub unread_count: usize,
    pub is_newsletter: bool,
    pub shield_reasons: Vec<ShieldReason>,
}

impl SenderGroup {
    pub fn is_protected(&self) -> bool {
        !self.shield_reasons.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub struct CleanupOptions {
    pub wave: CleanupWave,
    pub protect_starred: bool,
    pub protect_labeled: bool,
    pub protect_finance_and_docs: bool,
    pub whitelisted_senders: BTreeSet<String>,
    pub personal_contacts: BTreeSet<String>,
    pub replied_senders: BTreeSet<String>,
}

/// Normalizes an address like `"Alice <Alice@Example.COM>"` -> `"alice@example.com"`.
pub fn normalize_email(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let inside = trimmed
        .find('<')
        .and_then(|s| trimmed[s + 1..].find('>').map(|e| &trimmed[s + 1..s + 1 + e]))
        .unwrap_or(trimmed);
    let lower = inside.trim().to_ascii_lowercase();
    if lower.contains('@') && !lower.contains(' ') { lower } else { String::new() }
}

fn looks_like_finance_or_doc(subject: &str, body_preview: &str) -> bool {
    let combined = format!("{subject} {body_preview}").to_lowercase();
    const KEYWORDS: &[&str] = &[
        "счёт", "счет", "оплат", "квитанц", "чек", "договор", "акт сверки", "банк", "списан",
        "invoice", "receipt", "billing", "payment", "statement", "contract", "tax",
    ];
    KEYWORDS.iter().any(|kw| combined.contains(kw))
}

fn looks_like_newsletter(msg: &Message) -> bool {
    if msg.header("List-Unsubscribe").is_some() {
        return true;
    }
    let s = format!("{} {}", msg.subject, msg.body.text).to_lowercase();
    const KEYWORDS: &[&str] = &[
        "рассылк", "дайджест", "подборка", "отписаться", "скидк", "промокод", "распродаж",
        "newsletter", "digest", "weekly", "unsubscribe", "special offer", "promo",
    ];
    KEYWORDS.iter().any(|kw| s.contains(kw))
}

fn estimate_bytes(msg: &Message) -> u64 {
    let att: u64 = msg.attachments.iter().map(|a| u64::try_from(a.data.len()).unwrap_or(0)).sum();
    let body = msg.body.html.as_deref().map_or(0, str::len) as u64 + msg.body.text.len() as u64;
    att.saturating_add(body)
}

/// Scans `messages` and produces sorted sender groups with protection flags.
pub fn scan_cleanup(messages: &[Message], opts: &CleanupOptions) -> Vec<SenderGroup> {
    let mut map: BTreeMap<String, SenderGroup> = BTreeMap::new();
    for msg in messages {
        let email = normalize_email(&msg.from.email);
        if email.is_empty() {
            continue;
        }
        let is_news = looks_like_newsletter(msg);
        let bytes = estimate_bytes(msg);
        let group = map.entry(email.clone()).or_insert_with(|| SenderGroup {
            sender_email: email.clone(),
            display_name: if msg.from.name.is_empty() { email.clone() } else { msg.from.name.clone() },
            message_ids: Vec::new(),
            total_bytes: 0,
            unread_count: 0,
            is_newsletter: is_news,
            shield_reasons: Vec::new(),
        });
        group.message_ids.push(msg.id);
        group.total_bytes = group.total_bytes.saturating_add(bytes);
        if !msg.read {
            group.unread_count = group.unread_count.saturating_add(1);
        }
        if is_news {
            group.is_newsletter = true;
        }
        let mut add_reason = |r: ShieldReason| {
            if !group.shield_reasons.contains(&r) {
                group.shield_reasons.push(r);
            }
        };
        if opts.whitelisted_senders.contains(&email) {
            add_reason(ShieldReason::ManualWhitelist);
        }
        if opts.personal_contacts.contains(&email) {
            add_reason(ShieldReason::PersonalContact);
        }
        if opts.replied_senders.contains(&email) {
            add_reason(ShieldReason::RepliedThread);
        }
        if opts.protect_starred && msg.flag == FlagStatus::Flagged {
            add_reason(ShieldReason::Starred);
        }
        if opts.protect_labeled && !msg.categories.is_empty() {
            add_reason(ShieldReason::UserLabeled);
        }
        if opts.protect_finance_and_docs && looks_like_finance_or_doc(&msg.subject, &msg.body.text) {
            add_reason(ShieldReason::FinanceOrDocs);
        }
    }

    let mut groups: Vec<SenderGroup> = map
        .into_values()
        .filter(|g| match opts.wave {
            CleanupWave::AllSafe => !g.is_protected(),
            CleanupWave::Newsletters => !g.is_protected() && g.is_newsletter,
            CleanupWave::Alerts => !g.is_protected() && !g.is_newsletter,
            CleanupWave::UnreadOnly => !g.is_protected() && g.unread_count == g.message_ids.len(),
            CleanupWave::Large => !g.is_protected() && g.total_bytes >= 512 * 1024,
        })
        .collect();
    groups.sort_by(|a, b| b.message_ids.len().cmp(&a.message_ids.len()).then_with(|| b.total_bytes.cmp(&a.total_bytes)));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use mailcraft_model::Address;

    #[test]
    fn normalizes_email_headers() {
        assert_eq!(normalize_email("Alice <Alice@Example.COM>"), "alice@example.com");
        assert_eq!(normalize_email("  bot@mos.ru "), "bot@mos.ru");
        assert_eq!(normalize_email("not an address"), "");
    }

    #[test]
    fn shields_finance_and_personal_contacts() {
        let mut news = Message::default();
        news.id = 1;
        news.from = Address::new("Shop", "news@shop.example");
        news.subject = "Weekly digest".to_string();
        news.headers.push(("List-Unsubscribe".to_string(), "<mailto:unsub@shop.example>".to_string()));

        let mut bill = Message::default();
        bill.id = 2;
        bill.from = Address::new("Bank", "alerts@bank.example");
        bill.subject = "Счёт на оплату".to_string();

        let opts = CleanupOptions {
            protect_finance_and_docs: true,
            ..CleanupOptions::default()
        };
        let res = scan_cleanup(&[news, bill], &opts);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].sender_email, "news@shop.example");
    }
}
