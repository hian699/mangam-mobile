use super::widgets::*;
use super::{Reader, Screen};
use crate::api::{CatalogTag, CreatorProfile, DirectoryItem, Failure};
use gpui_kit::*;
use icu_collator::{Collator, options::CollatorOptions};
use icu_locale::locale;
use percent_encoding::percent_decode_str;
use unicode_normalization::UnicodeNormalization;

const PAGE_SIZE: usize = 40;
const PROFILE_BATCH: usize = 20;
const LETTERS: [char; 26] = [
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S',
    'T', 'U', 'V', 'W', 'X', 'Y', 'Z',
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Tags,
    Authors,
    Artists,
    Groups,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Tags, Self::Authors, Self::Artists, Self::Groups];

    fn label(self) -> &'static str {
        match self {
            Self::Tags => "Thẻ",
            Self::Authors => "Tác giả",
            Self::Artists => "Họa sĩ",
            Self::Groups => "Nhóm dịch",
        }
    }

    fn profile_label(self) -> &'static str {
        match self {
            Self::Authors => "tác giả",
            Self::Artists => "họa sĩ",
            _ => "",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Letter {
    #[default]
    All,
    Number,
    Alpha(char),
}

pub(super) struct Catalog {
    kind: Kind,
    letter: Letter,
    page: usize,
    busy: bool,
    rows: Option<Result<Vec<DirectoryItem>, Failure>>,
    load_generation: u64,
}

pub(super) struct Profile {
    kind: Kind,
    slug: String,
    data: Option<Result<CreatorProfile, Failure>>,
    visible: usize,
}

fn bucket(label: &str) -> Letter {
    // Match the web's NFD buckets (including Latin names outside Vietnamese).
    let first = label
        .trim()
        .nfd()
        .find(|ch| !('\u{0300}'..='\u{036f}').contains(ch));
    match first {
        Some('đ' | 'Đ') => Letter::Alpha('D'),
        Some(ch) if ch.is_ascii_alphabetic() => Letter::Alpha(ch.to_ascii_uppercase()),
        _ => Letter::Number,
    }
}

struct CatalogPage<'a> {
    rows: Vec<&'a DirectoryItem>,
    total: usize,
    pages: usize,
    current: usize,
}

fn page_rows(rows: &[DirectoryItem], letter: Letter, page: usize) -> CatalogPage<'_> {
    let mut matching: Vec<_> = rows
        .iter()
        .filter(|row| letter == Letter::All || bucket(&row.label) == letter)
        .collect();
    let total = matching.len();
    let pages = total.div_ceil(PAGE_SIZE).max(1);
    let current = page.clamp(1, pages);
    let start = (current - 1) * PAGE_SIZE;
    matching.truncate((start + PAGE_SIZE).min(total));
    matching.drain(..start);
    CatalogPage {
        rows: matching,
        total,
        pages,
        current,
    }
}

fn sort_rows(rows: &mut [DirectoryItem]) -> Result<(), Failure> {
    let collator = Collator::try_new(locale!("vi").into(), CollatorOptions::default())
        .map_err(|_| Failure::Invalid)?;
    rows.sort_by(|a, b| collator.compare(&a.label, &b.label));
    Ok(())
}

fn creator_slug(href: &str, prefix: &str) -> Option<String> {
    let segment = href.strip_prefix(prefix)?;
    if segment.is_empty() || segment.contains(['/', '\\', '?', '#']) {
        return None;
    }
    let slug = percent_decode_str(segment).decode_utf8().ok()?;
    (!matches!(&*slug, "." | "..")
        && !slug.contains(['/', '\\'])
        && !slug.chars().any(char::is_control))
    .then(|| slug.into_owned())
}

impl Reader {
    pub(super) fn open_creator_catalog(&mut self, cx: &mut Context<Self>) {
        self.push(
            Screen::CreatorCatalog(Box::new(Catalog {
                kind: Kind::default(),
                letter: Letter::All,
                page: 1,
                busy: false,
                rows: None,
                load_generation: 0,
            })),
            cx,
        );
        self.load_creator_catalog(cx);
    }

