//! Linear as a source (`tickets.source: linear:<TEAM>`): the issues of a team are tickets in their
//! manual order, a sub-issue is the child of its epic, and the project of an issue, else its cycle,
//! is its objective. The workflow state gives the state: completed or canceled is delivered,
//! started is in progress. The API key comes from the keyring (`linear`), then `LINEAR_API_KEY`,
//! read at each use and never kept.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::github::parse_time;
use crate::tracker::{Endpoint, is_summary, summary_body, untrusted};
use crate::{
    Error, Keyring, NewTicket, Objective, Snapshot, Ticket, TicketEdit, TicketRef, TicketSource,
    TicketState,
};

const API: &str = "https://api.linear.app/graphql";

const SNAPSHOT: &str = "query($team: String!, $after: String) {
  teams(filter: { key: { eq: $team } }) { nodes {
    id
    states { nodes { id type position } }
    projects(first: 100) { nodes { id name targetDate } }
    cycles(first: 50) { nodes { id name number endsAt } }
    issues(first: 100, after: $after) {
      pageInfo { hasNextPage endCursor }
      nodes {
        id identifier title description url sortOrder completedAt
        state { type } project { name } cycle { name number } parent { identifier }
        assignee { name } labels { nodes { name } }
      }
    }
  } }
}";

/// The issues of one Linear team.
pub struct LinearSource {
    id: String,
    team_key: String,
    api: String,
    endpoint: Endpoint,
    keys: Arc<dyn Keyring>,
    /// What the last snapshot learnt of the team, to write without asking again.
    team: Option<Team>,
}

/// The ids a write needs, from the last snapshot.
#[derive(Default)]
struct Team {
    id: String,
    /// The id of each issue, by identifier, and its sort order.
    issues: HashMap<String, (String, f64)>,
    /// The workflow states: `(id, type, position)`.
    states: Vec<(String, String, f64)>,
    /// The goals by name: `(id, is a cycle)`.
    goals: HashMap<String, (String, bool)>,
}

impl LinearSource {
    pub fn new(team: impl Into<String>, keys: Arc<dyn Keyring>) -> Self {
        Self::at(API, team, keys)
    }

    /// The team `team` of the API at `api` (a fake server).
    pub fn at(api: impl Into<String>, team: impl Into<String>, keys: Arc<dyn Keyring>) -> Self {
        let team_key = team.into();
        Self {
            id: format!("linear:{team_key}"),
            team_key,
            api: api.into(),
            endpoint: Endpoint::new("linear"),
            keys,
            team: None,
        }
    }

    async fn query(&self, query: &str, variables: Value) -> Result<Value, Error> {
        let key = self
            .keys
            .token("linear")
            .or_else(|| std::env::var("LINEAR_API_KEY").ok())
            .filter(|key| !key.is_empty())
            .ok_or_else(|| self.endpoint.fail("no API key: connect Linear first"))?;
        self.endpoint
            .graphql(&self.api, &key, query, variables)
            .await
    }

    /// The team as the last snapshot saw it, read now when there was none.
    async fn team(&mut self) -> Result<&Team, Error> {
        if self.team.is_none() {
            self.snapshot().await?;
        }
        self.team
            .as_ref()
            .ok_or_else(|| self.endpoint.fail(format!("no team {}", self.team_key)))
    }

    async fn issue_id(&mut self, ticket: &TicketRef) -> Result<String, Error> {
        let team = self.team().await?;
        team.issues
            .get(ticket.as_str())
            .map(|(id, _)| id.clone())
            .ok_or_else(|| Error::UnknownTicket(ticket.to_string()))
    }

    /// The first workflow state of the kind `state` stands for.
    async fn state_id(&mut self, state: TicketState) -> Result<String, Error> {
        let kind = match state {
            TicketState::Delivered => "completed",
            TicketState::Working | TicketState::Waiting | TicketState::Paused => "started",
            TicketState::Todo => "unstarted",
        };
        let team = self.team().await?;
        team.states
            .iter()
            .filter(|(_, of, _)| of == kind)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(id, _, _)| id.clone())
            .ok_or_else(|| self.endpoint.fail(format!("the team has no {kind} state")))
    }

    /// The fields that put an issue under the goal `name`: its cycle, or its project, made when
    /// the team has none of that name.
    async fn goal(&mut self, name: &str) -> Result<Value, Error> {
        let team = self.team().await?;
        if let Some((id, cycle)) = team.goals.get(name) {
            let key = if *cycle { "cycleId" } else { "projectId" };
            return Ok(json!({ key: id }));
        }
        let team_id = team.id.clone();
        let made = self
            .query(
                "mutation($name: String!, $team: String!) { projectCreate(input: { name: $name, teamIds: [$team] }) { project { id } } }",
                json!({ "name": name, "team": team_id }),
            )
            .await?;
        let id = made["projectCreate"]["project"]["id"]
            .as_str()
            .ok_or_else(|| self.endpoint.fail("the created project has no id"))?
            .to_owned();
        if let Some(team) = self.team.as_mut() {
            team.goals.insert(name.to_owned(), (id.clone(), false));
        }
        Ok(json!({ "projectId": id }))
    }

    async fn update_issue(&self, id: &str, input: Value) -> Result<(), Error> {
        self.query(
            "mutation($id: String!, $input: IssueUpdateInput!) { issueUpdate(id: $id, input: $input) { success } }",
            json!({ "id": id, "input": input }),
        )
        .await
        .map(drop)
    }
}

