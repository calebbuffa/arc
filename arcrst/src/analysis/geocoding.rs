//! ArcGIS GeocodeServer request handles.

use std::future::Future;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{
    ArcGis, Error, RestEndpoint,
    geometry::{Extent, Point},
    job::json_fields,
    service::{extra_field, opt_setters, opt_string_setters, plain_setters, require_text},
};
/// Handle for an ArcGIS geocoding REST endpoint.
#[derive(Clone)]
pub struct GeocodeService {
    endpoint: RestEndpoint,
}

/// Request for the GeocodeServer `findAddressCandidates` operation.
///
/// At least one of [`AddressCandidatesRequest::single_line`] (builder) or
/// [`AddressCandidatesRequest::address`] must be set; validated before any
/// I/O.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddressCandidatesRequest {
    /// Single-line address or free-form search text.
    pub single_line: Option<String>,
    /// Explicit address-field values, as ArcGIS address JSON.
    pub address: Option<Value>,
    /// Category filters, such as `Address` or `POI`.
    pub categories: Vec<String>,
    /// Comma-separated candidate fields to return.
    pub out_fields: Option<String>,
    /// WKID for returned geometries.
    pub out_srid: Option<u32>,
    /// Maximum number of candidates.
    pub max_locations: Option<u32>,
    /// Stores the result for later use; consumes credits when `true`.
    pub for_storage: bool,
    /// Language code for matched addresses.
    pub lang_code: Option<String>,
    /// Preferred label value set.
    pub preferred_label_values: Option<String>,
    /// Search-center location.
    pub location: Option<Point>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl AddressCandidatesRequest {
    /// Starts an empty candidate lookup.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the single-line address or free-form search text.
    pub fn single_line(mut self, text: impl Into<String>) -> Self {
        self.single_line = Some(text.into());
        self
    }

    /// Sets explicit address-field values, as ArcGIS address JSON.
    pub fn address(mut self, value: Value) -> Self {
        self.address = Some(value);
        self
    }

    /// Adds one category filter.
    pub fn category(mut self, value: impl Into<String>) -> Self {
        self.categories.push(value.into());
        self
    }

    opt_string_setters!(out_fields => out_fields, lang_code => lang_code, preferred_label_values => preferred_label_values);
    opt_setters!(out_srid => out_srid : u32, max_locations => max_locations : u32);
    plain_setters!(for_storage => for_storage : bool);

    /// Sets the search-center location.
    pub fn location(mut self, value: Point) -> Self {
        self.location = Some(value);
        self
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(text) = self.single_line.clone() {
            fields.insert("singleLine".to_owned(), Value::String(text));
        }
        if let Some(address) = self.address.clone() {
            fields.insert("address".to_owned(), address);
        }
        if !self.categories.is_empty() {
            fields.insert(
                "category".to_owned(),
                Value::String(self.categories.join(",")),
            );
        }
        if let Some(out_fields) = self.out_fields.clone() {
            fields.insert("outFields".to_owned(), Value::String(out_fields));
        }
        if let Some(srid) = self.out_srid {
            fields.insert("outSR".to_owned(), Value::from(srid));
        }
        if let Some(max) = self.max_locations {
            fields.insert("maxLocations".to_owned(), Value::from(max));
        }
        fields.insert("forStorage".to_owned(), Value::from(self.for_storage));
        if let Some(lang) = self.lang_code.clone() {
            fields.insert("langCode".to_owned(), Value::String(lang));
        }
        if let Some(labels) = self.preferred_label_values.clone() {
            fields.insert("preferredLabelValues".to_owned(), Value::String(labels));
        }
        if let Some(location) = &self.location {
            fields.insert(
                "location".to_owned(),
                serde_json::to_value(location).expect("point serializes"),
            );
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Request for the GeocodeServer `geocodeAddresses` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct BatchGeocodeRequest {
    /// Address record set, as ArcGIS record-set JSON.
    pub addresses: Value,
    /// Category filters, such as `Address` or `POI`.
    pub category: Option<String>,
    /// Stores results for later use; consumes credits when `true`.
    pub for_storage: bool,
    /// Language code for matched addresses.
    pub lang_code: Option<String>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

/// Request for the GeocodeServer `reverseGeocode` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct ReverseGeocodeRequest {
    /// Location to reverse geocode.
    pub location: Point,
    /// WKID of the input location.
    pub location_srid: Option<u32>,
    /// Returns the nearest street intersection.
    pub return_intersection: bool,
    /// Stores the result for later use; consumes credits when `true`.
    pub for_storage: bool,
    /// Language code for the matched address.
    pub lang_code: Option<String>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

/// Request for the GeocodeServer `suggest` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct AddressSuggestionRequest {
    /// Partial search text to complete.
    pub text: String,
    /// Maximum number of suggestions.
    pub max_results: Option<u32>,
    /// Search-center location.
    pub location: Option<Point>,
    /// Category filters.
    pub category: Option<String>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl GeocodeService {
    /// Creates a handle rooted at the service's REST endpoint.
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }

    /// Returns the underlying explicit endpoint for all documented operations.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves root service metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Executes a `findAddressCandidates` lookup.
    ///
    /// # Errors
    /// Rejects requests with neither a single-line address nor explicit
    /// address fields.
    pub fn find_address_candidates(
        &self,
        request: &AddressCandidatesRequest,
    ) -> impl Future<Output = Result<AddressCandidatesResponse, Error>> + Send {
        let prepared = if request.single_line.is_none() && request.address.is_none() {
            Err(Error::InvalidRequest(
                "candidate lookup requires single_line or address fields",
            ))
        } else {
            Ok(request.fields())
        };
        let endpoint = self.endpoint.clone();
        async move {
            let fields = prepared?;
            endpoint
                .post_form_json("findAddressCandidates", &json_fields(&fields))
                .await
        }
    }

    /// Executes a `geocodeAddresses` batch lookup.
    pub fn geocode_addresses(
        &self,
        request: &BatchGeocodeRequest,
    ) -> impl Future<Output = Result<BatchGeocodeResponse, Error>> + Send {
        self.endpoint
            .post_form_json("geocodeAddresses", &json_fields(&request.fields()))
    }

    /// Executes a `reverseGeocode` lookup.
    pub fn reverse_geocode(
        &self,
        request: &ReverseGeocodeRequest,
    ) -> impl Future<Output = Result<ReverseGeocodeResponse, Error>> + Send {
        self.endpoint
            .post_form_json("reverseGeocode", &json_fields(&request.fields()))
    }

    /// Executes a `suggest` lookup.
    pub fn suggest(
        &self,
        request: &AddressSuggestionRequest,
    ) -> impl Future<Output = Result<AddressSuggestionsResponse, Error>> + Send {
        self.endpoint
            .post_form_json("suggest", &json_fields(&request.fields()))
    }
}

impl BatchGeocodeRequest {
    /// Sets the category filter.
    pub fn category(mut self, value: impl Into<String>) -> Self {
        self.category = Some(value.into());
        self
    }

    /// Stores results for later use; consumes credits when `true`.
    pub fn for_storage(mut self, value: bool) -> Self {
        self.for_storage = value;
        self
    }

    /// Sets the language code for matched addresses.
    pub fn lang_code(mut self, value: impl Into<String>) -> Self {
        self.lang_code = Some(value.into());
        self
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("addresses".to_owned(), self.addresses.clone());
        if let Some(category) = self.category.clone() {
            fields.insert("category".to_owned(), Value::String(category));
        }
        fields.insert("forStorage".to_owned(), Value::from(self.for_storage));
        if let Some(lang) = self.lang_code.clone() {
            fields.insert("langCode".to_owned(), Value::String(lang));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl ReverseGeocodeRequest {
    /// Sets the WKID of the input location.
    pub fn location_srid(mut self, value: u32) -> Self {
        self.location_srid = Some(value);
        self
    }

    /// Returns the nearest street intersection.
    pub fn return_intersection(mut self, value: bool) -> Self {
        self.return_intersection = value;
        self
    }

    /// Stores the result for later use; consumes credits when `true`.
    pub fn for_storage(mut self, value: bool) -> Self {
        self.for_storage = value;
        self
    }

    /// Sets the language code for the matched address.
    pub fn lang_code(mut self, value: impl Into<String>) -> Self {
        self.lang_code = Some(value.into());
        self
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert(
            "location".to_owned(),
            serde_json::to_value(&self.location).expect("point serializes"),
        );
        if let Some(srid) = self.location_srid {
            fields.insert("locationSR".to_owned(), Value::from(srid));
        }
        fields.insert(
            "returnIntersection".to_owned(),
            Value::from(self.return_intersection),
        );
        fields.insert("forStorage".to_owned(), Value::from(self.for_storage));
        if let Some(lang) = self.lang_code.clone() {
            fields.insert("langCode".to_owned(), Value::String(lang));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl AddressSuggestionRequest {
    /// Starts a suggestion request for one search string.
    ///
    /// # Errors
    /// Rejects an empty search string.
    pub fn new(text: impl Into<String>) -> Result<Self, Error> {
        let text = text.into();
        require_text(&text, "suggest search text must not be empty")?;
        Ok(Self {
            text,
            max_results: None,
            location: None,
            category: None,
            extra: Map::new(),
        })
    }

    /// Sets the maximum number of suggestions.
    pub fn max_results(mut self, value: u32) -> Self {
        self.max_results = Some(value);
        self
    }

    /// Sets the search-center location.
    pub fn location(mut self, value: Point) -> Self {
        self.location = Some(value);
        self
    }

    /// Sets the category filter.
    pub fn category(mut self, value: impl Into<String>) -> Self {
        self.category = Some(value.into());
        self
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("text".to_owned(), Value::String(self.text.clone()));
        if let Some(max) = self.max_results {
            fields.insert("maxSuggestions".to_owned(), Value::from(max));
        }
        if let Some(location) = &self.location {
            fields.insert(
                "location".to_owned(),
                serde_json::to_value(location).expect("point serializes"),
            );
        }
        if let Some(category) = self.category.clone() {
            fields.insert("category".to_owned(), Value::String(category));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Response for `findAddressCandidates`.
#[derive(Clone, Debug, Deserialize)]
pub struct AddressCandidatesResponse {
    /// Matched address candidates.
    #[serde(default)]
    pub candidates: Vec<AddressCandidate>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One matched address candidate.
#[derive(Clone, Debug, Deserialize)]
pub struct AddressCandidate {
    /// Formatted address text.
    pub address: Option<String>,
    /// Matched point location.
    pub location: Option<Point>,
    /// Matched extent.
    pub extent: Option<Extent>,
    /// Match score.
    pub score: Option<f64>,
    /// Candidate attribute fields.
    pub attributes: Option<Map<String, Value>>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Response for `geocodeAddresses`.
#[derive(Clone, Debug, Deserialize)]
pub struct BatchGeocodeResponse {
    /// One match per input address record.
    #[serde(default)]
    pub locations: Vec<BatchGeocodeMatch>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One batch-geocoding match.
#[derive(Clone, Debug, Deserialize)]
pub struct BatchGeocodeMatch {
    /// Result ID within the batch.
    pub result_id: Option<u32>,
    /// Formatted address text.
    pub address: Option<String>,
    /// Matched point location.
    pub location: Option<Point>,
    /// Match score.
    pub score: Option<f64>,
    /// Match attribute fields.
    pub attributes: Option<Map<String, Value>>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Response for `reverseGeocode`.
#[derive(Clone, Debug, Deserialize)]
pub struct ReverseGeocodeResponse {
    /// The matched address.
    pub address: Option<MatchedAddress>,
    /// The matched point location.
    pub location: Option<Point>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The address portion of a reverse-geocode match.
#[derive(Clone, Debug, Deserialize)]
pub struct MatchedAddress {
    /// Formatted address text.
    pub address: Option<String>,
    /// Matched street address fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Response for `suggest`.
#[derive(Clone, Debug, Deserialize)]
pub struct AddressSuggestionsResponse {
    /// Search-text suggestions.
    #[serde(default)]
    pub suggestions: Vec<AddressSuggestion>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One address-text suggestion.
#[derive(Clone, Debug, Deserialize)]
pub struct AddressSuggestion {
    /// Suggested search text.
    pub text: Option<String>,
    /// Magic key to pass to a candidate lookup.
    pub magic_key: Option<String>,
    /// Whether the suggestion is a collection placeholder.
    pub is_collection: Option<bool>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
