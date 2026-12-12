use arcrst::analysis::{AddressCandidatesRequest, GeocodeService};
use arcrst::client::ArcGis;

#[tokio::main]
async fn main() {
    let client = ArcGis::default(); // You need to log into your account.
    let candidates = GeocodeService::new(
        client,
        "https://geocode-api.arcgis.com/arcgis/rest/services/World/GeocodeServer",
    )
    .find_address_candidates(
        &AddressCandidatesRequest::new()
            .single_line("380 New York St, Redlands, CA")
            .max_locations(1),
    )
    .await
    .expect("find address candidates");

    if let Some(candidate) = candidates.candidates.first() {
        println!("{:?}", candidate);
    }
}
