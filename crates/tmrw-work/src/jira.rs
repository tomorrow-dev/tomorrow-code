//! Jira Cloud as a source (`tickets.source: jira:<site>/<KEY>`, REST v3): the issues of a project
//! are tickets in their rank, a child of an epic is under it, and the fix version of an issue,
//! else its epic, is its objective. The status category gives the state: done is delivered, in
//! progress is in progress. The token is `email:api-token`, from the keyring (`jira`), then
//! `JIRA_EMAIL` and `JIRA_API_TOKEN`, read at each use and never kept.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::github::parse_time;
use crate::tracker::{Endpoint, is_summary, summary_body, untrusted};
use crate::{
    Error, Keyring, NewTicket, Objective, Snapshot, Ticket, TicketEdit, TicketRef, TicketSource,
    TicketState,
};

const FIELDS: [&str; 10] = [
    "summary",
    "status",
    "parent",
    "fixVersions",
    "assignee",
    "labels",
    "description",
    "issuetype",
    "resolutiondate",
    "updated",
];

/// The issues of one Jira project.
pub struct JiraSource {
    id: String,
    base: String,
    project: String,
    endpoint: Endpoint,
    keys: Arc<dyn Keyring>,
    /// The keys in their rank at the last snapshot, and the epics by their summary.
    order: Vec<String>,
    epics: HashMap<String, String>,
    versions: Vec<String>,
}

impl JiraSource {
    /// `site/KEY`: the project `KEY` of `site` (`acme.atlassian.net`, or a whole URL).
    pub fn new(setting: &str, keys: Arc<dyn Keyring>) -> Self {
        let (site, project) = setting.rsplit_once('/').unwrap_or((setting, ""));
        let base = match site.starts_with("http") {
            true => site.trim_end_matches('/').to_owned(),
            false => format!("https://{site}"),
        };
        Self {
            id: format!("jira:{setting}"),
            base,
            project: project.to_owned(),
            endpoint: Endpoint::new("jira"),
            keys,
            order: Vec::new(),
            epics: HashMap::new(),
            versions: Vec::new(),
        }
    }

    fn credentials(&self) -> Result<(String, String), Error> {
        let pair = self.keys.token("jira").or_else(|| {
            let email = std::env::var("JIRA_EMAIL").ok()?;
            let token = std::env::var("JIRA_API_TOKEN").ok()?;
            Some(format!("{email}:{token}"))
        });
        pair.as_deref()
            .and_then(|pair| pair.split_once(':'))
            .map(|(email, token)| (email.to_owned(), token.to_owned()))
            .ok_or_else(|| self.endpoint.fail("no token: connect Jira first"))
    }

    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, Error> {
        let (email, token) = self.credentials()?;
        let mut request = self
            .endpoint
            .http()
            .request(method, format!("{}{path}", self.base))
            .basic_auth(email, Some(token));
        if let Some(body) = body {
            request = request.json(&body);
        }
        self.endpoint.send(request).await
    }

    fn key(ticket: &TicketRef) -> &str {
        ticket.as_str()
    }

    /// The fields that put an issue under the goal `name`: a fix version, an epic, else a fix
    /// version made for it.
    async fn goal(&mut self, name: &str) -> Result<Value, Error> {
        if self.versions.is_empty() && self.epics.is_empty() {
            self.snapshot().await?;
        }
        if let Some(epic) = self.epics.get(name) {
            return Ok(json!({ "parent": { "key": epic } }));
        }
        if !self.versions.iter().any(|version| version == name) {
            let body = json!({ "name": name, "project": self.project });
            self.call(reqwest::Method::POST, "/rest/api/3/version", Some(body))
                .await?;
            self.versions.push(name.to_owned());
        }
        Ok(json!({ "fixVersions": [{ "name": name }] }))
    }

    async fn edit(&self, key: &str, fields: Value) -> Result<(), Error> {
        let path = format!("/rest/api/3/issue/{key}");
        self.call(
            reqwest::Method::PUT,
            &path,
            Some(json!({ "fields": fields })),
        )
        .await
        .map(drop)
    }

    /// Ranks `key` right after, or right before, `other`.
    async fn rank(&self, key: &str, other: &str, after: bool) -> Result<(), Error> {
        let side = if after {
            "rankAfterIssue"
        } else {
            "rankBeforeIssue"
        };
        let body = json!({ "issues": [key], side: other });
        self.call(
            reqwest::Method::PUT,
            "/rest/agile/1.0/issue/rank",
            Some(body),
        )
        .await
        .map(drop)
    }
}