/// The snapshot of the pages of one team, and what a write needs of it.
fn read(pages: &[Value]) -> Option<(Snapshot, Team)> {
    let first = pages.first()?;
    let mut team = Team {
        id: first["id"].as_str()?.to_owned(),
        ..Team::default()
    };
    let list = |value: &Value| value["nodes"].as_array().cloned().unwrap_or_default();
    for state in list(&first["states"]) {
        if let (Some(id), Some(kind)) = (state["id"].as_str(), state["type"].as_str()) {
            let position = state["position"].as_f64().unwrap_or_default();
            team.states.push((id.to_owned(), kind.to_owned(), position));
        }
    }
    let mut objectives = Vec::new();
    for project in list(&first["projects"]) {
        let (Some(id), Some(name)) = (project["id"].as_str(), project["name"].as_str()) else {
            continue;
        };
        team.goals.insert(name.to_owned(), (id.to_owned(), false));
        let objective = Objective::new(name);
        objectives.push(match project["targetDate"].as_str().and_then(parse_time) {
            Some(due) => objective.due_on(due),
            None => objective,
        });
    }
    for cycle in list(&first["cycles"]) {
        let (Some(id), Some(name)) = (cycle["id"].as_str(), cycle_name(&cycle)) else {
            continue;
        };
        team.goals.insert(name.clone(), (id.to_owned(), true));
        let objective = Objective::new(name);
        objectives.push(match cycle["endsAt"].as_str().and_then(parse_time) {
            Some(due) => objective.due_on(due),
            None => objective,
        });
    }
    let mut issues: Vec<Value> = pages
        .iter()
        .flat_map(|page| list(&page["issues"]))
        .collect();
    issues.sort_by(|a, b| {
        let order = |issue: &Value| issue["sortOrder"].as_f64().unwrap_or_default();
        order(a).total_cmp(&order(b))
    });
    let mut tickets = Vec::new();
    for issue in &issues {
        let (Some(id), Some(identifier)) = (issue["id"].as_str(), issue["identifier"].as_str())
        else {
            continue;
        };
        let Some(ticket) = ticket(issue) else {
            continue;
        };
        let order = issue["sortOrder"].as_f64().unwrap_or_default();
        team.issues
            .insert(identifier.to_owned(), (id.to_owned(), order));
        tickets.push(ticket);
    }
    Some((Snapshot::new(objectives, tickets), team))
}

/// `Cycle 12`, or the name the team gave it.
fn cycle_name(cycle: &Value) -> Option<String> {
    match cycle["name"].as_str().filter(|name| !name.is_empty()) {
        Some(name) => Some(name.to_owned()),
        None => Some(format!("Cycle {}", cycle["number"].as_u64()?)),
    }
}

