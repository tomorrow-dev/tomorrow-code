//! The Telegram gateway of the daemon: each decision of the inbox goes to a chat as a card with
//! three buttons (OK applies the recommendation, Autre choix lists the options or waits for a text
//! reply, Plus tard leaves the decision in the inbox), and the evening summary of the productivity
//! journal goes out once a day. Only the configured chat is heard.

use std::collections::HashMap;
use std::time::Duration;

use reqwest::Client;
use serde_json::{Value, json};
use tmrw_config::TelegramSettings;
use tmrw_web_types::EveningSummary;
use tokio::sync::mpsc;
use tokio::time::sleep;

use super::channels::Logger;

/// The long polling delay Telegram holds `getUpdates` for, in seconds.
const HOLD: u64 = 30;
/// What the gateway waits before asking again after a failure.
const BACKOFF: Duration = Duration::from_secs(10);
/// The updates that wait for the host.
const QUEUE: usize = 32;

/// What a button of a card says, as it travels in `callback_data` (64 bytes at most).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Action {
    /// Apply the recommendation.
    Ok(String),
    /// Choose another answer.
    Other(String),
    /// Leave it in the inbox.
    Later(String),
    /// Option number `.1` of the decision.
    Pick(String, usize),
}

impl Action {
    pub(super) fn parse(data: &str) -> Option<Self> {
        let mut parts = data.splitn(3, ':');
        let (kind, id) = (parts.next()?, parts.next()?.to_owned());
        match kind {
            "ok" => Some(Self::Ok(id)),
            "other" => Some(Self::Other(id)),
            "later" => Some(Self::Later(id)),
            "pick" => Some(Self::Pick(id, parts.next()?.parse().ok()?)),
            _ => None,
        }
    }
}

/// What the chat said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Update {
    /// A button was tapped on the message `message`; `query` is to be acknowledged.
    Tap {
        query: String,
        message: i64,
        action: Action,
    },
    /// A text, in reply to the message `to` when it is one.
    Text { to: Option<i64>, text: String },
}

impl Update {
    /// The update `raw` when it comes from `chat`.
    fn parse(raw: &Value, chat: i64) -> Option<Self> {
        if let Some(query) = raw.get("callback_query") {
            let message = &query["message"];
            if message["chat"]["id"].as_i64()? != chat {
                return None;
            }
            return Some(Self::Tap {
                query: query["id"].as_str()?.to_owned(),
                message: message["message_id"].as_i64()?,
                action: Action::parse(query["data"].as_str()?)?,
            });
        }
        let message = raw.get("message")?;
        if message["chat"]["id"].as_i64()? != chat {
            return None;
        }
        Some(Self::Text {
            to: message["reply_to_message"]["message_id"].as_i64(),
            text: message["text"].as_str()?.to_owned(),
        })
    }
}

/// The label of an option: a string, or the `label` of an object.
pub(super) fn label(option: &Value) -> String {
    option
        .as_str()
        .or_else(|| option["label"].as_str())
        .map_or_else(|| option.to_string(), str::to_owned)
}

fn show(value: &Value) -> String {
    value
        .as_str()
        .or_else(|| value["choice"].as_str())
        .or_else(|| value["text"].as_str())
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// The text of the card of a `decision_request` body, and its buttons.
pub(super) fn card(body: &Value) -> (String, Value) {
    let id = body["id"].as_str().unwrap_or_default();
    let mut text = format!("{}\n{}", show(&body["title"]), show(&body["context"]));
    let recommended = !body["recommended"].is_null();
    if recommended {
        text.push_str(&format!(
            "\n\nRecommandation : {}",
            show(&body["recommended"])
        ));
    }
    if body["reversible"].as_bool() == Some(false) {
        text.push_str("\nIrréversible.");
    }
    let button = |label: &str, action: &str| json!({"text": label, "callback_data": format!("{action}:{id}")});
    let mut row = Vec::new();
    if recommended {
        row.push(button("OK", "ok"));
    }
    row.push(button("Autre choix", "other"));
    row.push(button("Plus tard", "later"));
    (text, json!({"inline_keyboard": [row]}))
}

/// The buttons of the options of a decision, one per row.
pub(super) fn options_keyboard(id: &str, options: &[Value]) -> Value {
    let rows = options
        .iter()
        .enumerate()
        .map(|(index, option)| {
            json!([{"text": label(option), "callback_data": format!("pick:{id}:{index}")}])
        })
        .collect::<Vec<_>>();
    json!({"inline_keyboard": rows})
}

fn duration(secs: u32) -> String {
    match (secs / 3600, secs / 60 % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, minutes) => format!("{hours} h {minutes:02}"),
    }
}

