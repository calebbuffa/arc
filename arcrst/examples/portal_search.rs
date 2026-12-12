use arcrst::client::ArcGis;
use arcrst::portal::{PortalQuery, PortalSearchRequest};

#[tokio::main]
async fn main() {
    let client = ArcGis::connect("www.arcgis.com").expect("connect");
    let portal = client.portal().expect("portal");
    println!("{:?}", portal);
    let query = PortalQuery::new().item_type("Feature Layer");
    let results = portal
        .content()
        .search(PortalSearchRequest::new(query).expect("invalid request"))
        .with_max_pages(20)
        .collect()
        .await
        .expect("search failed");

    for item in &results.results {
        println!("{:?}", item);
    }
}
