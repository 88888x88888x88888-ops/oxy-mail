// SPDX-FileCopyrightText: 88
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Google Calendar API v3 types, OAuth2 scope, and request builders for two-way sync in Oxy-Mail.

use serde::{Deserialize, Serialize};

pub const CALENDAR_EVENTS_SCOPE: &str = "https://www.googleapis.com/auth/calendar.events";
pub const CALENDAR_LIST_URL: &str = "https://www.googleapis.com/calendar/v3/users/me/calendarList";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GCalDateTime {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GCalEvent {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub location: String,
    pub start: GCalDateTime,
    pub end: GCalDateTime,
    #[serde(default)]
    pub status: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GCalEventsResponse {
    #[serde(default)]
    pub items: Vec<GCalEvent>,
    #[serde(default, rename = "nextPageToken")]
    pub next_page_token: Option<String>,
    #[serde(default, rename = "nextSyncToken")]
    pub next_sync_token: Option<String>,
}

pub fn events_list_url(calendar_id: &str, time_min_rfc3339: &str) -> String {
    let encoded_cal = calendar_id.replace('@', "%40").replace(' ', "%20");
    format!(
        "https://www.googleapis.com/calendar/v3/calendars/{encoded_cal}/events?singleEvents=true&orderBy=startTime&timeMin={time_min_rfc3339}"
    )
}

pub fn event_insert_url(calendar_id: &str) -> String {
    let encoded_cal = calendar_id.replace('@', "%40").replace(' ', "%20");
    format!("https://www.googleapis.com/calendar/v3/calendars/{encoded_cal}/events")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_primary_and_email_urls() {
        assert_eq!(
            event_insert_url("primary"),
            "https://www.googleapis.com/calendar/v3/calendars/primary/events"
        );
        assert!(events_list_url("me@gmail.com", "2026-12-25T00:00:00Z").contains("me%40gmail.com"));
    }
}
