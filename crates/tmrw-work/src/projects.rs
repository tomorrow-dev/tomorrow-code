//! GitHub Projects v2 as a source (`tickets.source: github-project:<owner>/<number>`, GraphQL):
//! the items of a board are tickets in its order, its Status field gives their state, and the
//! iteration of an item, else the milestone of its issue, is its objective. An issue is
//! `owner/repo#n`, a draft is its item id. A new ticket is a draft of the board. The token comes
//! from the keyring (`github`), then `gh auth token` and `GH_TOKEN`, read at each use.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::github::{Client, parse_time};
use crate::tracker::{Endpoint, state_named, untrusted};
use crate::{
    Error, Keyring, NewTicket, Objective, Snapshot, Ticket, TicketEdit, TicketRef, TicketSource,
    TicketState,
};

const API: &str = "https://api.github.com/graphql";

const SNAPSHOT: &str = "query($owner: String!, $number: Int!, $after: String) {
  repositoryOwner(login: $owner) { ... on ProjectV2Owner { projectV2(number: $number) {
    id
    fields(first: 50) { nodes {
      ... on ProjectV2SingleSelectField { id name options { id name } }
      ... on ProjectV2IterationField { id name configuration {
        iterations { id title startDate duration }
        completedIterations { id title startDate duration }
      } }
    } }
    items(first: 100, after: $after) {
      pageInfo { hasNextPage endCursor }
      nodes {
        id
        fieldValues(first: 30) { nodes {
          ... on ProjectV2ItemFieldSingleSelectValue { name field { ... on ProjectV2FieldCommon { name } } }
          ... on ProjectV2ItemFieldIterationValue { title field { ... on ProjectV2FieldCommon { name } } }
        } }
        content {
          __typename
          ... on DraftIssue { id title body }
          ... on Issue {
            id number title body url state closedAt
            repository { nameWithOwner }
            milestone { title dueOn }
            assignees(first: 1) { nodes { login } }
            labels(first: 20) { nodes { name } }
            parent { number repository { nameWithOwner } }
          }
        }
      }
    }
  } } }
}";

/// One board of a user or an organisation.
pub struct GithubProjectSource {
    id: String,
    owner: String,
    number: i64,
    api: String,
    endpoint: Endpoint,
    keys: Arc<dyn Keyring>,
    board: Option<Board>,
}

/// What a write needs of the board, from the last snapshot.
#[derive(Default)]
struct Board {
    id: String,
    /// The Status field and its options `(id, name)`.
    status: Option<(String, Vec<(String, String)>)>,
    /// The iteration field and its iterations by title.
    iterations: Option<(String, HashMap<String, String>)>,
    /// Each ticket: its item id, its content id and whether it is a draft.
    items: HashMap<String, (String, String, bool)>,
    /// The tickets in the order of the board.
    order: Vec<String>,
}

impl GithubProjectSource {
    /// `owner/number`: the board `number` of `owner`.
    pub fn new(setting: &str, keys: Arc<dyn Keyring>) -> Self {
        Self::at(API, setting, keys)
    }

    pub fn at(api: impl Into<String>, setting: &str, keys: Arc<dyn Keyring>) -> Self {
        let (owner, number) = setting.rsplit_once('/').unwrap_or((setting, ""));
        Self {
            id: format!("github-project:{setting}"),
            owner: owner.to_owned(),
            number: number.parse().unwrap_or_default(),
            api: api.into(),
            endpoint: Endpoint::new("github project"),
            keys,
            board: None,
        }
    }

    async fn query(&self, query: &str, variables: Value) -> Result<Value, Error> {
        let token = match self.keys.token("github") {
            Some(token) => Some(token),
            None => Client::token().await,
        }
        .ok_or_else(|| self.endpoint.fail("no token: connect GitHub first"))?;
        let auth = format!("Bearer {token}");
        self.endpoint
            .graphql(&self.api, &auth, query, variables)
            .await
    }

    async fn board(&mut self) -> Result<&Board, Error> {
        if self.board.is_none() {
            self.snapshot().await?;
        }
        self.board
            .as_ref()
            .ok_or_else(|| self.endpoint.fail("the board is unknown"))
    }

    async fn item(&mut self, ticket: &TicketRef) -> Result<(String, String, bool), Error> {
        self.board()
            .await?
            .items
            .get(ticket.as_str())
            .cloned()
            .ok_or_else(|| Error::UnknownTicket(ticket.to_string()))
    }

