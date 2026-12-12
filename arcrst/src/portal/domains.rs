use super::PortalItem;
use crate::feature::SortOrder;
use crate::geometry::Point;
use crate::service::{Paged, extra_field, opt_setters, opt_string_setters, require_text};
use crate::{ArcGis, Error, Json, MultipartBody, OperationResult, RestEndpoint, job::json_fields};
use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Clone)]
pub struct PortalContent {
    endpoint: RestEndpoint,
}
#[derive(Clone)]
pub struct PortalUsers {
    endpoint: RestEndpoint,
}
#[derive(Clone)]
pub struct PortalGroups {
    endpoint: RestEndpoint,
}
#[derive(Clone)]
pub struct PortalSearch {
    endpoint: RestEndpoint,
    operation: String,
    parameters: Map<String, Value>,
}
#[derive(Clone)]
pub struct PortalUser {
    endpoint: RestEndpoint,
    username: String,
}
#[derive(Clone)]
pub struct PortalGroup {
    endpoint: RestEndpoint,
    group_id: String,
}
#[derive(Clone)]
pub struct PortalItemResource {
    endpoint: RestEndpoint,
    item_id: String,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ItemSharing {
    pub everyone: bool,
    pub org: bool,
    pub groups: Vec<String>,
    pub confirm_item_control: bool,
}

impl PortalContent {
    pub(crate) fn new(client: ArcGis, base_url: &str) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }
    pub fn item(&self, item_id: impl Into<String>) -> PortalItemResource {
        PortalItemResource {
            endpoint: self.endpoint.clone(),
            item_id: item_id.into(),
        }
    }
    pub fn search(&self, request: PortalSearchRequest) -> Paged<PortalSearch> {
        Paged::new(
            PortalSearch {
                endpoint: self.endpoint.clone(),
                operation: "search".to_owned(),
                parameters: request.fields(),
            },
            1_000,
        )
    }
    pub fn items(
        &self,
        owner: &str,
        folder_id: Option<&str>,
    ) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        let op = match folder_id {
            Some(fid) => format!("content/users/{owner}/{fid}"),
            None => format!("content/users/{owner}"),
        };
        self.endpoint.get_json(&op, &[])
    }
}

impl PortalItemResource {
    pub fn id(&self) -> &str {
        &self.item_id
    }
    pub fn metadata(&self) -> impl std::future::Future<Output = Result<PortalItem, Error>> + Send {
        self.endpoint
            .get_json(&format!("content/items/{}", self.item_id), &[])
    }
    pub fn data(&self) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        self.endpoint
            .get_json(&format!("content/items/{}/data", self.item_id), &[])
    }
    pub fn update(
        &self,
        fields: &[(String, String)],
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_form_json(&format!("content/items/{}/update", self.item_id), fields)
    }
    pub fn update_json(
        &self,
        body: &Json,
    ) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        self.endpoint
            .post_json(&format!("content/items/{}/update", self.item_id), body)
    }
    pub fn update_multipart(
        &self,
        body: MultipartBody,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_multipart_json(&format!("content/items/{}/update", self.item_id), body)
    }
    pub fn delete(
        &self,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_form_json(&format!("content/items/{}/delete", self.item_id), &[])
    }
    pub fn share(
        &self,
        sharing: ItemSharing,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        let fields = vec![
            ("everyone".to_owned(), sharing.everyone.to_string()),
            ("org".to_owned(), sharing.org.to_string()),
            ("groups".to_owned(), sharing.groups.join(",")),
        ];
        self.endpoint
            .post_form_json(&format!("content/items/{}/share", self.item_id), &fields)
    }
    pub fn unshare(
        &self,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_form_json(&format!("content/items/{}/unshare", self.item_id), &[])
    }
    pub fn resources(&self) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        self.endpoint
            .get_json(&format!("content/items/{}/resources", self.item_id), &[])
    }
    pub fn add_resource(
        &self,
        _name: &str,
        body: MultipartBody,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_multipart_json(
            &format!("content/items/{}/addResources", self.item_id),
            body,
        )
    }
    pub fn delete_resource(
        &self,
        rn: &str,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json(
            &format!("content/items/{}/deleteResources", self.item_id),
            &[("resource".to_owned(), rn.to_owned())],
        )
    }
}

/// A typed Portal search query, translated into ArcGIS's documented query
/// syntax (`owner:alice type:"Feature Service"`). For queries this builder
/// cannot express, `PortalSearchRequest::new` still accepts raw query text.
///
/// ```
/// use arcrst::portal::PortalQuery;
///
/// let query = PortalQuery::new()
///     .owner("alice")
///     .item_type("Feature Service")
///     .text("water quality");
/// assert_eq!(
///     query.to_string(),
///     "owner:alice type:\"Feature Service\" \"water quality\""
/// );
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortalQuery {
    terms: Vec<String>,
}

