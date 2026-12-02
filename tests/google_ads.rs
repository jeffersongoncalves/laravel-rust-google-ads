use laravel::Application;
use laravel::config::Env;
use laravel::http::client;
use laravel_rust_google_ads::{GoogleAds, GoogleAdsConfig, date_range, normalize_customer_id};
use serde_json::{Value, json};

fn ads() -> GoogleAds {
    GoogleAds::new(GoogleAdsConfig {
        access_token: Some("tok".into()),
        developer_token: Some("dev".into()),
        customer_id: Some("123-456-7890".into()),
        login_customer_id: Some("999-000-1111".into()),
        ..GoogleAdsConfig::default()
    })
}

#[test]
fn helpers() {
    assert_eq!(
        normalize_customer_id("customers/123-456").unwrap(),
        "123456"
    );
    assert!(normalize_customer_id("abc").is_err());
    assert_eq!(date_range(None), "LAST_30_DAYS");
    assert_eq!(date_range(Some(7)), "LAST_7_DAYS");
}

#[tokio::test]
async fn search_flattens_stream_chunks_and_sends_headers() {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(async || {
            let http = client::fake()
                .with(
                    "*googleAds:searchStream",
                    json!([{ "results": [{ "campaign": { "id": "1" } }] }, { "results": [{ "campaign": { "id": "2" } }] }]),
                )
                .with("*campaignBudgets:mutate", json!({ "results": [] }));
            let ads = ads();

            let rows = ads.campaigns(None).await.unwrap();
            assert_eq!(rows.len(), 2);
            ads.update_budget("55", 12.5, Some("111")).await.unwrap();

            let sent = http.sent();
            assert_eq!(
                sent[0].url(),
                "https://googleads.googleapis.com/v19/customers/1234567890/googleAds:searchStream"
            );
            assert_eq!(sent[0].header("authorization"), Some("Bearer tok"));
            assert_eq!(sent[0].header("developer-token"), Some("dev"));
            assert_eq!(sent[0].header("login-customer-id"), Some("9990001111"));
            let budget: Value = sent[1].json().unwrap();
            assert_eq!(budget["operations"][0]["update"]["amount_micros"], "12500000");
            assert_eq!(
                budget["operations"][0]["update"]["resourceName"],
                "customers/111/campaignBudgets/55"
            );
        })
        .await;
}

#[tokio::test]
async fn failures_are_empty() {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(async || {
            let _http = client::fake().with("*", client::response().status(401));
            assert!(ads().campaigns(None).await.unwrap().is_empty());
            assert_eq!(ads().pause_campaign("1", None).await.unwrap(), None);
            assert!(
                GoogleAds::default().campaigns(None).await.is_err(),
                "no customer id"
            );
        })
        .await;
}
