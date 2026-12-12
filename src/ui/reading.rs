use super::*;
use crate::api::{PageInfo, PageKind, Pages};
use std::ops::Range;

// Only keep decoded images near the viewport. Older rows retain their layout.
const ART_WINDOW: usize = 6;
const IMAGE_JOBS: usize = 2;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Webtoon,
    Book,
}

#[derive(Clone, Copy)]
enum Fetch {
    Open(usize),
    Next(usize),
    PrefetchNext(usize),
    Previous(usize),
}

impl Fetch {
    fn start(self) -> usize {
        match self {
            Self::Open(start)
            | Self::Next(start)
            | Self::PrefetchNext(start)
            | Self::Previous(start) => start,
        }
    }
}

enum ImageState {
    Waiting,
    Loading,
    Ready(Art),
    Failed,
}

struct Page {
    slot: usize,
    info: PageInfo,
    chunk: usize,
    aspect: Option<f32>,
    image: ImageState,
}

pub(super) struct Reading {
    pub(super) chapter: Chapter,
    manga_id: String,
    mode: Mode,
    resume: usize,
    position: usize,
    prev: Option<usize>,
    next: Option<usize>,
    total: usize,
    first_chunk: usize,
    last_chunk: usize,
    pages: Vec<Page>,
    list: ListState,
    visible: Range<usize>,
    wanted: Range<usize>,
    next_slot: usize,
    fetching: bool,
    access_epoch: u64,
    failure: Option<(Fetch, Failure)>,
    settings: bool,
    settings_focus: FocusHandle,
    settings_trigger: FocusHandle,
    book_pan: Option<Point<Pixels>>,
    furthest: usize,
}

impl Reading {
    fn new(chapter: Chapter, manga_id: String, resume: usize, mode: Mode, cx: &mut App) -> Self {
        Self {
            chapter,
            manga_id,
            mode,
            resume,
            position: 0,
            prev: None,
            next: None,
            total: 0,
            first_chunk: 0,
            last_chunk: 0,
            pages: Vec::new(),
            list: ListState::new(1, ListAlignment::Top, px(240.)),
            visible: 0..0,
            wanted: 0..0,
            next_slot: 0,
            fetching: false,
            access_epoch: 0,
            failure: None,
            settings: false,
            settings_focus: cx.focus_handle(),
            settings_trigger: cx.focus_handle(),
            book_pan: None,
            furthest: resume.saturating_sub(1),
        }
    }

    fn scroll_to(&self, index: usize) {
        self.list.scroll_to(ListOffset {
            item_ix: index,
            offset_in_item: px(0.),
        });
    }

    fn demand(&mut self, visible: Range<usize>, cx: &mut App) {
        let (position, wanted) = media_window(visible.clone(), self.pages.len());
        self.position = position;
        self.visible = visible;
        self.wanted = wanted;
        for (i, page) in self.pages.iter_mut().enumerate() {
            if !self.wanted.contains(&i) && matches!(page.image, ImageState::Ready(_)) {
                if let ImageState::Ready(art) =
                    std::mem::replace(&mut page.image, ImageState::Waiting)
                {
                    cx.drop_image(art, None);
                }
            }
        }
    }

    pub(super) fn release_art(mut self, cx: &mut App) {
        self.clear_pages(cx);
    }

    fn clear_pages(&mut self, cx: &mut App) {
        for page in self.pages.drain(..) {
            if let ImageState::Ready(art) = page.image {
                cx.drop_image(art, None);
            }
        }
        self.prev = None;
        self.next = None;
        self.total = 0;
        self.position = 0;
        self.visible = 0..0;
        self.wanted = 0..0;
        self.fetching = false;
        self.access_epoch += 1;
        self.list.reset(1);
    }

