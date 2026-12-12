use arcrst::ai::Prompt;
use arcrst::client::ArcGis;

#[tokio::main]
async fn main() {
    let portal_url = std::env::var("ARCGIS_PORTAL_URL").expect("ARCGIS_PORTAL_URL must be set");
    let username = std::env::var("ARCGIS_USERNAME").expect("ARCGIS_USERNAME must be set");
    let password = std::env::var("ARCGIS_PASSWORD").expect("ARCGIS_PASSWORD must be set");

    let arcgis = ArcGis::connect(&portal_url)
        .expect("connect")
        .with_password(username, password)
        .expect("password");
    let portal = arcgis.portal().expect("portal");
    let services = portal.services().await.expect("services");
    if let Some(ai_service) = services.ai() {
        let prompt = Prompt::keyed(
            "sentiment",
            "Classify the sentiment of this text as positive, negative, or neutral.",
        );
        let ai_text_service = ai_service.text();
        let result = ai_text_service
            .analyze("how are you today?", vec![prompt], None, None)
            .await
            .expect("analyze");
        println!("AI analyze result: {:?}", result);
    }
}