/// The text of a description in the Atlassian document format.
fn plain(document: &Value) -> String {
    match document {
        Value::String(text) => text.clone(),
        Value::Object(node) => {
            let own = node.get("text").and_then(Value::as_str).unwrap_or_default();
            let children: Vec<String> = node
                .get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(plain)
                .collect();
            let joiner = if node.get("type").and_then(Value::as_str) == Some("doc") {
                "\n"
            } else {
                ""
            };
            format!("{own}{}", children.join(joiner))
        }
        _ => String::new(),
    }
}

fn is_epic(fields: &Value) -> bool {
    fields["issuetype"]["name"] == "Epic" || fields["issuetype"]["hierarchyLevel"] == 1
}

/// The snapshot of the issues (in their rank) and versions of a project.
fn read(base: &str, issues: &[Value], versions: &[Value]) -> Snapshot {
    let mut objectives: Vec<Objective> = versions
        .iter()
        .filter(|version| version["archived"] != true)
        .filter_map(|version| {
            let objective = Objective::new(version["name"].as_str()?);
            Some(match version["releaseDate"].as_str().and_then(parse_time) {
                Some(due) => objective.due_on(due),
                None => objective,
            })
        })
        .collect();
    objectives.extend(issues.iter().filter_map(|issue| {
        let fields = &issue["fields"];
        is_epic(fields).then(|| Objective::new(fields["summary"].as_str().unwrap_or_default()))
    }));
    let tickets = issues
        .iter()
        .filter_map(|issue| ticket(base, issue))
        .collect();
    Snapshot::new(objectives, tickets)
}

