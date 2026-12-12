use std::sync::Arc;

use arcrst::client::MultipartBody;
use arcrst::feature::AttachmentFilter;
use arcrst::{client::ArcGis, feature::FeatureService};

#[tokio::main]
async fn main() {
    let portal_url = std::env::var("ARCGIS_PORTAL_URL").expect("ARCGIS_PORTAL_URL must be set");
    let username = std::env::var("ARCGIS_USERNAME").expect("ARCGIS_USERNAME must be set");
    let password = std::env::var("ARCGIS_PASSWORD").expect("ARCGIS_PASSWORD must be set");

    let _client = ArcGis::connect(portal_url)
        .expect("connect")
        .with_password(username, password)
        .expect("password");
    let _photograph: Arc<[u8]> = todo!();

    let _attachments = FeatureService::new(
        _client,
        "https://services.example.com/arcgis/rest/services/Inspections/FeatureServer",
    )
    .layer(0)
    .attachments();

    let mut upload = MultipartBody::new();
    upload.file(
        "attachment",
        Some("inspection.jpg"),
        Some("image/jpeg".to_owned()),
        _photograph,
    );
    _attachments
        .add("42", upload)
        .await
        .expect("add attachment");

    let listed = _attachments
        .query(AttachmentFilter::new().object_ids(vec![42]))
        .collect()
        .await
        .expect("query attachments");
    println!("{} groups", listed.groups.len());
}
