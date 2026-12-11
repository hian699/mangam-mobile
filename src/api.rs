use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::time::Duration;
use url::Url;

pub const DEFAULT_GATEWAY: &str = "https://hientruyen.online";
const LIMIT: usize = 20;
const CHUNK: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Network,
    Invalid,
    Missing,
    Restricted,
    SignIn,
    Verification,
    Busy,
}

impl Failure {
    pub fn text(self) -> &'static str {
        match self {
            Self::Network => "Không kết nối được. Kiểm tra mạng rồi thử lại.",
            Self::Invalid => "Không đọc được dữ liệu từ máy chủ.",
            Self::Missing => "Không tìm thấy nội dung này.",
            Self::Restricted => "Chương này không mở cho khách.",
            Self::SignIn => "Nội dung này yêu cầu đăng nhập. Hãy mở Hiên Truyện trên web.",
            Self::Verification => {
                "Máy chủ yêu cầu xác minh người dùng. Hãy mở Hiên Truyện trên web."
            }
            Self::Busy => "Máy chủ đang bận. Vui lòng thử lại sau.",
        }
    }
}

type Result<T> = std::result::Result<T, Failure>;

#[derive(Clone)]
pub struct Gateway {
    origin: Url,
    agent: ureq::Agent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CatalogSort {
    #[default]
    Updated,
    Latest,
    Views,
    Rating,
    Az,
    Za,
}

impl CatalogSort {
    pub const ALL: [Self; 6] = [
        Self::Updated,
        Self::Latest,
        Self::Views,
        Self::Rating,
        Self::Az,
        Self::Za,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Updated => "Mới cập nhật",
            Self::Latest => "Mới đăng",
            Self::Views => "Xem nhiều nhất",
            Self::Rating => "Đánh giá cao",
            Self::Az => "Tên A–Z",
            Self::Za => "Tên Z–A",
        }
    }

