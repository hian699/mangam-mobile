mod home;

use self::home::Home;
use crate::{
    api::{Chapter, DEFAULT_GATEWAY, Failure, Gateway, Manga, PageInfo, PageKind},
    art::{self, Art},
};
use parallax::{
    gpui::{
        BackGestureEvent, BackGesturePhase, ObjectFit, Role, ScrollHandle, SharedString,
        Subscription, img, point,
    },
    icons::icon,
    platform::behaviour::device_behaviour,
    prelude::*,
    widgets::{
        AppBar, Heading, Root, Scaffold, Text,
        text_field::{TextField, TextFieldEvent},
    },
};
use std::collections::{HashMap, VecDeque};

const NAME: &str = "Hiên Truyện";
const ORIGIN: &str = match option_env!("HIEN_TRUYEN_GATEWAY") {
    Some(value) => value,
    None => DEFAULT_GATEWAY,
};
const INLAY_LIGHT: u32 = 0xb3915f;
const INLAY_DARK: u32 = 0x997b50;

pub fn launch(cx: &mut App) {
    parallax::widgets::init(cx);
}

pub fn open_window(cx: &mut App) {
    cx.open_window(WindowOptions::default(), |window, cx| {
        let look = device_behaviour().ok();
        let appearance = look.map(|row| {
            Theme::sync_system_appearance(window, cx, move |appearance| {
                let mut theme = Theme::neutral(appearance, &row);
                let (ground, ink, surface, plum, on_plum, muted, rule) = match appearance {
                    Appearance::Light => (
                        0xf4f2f8, 0x1a1426, 0xece8f4, 0x542f96, 0xffffff, 0x564d6b, 0xd4cddd,
                    ),
                    Appearance::Dark => (
                        0x100c18, 0xf1eef6, 0x191326, 0x7a55d1, 0xfaf8fd, 0xb6aec6, 0x32293d,
                    ),
                };
                let t = &mut theme.colors;
                t.background = rgb(ground).into();
                t.foreground = rgb(ink).into();
                t.surface = rgb(surface).into();
                t.surface_foreground = t.foreground;
                t.primary = rgb(plum).into();
                t.primary_foreground = rgb(on_plum).into();
                t.primary_hover = t.primary;
                t.primary_active = t.primary;
                t.muted = t.surface;
                t.muted_foreground = rgb(muted).into();
                t.border = rgb(rule).into();
                theme
            })
        });
        let reader = cx.new(|cx| Reader::new(appearance, cx));
        cx.new(|cx| Root::new(reader, window, cx))
    })
    .detach_and_log_err(cx);
}

struct List<T> {
    rows: Vec<T>,
    next: Option<usize>,
    busy: bool,
    error: Option<Failure>,
}

impl<T> Default for List<T> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            next: None,
            busy: false,
            error: None,
        }
    }
}

#[derive(Clone)]
enum Cover {
    Pending,
    Loaded(Art),
    Missing,
}

struct Detail {
    manga: Manga,
    chapters: List<Chapter>,
}

struct Reading {
    chapter: Chapter,
    start: usize,
    prev: Option<usize>,
    next: Option<usize>,
    end: usize,
    total: usize,
    pages: Vec<(PageInfo, Option<Result<Art, Failure>>)>,
    busy: bool,
    error: Option<Failure>,
}

impl Reading {
    fn new(chapter: Chapter) -> Self {
        Self {
            chapter,
            start: 1,
            prev: None,
            next: None,
            end: 0,
            total: 0,
            pages: Vec::new(),
            busy: false,
            error: None,
        }
    }
}

enum Screen {
    Home,
    Browse {
        title: String,
        topic: Option<String>,
        list: List<Manga>,
    },
    Search {
        submitted: String,
        list: List<Manga>,
    },
    Detail(Box<Detail>),
    Reading(Reading),
}

struct Entry {
    id: u64,
    scroll: ScrollHandle,
    screen: Screen,
}

