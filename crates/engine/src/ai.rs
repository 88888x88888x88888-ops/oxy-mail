// SPDX-FileCopyrightText: 88
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Built-in hybrid AI assistant core for Oxy-Mail:
//! 1) Instant zero-download offline RU/EN NLP triage, money/deadline extraction, calendar event
//!    hint detection, and 4-tone reply drafts.
//! 2) Provider-agnostic OpenAI-compatible / Ollama / Gemini request & response helpers (no sockets
//!    in `engine`, keeping layer purity intact).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriageCategory {
    Priority,
    Action,
    Finance,
    Updates,
    Newsletters,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplyTone {
    Business,
    Friendly,
    Brief,
    PoliteDecline,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventSuggestion {
    pub title: String,
    pub raw_when: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailAnalysis {
    pub category: TriageCategory,
    pub summary: String,
    pub amounts: Vec<String>,
    pub deadlines: Vec<String>,
    pub event_suggestion: Option<EventSuggestion>,
}

/// Fast synchronous offline RU/EN email analysis (zero API keys, zero network).
pub fn analyze_offline(subject: &str, body_text: &str, has_unsubscribe: bool, is_ru: bool) -> EmailAnalysis {
    let full = format!("{subject}\n{body_text}");
    let lower = full.to_lowercase();

    let is_finance = ["счёт", "счет", "оплат", "квитанц", "чек", "invoice", "receipt", "billing", "payment", "руб", "₽", "usd", "eur"]
        .iter()
        .any(|kw| lower.contains(kw));
    let is_action = ["срочно", "urgent", "asap", "дедлайн", "deadline", "до завтра", "согласов", "подтверд", "проверь", "please review", "approve", "action required"]
        .iter()
        .any(|kw| lower.contains(kw));
    let is_newsletter = has_unsubscribe
        || ["дайджест", "рассылк", "подборка", "digest", "weekly", "newsletter", "unsubscribe", "отписаться", "скидк", "промокод"]
            .iter()
            .any(|kw| lower.contains(kw));
    let is_update = ["github", "ci build", "notification", "уведомлен", "сборка", "security alert", "заказ #", "tracking", "рейс", "билет"]
        .iter()
        .any(|kw| lower.contains(kw));

    let category = if is_finance {
        TriageCategory::Finance
    } else if is_action {
        TriageCategory::Action
    } else if is_newsletter {
        TriageCategory::Newsletters
    } else if is_update {
        TriageCategory::Updates
    } else {
        TriageCategory::Priority
    };

    let summary = body_text
        .lines()
        .map(str::trim)
        .filter(|l| l.len() >= 12)
        .take(2)
        .collect::<Vec<_>>()
        .join(" — ");
    let summary = if summary.is_empty() {
        subject.trim().to_string()
    } else {
        summary.chars().take(240).collect()
    };

    let mut deadlines = Vec::new();
    for marker in ["до завтра", "до сегодня", "до пятниц", "в субботу", "в воскресенье", "by tomorrow", "by friday", "on saturday"] {
        if lower.contains(marker) {
            deadlines.push(marker.to_string());
        }
    }

    let event_suggestion = if let Some(when) = detect_event_phrase(&lower) {
        Some(EventSuggestion {
            title: if subject.trim().is_empty() {
                if is_ru { "Событие из письма".to_string() } else { "Event from email".to_string() }
            } else {
                subject.trim().chars().take(80).collect()
            },
            raw_when: when,
        })
    } else {
        None
    };

    EmailAnalysis { category, summary, amounts: extract_amounts(&full), deadlines, event_suggestion }
}

fn detect_event_phrase(lower: &str) -> Option<String> {
    const TRIGGERS: &[&str] = &[
        "в понедельник", "во вторник", "в среду", "в четверг", "в пятницу", "в субботу", "в воскресенье",
        "завтра в ", "сегодня в ", "встреча ", "созвон ", "записаны на ", "приём ",
        "tomorrow at ", "meeting at ", "appointment ",
    ];
    for t in TRIGGERS {
        if let Some(idx) = lower.find(t) {
            let slice: String = lower[idx..].chars().take(36).collect();
            return Some(slice.trim().to_string());
        }
    }
    None
}

fn extract_amounts(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for tok in text.split_whitespace() {
        let clean = tok.trim_matches(|c: char| ",.;:()[]".contains(c));
        if (clean.contains('₽') || clean.contains('$') || clean.contains('€')) && clean.chars().any(|c| c.is_ascii_digit()) {
            out.push(clean.to_string());
            if out.len() >= 4 {
                break;
            }
        }
    }
    out
}

/// Generates a quick offline reply draft in the requested tone.
pub fn draft_reply(tone: ReplyTone, sender_name: &str, is_ru: bool) -> String {
    let name = sender_name.trim();
    let hi = if name.is_empty() {
        if is_ru { "Здравствуйте!".to_string() } else { "Hello,".to_string() }
    } else if is_ru {
        format!("Здравствуйте, {name}!")
    } else {
        format!("Hi {name},")
    };
    match (tone, is_ru) {
        (ReplyTone::Business, true) => format!("{hi}\n\nБлагодарю за письмо. Изучил информацию и скоро вернусь с ответом.\n\nС уважением,"),
        (ReplyTone::Friendly, true) => format!("{hi}\n\nСпасибо, получил! Всё посмотрел, напишу подробнее чуть позже."),
        (ReplyTone::Brief, true) => "Принято, спасибо!".to_string(),
        (ReplyTone::PoliteDecline, true) => format!("{hi}\n\nСпасибо за предложение, но сейчас не смогу принять участие. Будем на связи!"),
        (ReplyTone::Business, false) => format!("{hi}\n\nThank you for your message. I will review it and get back to you shortly.\n\nBest regards,"),
        (ReplyTone::Friendly, false) => format!("{hi}\n\nThanks for reaching out! Got it — I'll follow up soon."),
        (ReplyTone::Brief, false) => "Received, thank you!".to_string(),
        (ReplyTone::PoliteDecline, false) => format!("{hi}\n\nThank you for the invitation, unfortunately I won't be able to make it this time."),
    }
}

/// Builds an OpenAI-compatible `/v1/chat/completions` JSON body (works with Ollama, OpenAI,
/// DeepSeek, OpenRouter, LM Studio, and local llama.cpp servers).
pub fn chat_completion_request(model: &str, system: &str, user: &str) -> serde_json::Value {
    serde_json::json!({
        "model": model,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user }
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triage_and_event_detection() {
        let a = analyze_offline(
            "День рождения",
            "Завтра в 15:00 идём на праздник. Подарок 3500₽.",
            false,
            true,
        );
        assert_eq!(a.category, TriageCategory::Finance);
        assert_eq!(a.amounts, vec!["3500₽"]);
        assert!(a.event_suggestion.is_some());
    }

    #[test]
    fn drafts_russian_and_english_tones() {
        let ru = draft_reply(ReplyTone::Business, "Анна", true);
        assert!(ru.contains("Здравствуйте, Анна!"));
        let en = draft_reply(ReplyTone::Brief, "", false);
        assert_eq!(en, "Received, thank you!");
    }
}
