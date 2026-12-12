use super::widgets::*;
use super::{Cover, INLAY_DARK, INLAY_LIGHT, NAME, Reader, discovery::Destination};
use crate::api::{
    Failure, Gateway, GenreRanking, HomeManga, HomeShelves, RecentComment, Topic, plain_text,
};
use gpui_kit::*;

const STAGE: u32 = 0x100c18;
const GOLD: u32 = 0xd8b36a;
const CORAL: u32 = 0xd93430;
const PEARL: u32 = 0xfaf8fd;
const MIST: u32 = 0xcfc7df;
const LATEST: &str = "Cập nhật mới";
const FIRST_SHELF_ROW: usize = 5;

type Load<T> = Option<Result<T, Failure>>;

#[derive(Default)]
pub(super) struct Home {
    hero: Load<Vec<HomeManga>>,
    slide: usize,
    shelves: Load<HomeShelves>,
    fresh: Load<Vec<HomeManga>>,
    topics: Load<Vec<Topic>>,
    views: Load<Vec<HomeManga>>,
    rating: Load<Vec<HomeManga>>,
    genres: Load<Vec<GenreRanking>>,
    comments: Vec<RecentComment>,
    comments_cursor: Option<String>,
    comments_busy: bool,
    comments_error: Option<Failure>,
}

fn rows<T>(load: &Load<Vec<T>>) -> &[T] {
    match load {
        Some(Ok(rows)) => rows,
        _ => &[],
    }
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .active(|s| s.opacity(0.82))
}

fn text(size: f32) -> Div {
    div().text_size(rems(size / 16.))
}

fn fade(angle: f32, from: u32, to: u32) -> gpui_kit::Background {
    linear_gradient(
        angle,
        linear_color_stop(rgba(from), 0.),
        linear_color_stop(rgba(to), 1.),
    )
}

fn status_badge(row: &HomeManga) -> Option<Div> {
    let (label, bg, fg) = match row.status.as_deref()?.to_ascii_lowercase().as_str() {
        "ongoing" => ("Đang cập nhật", 0x25264e, 0xd4d2ff),
        "completed" => ("Hoàn thành", 0x123c35, 0x9bebc8),
        "hiatus" => ("Tạm dừng", 0x64461b, 0xffdf9a),
        "cancelled" | "canceled" | "dropped" => ("Ngừng cập nhật", 0x503144, 0xffd1df),
        _ => return None,
    };
    Some(
        text(10.)
            .px_2()
            .py_0p5()
            .rounded_md()
            .bg(rgb(bg))
            .text_color(rgb(fg))
            .child(label),
    )
}