/// The evening summary as a message.
pub(super) fn evening_text(summary: &EveningSummary) -> String {
    if summary.delivered == 0 {
        return "Résumé du soir\nRien de livré sur les dernières 24 h.".to_owned();
    }
    let mut lines = vec![
        "Résumé du soir".to_owned(),
        format!(
            "{} livré(s), dont {} du premier coup",
            summary.delivered, summary.first_try
        ),
    ];
    if let Some(delay) = summary.median_delay_secs {
        lines.push(format!("Délai médian : {}", duration(delay)));
    }
    lines.push(format!(
        "Machine sans rien en cours : {}",
        duration(summary.idle_secs)
    ));
    lines.push(format!(
        "Coût : {},{:02} $",
        summary.cost_cents / 100,
        summary.cost_cents % 100
    ));
    if !summary.models.is_empty() {
        let models = summary
            .models
            .iter()
            .map(|model| format!("{} {}", model.model, model.count))
            .collect::<Vec<_>>();
        lines.push(format!("Modèles : {}", models.join(", ")));
    }
    lines.join("\n")
}

/// The bot: sends the cards and the summary, hears the chat.
pub(super) struct Telegram {
    client: Client,
    api: String,
    chat: i64,
    pub(super) summary_at: Option<u16>,
    log: Logger,
}

impl Telegram {
    /// Starts the polling of the chat; the updates come out of the receiver.
    pub(super) fn start(settings: TelegramSettings, log: Logger) -> (Self, mpsc::Receiver<Update>) {
        let env = std::env::vars().collect::<HashMap<_, _>>();
        let token = tmrw_mcp::expand_vars(&settings.token, &env);
        let gateway = Self {
            client: Client::new(),
            api: format!("https://api.telegram.org/bot{token}"),
            chat: settings.chat,
            summary_at: settings.summary_at,
            log,
        };
        let (sender, updates) = mpsc::channel(QUEUE);
        let poller = Poller {
            client: gateway.client.clone(),
            api: gateway.api.clone(),
            chat: gateway.chat,
            log: gateway.log.clone(),
        };
        tokio::spawn(poller.run(sender));
        (gateway, updates)
    }

    async fn call(&self, method: &str, body: Value) -> Option<Value> {
        let sent = self
            .client
            .post(format!("{}/{method}", self.api))
            .json(&body)
            .send()
            .await;
        let failure = match sent {
            Ok(response) if response.status().is_success() => {
                return response.json::<Value>().await.ok();
            }
            Ok(response) => format!("status {}", response.status()),
            Err(error) => error.without_url().to_string(),
        };
        (self.log)(&format!("[telegram] {method} failed: {failure}"));
        None
    }

    /// Sends a text, with its buttons when there are some. The id of the message sent.
    pub(super) async fn send(&self, text: &str, keyboard: Option<Value>) -> Option<i64> {
        let mut body = json!({"chat_id": self.chat, "text": text});
        if let Some(keyboard) = keyboard {
            body["reply_markup"] = keyboard;
        }
        self.call("sendMessage", body).await?["result"]["message_id"].as_i64()
    }

    /// Replaces the text of `message` and removes its buttons.
    pub(super) async fn edit(&self, message: i64, text: &str) {
        self.call(
            "editMessageText",
            json!({"chat_id": self.chat, "message_id": message, "text": text,
                "reply_markup": {"inline_keyboard": []}}),
        )
        .await;
    }

    pub(super) async fn set_keyboard(&self, message: i64, keyboard: Value) {
        self.call(
            "editMessageReplyMarkup",
            json!({"chat_id": self.chat, "message_id": message, "reply_markup": keyboard}),
        )
        .await;
    }

    pub(super) async fn acknowledge(&self, query: &str, text: &str) {
        self.call(
            "answerCallbackQuery",
            json!({"callback_query_id": query, "text": text}),
        )
        .await;
    }
}

struct Poller {
    client: Client,
    api: String,
    chat: i64,
    log: Logger,
}

