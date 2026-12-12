use arcrst::{
    client::ArcGis,
    feature::{FeatureService, FeatureSet, QueryRequest},
};

#[derive(Debug, serde::Deserialize, Clone)]
struct OsmAttribute {
    osm_id: u32,
    osm_version: u32,
}

#[tokio::main]
async fn main() {
    let client = ArcGis::default();
    let layer = FeatureService::new(
        client,
        "https://services6.arcgis.com/Do88DoK2xjTUCXd1/arcgis/rest/services/OSM_NA_Buildings/FeatureServer",
    )
    .layer(0);
    let fset: FeatureSet<OsmAttribute> = layer
        .query_as(
            QueryRequest::new(
                "osm_id2 = 531139209",
                vec!["osm_id".to_owned(), "osm_version".to_owned()],
            )
            .expect("query request"),
        )
        .with_max_pages(50)
        .collect()
        .await
        .expect("collect");

    println!("{:?}", fset);
}
