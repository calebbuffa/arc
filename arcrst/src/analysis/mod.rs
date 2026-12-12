//! Stateless ArcGIS analysis and utility service operations.

mod geocoding;
mod geoenrichment;
mod geometry;
mod geoprocessing;
mod network;
mod raster;

pub use geocoding::{
    AddressCandidate, AddressCandidatesRequest, AddressCandidatesResponse, AddressSuggestion,
    AddressSuggestionRequest, AddressSuggestionsResponse, BatchGeocodeMatch, BatchGeocodeRequest,
    BatchGeocodeResponse, GeocodeService, MatchedAddress, ReverseGeocodeRequest,
    ReverseGeocodeResponse,
};
pub use geoenrichment::{GeoEnrichmentCountry, GeoEnrichmentService};
pub use geometry::{BufferRequest, GeometryService, GeometrySet};
pub use geoprocessing::{
    GeoprocessingService, GeoprocessingTask, GeoprocessingUploads, UploadedFile,
};
pub use network::{NetworkAnalysis, NetworkSolver};
pub use raster::{
    RasterAnalyticsResources, RasterAnalyticsService, RasterImageCollections, RasterJobs,
    RasterTasks,
};