impl Poller {
    async fn run(self, updates: mpsc::Sender<Update>) {
        let mut offset = 0_i64;
        loop {
            let fetched = self
                .client
                .post(format!("{}/getUpdates", self.api))
                .timeout(Duration::from_secs(HOLD + 10))
                .json(&json!({
                    "offset": offset,
                    "timeout": HOLD,
                    "allowed_updates": ["message", "callback_query"],
                }))
                .send()
                .await;
            let raw = match fetched {
                Ok(response) if response.status().is_success() => {
                    response.json::<Value>().await.ok()
                }
                Ok(response) => {
                    (self.log)(&format!(
                        "[telegram] getUpdates: status {}",
                        response.status()
                    ));
                    None
                }
                Err(error) => {
                    (self.log)(&format!("[telegram] getUpdates: {}", error.without_url()));
                    None
                }
            };
            let Some(raw) = raw else {
                sleep(BACKOFF).await;
                continue;
            };
            for update in raw["result"].as_array().into_iter().flatten() {
                offset = offset.max(update["update_id"].as_i64().unwrap_or(0) + 1);
                if let Some(update) = Update::parse(update, self.chat)
                    && updates.send(update).await.is_err()
                {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use tmrw_web_types::ModelDelivered;

    use super::*;

    #[test]
    fn a_button_travels_as_its_action_and_the_id() {
        assert_eq!(Action::parse("ok:abc"), Some(Action::Ok("abc".into())));
        assert_eq!(
            Action::parse("later:abc"),
            Some(Action::Later("abc".into()))
        );
        assert_eq!(
            Action::parse("pick:abc:2"),
            Some(Action::Pick("abc".into(), 2))
        );
        assert_eq!(Action::parse("pick:abc"), None);
        assert_eq!(Action::parse("boom:abc"), None);
    }

    #[test]
    fn the_card_offers_ok_only_when_there_is_a_recommendation() {
        let body = json!({"id": "d1", "title": "Quel modèle ?", "context": "projet",
            "recommended": "sonnet", "reversible": false});
        let (text, keyboard) = card(&body);
        assert!(text.contains("Recommandation : sonnet"));
        assert!(text.contains("Irréversible."));
        let row = keyboard["inline_keyboard"][0].as_array().unwrap();
        let data = row
            .iter()
            .map(|b| b["callback_data"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(data, ["ok:d1", "other:d1", "later:d1"]);
        let (_, keyboard) =
            card(&json!({"id": "d1", "title": "t", "context": "c", "recommended": null}));
        assert_eq!(keyboard["inline_keyboard"][0].as_array().unwrap().len(), 2);
    }

    #[test]
    fn the_options_get_a_button_each() {
        let keyboard = options_keyboard("d1", &[json!("a"), json!({"label": "b"})]);
        assert_eq!(keyboard["inline_keyboard"][1][0]["text"], "b");
        assert_eq!(
            keyboard["inline_keyboard"][1][0]["callback_data"],
            "pick:d1:1"
        );
    }

    #[test]
    fn only_the_configured_chat_is_heard() {
        let tap = |chat: i64| {
            json!({"update_id": 1, "callback_query": {"id": "q", "data": "ok:d1",
                "message": {"message_id": 7, "chat": {"id": chat}}}})
        };
        assert_eq!(
            Update::parse(&tap(5), 5),
            Some(Update::Tap {
                query: "q".into(),
                message: 7,
                action: Action::Ok("d1".into())
            })
        );
        assert_eq!(Update::parse(&tap(6), 5), None);
        let reply = json!({"message": {"chat": {"id": 5}, "text": "oui",
            "reply_to_message": {"message_id": 9}}});
        assert_eq!(
            Update::parse(&reply, 5),
            Some(Update::Text {
                to: Some(9),
                text: "oui".into()
            })
        );
    }

    #[test]
    fn the_evening_text_tells_the_day() {
        let summary = EveningSummary {
            delivered: 3,
            first_try: 2,
            median_delay_secs: Some(750),
            idle_secs: 3900,
            cost_cents: 420,
            models: vec![ModelDelivered {
                model: "sonnet".into(),
                count: 3,
            }],
            whats_new: Vec::new(),
            conflicts: Vec::new(),
            in_progress: Vec::new(),
            waiting: Vec::new(),
            decided: Vec::new(),
            saved_secs: 0,
            at: None,
        };
        let text = evening_text(&summary);
        assert!(text.contains("3 livré(s), dont 2 du premier coup"));
        assert!(text.contains("Délai médian : 12 min"));
        assert!(text.contains("1 h 05"));
        assert!(text.contains("Coût : 4,20 $"));
        assert!(text.contains("sonnet 3"));
        let none = EveningSummary {
            delivered: 0,
            ..summary
        };
        assert!(evening_text(&none).contains("Rien de livré"));
    }
}