    fn load_creator_catalog(&mut self, cx: &mut Context<Self>) {
        let screen_id = self.top().id;
        let Some(Screen::CreatorCatalog(view)) = self.find(screen_id) else {
            return;
        };
        if view.busy {
            return;
        }
        view.busy = true;
        view.rows = None;
        let generation = view.load_generation;
        let kind = view.kind;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move {
            let gateway = gateway?;
            let mut rows = match kind {
                Kind::Tags => gateway
                    .tags("")
                    .map(|tags| tags.into_iter().filter_map(tag_item).collect()),
                Kind::Authors => gateway.creator_catalog(false),
                Kind::Artists => gateway.creator_catalog(true),
                Kind::Groups => gateway.group_catalog(),
            }?;
            // The group endpoint is already ordered by the gateway, as on web.
            if kind != Kind::Groups {
                sort_rows(&mut rows)?;
            }
            Ok(rows)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(Screen::CreatorCatalog(view)) = this.find(screen_id) else {
                    return;
                };
                if view.load_generation != generation {
                    return;
                }
                view.busy = false;
                view.rows = Some(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn select_catalog_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let Some(Screen::CreatorCatalog(view)) =
            self.stack.last_mut().map(|entry| &mut entry.screen)
        else {
            return;
        };
        if view.kind == kind {
            return;
        }
        view.kind = kind;
        view.letter = Letter::All;
        view.page = 1;
        view.rows = None;
        view.busy = false;
        view.load_generation = view.load_generation.wrapping_add(1);
        self.top().scroll.set_offset(super::point(px(0.), px(0.)));
        self.load_creator_catalog(cx);
    }

    fn select_catalog_letter(&mut self, letter: Letter, cx: &mut Context<Self>) {
        if let Some(Screen::CreatorCatalog(view)) =
            self.stack.last_mut().map(|entry| &mut entry.screen)
        {
            view.letter = letter;
            view.page = 1;
            self.top().scroll.set_offset(super::point(px(0.), px(0.)));
            cx.notify();
        }
    }

    fn set_catalog_page(&mut self, page: usize, cx: &mut Context<Self>) {
        if let Some(Screen::CreatorCatalog(view)) =
            self.stack.last_mut().map(|entry| &mut entry.screen)
        {
            view.page = page;
            self.top().scroll.set_offset(super::point(px(0.), px(0.)));
            cx.notify();
        }
    }

    fn open_directory_item(&mut self, kind: Kind, item: &DirectoryItem, cx: &mut Context<Self>) {
        match kind {
            Kind::Authors | Kind::Artists => {
                let prefix = if kind == Kind::Authors {
                    "/author/"
                } else {
                    "/artist/"
                };
                let Some(slug) = creator_slug(&item.href, prefix) else {
                    return;
                };
                self.push(
                    Screen::CreatorProfile(Box::new(Profile {
                        kind,
                        slug,
                        data: None,
                        visible: PROFILE_BATCH,
                    })),
                    cx,
                );
                self.load_creator_profile(cx);
            }
            Kind::Groups => {
                let group = crate::api::PublicGroup {
                    id: item.id.clone(),
                    name: item.label.clone(),
                    description: None,
                    avatar_url: None,
                    is_recruiting: false,
                    member_count: 0,
                    manga_count: Some(item.count),
                };
                self.open_group(group, cx);
            }
            Kind::Tags => self.open_browse(item.label.clone(), Some(item.id.clone()), cx),
        }
    }

    fn load_creator_profile(&mut self, cx: &mut Context<Self>) {
        let screen_id = self.top().id;
        let Some(Screen::CreatorProfile(view)) = self.find(screen_id) else {
            return;
        };
        if view.data.as_ref().is_some_and(Result::is_ok) {
            return;
        }
        view.data = None;
        let slug = view.slug.clone();
        let artist = view.kind == Kind::Artists;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.creator_profile(artist, &slug) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(Screen::CreatorProfile(view)) = this.find(screen_id) else {
                    return;
                };
                view.data = Some(result);
                let covers = match &view.data {
                    Some(Ok(profile)) => profile
                        .mangas
                        .iter()
                        .take(view.visible)
                        .filter_map(|work| work.manga.cover_url.clone())
                        .collect::<Vec<_>>(),
                    _ => Vec::new(),
                };
                this.fetch_art(covers.iter().map(String::as_str), false, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn creator_catalog_view(
        &self,
        view: &Catalog,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut body = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(Heading::h1("Danh mục"))
            .child(CopyText::muted(
                "Duyệt nội dung công khai theo tên và chữ cái.",
            ));
        body = body.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(Kind::ALL.into_iter().map(|kind| {
                    let selected = view.kind == kind;
                    Button::new(SharedString::from(format!("creator-tab-{}", kind.label())))
                        .label(kind.label())
                        .with_size(px(48.))
                        .min_h(px(48.))
                        .min_w(px(48.))
                        .toggled(selected)
                        .when(selected, |button| button.primary())
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.select_catalog_kind(kind, cx)),
                        )
                })),
        );
        let letters = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .child(letter_button(
                "letter-all",
                "Tất cả",
                view.letter == Letter::All,
                Letter::All,
                cx,
            ))
            .child(letter_button(
                "letter-number",
                "0–9",
                view.letter == Letter::Number,
                Letter::Number,
                cx,
            ))
            .children(LETTERS.into_iter().map(|letter| {
                let value = Letter::Alpha(letter);
                letter_button(
                    SharedString::from(format!("letter-{letter}")),
                    &letter.to_string(),
                    view.letter == value,
                    value,
                    cx,
                )
            }));
        body = body.child(letters);

        match &view.rows {
            None if view.busy => body.child(CopyText::muted("Đang tải danh mục…")),
            None => body.child(self.action(
                "load-creator-catalog",
                "Tải danh mục",
                |this, _, cx| this.load_creator_catalog(cx),
                cx,
            )),
            Some(Err(error)) => body
                .child(self.status("Không tải được danh mục", error.text()))
                .child(self.action(
                    "retry-creator-catalog",
                    "Thử lại",
                    |this, _, cx| this.load_creator_catalog(cx),
                    cx,
                )),
            Some(Ok(rows)) => {
                let page = page_rows(rows, view.letter, view.page);
                let start = (page.current - 1) * PAGE_SIZE + 1;
                let end = start + page.rows.len().saturating_sub(1);
                let list = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(page.rows.iter().map(|&item| {
                        let item = item.clone();
                        let label = item.label.clone();
                        let count = item.count;
                        let kind = view.kind;
                        Button::new(SharedString::from(format!("directory-{}", item.id)))
                            .with_size(px(52.))
                            .min_h(px(52.))
                            .accessibility_label(format!("{label}, {count} truyện"))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(CopyText::body(label))
                                    .child(CopyText::caption(format!("{count} truyện"))),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_directory_item(kind, &item, cx)
                            }))
                    }));
                let range_label = if page.rows.is_empty() {
                    "0 mục".to_owned()
                } else {
                    format!("Mục {start}–{end} / {}", page.total)
                };
                body = body
                    .child(CopyText::caption(range_label))
                    .child(if page.rows.is_empty() {
                        div()
                            .py_8()
                            .child(CopyText::muted("Không có mục trong chữ cái này."))
                    } else {
                        list
                    });
                if page.pages > 1 {
                    let current = page.current;
                    let pages = page.pages;
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(if current > 1 {
                                self.action(
                                    "catalog-previous",
                                    "Trước",
                                    move |this, _, cx| this.set_catalog_page(current - 1, cx),
                                    cx,
                                )
                                .with_size(px(48.))
                                .min_h(px(48.))
                                .min_w(px(48.))
                            } else {
                                Button::new("catalog-previous-disabled")
                                    .label("Trước")
                                    .with_size(px(48.))
                                    .min_h(px(48.))
                                    .min_w(px(48.))
                                    .disabled(true)
                            })
                            .child(CopyText::caption(format!("Trang {current} / {pages}")))
                            .child(if current < pages {
                                self.action(
                                    "catalog-next",
                                    "Tiếp",
                                    move |this, _, cx| this.set_catalog_page(current + 1, cx),
                                    cx,
                                )
                                .with_size(px(48.))
                                .min_h(px(48.))
                                .min_w(px(48.))
                            } else {
                                Button::new("catalog-next-disabled")
                                    .label("Tiếp")
                                    .with_size(px(48.))
                                    .min_h(px(48.))
                                    .min_w(px(48.))
                                    .disabled(true)
                            }),
                    );
                }
                body
            }
        }
    }

    fn show_more_creator_works(&mut self, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::CreatorProfile(view)) = self.find(id) else {
            return;
        };
        let Some(Ok(profile)) = &view.data else {
            return;
        };
        let start = view.visible.min(profile.mangas.len());
        let end = (start + PROFILE_BATCH).min(profile.mangas.len());
        let covers: Vec<_> = profile.mangas[start..end]
            .iter()
            .filter_map(|work| work.manga.cover_url.clone())
            .collect();
        view.visible = end;
        self.fetch_art(covers.iter().map(String::as_str), false, cx);
        cx.notify();
    }

    pub(super) fn creator_profile_view(
        &self,
        view: &Profile,
        width: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut body = div().flex().flex_col().gap_4();
        let profile = match &view.data {
            None => {
                return body
                    .child(CopyText::muted("Đang tải hồ sơ…"))
                    .into_any_element();
            }
            Some(Err(error)) => {
                return body
                    .child(self.status("Không mở được hồ sơ", error.text()))
                    .child(self.action(
                        "retry-creator-profile",
                        "Thử lại",
                        |this, _, cx| this.load_creator_profile(cx),
                        cx,
                    ))
                    .into_any_element();
            }
            Some(Ok(profile)) => profile,
        };
        let works = &profile.mangas;
        let aliases = profile
            .aliases
            .iter()
            .map(|alias| alias.value.as_str())
            .collect::<Vec<_>>();
        body = body
            .child(Heading::h1(profile.name.clone()))
            .child(CopyText::caption(format!(
                "{} · {} truyện",
                view.kind.profile_label(),
                works.len()
            )));
        if !aliases.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(CopyText::caption("Tên khác:"))
                    .children(aliases.into_iter().map(|alias| {
                        div()
                            .rounded_full()
                            .px_3()
                            .py_1()
                            .bg(cx.theme().colors.muted)
                            .child(CopyText::caption(alias.to_owned()))
                    })),
            );
        }
        if works.is_empty() {
            return body
                .child(CopyText::muted("Chưa có truyện công khai."))
                .into_any_element();
        }
        let visible = view.visible.min(works.len());
        let cols = if width >= 720. {
            4
        } else if width >= 480. {
            3
        } else {
            2
        };
        let gap = 12.;
        let cover_height = px(((width - gap * (cols - 1) as f32) / cols as f32).max(58.) * 1.5);
        body.child(Heading::h2("Tác phẩm"))
            .child(
                div()
                    .grid()
                    .grid_cols(cols)
                    .gap(px(gap))
                    .children(works[..visible].iter().map(|work| {
                        let manga = work.manga.clone();
                        let meta = work
                            .latest_chapter
                            .as_ref()
                            .map(|chapter| format!("Chương {}", chapter.chapter_number))
                            .or_else(|| work.release_year.map(|year| year.to_string()));
                        let label = meta.as_ref().map_or_else(
                            || manga.title.clone(),
                            |meta| format!("{}, {meta}", manga.title),
                        );
                        Button::new(SharedString::from(format!("creator-work-{}", manga.id)))
                            .ghost()
                            .with_size(px(48.))
                            .min_h(px(48.))
                            .min_w(px(48.))
                            .h_auto()
                            .w_full()
                            .accessibility_label(label)
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(self.cover(&manga, cover_height, cx))
                                    .child(CopyText::body(manga.title.clone()))
                                    .when_some(meta, |d, meta| d.child(CopyText::caption(meta))),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_detail(manga.clone(), cx)
                            }))
                    })),
            )
            .when(visible < works.len(), |body| {
                body.child(
                    self.action(
                        "creator-works-more",
                        "Xem thêm truyện",
                        |this, _, cx| this.show_more_creator_works(cx),
                        cx,
                    )
                    .with_size(px(48.))
                    .min_h(px(48.))
                    .min_w(px(48.)),
                )
            })
            .into_any_element()
    }
}

