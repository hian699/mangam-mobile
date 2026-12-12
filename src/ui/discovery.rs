use super::widgets::*;
use super::{List, Reader, Screen};
use crate::api::{CatalogQuery, CatalogSort, CatalogTag, Failure, Manga};
use gpui_kit::component::{
    IndexPath,
    input::{Input, InputEvent, InputState},
    searchable_list::{SearchableListItem, SearchableVec},
    select::{Select, SelectState},
};
use gpui_kit::*;

#[derive(Clone)]
struct SelectItem {
    label: SharedString,
    value: SharedString,
}
impl SelectItem {
    fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: "".into(),
        }
    }
    fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = value.into();
        self
    }
}
impl SearchableListItem for SelectItem {
    type Value = SharedString;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.value
    }
}
fn index(row: usize) -> Option<IndexPath> {
    Some(IndexPath::default().row(row))
}

const STATUSES: [(Option<&str>, &str); 5] = [
    (None, "Tất cả"),
    (Some("ongoing"), "Đang tiến hành"),
    (Some("completed"), "Hoàn thành"),
    (Some("hiatus"), "Tạm dừng"),
    (Some("dropped"), "Ngừng cập nhật"),
];

#[derive(Clone, Copy)]
pub(super) enum Destination {
    Explore,
    Trending,
    Advanced,
}

impl Destination {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Explore => "Khám phá",
            Self::Trending => "Thịnh hành",
            Self::Advanced => "Tìm kiếm nâng cao",
        }
    }

    fn default_sort(self) -> usize {
        match self {
            Self::Trending => 2,
            _ => 0,
        }
    }
}

pub(super) struct Discovery {
    pub(super) destination: Destination,
    pub(super) applied: CatalogQuery,
    pub(super) revision: u64,
    pub(super) list: List<Manga>,
    keyword: Entity<InputState>,
    year: Entity<InputState>,
    status: Entity<SelectState<SearchableVec<SelectItem>>>,
    sort: Entity<SelectState<SearchableVec<SelectItem>>>,
    tag: Option<Entity<SelectState<SearchableVec<SelectItem>>>>,
    tag_names: Vec<SelectItem>,
    tags_busy: bool,
    tags_error: Option<Failure>,
    show_filters: bool,
    year_error: bool,
    _events: Vec<Subscription>,
}

pub(super) struct Tags {
    keyword: Entity<InputState>,
    submitted: String,
    rows: Option<Result<Vec<CatalogTag>, Failure>>,
    by_name: bool,
    _submit: Subscription,
}

fn parse_year(value: &str) -> Result<Option<i32>, &'static str> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    value
        .parse::<i32>()
        .ok()
        .filter(|year| value.len() == 4 && value.bytes().all(|b| b.is_ascii_digit()) && *year > 0)
        .map(Some)
        .ok_or("Nhập năm phát hành gồm 4 chữ số.")
}

