//! Google Ads REST client for Laravel for Rust: GAQL search (streamed), account info,
//! campaigns, campaign/ad group/keyword performance, pause/enable campaigns and budget updates.
//! Failed calls return empty results instead of erroring, like the PHP package.

use std::fmt;
use std::time::Duration;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::PendingRequest;
use serde_json::{Value, json};

const BASE_URL: &str = "https://googleads.googleapis.com";

/// Package config, read from `GOOGLE_ADS_*` env vars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleAdsConfig {
    /// OAuth access token. `GOOGLE_ADS_ACCESS_TOKEN`.
    pub access_token: Option<String>,
    /// `GOOGLE_ADS_DEVELOPER_TOKEN`.
    pub developer_token: Option<String>,
    /// Default account. `GOOGLE_ADS_CUSTOMER_ID` (dashes allowed).
    pub customer_id: Option<String>,
    /// Manager account. `GOOGLE_ADS_LOGIN_CUSTOMER_ID`.
    pub login_customer_id: Option<String>,
    /// `GOOGLE_ADS_API_VERSION`, default `v19`.
    pub version: String,
    /// `GOOGLE_ADS_TIMEOUT` (seconds), default 8.
    pub timeout: Duration,
}

impl Default for GoogleAdsConfig {
    fn default() -> Self {
        Self {
            access_token: None,
            developer_token: None,
            customer_id: None,
            login_customer_id: None,
            version: "v19".into(),
            timeout: Duration::from_secs(8),
        }
    }
}

/// A customer id that isn't numeric (after removing dashes and a `customers/` prefix).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidCustomerId(pub String);

impl fmt::Display for InvalidCustomerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Invalid Google Ads customer id: [{}]. Expected a numeric id, optionally dashed or prefixed with 'customers/'.",
            self.0
        )
    }
}

impl std::error::Error for InvalidCustomerId {}

/// `123-456-7890` / `customers/1234567890` → `1234567890`.
///
/// # Errors
/// When what's left isn't all digits.
pub fn normalize_customer_id(id: &str) -> Result<String, InvalidCustomerId> {
    let id = id.replace('-', "");
    let id = id.strip_prefix("customers/").unwrap_or(&id).to_owned();
    if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
        Ok(id)
    } else {
        Err(InvalidCustomerId(id))
    }
}

/// `7` → `LAST_7_DAYS` (default 30).
#[must_use]
pub fn date_range(days: Option<u32>) -> String {
    format!("LAST_{}_DAYS", days.filter(|d| *d > 0).unwrap_or(30))
}

/// Google Ads client.
#[derive(Debug, Clone, Default)]
pub struct GoogleAds {
    config: GoogleAdsConfig,
}

#[allow(clippy::missing_errors_doc)]
impl GoogleAds {
    #[must_use]
    pub fn new(config: GoogleAdsConfig) -> Self {
        Self { config }
    }

    fn customer(&self, customer_id: Option<&str>) -> Result<String, InvalidCustomerId> {
        normalize_customer_id(
            customer_id
                .or(self.config.customer_id.as_deref())
                .unwrap_or_default(),
        )
    }

    async fn post(&self, path: &str, body: Value) -> Option<Value> {
        let c = &self.config;
        let mut request = PendingRequest::new().timeout(c.timeout).accept_json();
        if let Some(token) = c.access_token.as_deref().filter(|t| !t.is_empty()) {
            request = request.token(token);
        }
        if let Some(dev) = c.developer_token.as_deref().filter(|t| !t.is_empty()) {
            request = request.header("developer-token", dev);
        }
        if let Some(login) = c.login_customer_id.as_deref().filter(|t| !t.is_empty()) {
            request = request.header("login-customer-id", login.replace('-', ""));
        }
        let response = request
            .post(format!("{BASE_URL}/{}{path}", c.version))
            .json(body)
            .send()
            .await
            .ok()
            .filter(|r| !r.failed())?;
        response.json().ok()
    }

