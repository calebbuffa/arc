use arcrst::analysis::{BufferRequest, GeometryService, GeometrySet};
use arcrst::client::ArcGis;
use arcrst::error::Error;
use arcrst::geometry::{Geometry, LinearUnit, Point};

#[tokio::main]
async fn main() -> Result<(), Error> {
    let geometries = [Geometry::Point(
        Point::new(-117.1956, 34.0572).with_wkid(4326),
    )];
    let arcgis = ArcGis::default(); // Anonymous - fine for the geometry service

    // WGS84 (4326) uses degrees, not meters. ArcGIS buffers in `bufferSR`,
    // which defaults to the input SR, so buffering 10_000 meters without
    // projecting first means "10,000 degrees" - a planet-wrapping polygon
    // the service cannot construct. Project to Web Mercator (3857) first
    // so the meter distance is meaningful, then project the result back.
    let request = BufferRequest::new(geometries.to_vec(), vec![10_000.0])?
        .unit(LinearUnit::Meter)
        .buffer_srid(3857)
        .out_srid(4326);

    let result: GeometrySet = GeometryService::new(
        arcgis,
        "https://utility.arcgisonline.com/arcgis/rest/services/Geometry/GeometryServer",
    )
    .buffer(&request)
    .await?;

    for geometry in &result.geometries {
        println!("{geometry:#?}");
    }
    Ok(())
}