fn ticket(base: &str, issue: &Value) -> Option<Ticket> {
    let key = issue["key"].as_str()?;
    let fields = &issue["fields"];
    let state = match fields["status"]["statusCategory"]["key"].as_str() {
        Some("done") => TicketState::Delivered,
        Some("indeterminate") => TicketState::Working,
        _ => TicketState::Todo,
    };
    let mut ticket = Ticket::new(TicketRef::key(key)?, fields["summary"].as_str()?, state)
        .assigned_to(
            fields["assignee"]["displayName"]
                .as_str()
                .map(str::to_owned),
        )
        .labelled(
            fields["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|label| label.as_str().map(str::to_owned))
                .collect(),
        )
        .at_url(format!("{base}/browse/{key}"));
    let parent = &fields["parent"];
    let goal = fields["fixVersions"][0]["name"].as_str().or_else(|| {
        is_epic(&parent["fields"])
            .then(|| parent["fields"]["summary"].as_str())
            .flatten()
    });
    if let Some(goal) = goal {
        ticket = ticket.in_objective(goal);
    }
    if let Some(parent) = parent["key"].as_str().and_then(TicketRef::key) {
        ticket = ticket.under(parent);
    }
    if let (TicketState::Delivered, Some(at)) = (
        state,
        fields["resolutiondate"].as_str().and_then(parse_time),
    ) {
        ticket = ticket.delivered_on(at);
    }
    Some(ticket.with_untrusted_body(untrusted(plain(&fields["description"]))))
}

impl TicketSource for JiraSource {
    fn id(&self) -> &str {
        &self.id
    }

    async fn snapshot(&mut self) -> Result<Snapshot, Error> {
        let mut issues = Vec::new();
        let mut token = Value::Null;
        loop {
            let mut body = json!({
                "jql": format!("project = \"{}\" ORDER BY Rank ASC", self.project),
                "fields": FIELDS,
                "maxResults": 100,
            });
            if !token.is_null() {
                body["nextPageToken"] = token.clone();
            }
            let page = self
                .call(reqwest::Method::POST, "/rest/api/3/search/jql", Some(body))
                .await?;
            issues.extend(page["issues"].as_array().cloned().unwrap_or_default());
            match page["nextPageToken"].as_str() {
                Some(next) if page["isLast"] != true => token = json!(next),
                _ => break,
            }
        }
        let path = format!("/rest/api/3/project/{}/versions", self.project);
        let versions = self.call(reqwest::Method::GET, &path, None).await?;
        let versions = versions.as_array().cloned().unwrap_or_default();
        self.order = issues
            .iter()
            .filter_map(|issue| issue["key"].as_str().map(str::to_owned))
            .collect();
        self.epics = issues
            .iter()
            .filter(|issue| is_epic(&issue["fields"]))
            .filter_map(|issue| {
                let summary = issue["fields"]["summary"].as_str()?;
                Some((summary.to_owned(), issue["key"].as_str()?.to_owned()))
            })
            .collect();
        self.versions = versions
            .iter()
            .filter_map(|version| version["name"].as_str().map(str::to_owned))
            .collect();
        Ok(read(&self.base, &issues, &versions))
    }

    async fn create(&mut self, ticket: NewTicket) -> Result<TicketRef, Error> {
        let mut fields = json!({
            "project": { "key": self.project },
            "summary": ticket.title.trim(),
            "issuetype": { "name": "Task" },
        });
        if let Some(goal) = &ticket.objective
            && let Value::Object(goal) = self.goal(goal).await?
        {
            fields
                .as_object_mut()
                .into_iter()
                .for_each(|f| f.extend(goal.clone()));
        }
        if let Some(parent) = &ticket.parent {
            fields["parent"] = json!({ "key": Self::key(parent) });
        }
        let made = self
            .call(
                reqwest::Method::POST,
                "/rest/api/3/issue",
                Some(json!({ "fields": fields })),
            )
            .await?;
        made["key"]
            .as_str()
            .and_then(TicketRef::key)
            .ok_or_else(|| self.endpoint.fail("the created issue has no key"))
    }

    /// Follows the first transition of the issue to a status of the category `state` stands for.
    async fn set_state(&mut self, ticket: &TicketRef, state: TicketState) -> Result<(), Error> {
        let category = match state {
            TicketState::Delivered => "done",
            TicketState::Working | TicketState::Waiting | TicketState::Paused => "indeterminate",
            TicketState::Todo => "new",
        };
        let path = format!("/rest/api/3/issue/{}/transitions", Self::key(ticket));
        let offered = self.call(reqwest::Method::GET, &path, None).await?;
        let transition = offered["transitions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t["to"]["statusCategory"]["key"] == category)
            .and_then(|t| t["id"].as_str())
            .ok_or_else(|| {
                self.endpoint
                    .fail(format!("{ticket} has no transition to {category}"))
            })?;
        let body = json!({ "transition": { "id": transition } });
        self.call(reqwest::Method::POST, &path, Some(body))
            .await
            .map(drop)
    }

    async fn update(&mut self, ticket: &TicketRef, edit: TicketEdit) -> Result<(), Error> {
        if let Some(state) = edit.state {
            self.set_state(ticket, state).await?;
        }
        let mut fields = json!({});
        if let Some(title) = edit.title {
            fields["summary"] = json!(title.trim());
        }
        match edit.objective {
            Some(Some(goal)) => {
                if let Value::Object(goal) = self.goal(&goal).await? {
                    fields
                        .as_object_mut()
                        .into_iter()
                        .for_each(|f| f.extend(goal.clone()));
                }
            }
            Some(None) => fields["fixVersions"] = json!([]),
            None => {}
        }
        if fields.as_object().is_none_or(serde_json::Map::is_empty) {
            return Ok(());
        }
        self.edit(Self::key(ticket), fields).await
    }

    /// The first ticket of `order` goes before the earliest of them, each next one after the one
    /// before it: the others keep their ranks.
    async fn reorder(&mut self, order: &[TicketRef]) -> Result<(), Error> {
        if self.order.is_empty() {
            self.snapshot().await?;
        }
        let earliest = self
            .order
            .iter()
            .find(|key| order.iter().any(|ticket| ticket.as_str() == key.as_str()))
            .cloned();
        let Some(first) = order.first() else {
            return Ok(());
        };
        if let Some(earliest) = earliest.filter(|key| key != first.as_str()) {
            self.rank(first.as_str(), &earliest, false).await?;
        }
        for pair in order.windows(2) {
            self.rank(pair[1].as_str(), pair[0].as_str(), true).await?;
        }
        self.order.clear();
        Ok(())
    }

    async fn assign(&mut self, ticket: &TicketRef, assignee: Option<&str>) -> Result<(), Error> {
        let account = match assignee {
            Some(name) => {
                let query: String = name
                    .bytes()
                    .map(|b| match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => {
                            (b as char).to_string()
                        }
                        _ => format!("%{b:02X}"),
                    })
                    .collect();
                let path = format!("/rest/api/3/user/search?query={query}");
                let found = self.call(reqwest::Method::GET, &path, None).await?;
                let id = found[0]["accountId"]
                    .as_str()
                    .ok_or_else(|| self.endpoint.fail(format!("no user {name}")))?;
                json!(id)
            }
            None => Value::Null,
        };
        let path = format!("/rest/api/3/issue/{}/assignee", Self::key(ticket));
        self.call(
            reqwest::Method::PUT,
            &path,
            Some(json!({ "accountId": account })),
        )
        .await
        .map(drop)
    }

    async fn report(&mut self, ticket: &TicketRef, summary: &str) -> Result<(), Error> {
        let path = format!("/rest/api/3/issue/{}/comment", Self::key(ticket));
        let comments = self
            .call(
                reqwest::Method::GET,
                &format!("{path}?maxResults=100"),
                None,
            )
            .await?;
        let body = json!({ "body": document(&summary_body(summary)) });
        match mine(&comments["comments"]) {
            Some(id) => {
                self.call(reqwest::Method::PUT, &format!("{path}/{id}"), Some(body))
                    .await?
            }
            None => self.call(reqwest::Method::POST, &path, Some(body)).await?,
        };
        Ok(())
    }
}

/// `text` in the Atlassian document format, a paragraph per line.
fn document(text: &str) -> Value {
    let paragraphs: Vec<Value> = text
        .lines()
        .map(|line| match line.is_empty() {
            true => json!({ "type": "paragraph", "content": [] }),
            false => json!({ "type": "paragraph", "content": [{ "type": "text", "text": line }] }),
        })
        .collect();
    json!({ "type": "doc", "version": 1, "content": paragraphs })
}

/// The id of the summary comment tmrw wrote among `comments`.
fn mine(comments: &Value) -> Option<String> {
    comments.as_array()?.iter().find_map(|comment| {
        is_summary(&plain(&comment["body"])).then(|| comment["id"].as_str().map(str::to_owned))?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_comment_reads_back_through_its_document() {
        let comments = json!([
            { "id": "10", "body": document("Looks good") },
            { "id": "11", "body": document(&summary_body("en cours\ncritères 1/3")) },
        ]);
        assert_eq!(mine(&comments).as_deref(), Some("11"));
        assert_eq!(mine(&json!([{ "id": "10", "body": document("hi") }])), None);
    }

    #[test]
    fn issues_read_in_their_rank_under_their_version_or_epic() {
        let epic = json!({ "key": "ENG-1", "fields": {
            "summary": "Billing", "issuetype": { "name": "Epic" },
            "status": { "statusCategory": { "key": "indeterminate" } },
        } });
        let issues = [
            epic.clone(),
            json!({ "key": "ENG-2", "fields": {
                "summary": "Invoice", "issuetype": { "name": "Task" },
                "status": { "statusCategory": { "key": "done" } },
                "resolutiondate": "2026-12-01T10:00:00.000+0000",
                "parent": epic,
                "description": { "type": "doc", "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Send it" }] },
                ] },
            } }),
            json!({ "key": "ENG-3", "fields": {
                "summary": "Export", "issuetype": { "name": "Task" },
                "status": { "statusCategory": { "key": "new" } },
                "fixVersions": [{ "name": "1.2" }],
            } }),
        ];
        let versions = [json!({ "name": "1.2", "releaseDate": "2026-12-20" })];
        let snapshot = read("https://acme.atlassian.net", &issues, &versions);
        let names: Vec<&str> = snapshot.objectives().iter().map(Objective::name).collect();
        assert_eq!(names, ["1.2", "Billing"]);
        let tickets = snapshot.tickets();
        assert_eq!(tickets[0].state(), TicketState::Working);
        assert_eq!(tickets[1].state(), TicketState::Delivered);
        assert_eq!(tickets[1].objective(), Some("Billing"));
        assert_eq!(tickets[1].parent().map(TicketRef::as_str), Some("ENG-1"));
        assert_eq!(tickets[1].untrusted_body(), Some("Send it"));
        assert_eq!(
            tickets[1].url(),
            Some("https://acme.atlassian.net/browse/ENG-2")
        );
        assert_eq!(tickets[2].objective(), Some("1.2"));
        assert_eq!(tickets[2].state(), TicketState::Todo);
    }
}