fn ticket(issue: &Value) -> Option<Ticket> {
    let state = match issue["state"]["type"].as_str().unwrap_or_default() {
        "completed" | "canceled" => TicketState::Delivered,
        "started" => TicketState::Working,
        _ => TicketState::Todo,
    };
    let reference = TicketRef::key(issue["identifier"].as_str()?)?;
    let mut ticket = Ticket::new(reference, issue["title"].as_str()?, state)
        .assigned_to(issue["assignee"]["name"].as_str().map(str::to_owned))
        .labelled(
            issue["labels"]["nodes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|label| label["name"].as_str().map(str::to_owned))
                .collect(),
        );
    let goal = issue["project"]["name"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| cycle_name(&issue["cycle"]).filter(|_| issue["cycle"].is_object()));
    if let Some(goal) = goal {
        ticket = ticket.in_objective(goal);
    }
    if let Some(parent) = issue["parent"]["identifier"]
        .as_str()
        .and_then(TicketRef::key)
    {
        ticket = ticket.under(parent);
    }
    if let Some(url) = issue["url"].as_str() {
        ticket = ticket.at_url(url);
    }
    if let (TicketState::Delivered, Some(at)) =
        (state, issue["completedAt"].as_str().and_then(parse_time))
    {
        ticket = ticket.delivered_on(at);
    }
    let body = issue["description"].as_str().unwrap_or_default().to_owned();
    Some(ticket.with_untrusted_body(untrusted(body)))
}

impl TicketSource for LinearSource {
    fn id(&self) -> &str {
        &self.id
    }

    async fn snapshot(&mut self) -> Result<Snapshot, Error> {
        let mut pages = Vec::new();
        let mut after = Value::Null;
        loop {
            let data = self
                .query(SNAPSHOT, json!({ "team": self.team_key, "after": after }))
                .await?;
            let Some(team) = data["teams"]["nodes"].get(0).cloned() else {
                return Err(self.endpoint.fail(format!("no team {}", self.team_key)));
            };
            let info = team["issues"]["pageInfo"].clone();
            pages.push(team);
            match (info["hasNextPage"].as_bool(), info["endCursor"].as_str()) {
                (Some(true), Some(cursor)) => after = json!(cursor),
                _ => break,
            }
        }
        let (snapshot, team) =
            read(&pages).ok_or_else(|| self.endpoint.fail("the team answer is incomplete"))?;
        self.team = Some(team);
        Ok(snapshot)
    }

    async fn create(&mut self, ticket: NewTicket) -> Result<TicketRef, Error> {
        let mut input = json!({ "teamId": self.team().await?.id, "title": ticket.title.trim() });
        if let Some(goal) = &ticket.objective
            && let Value::Object(fields) = self.goal(goal).await?
        {
            input
                .as_object_mut()
                .into_iter()
                .for_each(|i| i.extend(fields.clone()));
        }
        if let Some(parent) = &ticket.parent {
            input["parentId"] = json!(self.issue_id(parent).await?);
        }
        let made = self
            .query(
                "mutation($input: IssueCreateInput!) { issueCreate(input: $input) { issue { identifier } } }",
                json!({ "input": input }),
            )
            .await?;
        self.team = None;
        made["issueCreate"]["issue"]["identifier"]
            .as_str()
            .and_then(TicketRef::key)
            .ok_or_else(|| self.endpoint.fail("the created issue has no identifier"))
    }

    async fn set_state(&mut self, ticket: &TicketRef, state: TicketState) -> Result<(), Error> {
        let id = self.issue_id(ticket).await?;
        let state = self.state_id(state).await?;
        self.update_issue(&id, json!({ "stateId": state })).await
    }

    async fn update(&mut self, ticket: &TicketRef, edit: TicketEdit) -> Result<(), Error> {
        let id = self.issue_id(ticket).await?;
        let mut input = json!({});
        if let Some(title) = edit.title {
            input["title"] = json!(title.trim());
        }
        if let Some(state) = edit.state {
            input["stateId"] = json!(self.state_id(state).await?);
        }
        match edit.objective {
            Some(Some(goal)) => {
                if let Value::Object(fields) = self.goal(&goal).await? {
                    input
                        .as_object_mut()
                        .into_iter()
                        .for_each(|i| i.extend(fields.clone()));
                }
            }
            Some(None) => {
                input["projectId"] = Value::Null;
                input["cycleId"] = Value::Null;
            }
            None => {}
        }
        if input.as_object().is_none_or(serde_json::Map::is_empty) {
            return Ok(());
        }
        self.update_issue(&id, input).await
    }

    /// The tickets of `order` take, in that order, the sort orders they held: the others keep
    /// their places.
    async fn reorder(&mut self, order: &[TicketRef]) -> Result<(), Error> {
        let team = self.team().await?;
        let mut places: Vec<f64> = order
            .iter()
            .filter_map(|ticket| team.issues.get(ticket.as_str()).map(|(_, at)| *at))
            .collect();
        places.sort_by(f64::total_cmp);
        let moves: Vec<(String, f64)> = order
            .iter()
            .filter_map(|ticket| team.issues.get(ticket.as_str()).map(|(id, _)| id.clone()))
            .zip(places)
            .collect();
        for (id, place) in moves {
            self.update_issue(&id, json!({ "sortOrder": place }))
                .await?;
        }
        self.team = None;
        Ok(())
    }

    async fn assign(&mut self, ticket: &TicketRef, assignee: Option<&str>) -> Result<(), Error> {
        let id = self.issue_id(ticket).await?;
        let user = match assignee {
            Some(name) => {
                let found = self
                    .query(
                        "query($name: String!) { users(filter: { or: [{ name: { eq: $name } }, { displayName: { eq: $name } }, { email: { eq: $name } }] }) { nodes { id } } }",
                        json!({ "name": name }),
                    )
                    .await?;
                let id = found["users"]["nodes"][0]["id"]
                    .as_str()
                    .ok_or_else(|| self.endpoint.fail(format!("no user {name}")))?;
                json!(id)
            }
            None => Value::Null,
        };
        self.update_issue(&id, json!({ "assigneeId": user })).await
    }

    async fn report(&mut self, ticket: &TicketRef, summary: &str) -> Result<(), Error> {
        let id = self.issue_id(ticket).await?;
        let comments = self
            .query(
                "query($id: String!) { issue(id: $id) { comments(first: 100) { nodes { id body } } } }",
                json!({ "id": id }),
            )
            .await?;
        let body = summary_body(summary);
        match mine(&comments["issue"]["comments"]["nodes"]) {
            Some(comment) => {
                self.query(
                    "mutation($id: String!, $body: String!) { commentUpdate(id: $id, input: { body: $body }) { success } }",
                    json!({ "id": comment, "body": body }),
                )
                .await?;
            }
            None => {
                self.query(
                    "mutation($issue: String!, $body: String!) { commentCreate(input: { issueId: $issue, body: $body }) { success } }",
                    json!({ "issue": id, "body": body }),
                )
                .await?;
            }
        }
        Ok(())
    }
}

/// The id of the summary comment tmrw wrote among `comments`.
fn mine(comments: &Value) -> Option<String> {
    comments.as_array()?.iter().find_map(|comment| {
        let body = comment["body"].as_str()?;
        is_summary(body).then(|| comment["id"].as_str().map(str::to_owned))?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_comment_is_found_by_its_mark() {
        let comments = json!([
            { "id": "c-1", "body": "Looks good" },
            { "id": "c-2", "body": summary_body("en cours, critères 1/3") },
        ]);
        assert_eq!(mine(&comments).as_deref(), Some("c-2"));
        assert_eq!(mine(&json!([{ "id": "c-1", "body": "hi" }])), None);
    }

    #[test]
    fn a_team_page_reads_as_tickets_in_their_order_under_their_goals() {
        let page = json!({
            "id": "team-1",
            "states": { "nodes": [
                { "id": "s-done", "type": "completed", "position": 3.0 },
                { "id": "s-doing", "type": "started", "position": 2.0 },
            ] },
            "projects": { "nodes": [{ "id": "p-1", "name": "Launch", "targetDate": "2026-12-20" }] },
            "cycles": { "nodes": [{ "id": "c-1", "name": null, "number": 4, "endsAt": "2026-12-15T00:00:00Z" }] },
            "issues": { "nodes": [
                { "id": "i-2", "identifier": "ENG-2", "title": "Second", "sortOrder": 2.0,
                  "state": { "type": "completed" }, "completedAt": "2026-12-01T10:00:00Z",
                  "cycle": { "name": null, "number": 4 }, "parent": { "identifier": "ENG-1" } },
                { "id": "i-1", "identifier": "ENG-1", "title": "First", "sortOrder": 1.0,
                  "state": { "type": "started" }, "project": { "name": "Launch" },
                  "description": "token ghp_0123456789abcdefghijklmnopqrstuvwxyzAB" },
            ] },
        });
        let (snapshot, team) = read(&[page]).unwrap();
        let names: Vec<&str> = snapshot.objectives().iter().map(Objective::name).collect();
        assert_eq!(names, ["Launch", "Cycle 4"]);
        let tickets = snapshot.tickets();
        assert_eq!(tickets[0].reference().as_str(), "ENG-1");
        assert_eq!(tickets[0].state(), TicketState::Working);
        assert_eq!(tickets[0].objective(), Some("Launch"));
        assert!(!tickets[0].untrusted_body().unwrap().contains("ghp_0123"));
        assert_eq!(tickets[1].state(), TicketState::Delivered);
        assert_eq!(tickets[1].objective(), Some("Cycle 4"));
        assert_eq!(tickets[1].parent().map(TicketRef::as_str), Some("ENG-1"));
        assert!(tickets[1].delivered_at().is_some());
        assert_eq!(team.issues["ENG-1"], ("i-1".to_owned(), 1.0));
        assert_eq!(team.goals["Cycle 4"], ("c-1".to_owned(), true));
    }
}
