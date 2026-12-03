![Laravel Rust Google Ads](banners/laravel-rust-google-ads.png)

# Laravel Rust Google Ads

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-google-ads?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-google-ads/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-google-ads/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-google-ads/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-google-ads?style=flat-square)](LICENSE.md)

Google Ads REST client for [Laravel for Rust](https://laravel.com/rust). It covers:

- GAQL search (streamed) and account info;
- campaigns and performance for campaigns, ad groups and keywords;
- pausing and enabling campaigns, and updating budgets.

Failed calls return empty results rather than errors, like the PHP package. Built on the framework's HTTP client — `laravel::http::client::fake()` works in your tests.

Rust port of [jeffersongoncalves/laravel-google-ads](https://github.com/jeffersongoncalves/laravel-google-ads).

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-google-ads = { git = "https://github.com/jeffersongoncalves/laravel-rust-google-ads" }
```

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_rust_google_ads::GoogleAdsServiceProvider);
    })
```

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `GOOGLE_ADS_ACCESS_TOKEN` | — | OAuth access token |
| `GOOGLE_ADS_DEVELOPER_TOKEN` | — | |
| `GOOGLE_ADS_CUSTOMER_ID` | — | Default account (`123-456-7890` works) |
| `GOOGLE_ADS_LOGIN_CUSTOMER_ID` | — | Manager account, sent as `login-customer-id` |
| `GOOGLE_ADS_API_VERSION` | `v19` | |
| `GOOGLE_ADS_TIMEOUT` | `8` | Seconds |

## Usage

```rust
use laravel::container::Inject;
use laravel_rust_google_ads::{GoogleAds, InvalidCustomerId};

async fn example(ads: Inject<GoogleAds>) -> Result<(), InvalidCustomerId> {
    ads.account_info(None).await?;
    ads.campaigns(None).await?;
    ads.campaigns_performance(Some(7), None).await?;          // LAST_7_DAYS
    ads.ad_groups_performance(Some(30), Some(10), None).await?;
    ads.keywords_performance(None, 50, Some("987-654-3210")).await?;
    ads.pause_campaign("123", None).await?;
    ads.enable_campaign("123", None).await?;
    ads.update_budget("456", 25.0, None).await?;               // sent as 25000000 micros
    ads.search("SELECT customer.id FROM customer", None).await?;
    Ok(())
}
```

Each method takes an optional customer id, which overrides `GOOGLE_ADS_CUSTOMER_ID`. The only error is `InvalidCustomerId`, returned when the id isn't numeric after removing dashes and a `customers/` prefix. A failed call returns an empty list or `None`.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
