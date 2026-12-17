//! The accounts of the Vue: the registry of `tmrw auth`, each account with the windows of its last
//! quota seen, and `SwitchAccount`, which makes another account the default of its provider.

use std::path::{Path, PathBuf};

use futures::future::BoxFuture;
use serde_json::{Value, json};

use tmrw_provider::{AccountRegistry, Method, Registry};
use tmrw_store::Journal;
use tmrw_web_types::{Account, AccountReport, Usage};

use super::client::Bridge;
use super::protocol::{REFUSED, RpcError};

/// An account of the registry, and whether it is the default of its provider.
struct Listed {
    account: tmrw_provider::Account,
    default: bool,
}

impl Listed {
    /// The accounts of the registry at `path`; none when it cannot be read.
    fn all(path: &Path) -> Vec<Self> {
        let Ok(registry) = AccountRegistry::new(path).load() else {
            return Vec::new();
        };
        registry
            .accounts
            .iter()
            .map(|account| Self {
                default: registry.default.get(&account.provider) == Some(&account.name),
                account: account.clone(),
            })
            .collect()
    }

    /// What it spent since `since_ms` (micro dollars). A session that names no account has its
    /// Claude calls, without endpoint, charged to the default Anthropic account;
    /// `account_cost_since` applies that rule.
    fn spent_since(&self, journal: Option<&Journal>, since_ms: i64) -> u64 {
        let unnamed = self.default && self.account.provider == tmrw_provider::ANTHROPIC;
        journal
            .and_then(|journal| {
                journal
                    .account_cost_since(&self.account.name, unnamed, since_ms)
                    .ok()
            })
            .unwrap_or(0)
    }
}

/// The accounts of the registry at `path`, the default of each provider first, an API account with
/// what it spent this month as `journal` tells; none when it cannot be read.
pub(super) fn listed(path: &Path, journal: Option<&Journal>) -> Vec<Account> {
    let since = month_start_ms();
    let mut accounts = Listed::all(path);
    accounts.sort_by_key(|entry| !entry.default);
    accounts
        .iter()
        .map(|entry| {
            view(&entry.account, || {
                entry.spent_since(journal, since) / 10_000
            })
        })
        .collect()
}

/// The last 7 days of each account of the registry at `path`, `midnight` being the start of today
/// (seconds), for `journal`. `week`, oldest day first, is in cents for an API account; for a
/// subscription it is the 7-day window in use times 6 ("percent of 6", what the card divides back
/// by 6), spread over the days in proportion to what the account spent each one.
pub(super) fn weeks(path: &Path, journal: Option<&Journal>, midnight: i64) -> Vec<AccountReport> {
    const DAY: i64 = 24 * 3600;
    Listed::all(path)
        .iter()
        .map(|entry| {
            // What it spent since the start of each of the 7 days; the one after today is 0.
            let mut since: Vec<u64> = (0..7)
                .map(|day| entry.spent_since(journal, (midnight - (6 - day) * DAY) * 1000))
                .collect();
            since.push(0);
            let cents: Vec<u64> = since
                .windows(2)
                .map(|pair| pair[0].saturating_sub(pair[1]) / 10_000)
                .collect();
            let week = match view(&entry.account, || 0).usage {
                Usage::Subscription { window_7d, .. } => {
                    let total: u64 = cents.iter().sum();
                    let points = u64::from(window_7d) * 6;
                    cents
                        .iter()
                        .map(|day| {
                            (points * day)
                                .checked_div(total)
                                .map_or(0, |share| u32::try_from(share).unwrap_or(0))
                        })
                        .collect()
                }
                _ => cents
                    .iter()
                    .map(|day| u32::try_from(*day).unwrap_or(u32::MAX))
                    .collect(),
            };
            AccountReport {
                account: format!("{}/{}", entry.account.provider, entry.account.name),
                default: entry.default,
                week,
                forecast_pct: None,
                today_cents: None,
                stop_cents: None,
                resets_at: None,
            }
        })
        .collect()
}

