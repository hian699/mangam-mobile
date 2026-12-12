mod account;
#[cfg(target_os = "android")]
pub(crate) use account::set_data_directory;
mod catalog;
mod discovery;
mod groups;
mod home;
mod reading;
use reading::Reading;

use self::{
    catalog::{Catalog as CreatorCatalog, Profile as CreatorProfile},
    discovery::{Discovery, Tags},
    home::Home,
};
use crate::{
    api::{Chapter, DEFAULT_GATEWAY, Failure, Gateway, Manga},
    art::{self, Art},
};
use gpui_kit::{component::Theme, *};
use widgets::*;
#[cfg(target_os = "ios")]
mod ios_chrome;
mod widgets;
use std::collections::{HashMap, VecDeque};

const NAME: &str = "Hiên Truyện";
const ORIGIN: &str = match option_env!("HIEN_TRUYEN_GATEWAY") {
    Some(value) => value,
    None => DEFAULT_GATEWAY,
};
const INLAY_LIGHT: u32 = 0xb3915f;
const INLAY_DARK: u32 = 0x997b50;
const COVER_JOBS: usize = 4;

#[derive(Default)]
struct CoverQueue {
    priority: VecDeque<String>,
    normal: VecDeque<String>,
}

impl CoverQueue {
    fn promote(&mut self, url: &str) {
        if let Some(index) = self.normal.iter().position(|queued| queued == url)
            && let Some(url) = self.normal.remove(index)
        {
            self.priority.push_back(url);
        }
    }

    fn push(&mut self, url: String, priority: bool) {
        if priority {
            &mut self.priority
        } else {
            &mut self.normal
        }
        .push_back(url);
    }

    fn next(&mut self, active: usize) -> Option<String> {
        if active >= COVER_JOBS {
            return None;
        }
        // Keep a slot free for a cover on the current screen.
        if let Some(url) = self.priority.pop_front() {
            return Some(url);
        }
        if active < COVER_JOBS - 1 {
            return self.normal.pop_front();
        }
        None
    }
}

#[cfg(test)]
mod cover_queue_tests {
    use super::{COVER_JOBS, CoverQueue};

    #[test]
    fn reserves_a_slot_for_foreground_covers_in_request_order() {
        let mut queue = CoverQueue::default();
        queue.push("background".into(), false);
        queue.push("first".into(), false);
        queue.promote("first");
        queue.push("second".into(), true);

        assert_eq!(queue.next(COVER_JOBS), None);
        assert_eq!(queue.next(COVER_JOBS - 1).as_deref(), Some("first"));
        assert_eq!(queue.next(COVER_JOBS - 1).as_deref(), Some("second"));
        assert_eq!(queue.next(COVER_JOBS - 1), None);
        assert_eq!(queue.next(COVER_JOBS - 2).as_deref(), Some("background"));
        assert_eq!(queue.next(0), None);
    }
}

pub fn open_window(cx: &mut App) {
    gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
        apply_theme(window, cx, account::AppearanceChoice::load());
        cx.new(|cx| {
            let appearance =
                cx.observe_window_appearance(window, |this: &mut Reader, window, cx| {
                    apply_theme(window, cx, this.appearance_choice);
                    cx.notify();
                });
            #[cfg(target_os = "ios")]
            ios_chrome::install(window, cx);
            Reader::new(Some(appearance), cx)
        })
    })
    .detach_and_log_err(cx);
}

