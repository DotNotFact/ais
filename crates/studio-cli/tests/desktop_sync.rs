//! Реальный portable CLI и HTTP, окно GPUI и контролируемые события воркера без движка.
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{Bounds, WindowBounds, WindowOptions, px, size};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use studio_api::{
    http::{Client, HttpServer, QueueChange},
    read,
};
use studio_ui::Shell;

fn portable_profile(root: &Path) -> (PathBuf, PathBuf) {
    fs::create_dir(root.join("data")).unwrap();
    fs::write(
        root.join("data/recipes.json"),
        r#"[{"key":"photo","engine":"comfy","kind":"Images"}]"#,
    )
    .unwrap();
    let exe = root.join("ais.exe");
    fs::copy(env!("CARGO_BIN_EXE_ais"), &exe).unwrap();
    fs::write(root.join("portable.txt"), "").unwrap();
    let path = root.join("settings.json");
    let profile = serde_json::json!({"AiRoot":root, "ToolPolicy":"never","DaemonPort":0});
    fs::write(&path, profile.to_string()).unwrap();
    (path, exe)
}

fn serve(facade: &Arc<studio_api::ReadFacade>) -> Client {
    let api =
        HttpServer::bind(0, studio_api::endpoints::router(facade), &facade.settings()).unwrap();
    let mut settings = facade.settings();
    settings.daemon_port = api.local_addr().port();
    settings.save().unwrap();
    let _server = api.spawn().unwrap();
    Client::new(&settings)
}

fn open_shell(
    cx: &mut gpui_kit::TestAppContext,
    facade: Arc<studio_api::ReadFacade>,
) -> gpui_kit::AnyWindowHandle {
    let window = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    gpui_kit::Point::default(),
                    size(px(1280.), px(900.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(facade, window, cx)),
        )
        .unwrap()
        .0
    });
    cx.update_window(window, |_, w, cx| w.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    window
}

