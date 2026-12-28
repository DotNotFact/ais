//! Пользовательская пара фото. Хеширование и операции с файлами выполняет фоновый поток.
use super::{
    ButtonAria, Shell, button, button_with_aria, field, font, gpui_color, group_chip, step,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::test::TestSupportExt;
use gpui_kit::{Context, Entity, SharedString, Window, div, px};
use std::path::PathBuf;
use studio_api::custom_photo::{self, Selection};
use studio_theme::Palette;

#[derive(Clone, PartialEq, Eq)]
struct Draft {
    model: Option<PathBuf>,
    workflow: Option<PathBuf>,
    license: Option<&'static str>,
}

enum Action {
    Check,
    Apply(String),
    Undo,
}

pub struct Form {
    expanded: bool,
    model: Entity<InputState>,
    workflow: Entity<InputState>,
    license: Option<&'static str>,
    checked: Option<(Draft, Selection)>,
    undo: bool,
    busy: bool,
    status: SharedString,
}

impl Form {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let model = cx.new(|cx| InputState::new(window, cx));
        let workflow = cx.new(|cx| InputState::new(window, cx));
        for input in [&model, &workflow] {
            cx.subscribe(input, |shell, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    shell.custom_photo.invalidate();
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            expanded: false,
            model,
            workflow,
            license: None,
            checked: None,
            undo: false,
            busy: false,
            status: "".into(),
        }
    }
    fn invalidate(&mut self) {
        self.checked = None;
        self.undo = false;
        self.status = "".into();
    }
    fn draft(&self, cx: &Context<Shell>) -> Draft {
        let path = |input: &Entity<InputState>| {
            let value = input.read(cx).value();
            let text = value.trim().trim_matches('"');
            (!text.is_empty()).then(|| PathBuf::from(text))
        };
        let model = path(&self.model);
        let license = model.as_ref().and(self.license);
        Draft {
            model,
            workflow: path(&self.workflow),
            license,
        }
    }
}
impl Shell {
    /// Раскрывает настройки своей модели в разделе создания.
    pub const fn show_custom_photo(&mut self) {
        self.create_section = super::CreateSection::Models;
        self.custom_photo.expanded = true;
    }

    /// Esc отменяет инлайновые подтверждения панели (находка ревью CUSTOM):
    /// «Вернуть пару» и «Подключить» сбрасываются без закрытия оверлеев.
    /// Возвращает true, если подтверждение было и отменено.
    pub(super) fn escape_custom_photo(&mut self) -> bool {
        if self.custom_photo.undo || self.custom_photo.checked.is_some() {
            self.custom_photo.invalidate();
            true
        } else {
            false
        }
    }

    fn pick_photo(&self, model: bool, window: &Window, cx: &Context<Self>) {
        if self.custom_photo.busy {
            return;
        }
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                if model {
                    "Выбрать модель"
                } else {
                    "Выбрать граф"
                }
                .into(),
            ),
        });
        cx.spawn_in(window, async move |view, cx| {
            let picked = rx.await;
            let _ = view.update_in(cx, |shell, window, cx| {
                let form = &mut shell.custom_photo;
                if form.busy {
                    return;
                }
                match picked {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            form.invalidate();
                            let input = if model { &form.model } else { &form.workflow };
                            input.update(cx, |field, cx| {
                                field.set_value(path.to_string_lossy().into_owned(), window, cx);
                            });
                        }
                    }
                    Ok(Ok(None)) => return,
                    _ => {
                        form.status =
                            "Не удалось открыть выбор файла. Введите путь вручную.".into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_photo(&mut self, action: Action, window: &Window, cx: &mut Context<Self>) {
        let form = &mut self.custom_photo;
        if form.busy {
            return;
        }
        let draft = form.draft(cx);
        if matches!(action, Action::Check) {
            if draft.model.is_none() && draft.workflow.is_none() {
                form.status = "Выберите модель или граф.".into();
                cx.notify();
                return;
            }
            if draft.model.is_some() && draft.license.is_none() {
                form.status = "Выберите лицензию модели.".into();
                cx.notify();
                return;
            }
        }
        if let Action::Apply(id) = &action
            && !form
                .checked
                .as_ref()
                .is_some_and(|(old, result)| *old == draft && result.preview_id == *id)
        {
            form.invalidate();
            form.status = "Данные изменились. Повторите проверку.".into();
            cx.notify();
            return;
        }
        if matches!(action, Action::Undo) && !form.undo {
            return;
        }
        form.invalidate();
        form.busy = true;
        form.status = match action {
            Action::Check => "Проверяем файлы…",
            Action::Apply(_) => "Подключаем файлы…",
            Action::Undo => "Проверяем предыдущую пару…",
        }
        .into();
        cx.notify();
        let settings = self.facade.settings();
        let input = draft.clone();
        let check = matches!(action, Action::Check);
        let task = cx.background_executor().spawn(async move {
            let model = input.model.as_deref();
            let graph = input.workflow.as_deref();
            match action {
                Action::Check => {
                    custom_photo::select(&settings, model, graph, input.license, false)
                }
                Action::Apply(id) => {
                    custom_photo::apply_checked(&settings, model, graph, input.license, &id)
                }
                Action::Undo => custom_photo::rollback(&settings),
            }
        });
        // gpui диспатчит клавиши только по пути фокуса: кнопка, которая
        // исчезает из дерева (ряд действий меняется), уносит фокус с собой —
        // после завершения возвращаем его на видимое действие, иначе
        // клавиатура и Esc умирают (находка ревью CUSTOM #4).
        cx.spawn_in(window, async move |view, cx| {
            let outcome = task.await;
            let _ = view.update_in(cx, |shell, window, cx| {
                let form = &mut shell.custom_photo;
                form.busy = false;
                form.status = if check && draft != form.draft(cx) {
                    "Данные изменились. Повторите проверку.".into()
                } else {
                    match outcome {
                        Ok(report) if check => {
                            let label = format!(
                                "Проверено · {} · модель {} · граф {}",
                                report.license,
                                &report.checkpoint[4..12],
                                &report.workflow[13..21]
                            );
                            form.checked = Some((draft, report));
                            label.into()
                        }
                        Ok(_) => {
                            "Выбор сохранён. Перезапустите AIS, чтобы обновить рецепты.".into()
                        }
                        Err(error) => error.to_string().into(),
                    }
                };
                let next = if form.checked.is_some() {
                    "custom-photo-apply"
                } else {
                    "custom-photo-check"
                };
                shell.alloc_focus(cx, next).handle.focus(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn file_row(&self, model: bool, p: Palette, cx: &Context<Self>) -> impl IntoElement {
        let form = &self.custom_photo;
        let (id, chooser, label, input) = if model {
            (
                "custom-photo-model",
                "choose-model",
                "Модель · .safetensors",
                &form.model,
            )
        } else {
            (
                "custom-photo-workflow",
                "choose-workflow",
                "Граф ComfyUI · API JSON",
                &form.workflow,
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(step(1))
            .child(div().text_size(font(1)).child(label))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(field(input, id, label, p)),
                    )
                    .child(button(
                        chooser,
                        if model {
                            "Модель…"
                        } else {
                            "Граф…"
                        },
                        p,
                        false,
                        false,
                        &self.alloc_focus(cx, chooser),
                        cx,
                        move |s, w, c| s.pick_photo(model, w, c),
                    )),
            )
    }

    /// Поля и чипы лицензии видны всегда при раскрытой панели: скрытие во
    /// время busy давало layout-скачок на 375 px и теряло фокус в поле
    /// (находка ревью CUSTOM #7). Редактирование во время busy возможно —
    /// guard черновика в `run_photo` после этого живой, а подписка полей
    /// сбрасывает подтверждение (`invalidate`).
    fn custom_inputs(&self, p: Palette, cx: &Context<Self>) -> impl IntoElement {
        let f = &self.custom_photo;
        let note = |label: &'static str| {
            div()
                .text_size(font(1))
                .text_color(gpui_color(p.muted))
                .child(label)
        };
        let mut col = div().flex().flex_col().gap(step(2)).min_w(px(0.));
        col = col
            .child(note("Для первого запуска выберите модель SD. Без графа используется базовый. Затем можно менять файлы по одному."))
            .child(self.file_row(true, p, cx))
            .child(self.file_row(false, p, cx))
            .child(note("Лицензия модели · только при замене весов"));
        let mut licenses = div().flex().flex_wrap().gap(step(1));
        for (n, license) in custom_photo::MODEL_LICENSES.into_iter().enumerate() {
            let id = format!("photo-license-{n}");
            let aria = format!("Лицензия: {license}");
            licenses = licenses.child(group_chip(
                id.clone(),
                (license.into(), aria.into()),
                f.license == Some(license),
                p,
                &self.alloc_focus(cx, &id),
                cx,
                move |s, _, cx| {
                    s.custom_photo.invalidate();
                    s.custom_photo.license = Some(license);
                    cx.notify();
                },
            ));
        }
        col.child(licenses)
    }

    /// Ряд действий: подтверждение отката, «Подключить» после проверки либо
    /// «Проверить»/«Прежняя пара». Скрыт во время busy — повторное нажатие
    /// невозможно, статус показывает ход проверки.
    fn custom_actions(&self, p: Palette, cx: &Context<Self>) -> impl IntoElement {
        let f = &self.custom_photo;
        let mut col = div().flex().flex_col().gap(step(2)).min_w(px(0.));
        if f.undo {
            col = col.child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(p.muted))
                    .child("Вернуть предыдущую пару модели и графа? Исходные файлы сохранятся."),
            );
        }
        let mut actions = div().flex().flex_wrap().gap(step(2));
        if f.undo {
            actions = actions.child(button(
                "custom-photo-undo-confirm",
                "Вернуть пару",
                p,
                true,
                false,
                &self.alloc_focus(cx, "custom-photo-undo-confirm"),
                cx,
                |s, window, cx| s.run_photo(Action::Undo, window, cx),
            ));
        } else if let Some((_, report)) = &f.checked {
            let id = report.preview_id.clone();
            actions = actions.child(button(
                "custom-photo-apply",
                "Подключить",
                p,
                true,
                false,
                &self.alloc_focus(cx, "custom-photo-apply"),
                cx,
                move |s, window, cx| s.run_photo(Action::Apply(id.clone()), window, cx),
            ));
        } else {
            actions = actions
                .child(button(
                    "custom-photo-check",
                    "Проверить",
                    p,
                    true,
                    false,
                    &self.alloc_focus(cx, "custom-photo-check"),
                    cx,
                    |s, window, cx| s.run_photo(Action::Check, window, cx),
                ))
                .child(button(
                    "custom-photo-rollback",
                    "Прежняя пара",
                    p,
                    false,
                    false,
                    &self.alloc_focus(cx, "custom-photo-rollback"),
                    cx,
                    |s, window, cx| {
                        s.custom_photo.invalidate();
                        s.custom_photo.undo = true;
                        // Кнопка «Прежняя пара» исчезает из дерева при
                        // подтверждении — фокус возвращаем на подтверждение,
                        // иначе клавиши не диспатчатся (путь фокуса gpui).
                        s.alloc_focus(cx, "custom-photo-undo-confirm")
                            .handle
                            .focus(window, cx);
                        cx.notify();
                    },
                ));
        }
        if f.undo || f.checked.is_some() {
            actions = actions.child(button(
                "custom-photo-cancel",
                "Отмена",
                p,
                false,
                false,
                &self.alloc_focus(cx, "custom-photo-cancel"),
                cx,
                |s, window, cx| {
                    s.custom_photo.invalidate();
                    // «Отмена» исчезает из дерева — фокус на «Проверить».
                    s.alloc_focus(cx, "custom-photo-check")
                        .handle
                        .focus(window, cx);
                    cx.notify();
                },
            ));
        }
        col.child(actions)
    }

    pub(super) fn custom_panel(&self, p: Palette, cx: &Context<Self>) -> impl IntoElement {
        let f = &self.custom_photo;
        let mut col = div().flex().flex_col().gap(step(2)).min_w(px(0.));
        col = col.child(div().flex().child(button_with_aria(
            "custom-photo-toggle",
            if f.expanded {
                "Свернуть настройки фото"
            } else {
                "Своя модель и граф фото"
            },
            p,
            false,
            false,
            &self.alloc_focus(cx, "custom-photo-toggle"),
            cx,
            |s, _, cx| {
                s.custom_photo.expanded = !s.custom_photo.expanded;
                s.custom_photo.undo = false;
                cx.notify();
            },
            Some(&ButtonAria::Expanded(f.expanded)),
        )));
        if !f.expanded {
            return col;
        }
        col = col.child(self.custom_inputs(p, cx));
        if !f.status.is_empty() {
            col = col.child(
                div()
                    .id("custom-photo-status")
                    .test_support()
                    .role(gpui_kit::Role::Status)
                    .aria_label(f.status.clone())
                    .text_size(font(1))
                    .child(f.status.clone()),
            );
        }
        if f.busy {
            return col;
        }
        col.child(self.custom_actions(p, cx))
    }
}