/// Whether a provider moves on to another account when the window of one is exhausted.
pub(super) fn switches(path: &Path) -> bool {
    AccountRegistry::new(path)
        .load()
        .is_ok_and(|registry: Registry| registry.failover.values().any(|order| order.len() > 1))
}

/// `SetAutoSwitch`: on, each provider moves on through its subscription accounts, the default
/// first; off, through none.
pub(super) async fn set_auto_switch(path: &Path, on: bool) -> Result<(), String> {
    AccountRegistry::new(path)
        .update(|registry| {
            let providers: Vec<String> = registry
                .accounts
                .iter()
                .map(|account| account.provider.clone())
                .collect();
            for provider in providers {
                let mut names: Vec<String> = registry
                    .of(&provider)
                    .into_iter()
                    .filter(|account| account.method == Method::Oauth)
                    .map(|account| account.name.clone())
                    .collect();
                if let Some(default) = registry.default.get(&provider) {
                    names.sort_by_key(|name| name != default);
                }
                if !on {
                    names.truncate(1);
                }
                registry.set_failover(&provider, &names, false)?;
            }
            Ok(())
        })
        .await
        .map_err(|error| error.to_string())
}

/// `SwitchAccount`: `to` (an id of [`listed`]) becomes the default account of its provider.
pub(super) async fn switch(path: &Path, to: &str) -> Result<(), String> {
    let (provider, name) = to
        .split_once('/')
        .ok_or_else(|| format!("{to} is not an account"))?;
    AccountRegistry::new(path)
        .update(|registry| registry.set_default(provider, name))
        .await
        .map_err(|error| error.to_string())
}

/// The account as the web shows it; `spent` (cents of dollars this month) is only read for an
/// API account, which has no budget of its own: `budget_cents` stays 0.
fn view(account: &tmrw_provider::Account, spent: impl FnOnce() -> u64) -> Account {
    let percent = |window: Option<&tmrw_provider::Window>| {
        window.map_or(0, |window| {
            (window.utilization * 100.0).round().clamp(0.0, 100.0) as u8
        })
    };
    let reset = |window: Option<&tmrw_provider::Window>| {
        window
            .and_then(|window| window.reset)
            .and_then(|reset| i64::try_from(reset).ok())
            .unwrap_or(0)
    };
    let (plan, usage) = match account.method {
        Method::Oauth => {
            let quota = account.quota.as_ref();
            let five = quota.and_then(|quota| quota.five_hour.as_ref());
            let seven = quota.and_then(|quota| quota.seven_day.as_ref());
            (
                "subscription",
                Usage::Subscription {
                    window_5h: percent(five),
                    window_5h_resets_at: reset(five),
                    window_7d: percent(seven),
                    window_7d_resets_at: reset(seven),
                },
            )
        }
        Method::ApiKey => (
            "api",
            Usage::Api {
                spent_cents: spent(),
                budget_cents: 0,
            },
        ),
    };
    Account {
        id: format!("{}/{}", account.provider, account.name),
        name: account.name.clone(),
        provider: account.provider.clone(),
        plan: plan.to_owned(),
        usage,
    }
}

/// `account.delegated`: the accounts of this host whose holder is `params.holder`, with the
/// expiry of the token in use and whether less than a quarter of its lifetime is left; never the
/// token.
pub(super) fn delegated(path: &Path, params: &Value) -> Result<Value, RpcError> {
    let holder = params["holder"].as_str().unwrap_or_default();
    let registry = AccountRegistry::new(path)
        .load()
        .map_err(|error| RpcError::new(REFUSED, error.message))?;
    let held: Vec<Value> = registry
        .accounts
        .iter()
        .filter_map(|account| Some((account, account.delegation()?)))
        .filter(|(_, delegation)| delegation.holder == holder)
        .map(|(account, delegation)| {
            json!({
                "provider": account.provider,
                "name": account.name,
                "expires": delegation.token.expires,
                "due": delegation.due(now_ms()),
            })
        })
        .collect();
    Ok(Value::Array(held))
}

