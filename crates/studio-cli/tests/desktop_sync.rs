//! Реальный portable CLI и HTTP, окно GPUI и контролируемые события воркера без движка.
use gpui_kit::prelude::*;
use gpui_kit::{Bounds, WindowBounds, WindowOptions, px, size};
use std::fs;
use studio_api::{
    http::{Client, HttpServer},
    read,
};
use studio_ui::Shell;

#[gpui_kit::test]
#[allow(clippy::too_many_lines)] // Один связный сценарий: submit→pause/resume→прогресс→ошибка→retry→done→восстановление с диска; разрезание разорвёт сценарий (прецедент: photo_ui.rs:470).
fn cli_progress_and_cancel_follow_the_shared_queue(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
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
    let facade = read::open_app(&path);
    let api = HttpServer::bind(
        0,
        studio_api::endpoints::router(&facade),
        &facade.settings(),
    )
    .unwrap();
    let mut settings = facade.settings();
    settings.daemon_port = api.local_addr().port();
    settings.save().unwrap();
    let _server = api.spawn().unwrap();
    let cli = Client::new(&settings);
    cx.update(gpui_kit::init);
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
            |window, cx| cx.new(|cx| Shell::new(facade.clone(), window, cx)),
        )
        .unwrap()
        .0
    });
    cx.update_window(window, |_, w, cx| w.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    let submit = |topic: &str, explicit: bool| {
        let mut cmd = std::process::Command::new(&exe);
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
    };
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