impl Reader {
    pub(super) fn open_discovery(
        &mut self,
        destination: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keyword = cx.new(|cx| InputState::new(window, cx).placeholder("Nhập tên truyện"));
        let year = cx.new(|cx| InputState::new(window, cx).placeholder("Ví dụ: 2024"));
        let status = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(
                    STATUSES
                        .iter()
                        .map(|(_, label)| SelectItem::new(*label))
                        .collect::<Vec<_>>(),
                ),
                index(0),
                window,
                cx,
            )
        });
        let sort = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(
                    CatalogSort::ALL
                        .iter()
                        .map(|sort| SelectItem::new(sort.label()))
                        .collect::<Vec<_>>(),
                ),
                index(destination.default_sort()),
                window,
                cx,
            )
        });
        let events = [&keyword, &year]
            .into_iter()
            .map(|field| {
                cx.subscribe(field, |this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.apply_discovery(cx);
                    }
                })
            })
            .collect();
        let show_filters = matches!(destination, Destination::Advanced);
        self.push(
            Screen::Discovery(Box::new(Discovery {
                destination,
                applied: CatalogQuery {
                    sort: CatalogSort::ALL[destination.default_sort()],
                    ..Default::default()
                },
                revision: 0,
                list: List::default(),
                keyword,
                year,
                status,
                sort,
                tag: None,
                tag_names: Vec::new(),
                tags_busy: false,
                tags_error: None,
                show_filters,
                year_error: false,
                _events: events,
            })),
            cx,
        );
        self.load_catalog(0, cx);
        if show_filters {
            self.load_filter_tags(window, cx);
        }
    }

    fn apply_discovery(&mut self, cx: &mut Context<Self>) {
        let Some(Screen::Discovery(view)) = self.stack.last_mut().map(|entry| &mut entry.screen)
        else {
            return;
        };
        let year = parse_year(&view.year.read(cx).value());
        view.year_error = year.is_err();
        let Ok(year) = year else {
            view.show_filters = true;
            cx.notify();
            return;
        };
        let query = CatalogQuery {
            keyword: view
                .keyword
                .read(cx)
                .value()
                .trim()
                .chars()
                .take(120)
                .collect(),
            year,
            status: view
                .status
                .read(cx)
                .selected_index(cx)
                .map(|ix| ix.row)
                .and_then(|index| STATUSES.get(index).and_then(|(value, _)| *value)),
            sort: view
                .sort
                .read(cx)
                .selected_index(cx)
                .map(|ix| ix.row)
                .and_then(|index| CatalogSort::ALL.get(index).copied())
                .unwrap_or_default(),
            tags: view
                .tag
                .as_ref()
                .and_then(|tag| tag.read(cx).selected_value())
                .filter(|value| !value.is_empty())
                .map(|value| vec![value.to_string()])
                .unwrap_or_default(),
        };
        if view.list.busy && query == view.applied {
            return;
        }
        view.applied = query;
        view.list = List::default();
        view.revision += 1;
        self.top().scroll.set_offset(super::point(px(0.), px(0.)));
        self.load_catalog(0, cx);
    }

    fn clear_discovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Screen::Discovery(view)) = self.stack.last_mut().map(|entry| &mut entry.screen)
        else {
            return;
        };
        for field in [&view.keyword, &view.year] {
            field.update(cx, |field, cx| field.set_value("", window, cx));
        }
        view.status.update(cx, |state, cx| {
            state.set_selected_index(index(0), window, cx)
        });
        let sort = view.destination.default_sort();
        view.sort.update(cx, |state, cx| {
            state.set_selected_index(index(sort), window, cx)
        });
        if let Some(tag) = &view.tag {
            tag.update(cx, |state, cx| {
                state.set_selected_index(index(0), window, cx)
            });
        }
        self.apply_discovery(cx);
    }

    fn load_filter_tags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.top().id;
        let Some(Screen::Discovery(view)) = self.find(id) else {
            return;
        };
        if view.tags_busy || view.tag.is_some() {
            return;
        }
        view.tags_error = None;
        view.tags_busy = true;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.tags("") });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(Screen::Discovery(view)) = this.find(id) {
                    view.tags_busy = false;
                    match result {
                        Ok(mut tags) => {
                            sort_tags(&mut tags, true);
                            let items =
                                std::iter::once(SelectItem::new("Tất cả thể loại").value(""))
                                    .chain(
                                        tags.into_iter()
                                            .map(|tag| SelectItem::new(tag.name).value(tag.slug)),
                                    )
                                    .collect();
                            view.tag_names = items;
                            view.tag = Some(cx.new(|cx| {
                                SelectState::new(
                                    SearchableVec::new(view.tag_names.clone()),
                                    index(0),
                                    window,
                                    cx,
                                )
                            }));
                        }
                        Err(error) => view.tags_error = Some(error),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn discovery_view(
        &self,
        view: &Discovery,
        width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let mut filters = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(field("Tên truyện", Input::new(&view.keyword)));
        if view.show_filters {
            let row = |a: Div, b: Div| {
                let row = div().flex().gap_3();
                if width >= 560. {
                    row.flex_row()
                        .child(a.flex_1().min_w_0())
                        .child(b.flex_1().min_w_0())
                } else {
                    row.flex_col().child(a).child(b)
                }
            };
            let sort = div().child(
                div()
                    .child(CopyText::caption("Sắp xếp"))
                    .child(Select::new(&view.sort).with_size(px(48.))),
            );
            let status = div().child(
                div()
                    .child(CopyText::caption("Trạng thái"))
                    .child(Select::new(&view.status).with_size(px(48.))),
            );
            let tags = match (&view.tag, view.tags_error) {
                (Some(tag), _) => div().child(
                    div()
                        .child(CopyText::caption("Thể loại"))
                        .child(Select::new(tag).with_size(px(48.))),
                ),
                (_, Some(error)) => div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(CopyText::muted(error.text()))
                    .child(self.action(
                        "retry-filter-tags",
                        "Tải lại thể loại",
                        |this, window, cx| this.load_filter_tags(window, cx),
                        cx,
                    )),
                _ => div().child(CopyText::muted("Đang tải thể loại…")),
            };
            filters = filters.child(row(sort, status)).child(row(
                field("Năm phát hành", Input::new(&view.year)).when(view.year_error, |d| {
                    d.child(
                        CopyText::body("Nhập năm phát hành gồm 4 chữ số.")
                            .text_color(cx.theme().danger),
                    )
                }),
                tags,
            ));
        }
        let toggle_label = if view.show_filters {
            "Thu gọn bộ lọc"
        } else {
            "Bộ lọc"
        };
        filters = filters.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(
                    Button::new("discovery-apply")
                        .label("Tìm kiếm")
                        .primary()
                        .with_size(px(48.))
                        .on_click(cx.listener(|this, _, _, cx| this.apply_discovery(cx))),
                )
                .child(
                    self.action(
                        "discovery-toggle",
                        toggle_label,
                        |this, window, cx| {
                            let Some(Screen::Discovery(view)) =
                                this.stack.last_mut().map(|entry| &mut entry.screen)
                            else {
                                return;
                            };
                            view.show_filters = !view.show_filters;
                            if view.show_filters && view.tag.is_none() && view.tags_error.is_none()
                            {
                                this.load_filter_tags(window, cx);
                            }
                            cx.notify();
                        },
                        cx,
                    )
                    .with_size(px(48.)),
                )
                .when(view.show_filters, |d| {
                    d.child(
                        self.action(
                            "discovery-reset",
                            "Xóa bộ lọc",
                            |this, window, cx| this.clear_discovery(window, cx),
                            cx,
                        )
                        .with_size(px(48.)),
                    )
                }),
        );
        let query = &view.applied;
        let mut summary = vec![query.sort.label().to_owned()];
        if !query.keyword.is_empty() {
            summary.push(format!("“{}”", query.keyword));
        }
        if let Some(year) = query.year {
            summary.push(year.to_string());
        }
        if let Some((_, title)) = STATUSES
            .iter()
            .find(|(value, _)| value.is_some() && *value == query.status)
        {
            summary.push((*title).into());
        }
        if view.tag.is_some() {
            summary.extend(query.tags.iter().filter_map(|slug| {
                view.tag_names
                    .iter()
                    .find(|item| item.value.as_ref() == slug)
                    .map(|item| item.label.to_string())
            }));
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(Heading::h1(view.destination.title()))
            .child(filters.bg(colors.muted).rounded_lg().p_3())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Heading::h2("Danh sách truyện"))
                    .child(CopyText::caption(summary.join(" · "))),
            )
            .child(self.catalog_view(&view.list, true, width, cx))
    }

    pub(super) fn open_tags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keyword = cx.new(|cx| InputState::new(window, cx).placeholder("Nhập tên thể loại"));
        let submit = cx.subscribe(&keyword, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.load_tags(cx);
            }
        });
        self.push(
            Screen::Tags(Tags {
                keyword,
                submitted: String::new(),
                rows: None,
                by_name: false,
                _submit: submit,
            }),
            cx,
        );
        self.load_tags(cx);
    }

    fn load_tags(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.stack.last_mut() else {
            return;
        };
        let Screen::Tags(view) = &mut entry.screen else {
            return;
        };
        let keyword: String = view
            .keyword
            .read(cx)
            .value()
            .trim()
            .chars()
            .take(120)
            .collect();
        view.submitted = keyword.clone();
        self.id += 1;
        entry.id = self.id;
        let id = entry.id;
        view.rows = None;
        let gateway = self.gateway.clone();
        let task = cx.background_spawn(async move { gateway?.tags(&keyword) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Screen::Tags(view)) = this.find(id) {
                    view.rows = Some(result.map(|mut tags| {
                        tags.retain(|tag| tag.count() > 0);
                        sort_tags(&mut tags, view.by_name);
                        tags
                    }));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn tags_view(
        &self,
        view: &Tags,
        width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut body = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(Heading::h1("Thể loại"))
            .child(field("Tên thể loại", Input::new(&view.keyword)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("tags-submit")
                            .label("Tìm thể loại")
                            .primary()
                            .with_size(px(48.))
                            .on_click(cx.listener(|this, _, _, cx| this.load_tags(cx))),
                    )
                    .child(
                        self.action(
                            "tags-sort",
                            if view.by_name {
                                "Sắp xếp: Theo tên"
                            } else {
                                "Sắp xếp: Phổ biến"
                            },
                            |this, _, cx| {
                                if let Some(Screen::Tags(view)) =
                                    this.stack.last_mut().map(|entry| &mut entry.screen)
                                {
                                    view.by_name = !view.by_name;
                                    if let Some(Ok(rows)) = &mut view.rows {
                                        sort_tags(rows, view.by_name);
                                    }
                                    cx.notify();
                                }
                            },
                            cx,
                        )
                        .with_size(px(48.)),
                    ),
            );
        if !view.submitted.is_empty() {
            body = body.child(CopyText::caption(format!(
                "Kết quả cho “{}”",
                view.submitted
            )));
        }
        match &view.rows {
            None => body.child(CopyText::muted("Đang tải thể loại…")),
            Some(Err(error)) => body
                .child(self.status("Không tải được thể loại", error.text()))
                .child(self.action(
                    "tags-retry",
                    "Thử lại",
                    |this, _, cx| this.load_tags(cx),
                    cx,
                )),
            Some(Ok(rows)) if rows.is_empty() => {
                body.child(self.status("Không tìm thấy thể loại", "Thử tìm bằng tên khác."))
            }
            Some(Ok(rows)) => body.child(
                div()
                    .grid()
                    .grid_cols(if width >= 720. {
                        3
                    } else if width >= 390. {
                        2
                    } else {
                        1
                    })
                    .gap_2()
                    .children(rows.iter().map(|tag| {
                        let slug = tag.slug.clone();
                        let name = tag.name.clone();
                        Button::new(SharedString::from(format!("directory-{slug}")))
                            .with_size(px(48.))
                            .accessibility_label(format!("{}, {} truyện", tag.name, tag.count()))
                            .child(
                                div()
                                    .w_full()
                                    .min_h(px(48.))
                                    .py_2()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(div().min_w_0().child(CopyText::body(tag.name.clone())))
                                    .child(
                                        div()
                                            .flex_none()
                                            .child(CopyText::caption(tag.count().to_string())),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_browse(name.clone(), Some(slug.clone()), cx)
                            }))
                    })),
            ),
        }
    }
}

fn sort_tags(tags: &mut [CatalogTag], by_name: bool) {
    if by_name {
        tags.sort_by_cached_key(|tag| tag.name.to_lowercase());
    } else {
        tags.sort_by_key(|tag| std::cmp::Reverse(tag.count()));
    }
}

#[cfg(test)]
mod tests {
    use super::parse_year;

    #[test]
    fn blank_or_four_digit_year_only() {
        assert_eq!(parse_year("  "), Ok(None));
        assert_eq!(parse_year(" 2024 "), Ok(Some(2024)));
        for invalid in ["24", "0000", "-100", "20240", "hai nghìn"] {
            assert!(parse_year(invalid).is_err());
        }
    }
}
