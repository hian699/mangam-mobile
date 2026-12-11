use super::{List, Reader, Screen};
use crate::api::{CatalogQuery, CatalogSort, CatalogTag, Failure, Manga};
use parallax::{
    gpui::{Div, SharedString, Subscription},
    prelude::*,
    widgets::{
        ControlSize, Heading, Select, SelectItem, SelectState, Text,
        text_field::{TextField, TextFieldEvent},
    },
};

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
    keyword: Entity<TextField>,
    year: Entity<TextField>,
    status: Entity<SelectState>,
    sort: Entity<SelectState>,
    tag: Option<Entity<SelectState>>,
    tags_busy: bool,
    tags_error: Option<Failure>,
    show_filters: bool,
    _events: Vec<Subscription>,
}

pub(super) struct Tags {
    keyword: Entity<TextField>,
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
    pub(super) fn open_discovery(&mut self, destination: Destination, cx: &mut Context<Self>) {
        let keyword = cx.new(|cx| {
            TextField::new("discovery-keyword", cx)
                .label("Tên truyện")
                .placeholder("Nhập tên truyện")
        });
        let year = cx.new(|cx| {
            TextField::new("discovery-year", cx)
                .label("Năm phát hành")
                .placeholder("Ví dụ: 2024")
        });
        let status = cx.new(|cx| {
            SelectState::new(
                STATUSES
                    .iter()
                    .map(|(_, label)| SelectItem::new(*label))
                    .collect(),
                Some(0),
                cx,
            )
        });
        let sort = cx.new(|cx| {
            SelectState::new(
                CatalogSort::ALL
                    .iter()
                    .map(|sort| SelectItem::new(sort.label()))
                    .collect(),
                Some(destination.default_sort()),
                cx,
            )
        });
        let events = [&keyword, &year]
            .into_iter()
            .map(|field| {
                cx.subscribe(field, |this, _, event: &TextFieldEvent, cx| {
                    if matches!(event, TextFieldEvent::Submit) {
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
                tags_busy: false,
                tags_error: None,
                show_filters,
                _events: events,
            })),
            cx,
        );
        self.load_catalog(0, cx);
        if show_filters {
            self.load_filter_tags(cx);
        }
    }

    fn apply_discovery(&mut self, cx: &mut Context<Self>) {
        let Some(Screen::Discovery(view)) = self.stack.last_mut().map(|entry| &mut entry.screen)
        else {
            return;
        };
        let year = parse_year(view.year.read(cx).text());
        view.year.update(cx, |field, cx| {
            field.set_invalid(
                year.as_ref()
                    .err()
                    .map(|message| SharedString::from(*message)),
                cx,
            )
        });
        let Ok(year) = year else {
            view.show_filters = true;
            cx.notify();
            return;
        };
        let query = CatalogQuery {
            keyword: view
                .keyword
                .read(cx)
                .text()
                .trim()
                .chars()
                .take(120)
                .collect(),
            year,
            status: view
                .status
                .read(cx)
                .selected_index()
                .and_then(|index| STATUSES.get(index).and_then(|(value, _)| *value)),
            sort: view
                .sort
                .read(cx)
                .selected_index()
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
            field.update(cx, |field, cx| field.set_text("", window, cx));
        }
        view.status
            .update(cx, |state, cx| state.set_selected_index(Some(0), cx));
        let sort = view.destination.default_sort();
        view.sort
            .update(cx, |state, cx| state.set_selected_index(Some(sort), cx));
        if let Some(tag) = &view.tag {
            tag.update(cx, |state, cx| state.set_selected_index(Some(0), cx));
        }
        self.apply_discovery(cx);
    }

    fn load_filter_tags(&mut self, cx: &mut Context<Self>) {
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
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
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
                            view.tag = Some(cx.new(|cx| SelectState::new(items, Some(0), cx)));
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
        let mut filters = div().flex().flex_col().gap_3().child(view.keyword.clone());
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
                Select::new("discovery-sort", &view.sort)
                    .label("Sắp xếp")
                    .size(ControlSize::Large),
            );
            let status = div().child(
                Select::new("discovery-status", &view.status)
                    .label("Trạng thái")
                    .size(ControlSize::Large),
            );
            let tags = match (&view.tag, view.tags_error) {
                (Some(tag), _) => div().child(
                    Select::new("discovery-tag", tag)
                        .label("Thể loại")
                        .size(ControlSize::Large),
                ),
                (_, Some(error)) => div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Text::muted(error.text()))
                    .child(self.action(
                        "retry-filter-tags",
                        "Tải lại thể loại",
                        |this, _, cx| this.load_filter_tags(cx),
                        cx,
                    )),
                _ => div().child(Text::muted("Đang tải thể loại…")),
            };
            filters = filters
                .child(row(sort, status))
                .child(row(div().child(view.year.clone()), tags));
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
                        .variant(ButtonVariant::Primary)
                        .size(ControlSize::Large)
                        .on_click(cx.listener(|this, _, _, cx| this.apply_discovery(cx))),
                )
                .child(
                    self.action(
                        "discovery-toggle",
                        toggle_label,
                        |this, _, cx| {
                            let Some(Screen::Discovery(view)) =
                                this.stack.last_mut().map(|entry| &mut entry.screen)
                            else {
                                return;
                            };
                            view.show_filters = !view.show_filters;
                            if view.show_filters && view.tag.is_none() && view.tags_error.is_none()
                            {
                                this.load_filter_tags(cx);
                            }
                            cx.notify();
                        },
                        cx,
                    )
                    .size(ControlSize::Large),
                )
                .when(view.show_filters, |d| {
                    d.child(
                        self.action(
                            "discovery-reset",
                            "Xóa bộ lọc",
                            |this, window, cx| this.clear_discovery(window, cx),
                            cx,
                        )
                        .size(ControlSize::Large),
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
        if let Some(tag) = &view.tag {
            summary.extend(query.tags.iter().filter_map(|slug| {
                tag.read(cx)
                    .items()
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
            .child(filters.bg(colors.surface).rounded_lg().p_3())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Heading::h2("Danh sách truyện"))
                    .child(Text::caption(summary.join(" · "))),
            )
            .child(self.catalog_view(&view.list, true, width, cx))
    }

    pub(super) fn open_tags(&mut self, cx: &mut Context<Self>) {
        let keyword = cx.new(|cx| {
            TextField::new("tag-keyword", cx)
                .label("Tên thể loại")
                .placeholder("Nhập tên thể loại")
        });
        let submit = cx.subscribe(&keyword, |this, _, event: &TextFieldEvent, cx| {
            if matches!(event, TextFieldEvent::Submit) {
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
            .text()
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
            .child(view.keyword.clone())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("tags-submit")
                            .label("Tìm thể loại")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Large)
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
                        .size(ControlSize::Large),
                    ),
            );
        if !view.submitted.is_empty() {
            body = body.child(Text::caption(format!("Kết quả cho “{}”", view.submitted)));
        }
        match &view.rows {
            None => body.child(Text::muted("Đang tải thể loại…")),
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
                            .size(ControlSize::Large)
                            .variant(ButtonVariant::Outline)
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
                                    .child(div().min_w_0().child(Text::body(tag.name.clone())))
                                    .child(
                                        div()
                                            .flex_none()
                                            .child(Text::caption(tag.count().to_string())),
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
