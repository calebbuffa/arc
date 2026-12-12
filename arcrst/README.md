# arcrst

A Rust client for the ArcGIS REST API. Query feature layers, work with portal
content, and access mapping, imagery, geocoding, and other ArcGIS services.

## Install

```toml
[dependencies]
arcrst = "0.2"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## Query a feature layer

```rust
use arcrst::{
    client::ArcGis,
    feature::{FeatureService, QueryRequest},
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = ArcGis::default();
    let layer = FeatureService::new(
        client,
        "https://example.com/arcgis/rest/services/MyService/FeatureServer",
    )
    .layer(0);

    let query = QueryRequest::new("1=1", vec!["*".into()])?;
    let results = layer.query(query).page().await?;
    println!("Found {} features", results.features.len());
    Ok(())
}
```

Replace the URL with a public feature service. Use `.collect().await?` instead
of `.page().await?` to fetch multiple pages; `.with_max_pages(n)` sets the
limit.

## Authentication

Connect to a portal with an API key, username and password, or OAuth client
credentials:

```rust
use arcrst::client::ArcGis;

fn main() -> Result<(), arcrst::error::Error> {
    let _client = ArcGis::connect("https://www.arcgis.com")?
        .with_api_key("your-api-key")?;

    // For a public portal, use explicit anonymous access instead:
    let _public = ArcGis::connect("https://www.arcgis.com")?
        .without_authentication();
    Ok(())
}
```

Use `.with_password(username, password)` or `.with_oauth(client_id,
client_secret)` for renewable credentials. Do not embed secrets in application
source code. The default HTTP transport uses Tokio and does not follow redirects.

## Documentation

See the [API documentation](https://docs.rs/arcrst) for services,
authentication options, and custom transports.

Licensed under Apache-2.0.