impl PortalQuery {
    /// Starts an empty query.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one `field:value` term. Values containing spaces are quoted.
    pub fn field(mut self, field: impl Into<String>, value: impl Into<String>) -> Self {
        let value = value.into();
        let term = if value.contains(' ') {
            format!("{}:\"{}\"", field.into(), value)
        } else {
            format!("{}:{}", field.into(), value)
        };
        self.terms.push(term);
        self
    }

    /// Adds a free-text term.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.terms.push(if text.contains(' ') {
            format!("\"{}\"", text)
        } else {
            text
        });
        self
    }

    /// Adds an `owner:<name>` term.
    pub fn owner(self, owner: impl Into<String>) -> Self {
        self.field("owner", owner)
    }

    /// Adds a `title:<text>` term.
    pub fn title(self, title: impl Into<String>) -> Self {
        self.field("title", title)
    }

    /// Adds a `type:<item type>` term.
    pub fn item_type(self, item_type: impl Into<String>) -> Self {
        self.field("type", item_type)
    }

    /// Adds a `tags:<tag>` term.
    pub fn tags(self, tag: impl Into<String>) -> Self {
        self.field("tags", tag)
    }

    /// Adds a `group:<id>` term.
    pub fn group(self, group_id: impl Into<String>) -> Self {
        self.field("group", group_id)
    }

    /// Adds an `access:<level>` term.
    pub fn access(self, level: impl Into<String>) -> Self {
        self.field("access", level)
    }
}

impl std::fmt::Display for PortalQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.terms.join(" "))
    }
}

/// Escapes a raw query term into a builder, as the low-level escape hatch.
impl From<&str> for PortalQuery {
    fn from(raw: &str) -> Self {
        Self {
            terms: vec![raw.to_owned()],
        }
    }
}

impl From<String> for PortalQuery {
    fn from(raw: String) -> Self {
        Self { terms: vec![raw] }
    }
}