/// `account.delegate`: a fresh access token of a delegated account, pushed by its holder over
/// the bridge it opened. No token reaches the log nor an error.
pub(super) async fn receive(path: &Path, params: &Value) -> Result<Value, RpcError> {
    let field = |name: &str| params[name].as_str().unwrap_or_default();
    let (provider, name) = (field("provider"), field("name"));
    let refused = |message: String| RpcError::new(REFUSED, message);
    let registry = AccountRegistry::new(path)
        .load()
        .map_err(|error| refused(error.message))?;
    let account = registry
        .get(provider, name)
        .ok_or_else(|| refused(format!("no account {provider}/{name} here")))?;
    let (Some(access), Some(expires)) = (
        params["access"]
            .as_str()
            .filter(|access| !access.is_empty()),
        params["expires"].as_u64(),
    ) else {
        return Err(refused("no token in the push".to_owned()));
    };
    let token = tmrw_provider::AccessToken {
        access: tmrw_provider::Secret::new(access),
        expires,
        account_id: params["account_id"].as_str().map(str::to_owned),
    };
    tmrw_provider::receive(account, token)
        .await
        .map_err(|error| refused(error.message))?;
    Ok(Value::Null)
}

/// The start of the month in the local time zone, in Unix milliseconds.
fn month_start_ms() -> i64 {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    now.start_of_day()
        .and_then(|day| day.first_of_month())
        .map_or(0, |start| start.timestamp().as_millisecond())
}

/// Unix time in milliseconds.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// The fresh access tokens of the logins held here; a double in the tests.
pub(super) trait Issuer: Send + Sync {
    /// The token in use here, renewed when it would not outlive `after` (Unix milliseconds; 0
    /// for no such floor).
    fn issue<'a>(
        &'a self,
        provider: &'a str,
        name: &'a str,
        after: u64,
    ) -> BoxFuture<'a, Result<tmrw_provider::AccessToken, String>>;
}

/// The logins of the registry at `path`, renewed under their lock when they near their expiry.
pub(super) struct Registered(pub(super) PathBuf);

impl Issuer for Registered {
    fn issue<'a>(
        &'a self,
        provider: &'a str,
        name: &'a str,
        after: u64,
    ) -> BoxFuture<'a, Result<tmrw_provider::AccessToken, String>> {
        Box::pin(async move {
            let registry = AccountRegistry::new(&self.0)
                .load()
                .map_err(|error| error.message)?;
            let account = registry
                .get(provider, name)
                .ok_or_else(|| format!("no account {provider}/{name} here"))?;
            tmrw_provider::issue_access_after(account, after)
                .await
                .map_err(|error| error.message)
        })
    }
}

/// The holder's side (decision « Comptes OAuth sur plusieurs hôtes »): on the bridge this machine
/// opens to a host, the logins it delegated there get the token in use here whenever it differs
/// from the host's (renewed, or rotated). The host never has to reach this machine.
pub(super) struct TokenPush<'a> {
    issuer: &'a dyn Issuer,
    /// This machine as the delegations name it.
    holder: &'a str,
}

impl<'a> TokenPush<'a> {
    pub(super) fn new(issuer: &'a dyn Issuer, holder: &'a str) -> Self {
        Self { issuer, holder }
    }

    /// How many tokens went to the host.
    pub(super) async fn run(&self, host: &mut dyn Bridge) -> Result<usize, String> {
        let held = host
            .call(
                super::protocol::ACCOUNT_DELEGATED,
                json!({ "holder": self.holder }),
            )
            .await?;
        let mut pushed = 0;
        for entry in held.as_array().into_iter().flatten() {
            let field = |name: &str| entry[name].as_str().unwrap_or_default();
            let (provider, name) = (field("provider"), field("name"));
            // A token the host has used three quarters of is renewed here, even when this
            // machine has not needed to: the host gets one with most of its life ahead.
            let after = match entry["due"].as_bool() {
                Some(true) => entry["expires"].as_u64().unwrap_or_default() + 1,
                _ => 0,
            };
            let token = match self.issuer.issue(provider, name, after).await {
                Ok(token) => token,
                Err(reason) => {
                    tracing::warn!(account = %name, "no token to push: {reason}");
                    continue;
                }
            };
            if entry["expires"].as_u64() == Some(token.expires) {
                continue;
            }
            let push = json!({
                "provider": provider,
                "name": name,
                "access": token.access,
                "expires": token.expires,
                "account_id": token.account_id,
            });
            host.call(super::protocol::ACCOUNT_DELEGATE, push).await?;
            pushed += 1;
        }
        Ok(pushed)
    }
}