struct Reader {
    stack: Vec<Entry>,
    id: u64,
    search: Entity<TextField>,
    search_job: Option<Task<()>>,
    gateway: Result<Gateway, Failure>,
    mark: Option<Art>,
    covers: HashMap<String, Cover>,
    cover_queue: VecDeque<String>,
    cover_jobs: usize,
    home: Home,
    menu_open: bool,
    _appearance: Option<Subscription>,
    _search_events: Subscription,
}

impl Reader {
    fn new(appearance: Option<Subscription>, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextField::new("keyword", cx)
                .label("Tên truyện")
                .placeholder("Nhập tên truyện")
        });
        let events = cx.subscribe(&search, |this, field, event: &TextFieldEvent, cx| {
            if matches!(event, TextFieldEvent::Submit) {
                let value = field.read(cx).text().to_owned();
                this.submit(&value, cx);
            }
        });
        let mut view = Self {
            stack: vec![Entry {
                id: 0,
                scroll: ScrollHandle::new(),
                screen: Screen::Home,
            }],
            id: 0,
            search,
            search_job: None,
            gateway: Gateway::new(ORIGIN),
            mark: art::decode(include_bytes!("../assets/mark.avif"), true).ok(),
            covers: HashMap::new(),
            cover_queue: VecDeque::new(),
            cover_jobs: 0,
            home: Home::default(),
            menu_open: false,
            _appearance: appearance,
            _search_events: events,
        };
        view.load_home(cx);
        view.load_comments(cx);
        view
    }

    fn top(&self) -> &Entry {
        &self.stack[self.stack.len() - 1]
    }
    fn push(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.id += 1;
        self.stack.push(Entry {
            id: self.id,
            scroll: ScrollHandle::new(),
            screen,
        });
        cx.notify();
    }
    fn back(&mut self, cx: &mut Context<Self>) {
        if self.stack.len() > 1 {
            if matches!(self.top().screen, Screen::Search { .. }) {
                self.search_job = None;
            }
            self.stack.pop();
            cx.notify();
        }
    }
    fn find(&mut self, id: u64) -> Option<&mut Screen> {
        self.stack
            .iter_mut()
            .find(|entry| entry.id == id)
            .map(|entry| &mut entry.screen)
    }

    fn submit(&mut self, query: &str, cx: &mut Context<Self>) {
        let name = query.trim().chars().take(120).collect::<String>();
        let Some(entry) = self.stack.last_mut() else {
            return;
        };
        if let Screen::Search { submitted, list } = &mut entry.screen {
            self.search_job = None;
            self.id += 1;
            entry.id = self.id;
            entry.scroll = ScrollHandle::new();
            *submitted = name;
            *list = List {
                rows: Vec::new(),
                next: None,
                busy: false,
                error: None,
            };
            if !submitted.is_empty() {
                self.load_catalog(0, cx);
            }
            cx.notify();
        }
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.search
            .update(cx, |field, cx| field.set_text("", window, cx));
        self.push(
            Screen::Search {
                submitted: String::new(),
                list: List::default(),
            },
            cx,
        );
    }

    fn open_browse(&mut self, title: String, topic: Option<String>, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.push(
            Screen::Browse {
                title,
                topic,
                list: List::default(),
            },
            cx,
        );
        self.load_catalog(0, cx);
    }

    fn load_catalog(&mut self, offset: usize, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(screen) = self.find(id) else {
            return;
        };
        let (query, topic, list) = match screen {
            Screen::Browse { topic, list, .. } => (String::new(), topic.clone(), list),
            Screen::Search { submitted, list } => (submitted.clone(), None, list),
            _ => return,
        };
        if list.busy {
            return;
        }
        list.busy = true;
        list.error = None;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move {
            let gateway = gateway?;
            match topic {
                Some(slug) => gateway.tag_catalog(&slug, offset),
                None => gateway.catalog(&query, offset),
            }
        });
        let job = cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let list = match this.find(id) {
                    Some(Screen::Browse { list, .. } | Screen::Search { list, .. }) => list,
                    _ => return,
                };
                list.busy = false;
                match result {
                    Ok((manga, next)) => {
                        list.rows.extend(manga.iter().cloned());
                        list.next = next;
                        this.fetch_covers(&manga, cx);
                    }
                    Err(error) => list.error = Some(error),
                }
                cx.notify();
            });
        });
        if matches!(self.top().screen, Screen::Search { .. }) {
            self.search_job = Some(job);
        } else {
            job.detach();
        }
        cx.notify();
    }

    fn fetch_covers(&mut self, manga: &[Manga], cx: &mut Context<Self>) {
        self.fetch_art(
            manga.iter().filter_map(|item| item.cover_url.as_deref()),
            false,
            cx,
        );
    }

    fn fetch_art<'a>(
        &mut self,
        urls: impl IntoIterator<Item = &'a str>,
        priority: bool,
        cx: &mut Context<Self>,
    ) {
        for url in urls {
            if self.covers.contains_key(url) {
                if priority
                    && let Some(index) = self.cover_queue.iter().position(|queued| queued == url)
                {
                    self.cover_queue.remove(index);
                    self.cover_queue.push_front(url.to_owned());
                }
                continue;
            }
            self.covers.insert(url.to_owned(), Cover::Pending);
            if priority {
                self.cover_queue.push_front(url.to_owned());
            } else {
                self.cover_queue.push_back(url.to_owned());
            }
        }
        self.pump_covers(cx);
    }

    fn pump_covers(&mut self, cx: &mut Context<Self>) {
        let Ok(gateway) = self.gateway.clone() else {
            return;
        };
        while self.cover_jobs < 3 {
            let Some(url) = self.cover_queue.pop_front() else {
                break;
            };
            self.cover_jobs += 1;
            let gateway = gateway.clone();
            let source = url.clone();
            let job = cx.background_spawn(async move {
                gateway
                    .image(&source, false)
                    .and_then(|bytes| art::decode(&bytes, true))
            });
            cx.spawn(async move |this, cx| {
                let result = job.await;
                let _ = this.update(cx, |this, cx| {
                    this.covers
                        .insert(url, result.map(Cover::Loaded).unwrap_or(Cover::Missing));
                    this.cover_jobs -= 1;
                    this.pump_covers(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn open_detail(&mut self, manga: Manga, cx: &mut Context<Self>) {
        self.push(
            Screen::Detail(Box::new(Detail {
                manga,
                chapters: List {
                    rows: Vec::new(),
                    next: None,
                    busy: false,
                    error: None,
                },
            })),
            cx,
        );
        self.load_chapters(0, cx);
    }

    fn load_chapters(&mut self, offset: usize, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Detail(detail)) = self.find(id) else {
            return;
        };
        if detail.chapters.busy {
            return;
        }
        detail.chapters.busy = true;
        detail.chapters.error = None;
        let key = detail.manga.key().to_owned();
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move {
            let gateway = gateway?;
            let manga = if offset == 0 {
                Some(gateway.manga(&key)?)
            } else {
                None
            };
            let list = gateway.chapters(&key, offset)?;
            Ok((manga, list))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(Screen::Detail(detail)) = this.find(id) else {
                    return;
                };
                detail.chapters.busy = false;
                match result {
                    Ok((manga, (rows, next))) => {
                        detail.chapters.rows.extend(rows);
                        detail.chapters.next = next;
                        if let Some(manga) = manga {
                            detail.manga = manga.clone();
                            this.fetch_covers(&[manga], cx);
                        }
                    }
                    Err(error) => detail.chapters.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn load_pages(&mut self, start: usize, cx: &mut Context<Self>) {
        let id = self.top().id;
        let old_offset = self.top().scroll.clone();
        let Some(Screen::Reading(reading)) = self.find(id) else {
            return;
        };
        if reading.busy {
            return;
        }
        if reading.start != start {
            old_offset.set_offset(point(px(0.), px(0.)));
        }
        reading.start = start;
        reading.pages.clear();
        reading.busy = true;
        reading.error = None;
        let chapter = reading.chapter.id.clone();
        let gateway = self.gateway.clone();
        let request = gateway.clone();
        let task = cx.background_spawn(async move { request?.pages(&chapter, start) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let sources = this
                .update(cx, |this, cx| {
                    let Some(Screen::Reading(view)) = this.find(id) else {
                        return None;
                    };
                    let sources = match result {
                        Ok(batch) => {
                            view.start = batch.chunk.chunk_start_page;
                            view.end = batch.chunk.chunk_end_page;
                            view.total = batch.total_real_pages;
                            view.prev = batch
                                .chunk
                                .previous_chunk_start_page
                                .filter(|p| *p < view.start);
                            view.next = batch
                                .chunk
                                .next_chunk_start_page
                                .filter(|p| *p > view.start);
                            let sources = batch.pages.clone();
                            view.pages = batch.pages.into_iter().map(|page| (page, None)).collect();
                            Some(sources)
                        }
                        Err(error) => {
                            view.error = Some(error);
                            view.busy = false;
                            None
                        }
                    };
                    cx.notify();
                    sources
                })
                .ok()
                .flatten();
            let (Some(sources), Ok(gateway)) = (sources, gateway) else {
                return;
            };
            for (i, page) in sources.into_iter().enumerate() {
                let gateway = gateway.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        gateway
                            .image(&page.image_url, matches!(page.kind, PageKind::Image))
                            .and_then(|bytes| art::decode(&bytes, false))
                    })
                    .await;
                let mounted = this
                    .update(cx, |this, cx| {
                        let Some(Screen::Reading(view)) = this.find(id) else {
                            return false;
                        };
                        if let Some((_, slot)) = view.pages.get_mut(i) {
                            *slot = Some(result);
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !mounted {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(Screen::Reading(view)) = this.find(id) {
                    view.busy = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn cover(&self, manga: &Manga, height: Pixels, cx: &App) -> impl IntoElement {
        self.cover_source(manga.cover_url.as_deref(), height, cx)
    }

    fn cover_source(&self, source: Option<&str>, height: Pixels, cx: &App) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let art = source.and_then(|url| self.covers.get(url));
        div()
            .w_full()
            .h(height)
            .overflow_hidden()
            .rounded_lg()
            .bg(colors.surface)
            .flex()
            .items_center()
            .justify_center()
            .child(match art {
                Some(Cover::Loaded(art)) => img(art.clone())
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                Some(Cover::Pending) => div().into_any_element(),
                _ => icon("book-open")
                    .size(px(22.))
                    .color(colors.muted_foreground)
                    .into_any_element(),
            })
    }

    fn action(
        &self,
        id: &'static str,
        label: &'static str,
        click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &Context<Self>,
    ) -> Button {
        Button::new(id)
            .label(label)
            .variant(ButtonVariant::Outline)
            .on_click(cx.listener(move |this, _, window, cx| click(this, window, cx)))
    }

    fn status(&self, title: &'static str, copy: &'static str) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .py_5()
            .child(Heading::h3(title))
            .child(Text::muted(copy))
    }

    fn catalog_view(
        &self,
        list: &List<Manga>,
        is_search: bool,
        width: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let cols = if width >= 960. {
            5
        } else if width >= 720. {
            4
        } else if width >= 540. {
            3
        } else {
            2
        };
        let gap = 12.;
        let cover_h = px(((width - gap * (cols - 1) as f32) / cols as f32).max(58.) * 1.5);
        let colors = &cx.theme().colors;
        let mut grid = div().grid().grid_cols(cols).gap(px(gap));
        for row in &list.rows {
            let manga = row.clone();
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("title-{}", row.id)))
                    .role(Role::Button)
                    .aria_label(row.title.clone())
                    .tab_index(0)
                    .rounded_lg()
                    .min_w_0()
                    .pb_2()
                    .cursor_pointer()
                    .hover(|s| s.bg(colors.muted))
                    .active(|s| s.opacity(0.82))
                    .focus_visible(|s| s.border_1().border_color(colors.primary))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_detail(manga.clone(), cx)),
                    )
                    .child(self.cover(row, cover_h, cx))
                    .child(
                        div()
                            .pt_2()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Text::body(row.title.clone()))
                            .when_some(row.chapters_count, |d, count| {
                                d.child(Text::caption(format!("{count} chương")))
                            }),
                    ),
            );
        }
        if list.busy && list.rows.is_empty() {
            grid = grid
                .children((0..cols * 2).map(|_| div().h(cover_h).bg(colors.surface).rounded_lg()));
        }
        let mut body = div().flex().flex_col().gap_4().child(grid);
        if let Some(error) = list.error {
            let offset = list.next.unwrap_or(0);
            body = body
                .child(self.status("Không tải được danh sách", error.text()))
                .child(self.action(
                    "retry-catalog",
                    "Thử lại",
                    move |this, _, cx| this.load_catalog(offset, cx),
                    cx,
                ));
        } else if list.busy {
            body = body.child(Text::muted("Đang tải truyện…"));
        } else if list.rows.is_empty() {
            body = body.child(if is_search {
                self.status(
                    "Không tìm thấy truyện",
                    "Thử tên khác hoặc nhập một phần tên truyện.",
                )
                .into_any_element()
            } else {
                self.status("Chưa có truyện", "Tải lại để kiểm tra truyện mới.")
                    .into_any_element()
            });
            if !is_search {
                body = body.child(self.action(
                    "refresh-empty",
                    "Tải lại",
                    |this, _, cx| this.load_catalog(0, cx),
                    cx,
                ));
            }
        } else if let Some(offset) = list.next {
            body = body.child(self.action(
                "more-manga",
                "Xem thêm truyện",
                move |this, _, cx| this.load_catalog(offset, cx),
                cx,
            ));
        }
        body.into_any_element()
    }

    fn detail_view(&self, view: &Detail, cx: &Context<Self>) -> AnyElement {
        let manga = &view.manga;
        let colors = &cx.theme().colors;
        let mut heading = div()
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .min_w_0()
            .child(Heading::h1(manga.title.clone()));
        if let Some(name) = manga.author_name.as_ref().or(manga.author.as_ref()) {
            heading = heading.child(Text::muted(name.clone()));
        }
        if let Some(count) = manga.chapters_count {
            heading = heading.child(Text::caption(format!("{count} chương")));
        }
        let mut content = div().flex().flex_col().gap_5().child(
            div()
                .flex()
                .items_start()
                .gap_4()
                .child(
                    div()
                        .w(px(96.))
                        .flex_none()
                        .child(self.cover(manga, px(144.), cx)),
                )
                .child(heading),
        );
        if let Some(summary) = manga.summary() {
            content = content.child(div().max_w(px(640.)).child(Text::body(summary)));
        }
        content = content.child(Heading::h2("Danh sách chương"));
        for chapter in &view.chapters.rows {
            let select = chapter.clone();
            let label = chapter.label();
            let title = chapter.title.clone().filter(|t| !t.trim().is_empty());
            let group = (!chapter.groups.is_empty()).then(|| {
                chapter
                    .groups
                    .iter()
                    .map(|group| group.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            });
            let meta = group.map_or_else(
                || format!("{} trang", chapter.image_count),
                |name| format!("{name} · {} trang", chapter.image_count),
            );
            content = content.child(
                div()
                    .id(SharedString::from(format!("chapter-{}", chapter.id)))
                    .role(Role::Button)
                    .aria_label(
                        title
                            .as_ref()
                            .map_or_else(|| label.clone(), |t| format!("{label}: {t}")),
                    )
                    .tab_index(0)
                    .flex()
                    .items_center()
                    .gap_3()
                    .justify_between()
                    .min_h(px(56.))
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border)
                    .cursor_pointer()
                    .hover(|s| s.bg(colors.muted))
                    .active(|s| s.opacity(0.8))
                    .focus_visible(|s| s.border_1().border_color(colors.primary))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.push(Screen::Reading(Reading::new(select.clone())), cx);
                        this.load_pages(1, cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Heading::h3(label))
                            .when_some(title, |d, t| d.child(Text::body(t)))
                            .child(Text::caption(meta)),
                    )
                    .child(
                        icon("chevron-right")
                            .size(px(18.))
                            .color(colors.muted_foreground),
                    ),
            );
        }
        if view.chapters.busy {
            content = content.child(Text::muted("Đang tải chương…"));
        }
        if let Some(error) = view.chapters.error {
            let offset = view.chapters.next.unwrap_or(0);
            content = content
                .child(self.status("Không tải được chương", error.text()))
                .child(self.action(
                    "retry-chapters",
                    "Thử lại",
                    move |this, _, cx| this.load_chapters(offset, cx),
                    cx,
                ));
        } else if let Some(offset) = view.chapters.next.filter(|_| !view.chapters.busy) {
            content = content.child(self.action(
                "more-chapters",
                "Xem thêm chương",
                move |this, _, cx| this.load_chapters(offset, cx),
                cx,
            ));
        } else if !view.chapters.busy && view.chapters.rows.is_empty() {
            content = content.child(Text::muted("Truyện này chưa có chương để đọc."));
        }
        content.into_any_element()
    }

    fn reading_view(&self, view: &Reading, width: f32, cx: &Context<Self>) -> AnyElement {
        let start = view.start;
        let mut content = div().flex().flex_col().items_center();
        if let Some(error) = view.error {
            let retry = !matches!(
                error,
                Failure::Restricted | Failure::SignIn | Failure::Verification | Failure::Missing
            );
            return content
                .gap_4()
                .px_4()
                .items_start()
                .child(self.status("Không mở được chương", error.text()))
                .when(retry, |d| {
                    d.child(self.action(
                        "retry-pages",
                        "Thử lại",
                        move |this, _, cx| this.load_pages(start, cx),
                        cx,
                    ))
                })
                .when(
                    matches!(error, Failure::SignIn | Failure::Verification),
                    |d| {
                        d.child(
                            Button::new("open-site")
                                .label("Mở Hiên Truyện")
                                .on_click(|_, _, cx| cx.open_url(DEFAULT_GATEWAY)),
                        )
                    },
                )
                .into_any_element();
        }
        if view.total > 0 {
            content = content.child(div().p_3().child(Text::caption(format!(
                "Trang {}–{} / {}",
                start, view.end, view.total
            ))));
        }
        for (i, (page, art)) in view.pages.iter().enumerate() {
            let label = page.label();
            content = content.child(match art {
                Some(Ok(art)) => {
                    let size = art.size(0);
                    let height = width * i32::from(size.height) as f32
                        / (i32::from(size.width).max(1) as f32);
                    div()
                        .id(("page-art", i))
                        .role(Role::Image)
                        .aria_label(label)
                        .w_full()
                        .h(px(height))
                        .child(img(art.clone()).size_full().object_fit(ObjectFit::Contain))
                        .into_any_element()
                }
                Some(Err(_)) => div()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Text::body(format!("Không tải được ảnh · {label}")))
                    .child(
                        Button::new(("again", i))
                            .label("Tải lại ảnh")
                            .disabled(view.busy)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.load_pages(start, cx)),
                            ),
                    )
                    .into_any_element(),
                None => div()
                    .w_full()
                    .min_h(px(180.))
                    .p_4()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(cx.theme().colors.surface)
                    .child(Text::muted(format!("Đang tải · {label}")))
                    .into_any_element(),
            });
        }
        if view.pages.is_empty() {
            content = content.child(div().p_4().child(Text::muted(if view.busy {
                "Đang mở chương…"
            } else {
                "Chưa có trang trong phần này."
            })));
        }
        let mut nav = div()
            .w_full()
            .p_4()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2();
        if let Some(prev) = view.prev {
            nav = nav.child(
                Button::new("previous-pages")
                    .label("Trang trước")
                    .disabled(view.busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.load_pages(prev, cx))),
            );
        }
        if let Some(next) = view.next {
            nav = nav.child(
                Button::new("next-pages")
                    .label("Trang tiếp")
                    .variant(ButtonVariant::Primary)
                    .disabled(view.busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.load_pages(next, cx))),
            );
        } else if !view.busy && !view.pages.is_empty() {
            nav = nav.child(self.action(
                "finish",
                "Về danh sách chương",
                |this, _, cx| this.back(cx),
                cx,
            ));
        }
        content.child(nav).into_any_element()
    }
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = &self.top().screen;
        let nested = self.stack.len() > 1;
        let reading = matches!(screen, Screen::Reading(_));
        let insets = window.insets().safe_area;
        let viewport = f32::from(window.viewport_size().width - insets.left - insets.right);
        let width = if reading {
            viewport.clamp(1., 700.)
        } else {
            (viewport - 32.).clamp(1., 1024.)
        };
        let home = matches!(screen, Screen::Home);
        window.set_framework_handles_back(nested || self.menu_open);
        let mut bar = AppBar::new("navigation");
        if nested {
            bar = bar.leading(
                Button::new("back")
                    .variant(ButtonVariant::Ghost)
                    .icon(icon("chevron-left"))
                    .accessibility_label("Quay lại")
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            );
        }
        let body = match screen {
            Screen::Home => {
                bar = self.home_bar(bar, cx);
                self.home_view(width, viewport, cx)
            }
            Screen::Browse { title, list, .. } => {
                bar = bar.title(title.clone());
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(Heading::h1(title.clone()))
                    .child(self.catalog_view(list, false, width, cx))
                    .into_any_element()
            }
            Screen::Search { submitted, list } => {
                bar = bar.title("Tìm truyện");
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(Heading::h1("Tìm truyện"))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(self.search.clone())
                            .child(
                                Button::new("submit")
                                    .label("Tìm kiếm")
                                    .variant(ButtonVariant::Primary)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let value = this.search.read(cx).text().to_owned();
                                        this.submit(&value, cx);
                                    })),
                            ),
                    )
                    .child(if submitted.is_empty() {
                        Text::muted("Nhập tên truyện hoặc một phần tên truyện.").into_any_element()
                    } else {
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(Heading::h2(format!("Kết quả: {submitted}")))
                            .child(self.catalog_view(list, true, width, cx))
                            .into_any_element()
                    })
                    .into_any_element()
            }
            Screen::Detail(detail) => {
                bar = bar.title("Thông tin truyện");
                self.detail_view(detail, cx)
            }
            Screen::Reading(view) => {
                bar = bar.title(view.chapter.label());
                self.reading_view(view, width, cx)
            }
        };
        div()
            .id("app")
            .size_full()
            .on_back_gesture(cx.listener(|this, event: &BackGestureEvent, window, cx| {
                if this.stack.len() > 1 || this.menu_open {
                    window.prevent_default();
                    if event.phase == BackGesturePhase::Committed {
                        if this.menu_open {
                            this.menu_open = false;
                            cx.notify();
                        } else {
                            this.back(cx);
                        }
                    }
                }
            }))
            .child(
                Scaffold::new(("screen", self.top().id))
                    .app_bar(bar)
                    .body_margin(px(if reading || home { 0. } else { 16. }))
                    .track_scroll(&self.top().scroll)
                    .child(
                        div()
                            .w_full()
                            .max_w(px(if home { viewport.max(1.) } else { width }))
                            .mx_auto()
                            .child(body),
                    ),
            )
    }
}