fn enqueue(exe: &Path, root: &Path, topic: &str, explicit: bool) -> String {
    let mut cmd = std::process::Command::new(exe);
    cmd.current_dir(root)
        .args(["make", "photo", "--topic", topic, "--text", "Двор"]);
    if explicit {
        cmd.arg("--enqueue");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines()
        .find_map(|line| line.strip_prefix("QUEUED "))
        .and_then(|line| line.split_whitespace().next())
        .expect("queued id")
        .to_owned()
}

// Позднее открытие Shell у владельца очереди. Подключение второго процесса к демону
// требует отдельной проверки через run_ui, а здесь открывается окно поверх ReadFacade.
#[gpui_kit::test]
fn late_shell_shows_cli_progress_then_a_single_persisted_result(cx: &mut gpui_kit::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (path, exe) = portable_profile(root);
    let facade = read::open_app(&path);
    let client = serve(&facade);
    let mut cursor = client.queue_snapshot().unwrap();
    let mut late = client.queue_snapshot().unwrap();
    let id = enqueue(&exe, root, "Урок", false);
    assert_eq!(
        client.poll_queue(&mut cursor).unwrap(),
        QueueChange::Committed
    );
    assert_eq!(cursor.rows[0].id, id);
    assert_eq!(
        client.poll_queue(&mut cursor).unwrap(),
        QueueChange::Unchanged
    );
    let queue = facade.queue_arc();
    queue.mark_running(&id).unwrap();
    assert_eq!(client.poll_queue(&mut late).unwrap(), QueueChange::Resynced);
    assert_eq!(late.rows[0].status, "running");
    {
        let live = facade.live_progress_arc();
        let mut p = live.lock().unwrap();
        p.item_id = Some(id.clone());
        p.stage_index = 3;
        p.percent = 67.;
        "Сэмплинг".clone_into(&mut p.stage_text);
    }
    cx.update(gpui_kit::init);
    assert_eq!(client.poll_queue(&mut late).unwrap(), QueueChange::Live);
    let remote = late;
    assert_eq!(remote.rows.len(), 1);
    assert_eq!(remote.rows[0].id, id);
    assert_eq!(remote.rows[0].percent, Some(67.));
    assert_eq!(remote.rows[0].stage.as_deref(), Some("Сэмплинг"));
    assert_eq!(remote.rows[0].status, "running");
    assert_eq!(remote.rows[0].total, Some(70.3));
    let middle = open_shell(cx, facade.clone());
    cx.update_window(middle, |_, w, _| {
        let el = w.find("workspace-progress");
        let text = el.label().unwrap();
        assert!(
            text.contains("Урок") && text.contains("Сэмплинг 67% · всего 70%"),
            "{text}"
        );
    })
    .unwrap();

    let output = root.join("output/Images/Урок");
    fs::create_dir_all(&output).unwrap();
    let file = output.join("lesson.txt");
    fs::write(&file, "Friday").unwrap();
    let files = vec![file.to_string_lossy().into_owned()];
    queue.mark_done_files(&id, files.clone()).unwrap();

    for (i, owner) in [facade, read::open_app(&path)].into_iter().enumerate() {
        let window = open_shell(cx, owner.clone());
        cx.update_window(window, |_, w, cx| {
            assert!(w.find_all("workspace-progress").is_empty());
            w.click("tab-results", cx);
            w.render_frame(cx);
            let card = w.find("result-0");
            let label = card.label().unwrap();
            assert!(
                label.contains("lesson.txt") && label.contains("файл на месте"),
                "{label}"
            );
            assert!(w.find_all("result-1").is_empty());
        })
        .unwrap();
        assert_eq!(owner.queue_snapshot().counts.done, 1);
        let reader = if i == 0 {
            client.clone()
        } else {
            serve(&owner)
        };
        let view = reader.queue_snapshot().unwrap();
        assert_eq!(view.rows.len(), 1);
        assert_eq!(view.rows[0].status, "done");
        assert_eq!(view.revision, remote.revision + 1);
        assert_eq!(view.rows[0].id, id);
        assert_eq!(view.rows[0].files, files);
        assert!(owner.queue_arc().next_runnable().is_none());
    }
}

#[gpui_kit::test]
#[allow(clippy::too_many_lines)] // Один связный сценарий: submit→pause/resume→прогресс→ошибка→retry→done→восстановление с диска; разрезание разорвёт сценарий (прецедент: photo_ui.rs:470).
fn cli_progress_and_cancel_follow_the_shared_queue(cx: &mut gpui_kit::TestAppContext) {
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (path, exe) = portable_profile(root);
    let facade = read::open_app(&path);
    let cli = serve(&facade);
    cx.update(gpui_kit::init);
    let window = open_shell(cx, facade.clone());
    let submit = |topic: &str, explicit: bool| enqueue(&exe, root, topic, explicit);
    let cancelled = submit("Отмена", true);
    let id = submit("Сад", false);
    let snapshot = facade.queue_snapshot();
    assert_eq!(snapshot.counts.waiting, 2);
    assert!(!snapshot.running);
    // Waiting сам по себе не исключает auto. Проверяем выбор воркера до нажатия владельца.
    assert!(snapshot.rows.iter().all(|row| !row.auto));
    assert!(facade.queue_arc().next_runnable().is_none());
    assert_ne!(id, cancelled);
    for (key, topic) in [(&id, "Сад"), (&cancelled, "Отмена")] {
        assert!(
            snapshot
                .rows
                .iter()
                .any(|r| r.id == *key && r.topic == topic)
        );
    }
    let (code, body) = cli
        .post_json(
            &format!("/api/queue/cancel?id={cancelled}"),
            &serde_json::json!({}),
        )
        .unwrap();
    assert_eq!(code, 200, "{body}");
    assert_eq!(facade.queue_snapshot().counts.cancelled, 1);

    // Только события тестового воркера. Движок и очередь владельца не запускаются.
    let queue = facade.queue_arc();
    let index = facade
        .queue_snapshot()
        .rows
        .iter()
        .position(|row| row.id == id)
        .unwrap();
    cx.update_window(window, |_, w, cx| {
        w.render_frame(cx);
        w.click("tab-queue", cx);
        w.render_frame(cx);
        w.click(format!("queue-pause-{index}"), cx);
        w.render_frame(cx);
        let paused = facade.queue_snapshot();
        assert_eq!(paused.counts.paused, 1);
        assert!(paused.rows[index].starts_in_sec.is_none());
        assert!(queue.next_runnable().is_none());
        w.click(format!("queue-unpause-{index}"), cx);
        w.render_frame(cx);
        let resumed = facade.queue_snapshot();
        assert_eq!(resumed.rows.len(), 2);
        assert_eq!(resumed.counts.waiting, 1);
        assert_eq!(resumed.rows[index].id, id);
        assert_eq!(resumed.rows[index].starts_in_sec, Some(0));
        assert_eq!(queue.next_runnable().unwrap().id, id);
        w.click("tab-create", cx);
        w.render_frame(cx);
    })
    .unwrap();
    queue.mark_running(&id).unwrap();
    // После переписывания текста генерация занимает 90% общего прогресса.
    for (percent, total) in [(23, 31), (67, 70)] {
        {
            let live = facade.live_progress_arc();
            let mut p = live.lock().unwrap();
            p.item_id = Some(id.clone());
            p.stage_index = 3;
            p.percent = f64::from(percent);
            "Сэмплинг".clone_into(&mut p.stage_text);
        }
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        cx.update_window(window, |_, w, _| {
            let el = w.find("workspace-progress");
            let label = el.label().unwrap();
            assert!(
                label.contains("Сад")
                    && label.contains(&format!("Сэмплинг {percent}% · всего {total}%")),
                "{label}"
            );
            assert!(!label.contains("Отмена"));
            let inspector = w.find("inspector-progress");
            assert_eq!(inspector.label().unwrap(), format!("Сад · {total}%"));
        })
        .unwrap();
    }
    queue
        .mark_error(&id, "Ошибка тестового обработчика".into())
        .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update_window(window, |_, w, _| {
        assert!(w.find_all("workspace-progress").is_empty());
    })
    .unwrap();
    let retry = facade.retry(&id).unwrap();
    assert_ne!(retry.id, id);
    queue.mark_running(&retry.id).unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update_window(window, |_, w, _| {
        let el = w.find("workspace-progress");
        assert!(!el.label().unwrap().contains("Сэмплинг"));
    })
    .unwrap();
    let output = root.join("output/Images/Сад");
    fs::create_dir_all(&output).unwrap();
    let file = output.join("fixture.txt");
    fs::write(&file, "Тест очереди").unwrap();
    let files = vec![file.to_string_lossy().into_owned()];
    queue.mark_done_files(&retry.id, files.clone()).unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update_window(window, |_, w, _| {
        assert!(w.find_all("workspace-progress").is_empty());
    })
    .unwrap();
    let restored = read::open_app(&path).queue_snapshot();
    assert_eq!(restored.counts.cancelled, 1);
    assert_eq!(restored.counts.error, 1);
    assert_eq!(restored.counts.done, 1);
    let done = restored.rows.iter().find(|row| row.id == retry.id).unwrap();
    assert_eq!(done.files, files);
    assert_eq!(fs::read_to_string(file).unwrap(), "Тест очереди");
}