    fn accept(&mut self, fetch: Fetch, batch: Pages, cx: &mut App) -> Result<(), Failure> {
        let start = batch.chunk.chunk_start_page;
        let end = batch.chunk.chunk_end_page;
        let prev = batch
            .chunk
            .previous_chunk_start_page
            .filter(|p| *p > 0 && *p < start);
        let next = batch
            .chunk
            .next_chunk_start_page
            .filter(|p| *p > end && *p > start);
        let wrong_direction = match fetch {
            Fetch::Open(_) => false,
            Fetch::Next(_) | Fetch::PrefetchNext(_) => {
                start <= self.last_chunk || batch.pages.is_empty()
            }
            Fetch::Previous(_) => start >= self.first_chunk || batch.pages.is_empty(),
        };
        if wrong_direction || (batch.pages.is_empty() && (prev.is_some() || next.is_some())) {
            return Err(Failure::Invalid);
        }
        self.total = batch.total_real_pages;
        let rows: Vec<_> = batch
            .pages
            .into_iter()
            .map(|info| {
                let slot = self.next_slot;
                self.next_slot += 1;
                let aspect = info.aspect();
                Page {
                    slot,
                    info,
                    chunk: start,
                    aspect,
                    image: ImageState::Waiting,
                }
            })
            .collect();
        let count = rows.len();
        match fetch {
            Fetch::Open(requested) => {
                self.position = resume_index(
                    rows.iter().map(|p| p.info.progress_page()),
                    requested.min(self.total.max(1)),
                );
                self.first_chunk = start;
                self.last_chunk = start;
                self.prev = prev;
                self.next = next;
                self.pages = rows;
                self.list.reset(count + 1);
                self.scroll_to(self.position);
            }
            Fetch::Next(_) | Fetch::PrefetchNext(_) => {
                let before = self.pages.len();
                self.last_chunk = start;
                self.next = next;
                self.pages.extend(rows);
                self.list.splice(before..before, count);
                if matches!(fetch, Fetch::Next(_))
                    && self.mode == Mode::Book
                    && self.position + 1 == before
                {
                    self.position = before;
                }
            }
            Fetch::Previous(_) => {
                self.first_chunk = start;
                self.prev = prev;
                self.pages.splice(..0, rows);
                self.list.splice(0..0, count);
                self.position = if self.mode == Mode::Book {
                    count.saturating_sub(1)
                } else {
                    0
                };
                self.scroll_to(self.position);
            }
        }
        let visible = match fetch {
            Fetch::PrefetchNext(_) => self.visible.clone(),
            _ => {
                let count = if self.mode == Mode::Book { 1 } else { 2 };
                self.position..self.position.saturating_add(count)
            }
        };
        self.demand(visible, cx);
        Ok(())
    }
}

fn resume_index(pages: impl Iterator<Item = Option<usize>>, requested: usize) -> usize {
    if requested <= 1 {
        return 0;
    }
    let mut last = 0;
    for (index, page) in pages.enumerate() {
        if let Some(number) = page {
            if number >= requested {
                return index;
            }
            last = index;
        }
    }
    last
}

fn media_window(visible: Range<usize>, len: usize) -> (usize, Range<usize>) {
    let position = visible.start.min(len.saturating_sub(1));
    let start = position.saturating_sub(1);
    let end = visible
        .end
        .saturating_add(2)
        .max(position + 1)
        .min(start + ART_WINDOW)
        .min(len);
    (position, start..end)
}

fn prefetch_due(wanted_end: usize, page_count: usize) -> bool {
    page_count > 0 && wanted_end >= page_count
}

#[derive(Clone)]
struct ProgressPoint {
    manga: String,
    chapter: String,
    page: usize,
}

#[derive(Default)]
pub(super) struct Progress {
    sending: bool,
    pending: Option<ProgressPoint>,
}

impl Reader {
    pub(super) fn open_reader(
        &mut self,
        chapter: Chapter,
        manga: String,
        resume: usize,
        cx: &mut Context<Self>,
    ) {
        let resume = resume.max(1);
        let reading = Reading::new(chapter, manga, resume, self.reader_mode, cx);
        self.push(Screen::Reading(reading), cx);
        self.fetch_reader(Fetch::Open(resume), cx);
    }