fn letter_button(
    id: impl Into<ElementId>,
    label: &str,
    selected: bool,
    letter: Letter,
    cx: &Context<Reader>,
) -> Button {
    Button::new(id)
        .label(label)
        .with_size(px(48.))
        .min_h(px(48.))
        .min_w(px(48.))
        .toggled(selected)
        .when(selected, |button| button.primary())
        .on_click(cx.listener(move |this, _, _, cx| this.select_catalog_letter(letter, cx)))
}

fn tag_item(tag: CatalogTag) -> Option<DirectoryItem> {
    let count = tag.count();
    (count > 0).then(|| DirectoryItem {
        href: format!("/tags/{}", tag.slug),
        id: tag.slug,
        label: tag.name,
        count,
    })
}

#[cfg(test)]
mod tests {
    use super::{DirectoryItem, Letter, bucket, creator_slug, page_rows, sort_rows};

    fn item(id: &str, label: &str) -> DirectoryItem {
        DirectoryItem {
            id: id.into(),
            label: label.into(),
            href: String::new(),
            count: 1,
        }
    }

    #[test]
    fn letter_buckets_fold_vietnamese_marks_and_handle_digits() {
        assert_eq!(bucket("  Đường xa"), Letter::Alpha('D'));
        assert_eq!(bucket("  12 tháng"), Letter::Number);
        assert_eq!(bucket("  Ẩn danh"), Letter::Alpha('A'));
        assert_eq!(bucket("A\u{0302}\u{0309}n danh"), Letter::Alpha('A'));
        assert_eq!(bucket("Émile"), Letter::Alpha('E'));
        assert_eq!(bucket("漫画"), Letter::Number);
    }