    fn param(self) -> &'static str {
        match self {
            Self::Updated => "updated",
            Self::Latest => "latest",
            Self::Views => "views",
            Self::Rating => "rating",
            Self::Az => "az",
            Self::Za => "za",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogQuery {
    pub keyword: String,
    pub sort: CatalogSort,
    pub tags: Vec<String>,
    pub status: Option<&'static str>,
    pub year: Option<i32>,
}

impl CatalogQuery {
    fn params(&self, offset: usize) -> Vec<(&'static str, String)> {
        let mut params = vec![
            ("sort", self.sort.param().into()),
            ("order", "desc".into()),
            ("limit", LIMIT.to_string()),
            ("offset", offset.to_string()),
        ];
        if !self.keyword.is_empty() {
            params.push(("q", self.keyword.clone()));
        }
        if let Some(status) = self.status {
            params.push(("status", status.into()));
        }
        if let Some(year) = self.year {
            params.push(("year", year.to_string()));
        }
        if !self.tags.is_empty() {
            params.push(("tag", self.tags.join(",")));
        }
        params
    }
}

#[derive(Clone, Deserialize)]
pub struct CatalogTag {
    pub name: String,
    pub slug: String,
    #[serde(rename = "_count")]
    count: Option<TagCount>,
}

#[derive(Clone, Deserialize)]
struct TagCount {
    manga_tags: usize,
}

impl CatalogTag {
    pub fn count(&self) -> usize {
        self.count.as_ref().map_or(0, |count| count.manga_tags)
    }
}

#[derive(Clone, Deserialize)]
pub struct PublicGroup {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub avatar_url: Option<String>,
    pub is_recruiting: bool,
    pub member_count: usize,
    pub manga_count: Option<usize>,
}

#[derive(Deserialize)]
pub struct PublicMember {
    pub user_id: String,
    pub display_name: Option<String>,
    pub role: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GroupDirectory {
    items: Vec<PublicGroup>,
    total: usize,
    page_size: usize,
}

impl GroupDirectory {
    fn next(&self, index: usize) -> Option<usize> {
        (!self.items.is_empty()
            && index.saturating_add(1).saturating_mul(self.page_size) < self.total)
            .then(|| index + 1)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Manga {
    pub id: String,
    pub slug: Option<String>,
    pub title: String,
    pub cover_url: Option<String>,
    pub author: Option<String>,
    pub author_name: Option<String>,
    pub description: Option<serde_json::Value>,
    pub chapters_count: Option<u64>,
    pub panorama_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct HomeManga {
    #[serde(flatten)]
    pub manga: Manga,
    pub status: Option<String>,
    pub release_year: Option<u32>,
    pub rating_avg: Option<f64>,
    #[serde(default)]
    pub rating_count: u64,
    #[serde(default)]
    pub view_count: u64,
    #[serde(default)]
    pub follower_count: u64,
    pub last_chapter_number: Option<f64>,
    pub last_chapter_approved_at: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct HomeShelves {
    pub latest: Vec<HomeManga>,
    pub random: Vec<HomeManga>,
    pub trending: Vec<HomeManga>,
}

#[derive(Clone, Deserialize)]
pub struct Topic {
    pub key: String,
    pub label: String,
}

impl Topic {
    pub fn slug(&self) -> Option<&str> {
        self.key
            .strip_prefix("tag:")
            .filter(|slug| !slug.is_empty())
    }
}

#[derive(Deserialize)]
pub struct GenreRanking {
    pub label: String,
    pub items: Vec<HomeManga>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentComments {
    pub items: Vec<RecentComment>,
    pub next_cursor: Option<String>,
}

#[derive(Deserialize)]
pub struct RecentComment {
    pub id: String,
    pub content: serde_json::Value,
    pub created_at: String,
    pub user: Option<CommentAuthor>,
    pub manga: Manga,
}

#[derive(Deserialize)]
pub struct CommentAuthor {
    pub display_name: Option<String>,
    pub username: Option<String>,
    pub avatar_url: Option<String>,
}

pub fn featured_titles(rows: Vec<HomeManga>) -> Vec<HomeManga> {
    let featured: Vec<_> = rows
        .into_iter()
        .filter(|row| {
            (row.last_chapter_number.is_some() || row.last_chapter_approved_at.is_some())
                && (row.view_count >= 100 || row.follower_count >= 10 || row.rating_count >= 3)
        })
        .take(8)
        .collect();
    if featured.len() < 3 {
        Vec::new()
    } else {
        featured
    }
}

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

impl Manga {
    pub fn key(&self) -> &str {
        self.slug
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.id)
    }

    pub fn summary(&self) -> Option<String> {
        plain_text(self.description.as_ref()?)
    }
}

pub fn plain_text(value: &serde_json::Value) -> Option<String> {
    fn collect(value: &serde_json::Value, out: &mut String) {
        if let Some(s) = value.as_str() {
            out.push_str(s);
        } else if let Some(s) = value.get("text").and_then(|v| v.as_str()) {
            out.push_str(s);
        } else if let Some(nodes) = value.get("content").and_then(|v| v.as_array()) {
            for node in nodes {
                collect(node, out);
            }
            if matches!(
                value.get("type").and_then(|v| v.as_str()),
                Some("paragraph" | "heading")
            ) {
                out.push('\n');
            }
        } else if let Some(nodes) = value.as_array() {
            for node in nodes {
                collect(node, out);
            }
        }
    }
    let mut text = String::new();
    // Feed descriptions may contain a serialized tiptap document rather than a JSON object.
    let document = value
        .as_str()
        .filter(|s| s.trim_start().starts_with('{'))
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
    collect(document.as_ref().unwrap_or(value), &mut text);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[derive(Clone, Debug, Deserialize)]
pub struct Chapter {
    pub id: String,
    pub chapter_number: f64,
    pub title: Option<String>,
    pub is_oneshot: bool,
    pub groups: Vec<Group>,
    pub image_count: u64,
}

impl Chapter {
    pub fn label(&self) -> String {
        if self.is_oneshot {
            "Chương độc bản".into()
        } else {
            format!("Chương {}", self.chapter_number)
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Group {
    pub name: String,
}

#[derive(Deserialize)]
pub struct Listing<T> {
    pub data: Vec<T>,
    pub total: Option<usize>,
}

impl<T> Listing<T> {
    fn next(&self, offset: usize) -> Option<usize> {
        let end = offset.saturating_add(self.data.len());
        (!self.data.is_empty() && self.total.map_or(self.data.len() == LIMIT, |n| end < n))
            .then_some(end)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Access {
    can_access: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub image_url: String,
    pub page_number: usize,
    pub real_page_number: Option<usize>,
    pub kind: PageKind,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PageKind {
    Image,
    Donate,
    Credit,
}

impl PageInfo {
    pub fn label(&self) -> String {
        match self.kind {
            PageKind::Image => format!("Trang {}", self.real_number()),
            PageKind::Donate => "Ủng hộ nhóm dịch".into(),
            PageKind::Credit => "Thông tin nhóm dịch".into(),
        }
    }

    pub fn real_number(&self) -> usize {
        self.real_page_number.unwrap_or(self.page_number)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pages {
    pub total_real_pages: usize,
    pub pages: Vec<PageInfo>,
    pub chunk: Chunk,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chunk {
    pub previous_chunk_start_page: Option<usize>,
    pub next_chunk_start_page: Option<usize>,
    pub chunk_start_page: usize,
    pub chunk_end_page: usize,
}

impl Gateway {
    pub fn new(value: &str) -> Result<Self> {
        let origin = Url::parse(value).map_err(|_| Failure::Invalid)?;
        if !safe_https(&origin)
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
        {
            return Err(Failure::Invalid);
        }
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(3)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        Ok(Self { origin, agent })
    }

    fn endpoint(&self, segments: &[&str], query: &[(&str, &str)]) -> Result<Url> {
        let mut url = self.origin.clone();
        url.path_segments_mut()
            .map_err(|_| Failure::Invalid)?
            .clear()
            .extend(segments);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query.iter().copied());
        }
        Ok(url)
    }

    fn get<T: DeserializeOwned>(&self, path: &[&str], query: &[(&str, &str)]) -> Result<T> {
        let url = self.endpoint(path, query)?;
        let mut response = self
            .agent
            .get(url.as_str())
            .header("Accept", "application/json")
            .call()
            .map_err(|_| Failure::Network)?;
        let status = response.status().as_u16();
        let json: serde_json::Value = response
            .body_mut()
            .with_config()
            .limit(2 * 1024 * 1024)
            .read_to_vec()
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        decode(status, json)
    }

    pub fn catalog(
        &self,
        filters: &CatalogQuery,
        offset: usize,
    ) -> Result<(Vec<Manga>, Option<usize>)> {
        let params = filters.params(offset);
        let params: Vec<_> = params
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        let result: Listing<Manga> = self.get(&["v1", "manga"], &params)?;
        let next = result.next(offset);
        Ok((result.data, next))
    }

    pub fn tags(&self, query: &str) -> Result<Vec<CatalogTag>> {
        self.get::<Data<Vec<CatalogTag>>>(&["v1", "tags"], &[("limit", "200"), ("q", query)])
            .map(|page| page.data)
    }

    pub fn groups(&self, index: usize) -> Result<(Vec<PublicGroup>, Option<usize>)> {
        let page = index.saturating_add(1).to_string();
        let directory = self
            .get::<Data<GroupDirectory>>(&["v1", "groups", "directory"], &[("page", &page)])?
            .data;
        let next = directory.next(index);
        Ok((directory.items, next))
    }

    pub fn group(&self, id: &str) -> Result<PublicGroup> {
        self.get::<Data<PublicGroup>>(&["v1", "groups", id], &[])
            .map(|response| response.data)
    }

    pub fn group_members(&self, id: &str) -> Result<Vec<PublicMember>> {
        self.get::<Data<Vec<PublicMember>>>(&["v1", "groups", id, "public-members"], &[])
            .map(|response| response.data)
    }

    pub fn group_manga(&self, id: &str, offset: usize) -> Result<(Vec<Manga>, Option<usize>)> {
        let result: Listing<Manga> = self.get(
            &["v1", "groups", id, "manga"],
            &[
                ("limit", &LIMIT.to_string()),
                ("offset", &offset.to_string()),
                ("sort", "newest"),
                ("view", "public"),
            ],
        )?;
        let next = result.next(offset);
        Ok((result.data, next))
    }

    pub fn home_featured(&self) -> Result<Vec<HomeManga>> {
        self.home::<HomeShelves>("feed", &[("limit", "24")])
            .map(|feed| featured_titles(feed.trending))
    }

    pub fn home_shelves(&self) -> Result<HomeShelves> {
        self.home("shelves", &[])
    }

    pub fn home_fresh(&self) -> Result<Vec<HomeManga>> {
        self.home("fresh-24h", &[("limit", "12")])
    }

    pub fn home_topics(&self) -> Result<Vec<Topic>> {
        self.home("topics", &[("limit", "10")])
    }

    pub fn home_views(&self) -> Result<Vec<HomeManga>> {
        self.home("top-views", &[("limit", "8")])
    }

    pub fn home_rating(&self) -> Result<Vec<HomeManga>> {
        self.home("top-rating", &[("limit", "8")])
    }

    pub fn home_genres(&self) -> Result<Vec<GenreRanking>> {
        self.home("top-genres", &[("genres", "3"), ("per_genre", "6")])
    }

    fn home<T: DeserializeOwned>(&self, route: &str, query: &[(&str, &str)]) -> Result<T> {
        self.get::<Data<T>>(&["v1", "home", route], query)
            .map(|r| r.data)
    }

    pub fn recent_comments(&self, cursor: Option<&str>) -> Result<RecentComments> {
        let mut query = vec![("limit", "20")];
        if let Some(cursor) = cursor {
            query.push(("cursor", cursor));
        }
        self.get::<Data<RecentComments>>(&["v1", "comments", "recent"], &query)
            .map(|r| r.data)
    }

    pub fn tag_catalog(&self, slug: &str, page: usize) -> Result<(Vec<Manga>, Option<usize>)> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct TagPage {
            items: Vec<Manga>,
            has_next: bool,
        }
        let result = self
            .get::<Data<TagPage>>(
                &["v1", "tags", slug, "manga"],
                &[
                    ("page", &page.saturating_add(1).to_string()),
                    ("perPage", "24"),
                ],
            )?
            .data;
        let next = (result.has_next && !result.items.is_empty()).then(|| page.saturating_add(1));
        Ok((result.items, next))
    }

    pub fn manga(&self, id: &str) -> Result<Manga> {
        #[derive(Deserialize)]
        struct Item {
            data: Manga,
        }
        self.get::<Item>(&["v1", "manga", id], &[]).map(|v| v.data)
    }

    pub fn chapters(&self, id: &str, offset: usize) -> Result<(Vec<Chapter>, Option<usize>)> {
        let result: Listing<Chapter> = self.get(
            &["v1", "manga", id, "chapters"],
            &[
                ("order", "desc"),
                ("has_images", "true"),
                ("limit", &LIMIT.to_string()),
                ("offset", &offset.to_string()),
            ],
        )?;
        let next = result.next(offset);
        Ok((result.data, next))
    }

    pub fn pages(&self, id: &str, start: usize) -> Result<Pages> {
        let access: Access = self.get(&["v1", "chapters", id, "access"], &[])?;
        if !access.can_access {
            return Err(Failure::Restricted);
        }
        self.get(
            &["v1", "chapters", id, "pages"],
            &[("start", &start.to_string()), ("size", &CHUNK.to_string())],
        )
    }

    pub fn image(&self, source: &str, is_protected: bool) -> Result<Vec<u8>> {
        let url = media_url(&self.origin, source, is_protected)?;
        let mut response = self
            .agent
            .get(url.as_str())
            .header(
                "Accept",
                "image/avif,image/webp,image/png,image/jpeg,image/gif",
            )
            .call()
            .map_err(|_| Failure::Network)?;
        match response.status().as_u16() {
            200 => response
                .body_mut()
                .with_config()
                .limit(18 * 1024 * 1024)
                .read_to_vec()
                .map_err(|_| Failure::Invalid),
            401 | 403 => Err(Failure::Restricted),
            404 => Err(Failure::Missing),
            429 | 500..=599 => Err(Failure::Busy),
            _ => Err(Failure::Invalid),
        }
    }
}

fn decode<T: DeserializeOwned>(status: u16, value: serde_json::Value) -> Result<T> {
    match (status, value.get("error").and_then(|v| v.as_str())) {
        (403, Some("human_verification_required")) => return Err(Failure::Verification),
        (401, _) => return Err(Failure::SignIn),
        (403, _) => return Err(Failure::Restricted),
        (404, _) => return Err(Failure::Missing),
        (429 | 500..=599, _) => return Err(Failure::Busy),
        (200..=299, _) if value.get("ok") == Some(&serde_json::Value::Bool(true)) => {}
        _ => return Err(Failure::Invalid),
    }
    serde_json::from_value(value).map_err(|_| Failure::Invalid)
}

fn safe_https(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
}

fn media_url(origin: &Url, value: &str, is_protected: bool) -> Result<Url> {
    let value = value.trim();
    if value.is_empty() || value.starts_with("//") || value.contains('\\') {
        return Err(Failure::Invalid);
    }
    let url = if let Ok(absolute) = Url::parse(value) {
        absolute
    } else if value.starts_with("/_img/") {
        origin.join(value).map_err(|_| Failure::Invalid)?
    } else if !is_protected {
        let key = value.trim_start_matches('/').trim_start_matches("_img/");
        if key
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
        {
            return Err(Failure::Invalid);
        }
        origin
            .join(&format!("/_img/{key}"))
            .map_err(|_| Failure::Invalid)?
    } else {
        return Err(Failure::Invalid);
    };
    if !safe_https(&url) || url.fragment().is_some() {
        return Err(Failure::Invalid);
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decodes_flat_envelopes_and_rejects_non_success() {
        let rows: Listing<Manga> = decode(200, json!({"ok":true,"data":[{"id":"1","slug":"mot","title":"Một","chapters_count":2}],"total":4})).unwrap();
        assert_eq!(rows.data[0].key(), "mot");
        assert_eq!(rows.next(0), Some(1));
        assert_eq!(
            decode::<Access>(200, json!({"ok":false,"canAccess":true})).err(),
            Some(Failure::Invalid)
        );
        assert_eq!(
            decode::<Access>(
                403,
                json!({"ok":false,"error":"human_verification_required"})
            )
            .err(),
            Some(Failure::Verification)
        );
        assert!(
            !decode::<Access>(200, json!({"ok":true,"canAccess":false}))
                .unwrap()
                .can_access
        );
    }

    #[test]
    fn home_cards_decode_without_a_catalog_chapter_count() {
        let page: Data<HomeShelves> = decode(200, json!({"ok":true,"data":{
            "latest":[{"id":"1","slug":"mua-thu","title":"Mùa thu","description":"{\"type\":\"doc\",\"content\":[{\"text\":\"Một câu chuyện\"}]}","last_chapter_number":12.5,"tags":null}],
            "trending":[],"random":[],"topRated":[]
        }})).unwrap();
        let row = &page.data.latest[0];
        assert_eq!(row.manga.key(), "mua-thu");
        assert_eq!(row.manga.chapters_count, None);
        assert_eq!(row.manga.summary().as_deref(), Some("Một câu chuyện"));
        assert_eq!(row.last_chapter_number, Some(12.5));
    }

    #[test]
    fn featured_requires_three_readable_titles_with_audience_signals_and_keeps_order() {
        let row = |id, chapter: Option<u32>, views, follows, ratings| {
            serde_json::from_value::<HomeManga>(
                json!({"id":id,"title":"Truyện","last_chapter_number":chapter,
                "view_count":views,"follower_count":follows,"rating_count":ratings}),
            )
            .unwrap()
        };
        let first = row("views", Some(0), 100, 0, 0);
        let second = row("follows", Some(1), 0, 10, 0);
        let third = row("ratings", Some(1), 0, 0, 3);
        assert!(featured_titles(vec![first.clone(), second.clone()]).is_empty());
        let featured = featured_titles(vec![
            row("unreadable", None, 1000, 0, 0),
            first,
            row("low", Some(1), 99, 9, 2),
            second,
            third,
        ]);
        let ids: Vec<_> = featured.iter().map(|r| r.manga.id.as_str()).collect();
        assert_eq!(ids, ["views", "follows", "ratings"]);
        assert_eq!(
            featured_titles(vec![row("readable", Some(1), 100, 0, 0); 24]).len(),
            8
        );
    }

    #[test]
    fn recent_comments_decode_public_links_and_opaque_cursor() {
        let page: Data<RecentComments> = decode(200, json!({"ok":true,"data":{
            "items":[{"id":"c1","created_at":"2026-01-01T09:00:00Z","user":null,
                "content":{"type":"doc","content":[{"type":"paragraph","content":[{"text":"Truyện hay"}]}]},
                "manga":{"id":"m1","title":"Mùa thu","slug":null}}], "nextCursor":"example-cursor"
        }})).unwrap();
        assert_eq!(page.data.next_cursor.as_deref(), Some("example-cursor"));
        assert_eq!(page.data.items[0].manga.key(), "m1");
        assert_eq!(
            plain_text(&page.data.items[0].content).as_deref(),
            Some("Truyện hay")
        );
    }

    #[test]
    fn virtual_credit_stays_in_issued_order() {
        let value = json!({"ok":true,"rev":1,"totalRealPages":6,"chunk":{"chunkStartPage":1,"chunkEndPage":4,"nextChunkStartPage":5},"pages":[{"imageUrl":"credits/c.avif","pageNumber":1,"realPageNumber":1,"kind":"CREDIT"},{"imageUrl":"/_img/c.avif?sig=x","pageNumber":1,"kind":"IMAGE"}]});
        let batch: Pages = decode(200, value).unwrap();
        assert_eq!(batch.pages[0].label(), "Thông tin nhóm dịch");
        assert_eq!(batch.pages[0].real_number(), 1);
        assert_eq!(batch.chunk.next_chunk_start_page, Some(5));
    }

    #[test]
    fn preserves_image_proofs_and_requires_https() {
        let origin = Url::parse("https://example.test").unwrap();
        let src = "/_img/chapters/a%20b.avif?sig=a%2Fb&ts=123";
        assert_eq!(
            media_url(&origin, src, true).unwrap().as_str(),
            format!("https://example.test{src}")
        );
        assert_eq!(
            media_url(&origin, "covers/a.avif", false).unwrap().path(),
            "/_img/covers/a.avif"
        );
        assert!(media_url(&origin, "chapters/a.avif", true).is_err());
        assert!(media_url(&origin, "http://example.test/cover", false).is_err());
    }

    #[test]
    fn encodes_path_segments_and_vietnamese_queries() {
        let gateway = Gateway::new("https://example.test").unwrap();
        let url = gateway
            .endpoint(&["v1", "manga", "a/b"], &[("q", "Gió & mưa")])
            .unwrap();
        assert_eq!(url.path(), "/v1/manga/a%2Fb");
        assert_eq!(url.query_pairs().next().unwrap().1, "Gió & mưa");
    }
}