    pub(super) fn retry_reader_entry(&mut self, cx: &mut Context<Self>) {
        if let Screen::Reading(view) = &self.top().screen {
            if view.pages.is_empty() {
                self.fetch_reader(Fetch::Open(view.resume), cx);
            }
        }
    }

    pub(super) fn clear_private_readers(&mut self, cx: &mut Context<Self>) {
        self.reading_progress.pending = None;
        for entry in self.stack.drain(1..) {
            if let Screen::Reading(view) = entry.screen {
                view.release_art(cx);
            }
        }
    }

    fn fetch_reader(&mut self, fetch: Fetch, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Reading(view)) = self.find(id) else {
            return;
        };
        if view.fetching {
            return;
        }
        view.fetching = true;
        view.failure = None;
        let epoch = view.access_epoch;
        let chapter = view.chapter.id.clone();
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.pages(&chapter, fetch.start()) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(Screen::Reading(view)) = this.find(id) else {
                    return;
                };
                if view.access_epoch != epoch {
                    return;
                }
                view.fetching = false;
                match result.and_then(|batch| view.accept(fetch, batch, cx)) {
                    Ok(()) => {
                        if this.top().id == id {
                            this.record_reader_progress(cx);
                        }
                        this.pump_reader_images(id, cx);
                        this.prefetch_reader_chunk(id, cx);
                    }
                    Err(error) => this.reader_failure(id, fetch, error, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn prefetch_reader_chunk(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.top().id != id {
            return;
        }
        let Some(Screen::Reading(view)) = self.find(id) else {
            return;
        };
        if let Some(start) = view.next.filter(|_| {
            !view.fetching
                && view.failure.is_none()
                && prefetch_due(view.wanted.end, view.pages.len())
        }) {
            self.fetch_reader(Fetch::PrefetchNext(start), cx);
        }
    }

    fn reader_failure(&mut self, id: u64, fetch: Fetch, error: Failure, cx: &mut Context<Self>) {
        let Some(Screen::Reading(view)) = self.find(id) else {
            return;
        };
        if gated(error) {
            if let Some(page) = view
                .pages
                .get(view.position)
                .and_then(|p| p.info.progress_page())
            {
                view.resume = page;
            }
            view.clear_pages(cx);
            view.failure = Some((Fetch::Open(view.resume), error));
        } else {
            view.failure = Some((fetch, error));
        }
    }

    fn pump_reader_images(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.top().id != id {
            return;
        }
        while self.reading_image_jobs < IMAGE_JOBS {
            let Some(Screen::Reading(view)) = self.find(id) else {
                return;
            };
            let Some(index) = (view.position..view.wanted.end)
                .chain(view.wanted.start..view.position)
                .find(|i| {
                    view.pages
                        .get(*i)
                        .is_some_and(|p| matches!(p.image, ImageState::Waiting))
                })
            else {
                break;
            };
            self.load_reader_image(id, index, false, cx);
        }
    }

    fn load_reader_image(&mut self, id: u64, index: usize, refresh: bool, cx: &mut Context<Self>) {
        if self.reading_image_jobs >= IMAGE_JOBS {
            return;
        }
        let Some(Screen::Reading(view)) = self.find(id) else {
            return;
        };
        let Some(page) = view.pages.get_mut(index) else {
            return;
        };
        if !matches!(page.image, ImageState::Waiting | ImageState::Failed) {
            return;
        }
        page.image = ImageState::Loading;
        let info = page.info.clone();
        let slot = page.slot;
        let chunk = page.chunk;
        let epoch = view.access_epoch;
        let chapter = view.chapter.id.clone();
        self.reading_image_jobs += 1;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move {
            let gateway = gateway?;
            let page = if refresh {
                let batch = match gateway.pages(&chapter, chunk) {
                    Ok(batch) => batch,
                    Err(error) => return Ok::<_, Failure>((Err(error), info)),
                };
                batch
                    .pages
                    .into_iter()
                    .find(|page| page.same_slot(&info))
                    .ok_or(Failure::Invalid)?
            } else {
                info
            };
            let art = gateway
                .image(&page.image_url, matches!(page.kind, PageKind::Image))
                .and_then(|bytes| art::decode(&bytes, false))?;
            Ok((Ok(art), page))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.reading_image_jobs -= 1;
                let current = this.top().id;
                if let Some(Screen::Reading(view)) = this.find(id)
                    && view.access_epoch == epoch
                {
                    if let Ok((Err(error), _)) = result
                        && gated(error)
                    {
                        this.reader_failure(id, Fetch::Open(chunk), error, cx);
                    } else if let Some(index) = view.pages.iter().position(|page| page.slot == slot)
                    {
                        let page = &mut view.pages[index];
                        page.image = match result {
                            Ok((Ok(art), info)) => {
                                let size = art.size(0);
                                page.info = info;
                                page.aspect = Some(
                                    i32::from(size.height) as f32
                                        / i32::from(size.width).max(1) as f32,
                                );
                                if view.wanted.contains(&index) {
                                    ImageState::Ready(art)
                                } else {
                                    ImageState::Waiting
                                }
                            }
                            _ => ImageState::Failed,
                        };
                        view.list.remeasure_items(index..index + 1);
                        if current == id {
                            this.record_reader_progress(cx);
                        }
                    }
                }
                // A retired reader can still have a blocking download in flight.
                // Free its slot for the current reader without applying stale art.
                this.pump_reader_images(current, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn record_reader_progress(&mut self, cx: &mut Context<Self>) {
        if self.account_busy
            || !self
                .account
                .as_ref()
                .is_some_and(|a| !a.must_change_password)
        {
            return;
        }
        let id = self.top().id;
        let Some(Screen::Reading(view)) = self.find(id) else {
            return;
        };
        let Some(page) = view.pages.get(view.position) else {
            return;
        };
        let Some(real) = page
            .info
            .progress_page()
            .filter(|n| *n > view.furthest && matches!(page.image, ImageState::Ready(_)))
        else {
            return;
        };
        view.furthest = real;
        self.reading_progress.pending = Some(ProgressPoint {
            manga: view.manga_id.clone(),
            chapter: view.chapter.id.clone(),
            page: real,
        });
        self.flush_reader_progress(cx);
    }

    pub(super) fn progress_sync_pending(&self) -> bool {
        self.reading_progress.sending || self.reading_progress.pending.is_some()
    }

    fn flush_reader_progress(&mut self, cx: &mut Context<Self>) {
        if self.reading_progress.sending || self.account_busy || self.account.is_none() {
            return;
        }
        let Some(point) = self.reading_progress.pending.take() else {
            return;
        };
        self.reading_progress.sending = true;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move {
            gateway?.save_progress(&point.manga, &point.chapter, point.page)
        });
        cx.spawn(async move |this, cx| {
            let _ = task.await;
            let _ = this.update(cx, |this, cx| {
                this.reading_progress.sending = false;
                this.flush_reader_progress(cx);
                if !this.progress_sync_pending() {
                    this.load_detail_resume(cx);
                }
            });
        })
        .detach();
    }

    fn on_reader_scroll(&mut self, id: u64, count: usize, cx: &mut Context<Self>) {
        if self.top().id != id {
            return;
        }
        let Some(Screen::Reading(view)) = self.find(id) else {
            return;
        };
        if view.mode != Mode::Webtoon || view.settings || view.pages.is_empty() {
            return;
        }
        // The event reports the pre-scroll range in this GPUI revision. Read
        // the updated logical anchor after the callback releases the list.
        if count != view.list.item_count() {
            return;
        }
        let first = view.list.logical_scroll_top().item_ix;
        let end = (first..(first + ART_WINDOW).min(count))
            .find(|i| view.list.item_is_below_viewport(*i) == Some(true))
            .unwrap_or((first + 2).min(count));
        view.demand(first..end.max(first), cx);
        self.record_reader_progress(cx);
        self.pump_reader_images(id, cx);
        self.prefetch_reader_chunk(id, cx);
        cx.notify();
    }

    fn book_gesture(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        // The touch recognizer emits momentum after Ended. Only release an
        // active drag once, and leave both screen edges to system navigation.
        let id = self.top().id;
        let Some(Screen::Reading(view)) = self.find(id) else {
            return;
        };
        if view.mode != Mode::Book
            || view.settings
            || (event.source != ScrollSource::Touch && !cfg!(target_os = "ios"))
        {
            return;
        }
        let delta = event.delta.pixel_delta(px(20.));
        let direction = match event.touch_phase {
            TouchPhase::Started => {
                let x = event.position.x;
                let edge = px(32.);
                view.book_pan =
                    (x >= edge && x <= window.viewport_size().width - edge).then_some(delta);
                None
            }
            TouchPhase::Moved => {
                if let Some(pan) = &mut view.book_pan {
                    *pan += delta;
                }
                None
            }
            TouchPhase::Ended => view
                .book_pan
                .take()
                .and_then(|pan| swipe_direction(pan + delta)),
            TouchPhase::Cancelled => {
                view.book_pan = None;
                None
            }
        };
        if let Some(forward) = direction {
            self.turn_page(forward, cx);
        }
    }

    fn turn_page(&mut self, forward: bool, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Reading(view)) = self.find(id) else {
            return;
        };
        if view.mode != Mode::Book || view.settings || view.pages.is_empty() {
            return;
        }
        let target = if forward {
            (view.position + 1 < view.pages.len()).then_some(view.position + 1)
        } else {
            view.position.checked_sub(1)
        };
        if let Some(index) = target {
            view.demand(index..index + 1, cx);
            self.record_reader_progress(cx);
            self.pump_reader_images(id, cx);
            self.prefetch_reader_chunk(id, cx);
            cx.notify();
        } else if let Some(fetch) = if forward {
            view.next.map(Fetch::Next)
        } else {
            view.prev.map(Fetch::Previous)
        } {
            self.fetch_reader(fetch, cx);
        }
    }

    pub(super) fn dismiss_reader_settings(&mut self, cx: &mut Context<Self>) -> bool {
        let id = self.top().id;
        let Some(Screen::Reading(view)) = self.find(id) else {
            return false;
        };
        if !view.settings {
            return false;
        }
        view.settings = false;
        cx.notify();
        true
    }

    fn close_reader_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Screen::Reading(view) = &self.top().screen {
            view.settings_trigger.focus(window, cx);
        }
        self.dismiss_reader_settings(cx);
    }

    fn set_reading_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Reading(view)) = self.find(id) else {
            return;
        };
        if view.mode != mode {
            view.mode = mode;
            let index = view.position;
            if mode == Mode::Webtoon {
                view.scroll_to(index);
            }
            view.demand(index..index + 1, cx);
        }
        self.reader_mode = mode;
        self.close_reader_settings(window, cx);
        self.pump_reader_images(id, cx);
    }