#[cfg(test)]
mod tests {
    use super::super::protocol;
    use super::*;

    /// A host whose daemon is this one, on the registry at `path`.
    struct Host(PathBuf, Vec<String>);

    impl Bridge for Host {
        fn call<'a>(
            &'a mut self,
            method: &'a str,
            params: Value,
        ) -> BoxFuture<'a, Result<Value, String>> {
            self.1.push(method.to_owned());
            Box::pin(async move {
                match method {
                    protocol::ACCOUNT_DELEGATED => delegated(&self.0, &params),
                    _ => receive(&self.0, &params).await,
                }
                .map_err(|error| error.message().to_owned())
            })
        }
    }

    struct Desk(u64);

    impl Issuer for Desk {
        fn issue<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            after: u64,
        ) -> BoxFuture<'a, Result<tmrw_provider::AccessToken, String>> {
            // Renewed for an hour when the token in use would not outlive `after`.
            let expires = match after > self.0 {
                true => after + 3_600_000,
                false => self.0,
            };
            Box::pin(async move {
                Ok(tmrw_provider::AccessToken {
                    access: tmrw_provider::Secret::new("fresh"),
                    expires,
                    account_id: Some("acct".into()),
                })
            })
        }
    }

    fn host_with_delegation(dir: &Path, provider: &str, holder: &str) -> PathBuf {
        let tokens = dir.join("sent.json");
        let delegation = tmrw_provider::Delegation::new(
            provider,
            tmrw_provider::AccessToken {
                access: tmrw_provider::Secret::new("old"),
                expires: 1_000,
                account_id: None,
            },
            holder,
        );
        std::fs::write(&tokens, delegation.to_bytes()).unwrap();
        let path = dir.join("accounts.json");
        std::fs::write(
            &path,
            format!(
                r#"{{"version": 1, "accounts": [{{"provider": "{provider}", "name": "work",
                     "method": "oauth", "source": "tmrw", "path": {tokens:?}}}]}}"#
            ),
        )
        .unwrap();
        path
    }

    #[test]
    fn each_account_has_a_week_with_its_default_flagged_and_the_spend_of_today_last() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts.json");
        std::fs::write(
            &path,
            r#"{"version": 1,
                "accounts": [
                  {"provider": "anthropic", "name": "perso", "method": "api_key", "source": "tmrw", "path": "/x"},
                  {"provider": "anthropic", "name": "pro", "method": "api_key", "source": "tmrw", "path": "/y"}],
                "default": {"anthropic": "perso"}}"#,
        )
        .unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        journal.open_session("s1", "/p").unwrap();
        let usage = tmrw_provider::Usage {
            input_tokens: 1_000_000,
            ..tmrw_provider::Usage::default()
        };
        journal
            .record_turn_usage("s1", "claude-sonnet-4-5", &usage)
            .unwrap();
        let now = jiff::Timestamp::now().as_second();
        let reports = weeks(&path, Some(&journal), now - now % 86_400);
        assert_eq!(reports.len(), 2);
        assert!(reports[0].default && !reports[1].default);
        assert!(reports.iter().all(|report| report.week.len() == 7));
        assert!(reports[0].week[6] > 0);
        assert_eq!(reports[0].week[..6], [0; 6]);
        assert_eq!(reports[1].week, [0; 7]);
    }

    #[tokio::test]
    async fn the_desk_pushes_a_fresh_token_over_its_own_bridge_to_the_host() {
        let dir = tempfile::tempdir().unwrap();
        let path = host_with_delegation(dir.path(), "openai", "poste");
        let mut host = Host(path.clone(), Vec::new());
        let hour = now_ms() + 3_600_000;
        let pushed = TokenPush::new(&Desk(hour), "poste")
            .run(&mut host)
            .await
            .unwrap();
        assert_eq!(pushed, 1);
        let registry = AccountRegistry::new(&path).load().unwrap();
        let delegation = registry
            .get("openai", "work")
            .unwrap()
            .delegation()
            .unwrap();
        assert_eq!(delegation.token.access.expose(), "fresh");
        assert_eq!(delegation.token.expires, hour);
        assert_eq!(delegation.token.account_id.as_deref(), Some("acct"));
        assert_eq!(delegation.holder, "poste");

        // Up to date: nothing more goes.
        host.1.clear();
        let again = TokenPush::new(&Desk(hour), "poste").run(&mut host).await;
        assert_eq!(again, Ok(0));
        assert_eq!(host.1, [protocol::ACCOUNT_DELEGATED]);
    }

    #[tokio::test]
    async fn a_token_with_a_quarter_of_its_life_left_is_renewed_and_pushed_before_it_expires() {
        let dir = tempfile::tempdir().unwrap();
        let path = host_with_delegation(dir.path(), "anthropic", "poste");
        let (now, hour) = (now_ms(), 3_600_000);
        // Received three hours ago, valid for half an hour more: the same token as the desk's.
        let worn = tmrw_provider::Delegation {
            received: now - 3 * hour,
            ..tmrw_provider::Delegation::new(
                "anthropic",
                tmrw_provider::AccessToken {
                    access: tmrw_provider::Secret::new("old"),
                    expires: now + hour / 2,
                    account_id: None,
                },
                "poste",
            )
        };
        std::fs::write(dir.path().join("sent.json"), worn.to_bytes()).unwrap();
        let mut host = Host(path.clone(), Vec::new());
        let pushed = TokenPush::new(&Desk(now + hour / 2), "poste")
            .run(&mut host)
            .await;
        assert_eq!(pushed, Ok(1));
        let registry = AccountRegistry::new(&path).load().unwrap();
        let delegation = registry
            .get("anthropic", "work")
            .unwrap()
            .delegation()
            .unwrap();
        assert!(
            delegation.token.expires > now + hour,
            "renewed for its full life"
        );
        assert!(!delegation.due(now_ms()));
    }

    #[tokio::test]
    async fn the_logins_of_another_holder_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = host_with_delegation(dir.path(), "gemini", "portable");
        let mut host = Host(path, Vec::new());
        let pushed = TokenPush::new(&Desk(2_000), "poste").run(&mut host).await;
        assert_eq!(pushed, Ok(0));
    }

    #[tokio::test]
    async fn the_default_account_comes_first_and_a_switch_changes_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts.json");
        std::fs::write(
            &path,
            r#"{"version": 1, "default": {"anthropic": "perso"},
                "failover": {"anthropic": ["perso", "pro"]},
                "accounts": [
                  {"provider": "anthropic", "name": "pro", "method": "oauth", "source": "tmrw",
                   "path": "/x/pro.json"},
                  {"provider": "anthropic", "name": "perso", "method": "oauth", "source": "tmrw",
                   "path": "/x/perso.json",
                   "quota": {"updated_at": 1, "status": "allowed",
                             "five_hour": {"utilization": 0.42, "reset": 1800000000}}}
                ]}"#,
        )
        .unwrap();

        let accounts = listed(&path, None);
        assert_eq!(accounts[0].id, "anthropic/perso");
        assert_eq!(
            accounts[0].usage,
            Usage::Subscription {
                window_5h: 42,
                window_5h_resets_at: 1_800_000_000,
                window_7d: 0,
                window_7d_resets_at: 0,
            }
        );
        assert!(switches(&path));

        set_auto_switch(&path, false).await.unwrap();
        assert!(!switches(&path));
        set_auto_switch(&path, true).await.unwrap();
        assert!(switches(&path));

        switch(&path, "anthropic/pro").await.unwrap();
        assert_eq!(listed(&path, None)[0].id, "anthropic/pro");
        assert!(switch(&path, "anthropic/absent").await.is_err());
    }
}