    #[test]
    fn vietnamese_sort_keeps_distinct_letters_inside_the_same_bucket() {
        let mut rows = [
            item("dd", "Đá"),
            item("d", "Dưa"),
            item("aa", "Âm"),
            item("aw", "Ăn"),
            item("a", "Ao"),
            item("b", "Bình minh"),
        ];
        sort_rows(&mut rows).unwrap();
        let page = page_rows(&rows, Letter::All, 1);
        let labels: Vec<_> = page.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Ao", "Ăn", "Âm", "Bình minh", "Dưa", "Đá"]);
        let filtered = page_rows(&rows, Letter::Alpha('A'), 1);
        assert_eq!(filtered.total, 3);
        assert_eq!(filtered.rows.len(), 3);
    }

    #[test]
    fn catalog_page_clamps_to_last_available_page() {
        let rows: Vec<_> = (0..45)
            .map(|index| item(&index.to_string(), "Tên"))
            .collect();
        assert_eq!(page_rows(&rows, Letter::All, 0).rows.len(), 40);
        let last = page_rows(&rows, Letter::All, usize::MAX);
        assert_eq!((last.current, last.pages, last.total), (2, 2, 45));
        assert_eq!(last.rows.len(), 5);
        let empty = page_rows(&rows, Letter::Alpha('X'), 2);
        assert_eq!((empty.current, empty.pages, empty.total), (1, 1, 0));
    }

    #[test]
    fn creator_links_resolve_single_role_specific_slugs() {
        assert_eq!(
            creator_slug("/author/%C4%91an", "/author/").as_deref(),
            Some("đan")
        );
        assert!(creator_slug("/artist/dan", "/author/").is_none());
        assert!(creator_slug("/author/%2e%2e", "/author/").is_none());
        assert!(creator_slug("/author/a%2Fb", "/author/").is_none());
        assert!(creator_slug("/author/a?b", "/author/").is_none());
    }
}