    pub(super) fn reader_settings_button(
        &self,
        view: &Reading,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.theme().colors;
        div()
            .id("reader-settings")
            .track_focus(&view.settings_trigger)
            .tab_index(0)
            .role(Role::Button)
            .aria_label("Cài đặt đọc truyện")
            .size(px(48.))
            .flex()
            .justify_center()
            .items_center()
            .rounded_md()
            .hover(|d| d.bg(colors.muted))
            .active(|d| d.opacity(0.8))
            .focus_visible(|d| d.border_1().border_color(colors.ring))
            .on_click(cx.listener(|this, _, window, cx| {
                let id = this.top().id;
                if let Some(Screen::Reading(view)) = this.find(id) {
                    view.settings = !view.settings;
                    if view.settings {
                        view.settings_focus.focus(window, cx);
                    }
                    cx.notify();
                }
            }))
            .child(icon("settings").size(px(20.)))
    }

    fn reader_sheet(&self, view: &Reading, width: f32, cx: &Context<Self>) -> AnyElement {
        let colors = &cx.theme().colors;
        let mut panel = div()
            .id("reader-settings-sheet")
            .role(Role::Dialog)
            .aria_label("Cài đặt đọc truyện")
            .track_focus(&view.settings_focus)
            .tab_group()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close_reader_settings(window, cx);
                    window.prevent_default();
                }
            }))
            .w_full()
            .max_w(px(480.))
            .max_h_full()
            .overflow_y_scroll()
            .rounded_xl()
            .border_1()
            .border_color(colors.border)
            .bg(colors.background)
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(Heading::h2("Cài đặt đọc truyện"))
                    .child(
                        self.action(
                            "reader-settings-close",
                            "Đóng",
                            Self::close_reader_settings,
                            cx,
                        )
                        .with_size(px(48.))
                        .ghost(),
                    ),
            )
            .child(CopyText::caption("Chế độ đọc"));
        for (id, mode, label, description) in [
            (
                "reader-mode-webtoon",
                Mode::Webtoon,
                "Webtoon (cuộn)",
                "Cuộn dọc qua các trang.",
            ),
            (
                "reader-mode-book",
                Mode::Book,
                "Sách (lật trang)",
                "Đọc từng trang với nút chuyển trang.",
            ),
        ] {
            let selected = view.mode == mode;
            panel = panel.child(
                div()
                    .id(id)
                    .role(Role::Tab)
                    .aria_selected(selected)
                    .tab_index(0)
                    .min_h(px(48.))
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .rounded_lg()
                    .border_1()
                    .border_color(if selected {
                        colors.primary
                    } else {
                        colors.border
                    })
                    .when(selected, |d| d.bg(colors.muted))
                    .focus_visible(|d| d.border_color(colors.ring))
                    .active(|d| d.opacity(0.8))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_reading_mode(mode, window, cx)
                    }))
                    .child(Heading::h3(label))
                    .child(CopyText::caption(description)),
            );
        }
        div()
            .size_full()
            .flex()
            .justify_center()
            .when(width >= 560., |d| d.items_center())
            .when(width < 560., |d| d.items_end())
            .bg(rgba(0x00000080))
            .child(panel)
            .into_any_element()
    }

    pub(super) fn reading_view(
        &self,
        view: &Reading,
        width: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        if view.settings {
            return self.reader_sheet(view, width, cx);
        }
        let id = self.top().id;
        let weak = cx.entity().downgrade();
        if view.pages.is_empty() {
            return div()
                .id("reader-empty")
                .size_full()
                .overflow_y_scroll()
                .child(self.reader_footer(view, weak, id))
                .into_any_element();
        }
        let summary = view
            .pages
            .get(view.position)
            .map(|p| p.info.label())
            .unwrap_or_default();
        let header = div()
            .w_full()
            .min_h(px(36.))
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(CopyText::caption(if view.total > 0 {
                format!("{summary} · {} trang", view.total)
            } else {
                summary
            }))
            .when_some(
                view.prev
                    .filter(|_| view.mode == Mode::Webtoon && view.position == 0),
                |d, start| {
                    d.child(
                        self.action(
                            "reader-prev-batch",
                            "Các trang trước",
                            move |this, _, cx| this.fetch_reader(Fetch::Previous(start), cx),
                            cx,
                        )
                        .with_size(px(48.))
                        .ghost()
                        .disabled(view.fetching),
                    )
                },
            );
        let content = if view.mode == Mode::Webtoon {
            let events = weak.clone();
            let entity = weak.clone();
            view.list.set_scroll_handler(move |event, _, cx| {
                let count = event.count;
                let events = events.clone();
                // ListState holds an internal borrow while dispatching this callback.
                cx.defer(move |cx| {
                    let _ = events.update(cx, |this, cx| this.on_reader_scroll(id, count, cx));
                });
            });
            list(view.list.clone(), move |i, _, cx| {
                let Some(reader) = entity.upgrade() else {
                    return div().into_any_element();
                };
                let reader = reader.read(cx);
                let Screen::Reading(view) = &reader.top().screen else {
                    return div().into_any_element();
                };
                if reader.top().id != id {
                    return div().into_any_element();
                }
                if i < view.pages.len() {
                    reader_page(
                        view,
                        i,
                        width,
                        cx,
                        entity.clone(),
                        id,
                        reader.reading_image_jobs,
                    )
                } else {
                    reader.reader_footer(view, entity.clone(), id)
                }
            })
            .flex_1()
            .min_h_0()
            .w_full()
            .into_any_element()
        } else {
            div()
                .id("book-reader-surface")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                    this.book_gesture(event, window, cx)
                }))
                .on_pinch(cx.listener(|this, _: &PinchEvent, _, _| {
                    if let Some(Entry {
                        screen: Screen::Reading(view),
                        ..
                    }) = this.stack.last_mut()
                    {
                        view.book_pan = None;
                    }
                }))
                .child(reader_page(
                    view,
                    view.position,
                    width,
                    cx,
                    weak.clone(),
                    id,
                    self.reading_image_jobs,
                ))
                .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(content)
            .when(view.mode == Mode::Book, |d| {
                d.child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .gap_2()
                        .p_3()
                        .border_t_1()
                        .border_color(cx.theme().colors.border)
                        .child(
                            self.action(
                                "book-prev",
                                "Trang trước",
                                |this, _, cx| this.turn_page(false, cx),
                                cx,
                            )
                            .with_size(px(48.))
                            .disabled(view.position == 0 && (view.prev.is_none() || view.fetching)),
                        )
                        .child(
                            self.action(
                                "book-next",
                                "Trang tiếp",
                                |this, _, cx| this.turn_page(true, cx),
                                cx,
                            )
                            .with_size(px(48.))
                            .primary()
                            .disabled(
                                view.position + 1 >= view.pages.len()
                                    && (view.next.is_none() || view.fetching),
                            ),
                        ),
                )
                .when(
                    view.failure.is_some()
                        || view.fetching
                        || (view.position + 1 == view.pages.len() && view.next.is_none()),
                    |d| d.child(self.reader_footer(view, weak, id)),
                )
            })
            .into_any_element()
    }

    fn reader_footer(&self, view: &Reading, entity: WeakEntity<Self>, id: u64) -> AnyElement {
        let body = div().p_4().flex().flex_col().gap_2().items_start();
        if view.fetching {
            return body
                .child(CopyText::muted(if view.pages.is_empty() {
                    "Đang mở chương…"
                } else {
                    "Đang tải thêm trang…"
                }))
                .into_any_element();
        }
        if let Some((fetch, error)) = view.failure {
            let mut body = body.child(self.status(
                if view.pages.is_empty() {
                    "Không mở được chương"
                } else {
                    "Không tải được trang"
                },
                error.text(),
            ));
            if error == Failure::SignIn {
                body = body.child(reader_button(
                    entity,
                    id,
                    "reader-sign-in",
                    "Đăng nhập",
                    Self::open_login,
                ));
            } else if error == Failure::Verification {
                body = body.child(reader_button(
                    entity,
                    id,
                    "reader-verify",
                    "Xác minh để đọc",
                    Self::open_verify,
                ));
            } else if !gated(error) {
                body = body.child(reader_button(
                    entity,
                    id,
                    "reader-retry",
                    "Thử lại",
                    move |this, _, cx| this.fetch_reader(fetch, cx),
                ));
            }
            return body.into_any_element();
        }
        if view.pages.is_empty() {
            return body
                .child(CopyText::muted("Chương này chưa có trang để đọc."))
                .into_any_element();
        }
        if let Some(next) = view.next {
            return body
                .child(
                    reader_button(
                        entity,
                        id,
                        "reader-next-batch",
                        "Tải thêm trang",
                        move |this, _, cx| this.fetch_reader(Fetch::Next(next), cx),
                    )
                    .primary(),
                )
                .into_any_element();
        }
        body.child(CopyText::caption("Hết chương"))
            .child(reader_button(
                entity,
                id,
                "reader-end",
                "Quay lại",
                |this, _, cx| this.back(cx),
            ))
            .into_any_element()
    }
}