    async fn set_field(&self, item: &str, field: &str, value: Value) -> Result<(), Error> {
        let board = self
            .board
            .as_ref()
            .map(|b| b.id.clone())
            .unwrap_or_default();
        self.query(
            "mutation($project: ID!, $item: ID!, $field: ID!, $value: ProjectV2FieldValue!) { updateProjectV2ItemFieldValue(input: { projectId: $project, itemId: $item, fieldId: $field, value: $value }) { clientMutationId } }",
            json!({ "project": board, "item": item, "field": field, "value": value }),
        )
        .await
        .map(drop)
    }

    /// Puts the item under the iteration `goal`, or out of any.
    async fn set_goal(&mut self, item: &str, goal: Option<&str>) -> Result<(), Error> {
        let board = self.board().await?;
        let Some((field, iterations)) = board.iterations.clone() else {
            return Err(self.endpoint.fail("the board has no iteration field"));
        };
        let project = board.id.clone();
        match goal {
            Some(goal) => {
                let iteration = iterations
                    .get(goal)
                    .ok_or_else(|| self.endpoint.fail(format!("no iteration {goal}")))?;
                self.set_field(item, &field, json!({ "iterationId": iteration }))
                    .await
            }
            None => self
                .query(
                    "mutation($project: ID!, $item: ID!, $field: ID!) { clearProjectV2ItemFieldValue(input: { projectId: $project, itemId: $item, fieldId: $field }) { clientMutationId } }",
                    json!({ "project": project, "item": item, "field": field }),
                )
                .await
                .map(drop),
        }
    }
}

/// The value an item holds for the field named `field`.
fn value_of<'a>(item: &'a Value, field: &str, key: &str) -> Option<&'a str> {
    item["fieldValues"]["nodes"]
        .as_array()?
        .iter()
        .find(|value| value["field"]["name"] == field && value[key].is_string())
        .and_then(|value| value[key].as_str())
}