fn slide_art(hero: &[HomeManga], index: usize) -> Vec<String> {
    let Some(row) = hero.get(index) else {
        return Vec::new();
    };
    let next = &hero[(index + 1) % hero.len()].manga;
    [
        row.manga.cover_url.clone(),
        row.manga.panorama_url.clone(),
        next.cover_url.clone(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn stats(row: &HomeManga) -> Vec<String> {
    let mut labels = Vec::new();
    if let Some(year) = row.release_year {
        labels.push(year.to_string());
    }
    if let Some(rating) = row.rating_avg.filter(|_| row.rating_count > 0) {
        labels.push(format!("★ {rating:.1} ({})", row.rating_count));
    }
    if row.view_count > 0 {
        labels.push(format!("{} lượt xem", row.view_count));
    }
    if row.follower_count > 0 {
        labels.push(format!("{} theo dõi", row.follower_count));
    }
    labels
}

impl Reader {
    pub(super) fn load_home(&mut self, cx: &mut Context<Self>) {
        self.load_home_section(
            Gateway::home_featured,
            |h| &mut h.hero,
            |this, hero, cx| {
                let urls = slide_art(hero, this.home.slide);
                this.fetch_art(urls.iter().map(String::as_str), true, cx);
            },
            cx,
        );
        self.load_home_section(Gateway::home_topics, |h| &mut h.topics, |_, _, _| {}, cx);
        self.load_home_section(
            Gateway::home_fresh,
            |h| &mut h.fresh,
            |this, rows, cx| this.home_first_shelf(rows, cx),
            cx,
        );
        self.load_home_section(
            Gateway::home_shelves,
            |h| &mut h.shelves,
            |this, shelves, cx| {
                this.home_first_shelf(&shelves.latest, cx);
                this.home_covers(&shelves.random, cx);
            },
            cx,
        );
        self.load_home_section(
            Gateway::home_views,
            |h| &mut h.views,
            |this, rows, cx| this.home_covers(rows, cx),
            cx,
        );
        self.load_home_section(
            Gateway::home_rating,
            |h| &mut h.rating,
            |this, rows, cx| this.home_covers(rows, cx),
            cx,
        );
        self.load_home_section(
            Gateway::home_genres,
            |h| &mut h.genres,
            |this, genres, cx| {
                for genre in genres {
                    this.home_covers(&genre.items, cx);
                }
            },
            cx,
        );
    }

    fn load_home_section<T: Send + 'static>(
        &mut self,
        request: fn(&Gateway) -> Result<T, Failure>,
        slot: fn(&mut Home) -> &mut Load<T>,
        loaded: impl FnOnce(&mut Self, &T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let target = slot(&mut self.home);
        if matches!(target, Some(Ok(_))) {
            return;
        }
        *target = None;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { request(&gateway?) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(data) = &result {
                    loaded(this, data, cx);
                }
                *slot(&mut this.home) = Some(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn home_first_shelf(&mut self, rows: &[HomeManga], cx: &mut Context<Self>) {
        let (first, rest) = rows.split_at(rows.len().min(FIRST_SHELF_ROW));
        self.fetch_art(
            first
                .iter()
                .filter_map(|row| row.manga.cover_url.as_deref()),
            true,
            cx,
        );
        self.home_covers(rest, cx);
    }

    fn home_covers(&mut self, rows: &[HomeManga], cx: &mut Context<Self>) {
        self.fetch_art(
            rows.iter().filter_map(|row| row.manga.cover_url.as_deref()),
            false,
            cx,
        );
    }

    pub(super) fn load_comments(&mut self, cx: &mut Context<Self>) {
        if self.home.comments_busy {
            return;
        }
        self.home.comments_busy = true;
        self.home.comments_error = None;
        let cursor = self.home.comments_cursor.clone();
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.recent_comments(cursor.as_deref()) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.home.comments_busy = false;
                match result {
                    Ok(page) => {
                        this.fetch_art(
                            page.items
                                .iter()
                                .filter_map(|row| row.user.as_ref()?.avatar_url.as_deref()),
                            false,
                            cx,
                        );
                        let home = &mut this.home;
                        home.comments_cursor = page
                            .next_cursor
                            .filter(|next| Some(next) != home.comments_cursor.as_ref());
                        home.comments.extend(page.items);
                    }
                    Err(error) => this.home.comments_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn change_slide(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < rows(&self.home.hero).len() && index != self.home.slide {
            self.home.slide = index;
            let urls = slide_art(rows(&self.home.hero), index);
            self.fetch_art(urls.iter().map(String::as_str), true, cx);
            cx.notify();
        }
    }

    fn brand(&self) -> Div {
        div()
            .flex()
            .items_center()
            .gap_2()
            .when_some(self.mark.clone(), |d, mark| {
                d.child(img(mark).size(px(32.)).rounded_md())
            })
            .child(text(19.).font_weight(FontWeight::BOLD).child(NAME))
    }

    #[cfg(target_os = "ios")]
    pub(super) fn home_has_spotlight(&self) -> bool {
        !rows(&self.home.hero).is_empty()
    }

    pub(super) fn home_bar(&self, bar: AppBar, native: bool, cx: &Context<Self>) -> AppBar {
        let dark =
            self.home.hero.is_none() || !rows(&self.home.hero).is_empty() || cx.theme().is_dark();
        let color: Hsla = if dark {
            rgb(PEARL).into()
        } else {
            cx.theme().colors.foreground
        };
        let (glyph, name) = if self.menu_open {
            ("x", "Đóng menu")
        } else {
            ("menu", "Mở menu")
        };
        let bar = bar
            .when(dark, |b| b.bg(rgb(STAGE)))
            .title_content(self.brand().text_color(color));
        if native {
            return bar.action(div().w(px(48.)));
        }
        bar.action(
            Button::new("home-menu")
                .with_size(px(48.))
                .ghost()
                .icon(icon(glyph).text_color(color))
                .accessibility_label(name)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.menu_open = !this.menu_open;
                    if this.menu_open {
                        this.top().scroll.set_offset(super::point(px(0.), px(0.)));
                    }
                    cx.notify();
                })),
        )
    }

    pub(super) fn home_view(&self, width: f32, viewport: f32, cx: &Context<Self>) -> AnyElement {
        let home = &self.home;
        let mut body = div().flex().flex_col();
        if self.menu_open {
            let colors = &cx.theme().colors;
            body = body.child(
                div()
                    .bg(colors.muted)
                    .border_b_1()
                    .border_color(colors.border)
                    .p_4()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.action(
                        "menu-home",
                        "Trang chủ",
                        |this, _, cx| {
                            this.menu_open = false;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(self.action(
                        "menu-search",
                        "Tìm kiếm nâng cao",
                        |this, window, cx| this.open_discovery(Destination::Advanced, window, cx),
                        cx,
                    ))
                    .child(self.action(
                        "menu-explore",
                        "Khám phá",
                        |this, window, cx| this.open_discovery(Destination::Explore, window, cx),
                        cx,
                    ))
                    .child(self.action(
                        "menu-trending",
                        "Thịnh hành",
                        |this, window, cx| this.open_discovery(Destination::Trending, window, cx),
                        cx,
                    ))
                    .child(self.action(
                        "menu-tags",
                        "Thể loại",
                        |this, window, cx| this.open_tags(window, cx),
                        cx,
                    ))
                    .child(self.action(
                        "menu-groups",
                        "Nhóm dịch",
                        |this, _, cx| this.open_groups(cx),
                        cx,
                    ))
                    .child(self.action(
                        "menu-catalog",
                        "Danh mục",
                        |this, _, cx| this.open_creator_catalog(cx),
                        cx,
                    ))
                    .child(self.action(
                        "menu-settings",
                        "Cài đặt",
                        |this, _, cx| this.push(super::Screen::Settings, cx),
                        cx,
                    ))
                    .child(self.action(
                        "menu-inbox",
                        "Thông báo",
                        |this, _, cx| this.open_inbox(cx),
                        cx,
                    ))
                    .child(self.action(
                        "menu-latest",
                        LATEST,
                        |this, _, cx| this.open_browse(LATEST.into(), None, cx),
                        cx,
                    )),
            );
        }
        if let Some(row) = rows(&home.hero).get(home.slide) {
            body = body.child(self.spotlight(row, viewport, cx));
        } else if home.hero.is_none() {
            body = body.child(
                div()
                    .h(px(340.))
                    .bg(rgb(STAGE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        text(14.)
                            .text_color(rgb(MIST))
                            .child("Đang tải truyện nổi bật…"),
                    ),
            );
        }
        let mut sections = div()
            .w_full()
            .max_w(px(width))
            .mx_auto()
            .pt_8()
            .pb_12()
            .flex()
            .flex_col()
            .gap(px(44.));
        let topics = rows(&home.topics);
        if !topics.is_empty() {
            let chips = div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(topics.iter().filter_map(|topic| {
                    let slug = topic.slug()?.to_owned();
                    let title = topic.label.clone();
                    let colors = &cx.theme().colors;
                    Some(
                        button(SharedString::from(format!("topic-{slug}")), title.clone())
                            .min_h(px(44.))
                            .px_3()
                            .py_1()
                            .rounded_lg()
                            .flex()
                            .items_center()
                            .border_1()
                            .border_color(colors.border)
                            .bg(colors.muted)
                            .child(text(13.).child(title.clone()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_browse(title.clone(), Some(slug.clone()), cx)
                            })),
                    )
                }));
            sections = sections.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(self.section_title("Chủ đề nhanh hôm nay", 16., cx))
                    .child(chips),
            );
        }
        let fresh = rows(&home.fresh);
        if !fresh.is_empty() {
            sections = sections.child(self.home_shelf(
                "fresh",
                "Mới ra chương trong 24h",
                fresh,
                width,
                cx,
            ));
        }
        if let Some(Ok(shelves)) = &home.shelves {
            sections = sections
                .when(!shelves.latest.is_empty(), |d| {
                    d.child(self.home_shelf("latest", LATEST, &shelves.latest, width, cx))
                })
                .when(!shelves.random.is_empty(), |d| {
                    d.child(self.home_shelf(
                        "random",
                        "Khám phá ngẫu nhiên",
                        &shelves.random,
                        width,
                        cx,
                    ))
                });
        }
        sections = sections.child(self.comment_section(cx));
        if let Some(rankings) = self.rankings(cx) {
            sections = sections.child(rankings);
        }
        let phases = [
            &home.hero.as_ref().map(|r| r.is_err()),
            &home.shelves.as_ref().map(|r| r.is_err()),
            &home.fresh.as_ref().map(|r| r.is_err()),
            &home.topics.as_ref().map(|r| r.is_err()),
            &home.views.as_ref().map(|r| r.is_err()),
            &home.rating.as_ref().map(|r| r.is_err()),
            &home.genres.as_ref().map(|r| r.is_err()),
        ];
        if phases.iter().any(|state| state.is_none()) {
            sections = sections.child(CopyText::muted("Đang tải trang chủ…"));
        } else if phases.contains(&&Some(true)) {
            sections = sections.child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .child(CopyText::muted("Một số mục trang chủ không tải được."))
                    .child(self.action(
                        "retry-home",
                        "Thử lại",
                        |this, _, cx| this.load_home(cx),
                        cx,
                    )),
            );
        }
        body.child(sections)
            .child(self.home_footer(width, cx))
            .into_any_element()
    }

    fn spotlight(&self, row: &HomeManga, viewport: f32, cx: &Context<Self>) -> Div {
        let manga = row.manga.clone();
        let width = (viewport - 32.).clamp(1., 640.);
        let cover_w = width.min(if viewport >= 640. { 208. } else { 176. });
        let hero = rows(&self.home.hero);
        let n = hero.len();
        let slide = self.home.slide;
        let background = [manga.panorama_url.as_ref(), manga.cover_url.as_ref()]
            .into_iter()
            .flatten()
            .find_map(|url| match self.covers.get(url) {
                Some(Cover::Loaded(image)) => Some(image.clone()),
                _ => None,
            });
        let portrait = div()
            .relative()
            .w(px(cover_w))
            .rounded_xl()
            .border_1()
            .border_color(rgba(0xd8b36a80))
            .child(self.cover(&manga, px(cover_w * 16. / 11.), cx))
            .when_some(status_badge(row), |d, badge| {
                d.child(badge.absolute().right_0().top_0().m_1())
            });
        let mut cover = div()
            .relative()
            .w_full()
            .flex()
            .justify_center()
            .child(portrait);
        for (id, name, glyph, index, left) in [
            (
                "hero-prev",
                "Truyện trước",
                "chevron-left",
                (slide + n - 1) % n,
                true,
            ),
            (
                "hero-next",
                "Truyện tiếp",
                "chevron-right",
                (slide + 1) % n,
                false,
            ),
        ] {
            cover = cover.child(
                button(id, name)
                    .absolute()
                    .bottom_0()
                    .when(left, |d| d.left_0())
                    .when(!left, |d| d.right_0())
                    .size(px(44.))
                    .rounded_lg()
                    .bg(rgba(0x211930d9))
                    .border_1()
                    .border_color(rgba(0xffffff24))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(glyph).size(px(18.)).text_color(rgb(PEARL)))
                    .on_click(cx.listener(move |this, _, _, cx| this.change_slide(index, cx))),
            );
        }
        let mut details = div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .text_center()
            .child(
                text(24.)
                    .font_weight(FontWeight::BOLD)
                    .line_clamp(2)
                    .text_color(rgb(PEARL))
                    .child(manga.title.clone()),
            )
            .child(
                div()
                    .w(px(96.))
                    .h(px(1.))
                    .bg(fade(90., 0xd8b36aff, 0xd8b36a00)),
            )
            .when_some(manga.summary(), |d, summary| {
                d.child(text(14.).line_clamp(3).text_color(rgb(MIST)).child(summary))
            });
        if let Some(tags) = row.tags.as_ref().filter(|tags| !tags.is_empty()) {
            details = details.child(div().flex().flex_wrap().justify_center().gap_2().children(
                tags.iter().take(4).map(|tag| {
                    text(12.)
                        .px_2()
                        .py_1()
                        .bg(rgb(0x221a33))
                        .rounded_md()
                        .text_color(rgb(PEARL))
                        .child(tag.replace('-', " "))
                }),
            ));
        }
        details = details.child(
            div().flex().flex_wrap().justify_center().gap_3().children(
                stats(row)
                    .into_iter()
                    .map(|stat| text(12.).text_color(rgb(MIST)).child(stat)),
            ),
        );
        let cta = button("hero-read", format!("Mở trang truyện {}", manga.title))
            .w_full()
            .min_h(px(44.))
            .bg(rgb(CORAL))
            .rounded_lg()
            .flex()
            .justify_center()
            .items_center()
            .gap_2()
            .text_color(rgb(0xffffff))
            .child(icon("book-open").size(px(16.)).text_color(rgb(0xffffff)))
            .child(
                text(14.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Đọc ngay"),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.open_detail(manga.clone(), cx)));
        let dot_width = (width / n as f32).clamp(1., 44.);
        let dots = div()
            .flex()
            .justify_center()
            .children(hero.iter().enumerate().map(|(i, item)| {
                button(
                    ("hero-dot", i),
                    format!("Truyện {} trên {n}: {}", i + 1, item.manga.title),
                )
                .w(px(dot_width))
                .h(px(44.))
                .rounded_md()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .h(px(4.))
                        .w(px(if i == slide {
                            dot_width.min(24.)
                        } else {
                            dot_width.min(6.)
                        }))
                        .rounded_full()
                        .bg(rgb(if i == slide { GOLD } else { 0x696173 })),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.change_slide(i, cx)))
            }));
        div()
            .relative()
            .overflow_hidden()
            .bg(fade(150., 0x23163dff, 0x100c18ff))
            .when_some(background, |d, art| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(
                            img(art)
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .opacity(0.35),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(fade(180., 0x100c1877, 0x100c18ff)),
                        ),
                )
            })
            .child(
                div()
                    .w(px(width))
                    .mx_auto()
                    .pt_8()
                    .pb_2()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_4()
                    .child(cover)
                    .child(details)
                    .child(cta)
                    .child(dots),
            )
    }

    fn section_title(&self, title: &'static str, size: f32, cx: &Context<Self>) -> Div {
        let inlay = if cx.theme().is_dark() {
            INLAY_DARK
        } else {
            INLAY_LIGHT
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().size(px(5.)).rounded_sm().bg(rgb(inlay)))
            .child(text(size).font_weight(FontWeight::BOLD).child(title))
            .child(div().h(px(1.)).min_w(px(8.)).flex_1().bg(fade(
                90.,
                (inlay << 8) | 0xa0,
                inlay << 8,
            )))
    }

    fn home_shelf(
        &self,
        id: &'static str,
        title: &'static str,
        rows: &[HomeManga],
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let cols = if width >= 960. {
            5
        } else if width >= 640. {
            4
        } else if width >= 480. {
            3
        } else {
            2
        };
        let gap = 12.;
        let height = px(((width - gap * (cols - 1) as f32) / cols as f32).max(1.) * 16. / 11.);
        let colors = &cx.theme().colors;
        let header = div()
            .flex()
            .items_center()
            .gap_3()
            .child(self.section_title(title, 20., cx).flex_1())
            .when(id != "random", |d| {
                d.child(
                    button((id, 0usize), "Xem tất cả truyện mới")
                        .min_h(px(44.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_color(colors.muted_foreground)
                        .child(
                            text(12.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Xem tất cả"),
                        )
                        .child(
                            icon("arrow-right")
                                .size(px(14.))
                                .text_color(colors.muted_foreground),
                        )
                        .on_click(
                            cx.listener(|this, _, _, cx| this.open_browse(LATEST.into(), None, cx)),
                        ),
                )
            });
        let grid = div()
            .grid()
            .grid_cols(cols)
            .gap(px(gap))
            .children(rows.iter().enumerate().map(|(i, row)| {
                let manga = row.manga.clone();
                let chapter = row.last_chapter_number.map(|n| format!("Chương {n}"));
                button((id, i + 1), manga.title.clone())
                    .min_w_0()
                    .overflow_hidden()
                    .rounded_lg()
                    .bg(colors.muted)
                    .border_1()
                    .border_color(colors.border)
                    .child(
                        div()
                            .relative()
                            .child(self.cover(&manga, height, cx))
                            .child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .w_full()
                                    .px_2()
                                    .pt_5()
                                    .pb_2()
                                    .bg(fade(180., 0x100c1800, 0x100c18f2))
                                    .child(
                                        text(12.)
                                            .text_color(rgb(PEARL))
                                            .font_weight(FontWeight::BOLD)
                                            .line_clamp(2)
                                            .child(manga.title.clone()),
                                    )
                                    .when_some(chapter.clone(), |d, label| {
                                        d.child(text(10.).text_color(rgb(MIST)).child(label))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .p_2()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                text(15.)
                                    .font_weight(FontWeight::BOLD)
                                    .line_clamp(2)
                                    .child(manga.title.clone()),
                            )
                            .when_some(chapter, |d, label| {
                                d.child(text(12.).text_color(colors.muted_foreground).child(label))
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .justify_between()
                                    .gap_1()
                                    .pt_1()
                                    .when(row.view_count > 0, |d| {
                                        d.child(
                                            text(11.)
                                                .text_color(colors.muted_foreground)
                                                .child(format!("{} lượt xem", row.view_count)),
                                        )
                                    })
                                    .when_some(status_badge(row), |d, badge| d.child(badge)),
                            ),
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_detail(manga.clone(), cx)),
                    )
            }));
        div().flex().flex_col().gap_3().child(header).child(grid)
    }

    fn comment_section(&self, cx: &Context<Self>) -> Div {
        let home = &self.home;
        let colors = &cx.theme().colors;
        let mut section = div().flex().flex_col().gap_3().child(self.section_title(
            "Bình luận mới nhất",
            20.,
            cx,
        ));
        for (i, row) in home.comments.iter().enumerate() {
            let manga = row.manga.clone();
            let user = row.user.as_ref();
            let name = user
                .and_then(|u| u.display_name.as_deref().or(u.username.as_deref()))
                .unwrap_or("Thành viên");
            let date = row.created_at.get(..10).unwrap_or(&row.created_at);
            section = section.child(
                div()
                    .rounded_xl()
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.muted)
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(32.)).flex_none().child(self.cover_source(
                                user.and_then(|u| u.avatar_url.as_deref()),
                                px(32.),
                                cx,
                            )))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        text(13.)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(name.to_owned()),
                                    )
                                    .child(
                                        text(11.)
                                            .text_color(colors.muted_foreground)
                                            .child(date.to_owned()),
                                    ),
                            ),
                    )
                    .when_some(plain_text(&row.content), |d, label| {
                        d.child(text(14.).line_clamp(4).child(label))
                    })
                    .child(
                        button(
                            SharedString::from(format!("comment-title-{}-{i}", row.id)),
                            manga.title.clone(),
                        )
                        .min_h(px(44.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            icon("book-open")
                                .size(px(14.))
                                .text_color(colors.muted_foreground),
                        )
                        .child(
                            text(13.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .line_clamp(2)
                                .child(manga.title.clone()),
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_detail(manga.clone(), cx)),
                        ),
                    ),
            );
        }
        if home.comments_busy {
            section = section.child(CopyText::muted("Đang tải bình luận…"));
        } else if let Some(error) = home.comments_error {
            section = section
                .child(CopyText::muted(error.text()))
                .child(self.action(
                    "retry-comments",
                    "Thử lại",
                    |this, _, cx| this.load_comments(cx),
                    cx,
                ));
        } else if home.comments.is_empty() {
            section = section.child(CopyText::muted("Chưa có bình luận mới."));
        } else if home.comments_cursor.is_some() {
            section = section.child(self.action(
                "more-comments",
                "Xem thêm bình luận",
                |this, _, cx| this.load_comments(cx),
                cx,
            ));
        }
        section
    }

    fn rankings(&self, cx: &Context<Self>) -> Option<Div> {
        let home = &self.home;
        let trending = home
            .shelves
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map(|s| s.trending.as_slice())
            .unwrap_or_default();
        let panels = [
            ("Đang thịnh hành", trending, false),
            ("Đọc nhiều nhất", rows(&home.views), false),
            ("Đánh giá cao", rows(&home.rating), true),
        ]
        .into_iter()
        .map(|(title, rows, rating)| (title.to_owned(), rows, rating))
        .chain(rows(&home.genres).iter().map(|genre| {
            (
                format!("Top {}", genre.label),
                genre.items.as_slice(),
                false,
            )
        }))
        .filter(|(_, rows, _)| !rows.is_empty())
        .collect::<Vec<_>>();
        if panels.is_empty() {
            return None;
        }
        let colors = &cx.theme().colors;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(self.section_title("Bảng xếp hạng", 20., cx))
                .children(
                    panels
                        .into_iter()
                        .enumerate()
                        .map(|(panel, (title, rows, rating))| {
                            div()
                                .bg(colors.muted)
                                .rounded_xl()
                                .border_1()
                                .border_color(colors.border)
                                .p_3()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    text(15.)
                                        .font_weight(FontWeight::BOLD)
                                        .pb_2()
                                        .border_b_1()
                                        .border_color(colors.border)
                                        .child(title),
                                )
                                .children(rows.iter().enumerate().map(|(i, row)| {
                                    let manga = row.manga.clone();
                                    let metric = if rating {
                                        row.rating_avg.map(|n| format!("★ {n:.1}"))
                                    } else {
                                        Some(format!("{} lượt xem", row.view_count))
                                    };
                                    button(("ranking", panel * 32 + i), manga.title.clone())
                                        .flex()
                                        .items_center()
                                        .gap_3()
                                        .min_h(px(52.))
                                        .rounded_lg()
                                        .child(
                                            text(12.)
                                                .w(px(20.))
                                                .text_center()
                                                .text_color(colors.muted_foreground)
                                                .child((i + 1).to_string()),
                                        )
                                        .child(div().w(px(32.)).flex_none().child(self.cover(
                                            &manga,
                                            px(46.),
                                            cx,
                                        )))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(
                                                    text(13.)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .line_clamp(2)
                                                        .child(manga.title.clone()),
                                                )
                                                .when_some(metric, |d, label| {
                                                    d.child(
                                                        text(11.)
                                                            .text_color(colors.muted_foreground)
                                                            .child(label),
                                                    )
                                                }),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_detail(manga.clone(), cx)
                                        }))
                                }))
                        }),
                ),
        )
    }

    fn home_footer(&self, width: f32, cx: &Context<Self>) -> Div {
        let colors = &cx.theme().colors;
        div()
            .bg(colors.muted)
            .border_t_1()
            .border_color(colors.border)
            .py_8()
            .child(
                div()
                    .w_full()
                    .max_w(px(width))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(self.brand())
                    .child(CopyText::muted(
                        "Đọc truyện tranh miễn phí, cập nhật chương mới mỗi ngày.",
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(self.action(
                                "footer-search",
                                "Tìm truyện",
                                |this, window, cx| {
                                    this.open_discovery(Destination::Advanced, window, cx)
                                },
                                cx,
                            ))
                            .child(self.action(
                                "footer-latest",
                                LATEST,
                                |this, _, cx| this.open_browse(LATEST.into(), None, cx),
                                cx,
                            )),
                    ),
            )
    }
}