/// Documented parameters for the Portal `/search` and user/group/item search
/// operations.
///
/// A query string plus the documented paging, sorting, and filtering options.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortalSearchRequest {
    /// Search query, using ArcGIS query syntax such as `owner:esri AND type:"Feature Service"`.
    pub q: String,
    /// Bounding-box filter, `[xmin, ymin, xmax, ymax]` in WGS84.
    pub bbox: Option<[f64; 4]>,
    /// Category filters.
    pub categories: Vec<String>,
    /// Sort field, such as `title` or `-created`.
    pub sort_field: Option<String>,
    /// Sort direction.
    pub sort_order: Option<SortOrder>,
    /// One-based index of the first result.
    pub start: Option<u32>,
    /// Maximum results per page (service caps at 100).
    pub num: Option<u32>,
    /// Search-center location, for distance ranking.
    pub location: Option<Point>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl PortalSearchRequest {
    /// Starts a search with one query string.
    ///
    /// # Errors
    /// Rejects an empty query string.
    pub fn new(q: impl Into<PortalQuery>) -> Result<Self, Error> {
        let q = q.into().to_string();
        require_text(&q, "portal search query must not be empty")?;
        Ok(Self {
            q,
            ..Default::default()
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("q".to_owned(), Value::String(self.q.clone()));
        if let Some(bbox) = self.bbox {
            fields.insert(
                "bbox".to_owned(),
                Value::String(
                    bbox.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(","),
                ),
            );
        }
        if let Some(location) = &self.location {
            fields.insert(
                "location".to_owned(),
                serde_json::to_value(location).expect("point serializes"),
            );
        }
        if !self.categories.is_empty() {
            fields.insert(
                "categories".to_owned(),
                Value::String(self.categories.join(",")),
            );
        }
        if let Some(sort_field) = self.sort_field.clone() {
            fields.insert("sortField".to_owned(), Value::String(sort_field));
        }
        if let Some(sort_order) = self.sort_order {
            fields.insert(
                "sortOrder".to_owned(),
                Value::String(sort_order.as_str().to_owned()),
            );
        }
        if let Some(start) = self.start {
            fields.insert("start".to_owned(), Value::from(start));
        }
        if let Some(num) = self.num {
            fields.insert("num".to_owned(), Value::from(num));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Typed response for Portal `/search` operations.
///
/// Known paging fields are typed; every field the service adds is retained
/// in [`PortalSearchResponse::extra`].
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalSearchResponse {
    /// One item per search hit.
    #[serde(default)]
    pub results: Vec<PortalItem>,
    /// One-based index of the next page, when more pages exist.
    pub next_start: Option<i64>,
    /// Total number of matching items.
    pub total: Option<u64>,
    /// One-based index of this page's first result.
    pub start: Option<u32>,
    /// Number of results in this page.
    pub num: Option<u32>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl crate::service::Page for PortalSearchResponse {
    fn exceeded(&self) -> bool {
        self.next_start.is_some_and(|next| next > 0)
    }

    fn merge(&mut self, page: Self) {
        self.results.extend(page.results);
        self.next_start = page.next_start;
        self.total = page.total;
    }
}

impl crate::service::Pager for PortalSearch {
    type Page = PortalSearchResponse;

    async fn fetch_page(&self) -> Result<PortalSearchResponse, Error> {
        self.endpoint
            .get_json(&self.operation, &json_fields(&self.parameters))
            .await
    }

    fn next_page(&self, page: &PortalSearchResponse) -> Option<Self> {
        let next = page.next_start?;
        if next <= 0 {
            return None;
        }
        let mut parameters = self.parameters.clone();
        parameters.insert("start".to_owned(), Value::from(next));
        Some(Self {
            endpoint: self.endpoint.clone(),
            operation: self.operation.clone(),
            parameters,
        })
    }
}
impl PortalUsers {
    pub(crate) fn new(client: ArcGis, base_url: &str) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }
    pub fn user(&self, username: impl Into<String>) -> PortalUser {
        PortalUser {
            endpoint: self.endpoint.clone(),
            username: username.into(),
        }
    }
}
impl PortalGroups {
    pub(crate) fn new(client: ArcGis, base_url: &str) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }
    pub fn group(&self, group_id: impl Into<String>) -> PortalGroup {
        PortalGroup {
            endpoint: self.endpoint.clone(),
            group_id: group_id.into(),
        }
    }
}
impl PortalUser {
    pub fn username(&self) -> &str {
        &self.username
    }
    pub fn metadata(&self) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        self.endpoint
            .get_json(&format!("community/users/{}", self.username), &[])
    }
    pub fn items(
        &self,
        folder_id: Option<&str>,
    ) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        let op = match folder_id {
            Some(fid) => format!("content/users/{}/{}", self.username, fid),
            None => format!("content/users/{}", self.username),
        };
        self.endpoint.get_json(&op, &[])
    }
    pub fn update(
        &self,
        fields: &[(String, String)],
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_form_json(&format!("community/users/{}/update", self.username), fields)
    }
    pub fn update_multipart(
        &self,
        body: MultipartBody,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_multipart_json(&format!("community/users/{}/update", self.username), body)
    }
    pub fn delete(
        &self,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_form_json(&format!("community/users/{}/delete", self.username), &[])
    }
    pub fn reassign_to(
        &self,
        target: &str,
    ) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        self.endpoint.post_form_json(
            &format!("community/users/{}/reassign", self.username),
            &[("targetUsername".to_owned(), target.to_owned())],
        )
    }
}
impl PortalGroup {
    pub fn id(&self) -> &str {
        &self.group_id
    }
    pub fn metadata(&self) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        self.endpoint
            .get_json(&format!("community/groups/{}", self.group_id), &[])
    }
    pub fn members(&self) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        self.endpoint
            .get_json(&format!("community/groups/{}/users", self.group_id), &[])
    }
    pub fn add_members(
        &self,
        users: &[String],
        admins: &[String],
    ) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        let mut fields = vec![("users".to_owned(), users.join(","))];
        if !admins.is_empty() {
            fields.push(("admins".to_owned(), admins.join(",")));
        }
        self.endpoint.post_form_json(
            &format!("community/groups/{}/addUsers", self.group_id),
            &fields,
        )
    }
    pub fn remove_members(
        &self,
        users: &[String],
    ) -> impl std::future::Future<Output = Result<Json, Error>> + Send {
        self.endpoint.post_form_json(
            &format!("community/groups/{}/removeUsers", self.group_id),
            &[("users".to_owned(), users.join(","))],
        )
    }
    pub fn reassign_to(
        &self,
        target: &str,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json(
            &format!("community/groups/{}/reassign", self.group_id),
            &[("targetUsername".to_owned(), target.to_owned())],
        )
    }
    pub fn delete(
        &self,
    ) -> impl std::future::Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_form_json(&format!("community/groups/{}/delete", self.group_id), &[])
    }
}

impl PortalSearchRequest {
    opt_string_setters!(sort_field => sort_field);
    opt_setters!(
        start => start : u32,
        num => num : u32,
        sort_order => sort_order : SortOrder
    );

    /// Sets the search-center location.
    pub fn location(mut self, value: Point) -> Self {
        self.location = Some(value);
        self
    }
}

impl PortalSearchRequest {
    /// Sets the bounding-box filter, `[xmin, ymin, xmax, ymax]` in WGS84.
    pub fn bbox(mut self, value: [f64; 4]) -> Self {
        self.bbox = Some(value);
        self
    }

    /// Adds one category filter.
    pub fn category(mut self, value: impl Into<String>) -> Self {
        self.categories.push(value.into());
        self
    }
}