fn swipe_direction(delta: Point<Pixels>) -> Option<bool> {
    let x = f32::from(delta.x);
    let y = f32::from(delta.y);
    (x.abs() >= 48. && x.abs() > y.abs() * 1.5).then_some(x < 0.)
}

fn gated(error: Failure) -> bool {
    matches!(
        error,
        Failure::Restricted | Failure::SignIn | Failure::Verification | Failure::Missing
    )
}

fn reader_button(
    entity: WeakEntity<Reader>,
    id: u64,
    key: impl Into<ElementId>,
    label: &'static str,
    run: impl Fn(&mut Reader, &mut Window, &mut Context<Reader>) + 'static,
) -> Button {
    Button::new(key)
        .label(label)
        .with_size(px(48.))
        .on_click(move |_, window, cx| {
            let _ = entity.update(cx, |this, cx| {
                if this.top().id == id {
                    run(this, window, cx);
                }
            });
        })
}

fn reader_page(
    view: &Reading,
    index: usize,
    width: f32,
    cx: &App,
    entity: WeakEntity<Reader>,
    id: u64,
    image_jobs: usize,
) -> AnyElement {
    let Some(page) = view.pages.get(index) else {
        return div().into_any_element();
    };
    let label = page.info.label();
    let height = width * page.aspect.unwrap_or(1.5);
    let well = div()
        .id(("reader-page", page.slot))
        .w_full()
        .when(view.mode == Mode::Webtoon, |d| d.h(px(height)))
        .when(view.mode == Mode::Book, |d| d.h_full());
    match &page.image {
        ImageState::Ready(art) => well
            .role(Role::Image)
            .aria_label(label)
            .child(img(art.clone()).size_full().object_fit(ObjectFit::Contain))
            .into_any_element(),
        ImageState::Failed => {
            let slot = page.slot;
            well.flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().colors.muted)
                .child(
                    div()
                        .p_4()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .child(CopyText::body(format!("Không tải được ảnh · {label}")))
                        .child(
                            reader_button(
                                entity,
                                id,
                                ("reader-retry-image", slot),
                                "Tải lại ảnh",
                                move |this, _, cx| {
                                    if let Screen::Reading(view) = &this.top().screen {
                                        if let Some(i) =
                                            view.pages.iter().position(|p| p.slot == slot)
                                        {
                                            this.load_reader_image(id, i, true, cx);
                                        }
                                    }
                                },
                            )
                            .disabled(image_jobs >= IMAGE_JOBS),
                        ),
                )
                .into_any_element()
        }
        ImageState::Waiting | ImageState::Loading => well
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().colors.muted)
            .text_color(cx.theme().colors.muted_foreground)
            .child(CopyText::caption(format!("Đang tải · {label}")))
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::{media_window, prefetch_due, resume_index};

    #[test]
    fn prefetches_at_the_end_of_the_media_window_without_fetching_the_whole_chapter() {
        let (_, initial) = media_window(0..2, 4);
        assert!(prefetch_due(initial.end, 4));
        let (_, after_appending) = media_window(0..2, 8);
        assert!(!prefetch_due(after_appending.end, 8));
        let (_, at_chunk_boundary) = media_window(5..6, 8);
        assert!(prefetch_due(at_chunk_boundary.end, 8));
        assert!(!prefetch_due(0, 0));
    }

    #[test]
    fn resume_uses_the_real_page_not_the_virtual_index() {
        let pages = [None, Some(5), Some(6), None, Some(7), None];
        assert_eq!(resume_index(pages.into_iter(), 6), 2);
        assert_eq!(resume_index(pages.into_iter(), 7), 4);
        assert_eq!(resume_index(pages.into_iter(), 9), 4);
        assert_eq!(resume_index(pages.into_iter(), 1), 0);
    }

    #[test]
    fn media_window_is_bounded_even_when_many_rows_are_visible() {
        assert_eq!(media_window(0..0, 0), (0, 0..0));
        assert_eq!(media_window(3..100, 100), (3, 2..8));
        assert_eq!(media_window(100..101, 100), (99, 98..100));
    }
}