    /// Run a GAQL query; rows from every streamed chunk, empty on failure.
    pub async fn search(
        &self,
        query: &str,
        customer_id: Option<&str>,
    ) -> Result<Vec<Value>, InvalidCustomerId> {
        let customer = self.customer(customer_id)?;
        let chunks = self
            .post(
                &format!("/customers/{customer}/googleAds:searchStream"),
                json!({ "query": query }),
            )
            .await;
        Ok(chunks
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|chunk| chunk["results"].as_array().cloned().unwrap_or_default())
            .collect())
    }

    pub async fn account_info(
        &self,
        customer_id: Option<&str>,
    ) -> Result<Option<Value>, InvalidCustomerId> {
        let rows = self
            .search(
                "SELECT customer.id, customer.descriptive_name FROM customer",
                customer_id,
            )
            .await?;
        Ok(rows.into_iter().next())
    }

    pub async fn campaigns(
        &self,
        customer_id: Option<&str>,
    ) -> Result<Vec<Value>, InvalidCustomerId> {
        self.search(
            "SELECT campaign.id, campaign.name, campaign.status, campaign_budget.amount_micros FROM campaign ORDER BY campaign.id",
            customer_id,
        )
        .await
    }

    pub async fn campaigns_performance(
        &self,
        days: Option<u32>,
        customer_id: Option<&str>,
    ) -> Result<Vec<Value>, InvalidCustomerId> {
        let q = format!(
            "SELECT campaign.name, metrics.impressions, metrics.clicks, metrics.cost_micros, metrics.conversions FROM campaign WHERE segments.date DURING {}",
            date_range(days)
        );
        self.search(&q, customer_id).await
    }

    pub async fn ad_groups_performance(
        &self,
        days: Option<u32>,
        limit: Option<u32>,
        customer_id: Option<&str>,
    ) -> Result<Vec<Value>, InvalidCustomerId> {
        let limit = limit.map(|l| format!(" LIMIT {l}")).unwrap_or_default();
        let q = format!(
            "SELECT ad_group.name, metrics.impressions, metrics.clicks, metrics.conversions FROM ad_group WHERE segments.date DURING {}{limit}",
            date_range(days)
        );
        self.search(&q, customer_id).await
    }

    pub async fn keywords_performance(
        &self,
        days: Option<u32>,
        limit: u32,
        customer_id: Option<&str>,
    ) -> Result<Vec<Value>, InvalidCustomerId> {
        let q = format!(
            "SELECT ad_group_criterion.keyword.text, metrics.impressions, metrics.clicks, metrics.average_cpc FROM keyword_view WHERE segments.date DURING {} ORDER BY metrics.clicks DESC LIMIT {limit}",
            date_range(days)
        );
        self.search(&q, customer_id).await
    }

    pub async fn pause_campaign(
        &self,
        campaign_id: &str,
        customer_id: Option<&str>,
    ) -> Result<Option<Value>, InvalidCustomerId> {
        self.campaign_status(campaign_id, "PAUSED", customer_id)
            .await
    }

    pub async fn enable_campaign(
        &self,
        campaign_id: &str,
        customer_id: Option<&str>,
    ) -> Result<Option<Value>, InvalidCustomerId> {
        self.campaign_status(campaign_id, "ENABLED", customer_id)
            .await
    }

    async fn campaign_status(
        &self,
        campaign_id: &str,
        status: &str,
        customer_id: Option<&str>,
    ) -> Result<Option<Value>, InvalidCustomerId> {
        let customer = self.customer(customer_id)?;
        Ok(self
            .post(
                &format!("/customers/{customer}/campaigns:mutate"),
                json!({ "operations": [{
                    "update": { "resourceName": format!("customers/{customer}/campaigns/{campaign_id}"), "status": status },
                    "updateMask": "status",
                }] }),
            )
            .await)
    }

    /// Set a campaign budget to `amount` (account currency; sent as micros).
    pub async fn update_budget(
        &self,
        budget_id: &str,
        amount: f64,
        customer_id: Option<&str>,
    ) -> Result<Option<Value>, InvalidCustomerId> {
        let customer = self.customer(customer_id)?;
        #[allow(clippy::cast_possible_truncation)]
        let micros = (amount * 1_000_000.0).round() as i64;
        Ok(self
            .post(
                &format!("/customers/{customer}/campaignBudgets:mutate"),
                json!({ "operations": [{
                    "update": { "resourceName": format!("customers/{customer}/campaignBudgets/{budget_id}"), "amount_micros": micros.to_string() },
                    "updateMask": "amount_micros",
                }] }),
            )
            .await)
    }
}

/// Reads `GOOGLE_ADS_*` env vars and registers a shared [`GoogleAds`].
pub struct GoogleAdsServiceProvider;

impl ServiceProvider for GoogleAdsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let defaults = GoogleAdsConfig::default();
        let opt = |key: &str| env.get::<String>(key).filter(|v| !v.is_empty());
        config.set(GoogleAdsConfig {
            access_token: opt("GOOGLE_ADS_ACCESS_TOKEN"),
            developer_token: opt("GOOGLE_ADS_DEVELOPER_TOKEN"),
            customer_id: opt("GOOGLE_ADS_CUSTOMER_ID"),
            login_customer_id: opt("GOOGLE_ADS_LOGIN_CUSTOMER_ID"),
            version: opt("GOOGLE_ADS_API_VERSION").unwrap_or(defaults.version),
            timeout: env
                .get::<u64>("GOOGLE_ADS_TIMEOUT")
                .map_or(defaults.timeout, Duration::from_secs),
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<GoogleAdsConfig>().clone();
        app.instance(GoogleAds::new(config));
    }
}