fn apply_theme(window: &mut Window, cx: &mut App, choice: account::AppearanceChoice) {
    use gpui_kit::component::ThemeMode;
    match choice {
        account::AppearanceChoice::System => Theme::sync_system_appearance(Some(window), cx),
        account::AppearanceChoice::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        account::AppearanceChoice::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
    let dark = Theme::global(cx).is_dark();
    let (ground, ink, surface, plum, on_plum, muted, rule) = if dark {
        (
            0x100c18, 0xf1eef6, 0x191326, 0x7a55d1, 0xfaf8fd, 0xb6aec6, 0x32293d,
        )
    } else {
        (
            0xf4f2f8, 0x1a1426, 0xece8f4, 0x542f96, 0xffffff, 0x564d6b, 0xd4cddd,
        )
    };
    Theme::update(cx, |theme| {
        let colors = &mut theme.colors;
        colors.background = rgb(ground).into();
        colors.foreground = rgb(ink).into();
        colors.primary = rgb(plum).into();
        colors.primary_foreground = rgb(on_plum).into();
        colors.muted = rgb(surface).into();
        colors.muted_foreground = rgb(muted).into();
        colors.border = rgb(rule).into();
        colors.ring = colors.primary;
    });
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
    first: Option<Result<Option<Chapter>, Failure>>,
    first_busy: bool,
    resume: Option<Result<Option<crate::api::ContinueReading>, Failure>>,
    resume_busy: bool,
}

#[derive(Clone)]
enum BrowseSource {
    Latest,
    Tag(String),
    Group(String),
}

enum Screen {
    Home,
    Browse {
        title: String,
        source: BrowseSource,
        list: List<Manga>,
    },
    Groups(List<crate::api::PublicGroup>),
    GroupProfile(groups::Profile),
    GroupMembers(groups::Members),
    CreatorCatalog(Box<CreatorCatalog>),
    CreatorProfile(Box<CreatorProfile>),
    Discovery(Box<Discovery>),
    Tags(Tags),
    Detail(Box<Detail>),
    Reading(Reading),
    Settings,
    Login(account::Login),
    Verify(account::Verify),
    Library(crate::api::Library, List<crate::api::LibraryRow>),
    Inbox(account::InboxView),
}

struct Entry {
    id: u64,
    scroll: ScrollHandle,
    screen: Screen,
}

struct Reader {
    stack: Vec<Entry>,
    id: u64,
    gateway: Result<Gateway, Failure>,
    mark: Option<Art>,
    covers: HashMap<String, Cover>,
    cover_queue: CoverQueue,
    cover_jobs: usize,
    reading_image_jobs: usize,
    home: Home,
    menu_open: bool,
    _appearance: Option<Subscription>,
    appearance_choice: account::AppearanceChoice,
    account: Option<crate::api::Account>,
    account_busy: bool,
    preference_error: bool,
    account_error: Option<Failure>,
    follow_state: HashMap<String, Result<bool, Failure>>,
    reader_mode: reading::Mode,
    reading_progress: reading::Progress,
}

impl Reader {
    fn new(appearance: Option<Subscription>, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            stack: vec![Entry {
                id: 0,
                scroll: ScrollHandle::new(),
                screen: Screen::Home,
            }],
            id: 0,
            gateway: Gateway::new(ORIGIN),
            mark: art::decode(include_bytes!("../assets/mark.png"), true).ok(),
            covers: HashMap::new(),
            cover_queue: CoverQueue::default(),
            cover_jobs: 0,
            reading_image_jobs: 0,
            home: Home::default(),
            menu_open: false,
            _appearance: appearance,
            appearance_choice: account::AppearanceChoice::load(),
            account: None,
            account_busy: false,
            preference_error: false,
            account_error: None,
            follow_state: HashMap::new(),
            reader_mode: reading::Mode::default(),
            reading_progress: reading::Progress::default(),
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
        if self.dismiss_reader_settings(cx) {
            return;
        }
        if self.stack.len() > 1 {
            let was_reading = if let Some(Entry {
                screen: Screen::Reading(view),
                ..
            }) = self.stack.pop()
            {
                view.release_art(cx);
                true
            } else {
                false
            };
            if was_reading && !self.progress_sync_pending() {
                self.load_detail_resume(cx);
            }
            cx.notify();
        }
    }
    fn find(&mut self, id: u64) -> Option<&mut Screen> {
        self.stack
            .iter_mut()
            .find(|entry| entry.id == id)
            .map(|entry| &mut entry.screen)
    }

    fn open_browse(&mut self, title: String, topic: Option<String>, cx: &mut Context<Self>) {
        let source = topic.map_or(BrowseSource::Latest, BrowseSource::Tag);
        self.open_catalog(title, source, cx);
    }

    fn open_catalog(&mut self, title: String, source: BrowseSource, cx: &mut Context<Self>) {
        self.push(
            Screen::Browse {
                title,
                source,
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
        let (filters, source, list, revision) = match screen {
            Screen::Browse { source, list, .. } => (Default::default(), source.clone(), list, 0),
            Screen::Discovery(view) => (
                view.applied.clone(),
                BrowseSource::Latest,
                &mut view.list,
                view.revision,
            ),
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
            match source {
                BrowseSource::Tag(slug) => gateway.tag_catalog(&slug, offset),
                BrowseSource::Group(id) => gateway.group_manga(&id, offset),
                BrowseSource::Latest => gateway.catalog(&filters, offset),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let list = match this.find(id) {
                    Some(Screen::Browse { list, .. }) => list,
                    Some(Screen::Discovery(view)) if view.revision == revision => &mut view.list,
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
        })
        .detach();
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
                if priority {
                    self.cover_queue.promote(url);
                }
                continue;
            }
            self.covers.insert(url.to_owned(), Cover::Pending);
            self.cover_queue.push(url.to_owned(), priority);
        }
        self.pump_covers(cx);
    }

    fn pump_covers(&mut self, cx: &mut Context<Self>) {
        let Ok(gateway) = self.gateway.clone() else {
            return;
        };
        while let Some(url) = self.cover_queue.next(self.cover_jobs) {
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
                chapters: List::default(),
                first: None,
                first_busy: false,
                resume: None,
                resume_busy: false,
            })),
            cx,
        );
        self.load_chapters(0, cx);
        self.load_first_chapter(cx);
        if self.account.is_some() {
            self.refresh_follow(cx);
            self.load_detail_resume(cx);
        }
    }

    fn load_first_chapter(&mut self, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Detail(view)) = self.find(id) else {
            return;
        };
        if view.first_busy {
            return;
        }
        view.first_busy = true;
        let key = view.manga.key().to_owned();
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.first_chapter(&key) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Screen::Detail(view)) = this.find(id) {
                    view.first_busy = false;
                    view.first = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn load_detail_resume(&mut self, cx: &mut Context<Self>) {
        if self.account_busy
            || !self
                .account
                .as_ref()
                .is_some_and(|a| !a.must_change_password)
        {
            return;
        }
        let id = self.top().id;
        let Some(Screen::Detail(view)) = self.find(id) else {
            return;
        };
        if view.resume_busy {
            return;
        }
        view.resume_busy = true;
        let manga = view.manga.id.clone();
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.continue_reading(&manga) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Screen::Detail(view)) = this.find(id) {
                    view.resume_busy = false;
                    view.resume = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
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
            .bg(colors.muted)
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
                    .text_color(colors.muted_foreground)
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
            .on_click(cx.listener(move |this, _, window, cx| click(this, window, cx)))
    }

    fn status(&self, title: &'static str, copy: &'static str) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .py_5()
            .child(Heading::h3(title))
            .child(CopyText::muted(copy))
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
                            .child(CopyText::body(row.title.clone()))
                            .when_some(row.chapters_count, |d, count| {
                                d.child(CopyText::caption(format!("{count} chương")))
                            }),
                    ),
            );
        }
        if list.busy && list.rows.is_empty() {
            grid = grid
                .children((0..cols * 2).map(|_| div().h(cover_h).bg(colors.muted).rounded_lg()));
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
            body = body.child(CopyText::muted("Đang tải truyện…"));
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

    fn detail_actions(&self, view: &Detail, cx: &Context<Self>) -> impl IntoElement {
        let manga = view.manga.id.clone();
        let latest = view.chapters.rows.first().cloned();
        let first = match &view.first {
            Some(Ok(chapter)) => chapter.clone(),
            _ if view.chapters.next.is_none() && !view.chapters.busy => {
                view.chapters.rows.last().cloned()
            }
            _ => None,
        };
        let mut row = div().flex().flex_wrap().items_center().gap_2();
        if let Some(chapter) = latest {
            let manga = manga.clone();
            row = row.child(
                self.action(
                    "detail-latest",
                    "Đọc mới nhất",
                    move |this, _, cx| {
                        this.open_reader(chapter.clone(), manga.clone(), 1, cx);
                    },
                    cx,
                )
                .with_size(px(48.))
                .primary(),
            );
        }
        if let Some(chapter) = first {
            let manga = manga.clone();
            row = row.child(
                self.action(
                    "detail-first",
                    "Đọc từ đầu",
                    move |this, _, cx| {
                        this.open_reader(chapter.clone(), manga.clone(), 1, cx);
                    },
                    cx,
                )
                .with_size(px(48.))
                .outline(),
            );
        } else if matches!(view.first, Some(Err(_))) && !view.first_busy {
            row = row.child(
                self.action(
                    "detail-first-retry",
                    "Thử tải chương đầu",
                    |this, _, cx| this.load_first_chapter(cx),
                    cx,
                )
                .with_size(px(48.))
                .outline(),
            );
        }
        let mut bar = div()
            .w_full()
            .max_w(px(1024.))
            .mx_auto()
            .px_2()
            .py_2()
            .flex()
            .flex_col()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().colors.border);
        if let Some(Ok(Some(resume))) = &view.resume {
            let chapter = resume.chapter();
            let page = resume.last_page.max(1);
            bar = bar.child(
                Button::new("detail-resume")
                    .label(format!("Đọc tiếp · {} · Trang {page}", chapter.label()))
                    .with_size(px(48.))
                    .primary()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_reader(chapter.clone(), manga.clone(), page, cx);
                    })),
            );
        } else if matches!(view.resume, Some(Err(_))) && !view.resume_busy {
            bar = bar.child(
                self.action(
                    "detail-resume-retry",
                    "Thử tải lịch sử đọc",
                    |this, _, cx| this.load_detail_resume(cx),
                    cx,
                )
                .with_size(px(48.))
                .ghost(),
            );
        }
        bar.child(row.child(self.follow_button(view.manga.key(), cx)))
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
            heading = heading.child(CopyText::muted(name.clone()));
        }
        if let Some(count) = manga.chapters_count {
            heading = heading.child(CopyText::caption(format!("{count} chương")));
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
            content = content.child(div().max_w(px(640.)).child(CopyText::body(summary)));
        }
        content = content.child(Heading::h2("Danh sách chương"));
        for chapter in &view.chapters.rows {
            let select = chapter.clone();
            let manga_id = manga.id.clone();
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
                        this.open_reader(select.clone(), manga_id.clone(), 1, cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Heading::h3(label))
                            .when_some(title, |d, t| d.child(CopyText::body(t)))
                            .child(CopyText::caption(meta)),
                    )
                    .child(
                        icon("chevron-right")
                            .size(px(18.))
                            .text_color(colors.muted_foreground),
                    ),
            );
        }
        if view.chapters.busy {
            content = content.child(CopyText::muted("Đang tải chương…"));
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
            content = content.child(CopyText::muted("Truyện này chưa có chương để đọc."));
        }
        content.into_any_element()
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
        #[cfg(target_os = "ios")]
        let native = ios_chrome::update(
            window,
            nested,
            self.menu_open,
            cx.theme().is_dark() || (home && self.home_has_spotlight()),
        );
        #[cfg(not(target_os = "ios"))]
        let native = false;
        let mut bar = AppBar::new();
        if nested && native {
            bar = bar.leading(div().w(px(48.)));
        } else if nested {
            bar = bar.leading(
                Button::new("back")
                    .with_size(px(48.))
                    .ghost()
                    .icon(icon("chevron-left"))
                    .accessibility_label("Quay lại")
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            );
        }
        let body = match screen {
            Screen::Settings => {
                bar = bar.title("Cài đặt");
                self.settings_view(cx).into_any_element()
            }
            Screen::Verify(view) => {
                bar = bar.title("Xác minh");
                self.verify_view(view, cx).into_any_element()
            }
            Screen::Login(view) => {
                bar = bar.title("Đăng nhập");
                self.login_view(view, cx).into_any_element()
            }
            Screen::Library(kind, list) => {
                bar = bar.title(kind.title());
                self.library_view(*kind, list, cx).into_any_element()
            }
            Screen::Inbox(view) => {
                bar = bar.title("Thông báo");
                self.inbox_view(view, cx).into_any_element()
            }
            Screen::Home => {
                bar = self.home_bar(bar, native, cx);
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
            Screen::Discovery(view) => {
                bar = bar.title(view.destination.title());
                self.discovery_view(view, width, cx).into_any_element()
            }
            Screen::Tags(view) => {
                bar = bar.title("Thể loại");
                self.tags_view(view, width, cx).into_any_element()
            }
            Screen::Groups(list) => {
                bar = bar.title("Nhóm dịch");
                self.groups_view(list, width, cx).into_any_element()
            }
            Screen::GroupProfile(view) => {
                bar = bar.title("Nhóm dịch");
                self.group_profile_view(view, cx).into_any_element()
            }
            Screen::GroupMembers(view) => {
                bar = bar.title("Thành viên");
                self.group_members_view(view, cx).into_any_element()
            }
            Screen::CreatorCatalog(view) => {
                bar = bar.title("Danh mục");
                self.creator_catalog_view(view, cx).into_any_element()
            }
            Screen::CreatorProfile(view) => {
                bar = bar.title("Hồ sơ");
                self.creator_profile_view(view, width, cx)
            }
            Screen::Detail(detail) => {
                bar = bar.title("Thông tin truyện");
                self.detail_view(detail, cx)
            }
            Screen::Reading(view) => {
                bar = bar
                    .title(view.chapter.label())
                    .action(self.reader_settings_button(view, cx));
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
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(cx.theme().background)
                    .text_color(cx.theme().foreground)
                    .pt(window.insets().effective().top)
                    .pb(window.insets().effective().bottom)
                    .pl(insets.left)
                    .pr(insets.right)
                    .child(bar.render(cx))
                    .child(
                        div()
                            .id(("screen", self.top().id))
                            .flex_1()
                            .min_h_0()
                            .when(!reading, |d| {
                                d.overflow_y_scroll().track_scroll(&self.top().scroll)
                            })
                            .px(px(if reading || home { 0. } else { 16. }))
                            .child(
                                div()
                                    .w_full()
                                    .when(reading, |d| d.h_full().min_h_0())
                                    .max_w(px(if home { viewport.max(1.) } else { width }))
                                    .mx_auto()
                                    .child(body),
                            ),
                    )
                    .when_some(
                        match screen {
                            Screen::Detail(view) => Some(view),
                            _ => None,
                        },
                        |d, view| d.child(self.detail_actions(view, cx)),
                    ),
            )
    }
}
