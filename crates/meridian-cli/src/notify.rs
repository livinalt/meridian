use std::process::Command;

use meridian_core::{ControlPlaneState, NotificationSettings};
use serde_json::json;

use crate::stellar_rpc::current_unix_secs;

/// Dispatches an alert across all enabled & configured channels in `ControlPlaneState`
/// and records an in-app notification when `in_app_enabled` is true.
pub fn dispatch_notification(
    state: &mut ControlPlaneState,
    category: &str,
    title: &str,
    message: &str,
) -> Vec<String> {
    let settings = state.notification_settings().clone();
    let mut delivered = Vec::new();

    if settings.in_app_enabled {
        delivered.push("in_app".to_string());
    }

    if settings.telegram_enabled {
        if let (Some(token), Some(chat_id)) = (
            settings.telegram_bot_token.as_deref(),
            settings.telegram_chat_id.as_deref(),
        ) {
            if !token.trim().is_empty() && !chat_id.trim().is_empty() {
                let text = format!("[Meridian] {title}\n{message}");
                if send_telegram_message(token.trim(), chat_id.trim(), &text).is_ok() {
                    delivered.push("telegram".to_string());
                }
            }
        }
    }

    if settings.whatsapp_enabled {
        if let Some(webhook) = settings.whatsapp_webhook_url.as_deref() {
            if !webhook.trim().is_empty() {
                let payload = json!({
                    "channel": "whatsapp",
                    "to": settings.whatsapp_number,
                    "title": title,
                    "message": message,
                });
                if post_webhook(webhook.trim(), &payload).is_ok() {
                    delivered.push("whatsapp".to_string());
                }
            }
        }
    }

    if settings.email_enabled {
        if let Some(webhook) = settings.email_webhook_url.as_deref() {
            if !webhook.trim().is_empty() {
                let payload = json!({
                    "channel": "email",
                    "to": settings.email_address,
                    "subject": format!("[Meridian] {title}"),
                    "text": message,
                });
                if post_webhook(webhook.trim(), &payload).is_ok() {
                    delivered.push("email".to_string());
                }
            }
        }
    }

    if settings.in_app_enabled || !delivered.is_empty() {
        state.push_notification(
            current_unix_secs(),
            title,
            message,
            category,
            delivered.clone(),
        );
    }

    delivered
}

pub fn should_notify(settings: &NotificationSettings, category: &str) -> bool {
    match category {
        "opportunity" => settings.notify_on_opportunity,
        "trade" => settings.notify_on_trade,
        "safety" => settings.notify_on_kill_switch,
        _ => true,
    }
}

fn send_telegram_message(bot_token: &str, chat_id: &str, text: &str) -> Result<(), String> {
    let url = format!("https://api.telegram.org/bot{bot_token}/sendMessage");
    let body = json!({
        "chat_id": chat_id,
        "text": text,
    });
    post_webhook(&url, &body)
}

fn post_webhook(url: &str, body: &serde_json::Value) -> Result<(), String> {
    let payload = serde_json::to_string(body).map_err(|e| e.to_string())?;
    let output = Command::new("curl")
        .args([
            "-sS",
            "--fail",
            "--max-time",
            "8",
            "-H",
            "Content-Type: application/json",
            "-d",
            &payload,
            url,
        ])
        .output()
        .map_err(|e| format!("failed to invoke curl: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("webhook POST failed: {stderr}"));
    }
    Ok(())
}