/// The snapshot of the pages of one board, and what a write needs of it.
fn read(pages: &[Value]) -> Option<(Snapshot, Board)> {
    let first = pages.first()?;
    let mut board = Board {
        id: first["id"].as_str()?.to_owned(),
        ..Board::default()
    };
    let mut objectives = Vec::new();
    let mut iteration_field = None;
    for field in first["fields"]["nodes"].as_array().into_iter().flatten() {
        let (Some(id), Some(name)) = (field["id"].as_str(), field["name"].as_str()) else {
            continue;
        };
        if name == "Status" && field["options"].is_array() {
            let options = field["options"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|o| {
                    Some((o["id"].as_str()?.to_owned(), o["name"].as_str()?.to_owned()))
                })
                .collect();
            board.status = Some((id.to_owned(), options));
        }
        let configuration = &field["configuration"];
        if configuration.is_object() && iteration_field.is_none() {
            iteration_field = Some(name.to_owned());
            let mut iterations = HashMap::new();
            let all = ["completedIterations", "iterations"]
                .into_iter()
                .flat_map(|key| configuration[key].as_array().cloned().unwrap_or_default());
            for iteration in all {
                let (Some(iteration_id), Some(title)) =
                    (iteration["id"].as_str(), iteration["title"].as_str())
                else {
                    continue;
                };
                iterations.insert(title.to_owned(), iteration_id.to_owned());
                let objective = Objective::new(title);
                let start = iteration["startDate"].as_str().and_then(parse_time);
                let days = iteration["duration"].as_i64().unwrap_or_default();
                objectives.push(match start {
                    Some(start) => objective.due_on(start + days * 86_400_000),
                    None => objective,
                });
            }
            board.iterations = Some((id.to_owned(), iterations));
        }
    }
    let mut milestones: Vec<Objective> = Vec::new();
    let mut tickets = Vec::new();
    for item in pages.iter().flat_map(|page| {
        page["items"]["nodes"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }) {
        let content = &item["content"];
        let draft = content["__typename"] == "DraftIssue";
        let reference = match content["repository"]["nameWithOwner"].as_str() {
            Some(repo) => TicketRef::key(&format!("{repo}#{}", content["number"].as_u64()?)),
            None if draft => TicketRef::key(item["id"].as_str()?),
            None => None,
        };
        let (Some(reference), Some(item_id), Some(content_id), Some(title)) = (
            reference,
            item["id"].as_str(),
            content["id"].as_str(),
            content["title"].as_str(),
        ) else {
            continue;
        };
        let closed = content["state"] == "CLOSED";
        let state = match value_of(&item, "Status", "name") {
            Some(status) => state_named(status),
            None if closed => TicketState::Delivered,
            None => TicketState::Todo,
        };
        let mut ticket = Ticket::new(reference.clone(), title, state)
            .assigned_to(
                content["assignees"]["nodes"][0]["login"]
                    .as_str()
                    .map(str::to_owned),
            )
            .labelled(
                content["labels"]["nodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| l["name"].as_str().map(str::to_owned))
                    .collect(),
            );
        let milestone = &content["milestone"];
        if let Some(name) = milestone["title"].as_str()
            && !milestones.iter().any(|m| m.name() == name)
        {
            let objective = Objective::new(name);
            milestones.push(match milestone["dueOn"].as_str().and_then(parse_time) {
                Some(due) => objective.due_on(due),
                None => objective,
            });
        }
        let iteration = iteration_field
            .as_deref()
            .and_then(|field| value_of(&item, field, "title"));
        if let Some(goal) = iteration.or(milestone["title"].as_str()) {
            ticket = ticket.in_objective(goal);
        }
        let parent = &content["parent"];
        if let (Some(repo), Some(number)) = (
            parent["repository"]["nameWithOwner"].as_str(),
            parent["number"].as_u64(),
        ) && let Some(parent) = TicketRef::key(&format!("{repo}#{number}"))
        {
            ticket = ticket.under(parent);
        }
        if let Some(url) = content["url"].as_str() {
            ticket = ticket.at_url(url);
        }
        if let (TicketState::Delivered, Some(at)) =
            (state, content["closedAt"].as_str().and_then(parse_time))
        {
            ticket = ticket.delivered_on(at);
        }
        let body = content["body"].as_str().unwrap_or_default().to_owned();
        tickets.push(ticket.with_untrusted_body(untrusted(body)));
        board.items.insert(
            reference.as_str().to_owned(),
            (item_id.to_owned(), content_id.to_owned(), draft),
        );
        board.order.push(reference.as_str().to_owned());
    }
    objectives.extend(milestones);
    Some((Snapshot::new(objectives, tickets), board))
}

impl TicketSource for GithubProjectSource {
    fn id(&self) -> &str {
        &self.id
    }

    async fn snapshot(&mut self) -> Result<Snapshot, Error> {
        let mut pages = Vec::new();
        let mut after = Value::Null;
        loop {
            let variables = json!({ "owner": self.owner, "number": self.number, "after": after });
            let data = self.query(SNAPSHOT, variables).await?;
            let project = data["repositoryOwner"]["projectV2"].clone();
            if !project.is_object() {
                return Err(self
                    .endpoint
                    .fail(format!("no board {}/{}", self.owner, self.number)));
            }
            let info = project["items"]["pageInfo"].clone();
            pages.push(project);
            match (info["hasNextPage"].as_bool(), info["endCursor"].as_str()) {
                (Some(true), Some(cursor)) => after = json!(cursor),
                _ => break,
            }
        }
        let (snapshot, board) =
            read(&pages).ok_or_else(|| self.endpoint.fail("the board answer is incomplete"))?;
        self.board = Some(board);
        Ok(snapshot)
    }

    async fn create(&mut self, ticket: NewTicket) -> Result<TicketRef, Error> {
        let project = self.board().await?.id.clone();
        let made = self
            .query(
                "mutation($project: ID!, $title: String!) { addProjectV2DraftIssue(input: { projectId: $project, title: $title }) { projectItem { id } } }",
                json!({ "project": project, "title": ticket.title.trim() }),
            )
            .await?;
        let item = made["addProjectV2DraftIssue"]["projectItem"]["id"]
            .as_str()
            .ok_or_else(|| self.endpoint.fail("the created item has no id"))?
            .to_owned();
        if let Some(goal) = &ticket.objective {
            self.set_goal(&item, Some(goal)).await?;
        }
        self.board = None;
        TicketRef::key(&item).ok_or_else(|| self.endpoint.fail("the created item has no id"))
    }

    /// Moves the Status of the item to the first option of the state wanted.
    async fn set_state(&mut self, ticket: &TicketRef, state: TicketState) -> Result<(), Error> {
        let (item, _, _) = self.item(ticket).await?;
        let wanted = match state {
            TicketState::Waiting | TicketState::Paused => TicketState::Working,
            other => other,
        };
        let board = self.board().await?;
        let (field, options) = board
            .status
            .clone()
            .ok_or_else(|| self.endpoint.fail("the board has no Status field"))?;
        let option = options
            .iter()
            .find(|(_, name)| state_named(name) == wanted)
            .map(|(id, _)| id.clone())
            .ok_or_else(|| {
                self.endpoint
                    .fail(format!("no Status for {}", wanted.as_str()))
            })?;
        self.set_field(&item, &field, json!({ "singleSelectOptionId": option }))
            .await
    }

    async fn update(&mut self, ticket: &TicketRef, edit: TicketEdit) -> Result<(), Error> {
        let (item, content, draft) = self.item(ticket).await?;
        if let Some(state) = edit.state {
            self.set_state(ticket, state).await?;
        }
        if let Some(title) = edit.title {
            let mutation = match draft {
                true => {
                    "mutation($id: ID!, $title: String!) { updateProjectV2DraftIssue(input: { draftIssueId: $id, title: $title }) { clientMutationId } }"
                }
                false => {
                    "mutation($id: ID!, $title: String!) { updateIssue(input: { id: $id, title: $title }) { clientMutationId } }"
                }
            };
            self.query(mutation, json!({ "id": content, "title": title.trim() }))
                .await?;
        }
        if let Some(goal) = edit.objective {
            self.set_goal(&item, goal.as_deref()).await?;
        }
        Ok(())
    }

    /// The first ticket of `order` takes the place of the earliest of them, each next one comes
    /// after the one before it: the others keep their places.
    async fn reorder(&mut self, order: &[TicketRef]) -> Result<(), Error> {
        let board = self.board().await?;
        let project = board.id.clone();
        let earliest = board
            .order
            .iter()
            .position(|key| order.iter().any(|ticket| ticket.as_str() == key));
        // The item before the earliest stays where it is: the first one goes right after it.
        let mut after = earliest
            .and_then(|at| at.checked_sub(1))
            .and_then(|at| board.order.get(at))
            .and_then(|key| board.items.get(key))
            .map(|(item, _, _)| item.clone());
        let items: Vec<String> = order
            .iter()
            .filter_map(|ticket| {
                board
                    .items
                    .get(ticket.as_str())
                    .map(|(item, _, _)| item.clone())
            })
            .collect();
        for item in items {
            self.query(
                "mutation($project: ID!, $item: ID!, $after: ID) { updateProjectV2ItemPosition(input: { projectId: $project, itemId: $item, afterId: $after }) { clientMutationId } }",
                json!({ "project": project, "item": item, "after": after }),
            )
            .await?;
            after = Some(item);
        }
        self.board = None;
        Ok(())
    }

    async fn assign(&mut self, _ticket: &TicketRef, _assignee: Option<&str>) -> Result<(), Error> {
        Err(Error::ReadOnly("the assignee of a GitHub Projects item"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_reads_its_items_in_order_with_status_and_iteration() {
        let page = json!({
            "id": "PVT_1",
            "fields": { "nodes": [
                { "id": "F_status", "name": "Status", "options": [
                    { "id": "o1", "name": "Todo" }, { "id": "o2", "name": "In Progress" },
                    { "id": "o3", "name": "Done" },
                ] },
                { "id": "F_iter", "name": "Sprint", "configuration": {
                    "iterations": [{ "id": "it1", "title": "Sprint 3", "startDate": "2026-12-01", "duration": 14 }],
                    "completedIterations": [],
                } },
            ] },
            "items": { "nodes": [
                { "id": "PVTI_a", "fieldValues": { "nodes": [
                    { "name": "In Progress", "field": { "name": "Status" } },
                    { "title": "Sprint 3", "field": { "name": "Sprint" } },
                  ] },
                  "content": { "__typename": "Issue", "id": "I_1", "number": 7, "title": "Router",
                    "state": "OPEN", "repository": { "nameWithOwner": "me/app" },
                    "milestone": { "title": "v1", "dueOn": "2026-12-31T00:00:00Z" } } },
                { "id": "PVTI_b", "fieldValues": { "nodes": [
                    { "name": "Done", "field": { "name": "Status" } },
                  ] },
                  "content": { "__typename": "DraftIssue", "id": "DI_1", "title": "Idea" } },
            ] },
        });
        let (snapshot, board) = read(&[page]).unwrap();
        let names: Vec<&str> = snapshot.objectives().iter().map(Objective::name).collect();
        assert_eq!(names, ["Sprint 3", "v1"]);
        let tickets = snapshot.tickets();
        assert_eq!(tickets[0].reference().as_str(), "me/app#7");
        assert_eq!(tickets[0].state(), TicketState::Working);
        assert_eq!(tickets[0].objective(), Some("Sprint 3"));
        assert_eq!(tickets[1].reference().as_str(), "PVTI_b");
        assert_eq!(tickets[1].state(), TicketState::Delivered);
        assert_eq!(board.order, ["me/app#7", "PVTI_b"]);
        assert_eq!(
            board.items["PVTI_b"],
            ("PVTI_b".to_owned(), "DI_1".to_owned(), true)
        );
        assert_eq!(board.status.unwrap().1.len(), 3);
    }
}
