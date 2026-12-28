# ReadFacade · переход к возможностям

В двух блоках impl ReadFacade найдено методов — 112. Свободные функции исключены.
В таблице показаны кандидаты по имени вызова из src, по одному примеру на группу и количеству совпадений. Для UI указан studio-ui, для HTTP файл endpoints.rs. Остальное сгруппировано по крейту. Поиск не разрешает тип получателя и макросы. У open и settings особенно много одноимённых вызовов. Прочерк означает отсутствие совпадений. Удалять API на этом основании нельзя.

| Метод | Проверка для 2.8 | Возможные места вызова |
|---|---|---|
| [open](../crates/studio-api/src/read.rs#L920) | Сверить выбор и адаптер | studio-api (5) [acp.rs#1230](../crates/studio-api/src/acp.rs#L1230), studio-cli (2) [daemon.rs#109](../crates/studio-cli/src/daemon.rs#L109), studio-core (3) [filelock.rs#186](../crates/studio-core/src/filelock.rs#L186), studio-installer (2) [download.rs#248](../crates/studio-installer/src/download.rs#L248), studio-proc (1) [watchdog.rs#200](../crates/studio-proc/src/watchdog.rs#L200) |
| [queue_arc](../crates/studio-api/src/read.rs#L1001) | Сохранить сигнатуру | studio-api (2) [worker.rs#553](../crates/studio-api/src/worker.rs#L553) |
| [any_running](../crates/studio-api/src/read.rs#L1015) | Сохранить сигнатуру | UI (1) [lib.rs#483](../crates/studio-ui/src/lib.rs#L483) |
| [live_progress_arc](../crates/studio-api/src/read.rs#L1022) | Сохранить сигнатуру | studio-api (1) [worker.rs#605](../crates/studio-api/src/worker.rs#L605) |
| [settings](../crates/studio-api/src/read.rs#L1029) | Проверить совместимость | HTTP (3) [endpoints.rs#554](../crates/studio-api/src/endpoints.rs#L554), UI (8) [lib.rs#2234](../crates/studio-ui/src/lib.rs#L2234), studio-api (18) [read.rs#1089](../crates/studio-api/src/read.rs#L1089), studio-cli (2) [lab.rs#281](../crates/studio-cli/src/lab.rs#L281) |
| [incidents_health](../crates/studio-api/src/read.rs#L1038) | Сохранить сигнатуру | UI (2) [lib.rs#665](../crates/studio-ui/src/lib.rs#L665), studio-api (1) [read.rs#1061](../crates/studio-api/src/read.rs#L1061) |
| [guard](../crates/studio-api/src/read.rs#L1050) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#81](../crates/studio-api/src/endpoints.rs#L81), UI (2) [lib.rs#2058](../crates/studio-ui/src/lib.rs#L2058) |
| [audit_write_failures](../crates/studio-api/src/read.rs#L1056) | Сохранить сигнатуру | — |
| [set_health_snapshot](../crates/studio-api/src/read.rs#L1060) | Сохранить сигнатуру | studio-cli (1) [health.rs#94](../crates/studio-cli/src/health.rs#L94) |
| [health_snapshot](../crates/studio-api/src/read.rs#L1072) | Сохранить сигнатуру | HTTP (2) [endpoints.rs#553](../crates/studio-api/src/endpoints.rs#L553), UI (3) [health.rs#23](../crates/studio-ui/src/health.rs#L23), studio-api (1) [read.rs#1083](../crates/studio-api/src/read.rs#L1083) |
| [health_indicators](../crates/studio-api/src/read.rs#L1082) | Сохранить сигнатуру | UI (1) [lib.rs#6352](../crates/studio-ui/src/lib.rs#L6352) |
| [register_run_stop](../crates/studio-api/src/read.rs#L1096) | Сохранить сигнатуру | studio-api (1) [worker.rs#319](../crates/studio-api/src/worker.rs#L319) |
| [clear_run_stop](../crates/studio-api/src/read.rs#L1105) | Сохранить сигнатуру | studio-api (1) [worker.rs#414](../crates/studio-api/src/worker.rs#L414) |
| [stop_now](../crates/studio-api/src/read.rs#L1117) | Сохранить сигнатуру | studio-api (1) [read.rs#1150](../crates/studio-api/src/read.rs#L1150) |
| [set_proc_kill](../crates/studio-api/src/read.rs#L1135) | Сохранить сигнатуру | studio-cli (1) [daemon.rs#121](../crates/studio-cli/src/daemon.rs#L121) |
| [free_pc](../crates/studio-api/src/read.rs#L1149) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#1385](../crates/studio-api/src/endpoints.rs#L1385), studio-api (1) [mcp.rs#516](../crates/studio-api/src/mcp.rs#L516) |
| [update_default_count](../crates/studio-api/src/read.rs#L1195) | Сохранить сигнатуру | UI (1) [lib.rs#6670](../crates/studio-ui/src/lib.rs#L6670) |
| [update_rewrite_mode](../crates/studio-api/src/read.rs#L1204) | Сохранить сигнатуру | UI (1) [lib.rs#6691](../crates/studio-ui/src/lib.rs#L6691) |
| [bind_storage_root](../crates/studio-api/src/read.rs#L1227) | Сохранить сигнатуру | — |
| [connect_storage](../crates/studio-api/src/read.rs#L1239) | Сохранить сигнатуру | UI (1) [lib.rs#2452](../crates/studio-ui/src/lib.rs#L2452) |
| [storage_status](../crates/studio-api/src/read.rs#L1265) | Сохранить сигнатуру | UI (4) [app.rs#91](../crates/studio-ui/src/app.rs#L91), studio-api (2) [read.rs#1267](../crates/studio-api/src/read.rs#L1267), studio-cli (1) [main.rs#177](../crates/studio-cli/src/main.rs#L177), studio-core (3) [settings.rs#835](../crates/studio-core/src/settings.rs#L835) |
| [create_layout_dirs](../crates/studio-api/src/read.rs#L1294) | Сохранить сигнатуру | UI (1) [lib.rs#2506](../crates/studio-ui/src/lib.rs#L2506) |
| [broken_recipes](../crates/studio-api/src/read.rs#L1318) | Проверить совместимость | studio-cli (1) [daemon.rs#110](../crates/studio-cli/src/daemon.rs#L110) |
| [wishlist_items](../crates/studio-api/src/read.rs#L1333) | Сохранить сигнатуру | UI (2) [lib.rs#1934](../crates/studio-ui/src/lib.rs#L1934) |
| [wishlist_warning](../crates/studio-api/src/read.rs#L1339) | Сохранить сигнатуру | UI (1) [lib.rs#6245](../crates/studio-ui/src/lib.rs#L6245) |
| [wish_add](../crates/studio-api/src/read.rs#L1348) | Сохранить сигнатуру | UI (2) [lib.rs#6130](../crates/studio-ui/src/lib.rs#L6130) |
| [wish_remove](../crates/studio-api/src/read.rs#L1357) | Сохранить сигнатуру | UI (2) [lib.rs#6237](../crates/studio-ui/src/lib.rs#L6237) |
| [wish_toggle](../crates/studio-api/src/read.rs#L1366) | Сохранить сигнатуру | UI (2) [lib.rs#6209](../crates/studio-ui/src/lib.rs#L6209) |
| [queue_snapshot](../crates/studio-api/src/read.rs#L1448) | Сверить выбор и адаптер | HTTP (2) [endpoints.rs#505](../crates/studio-api/src/endpoints.rs#L505), UI (8) [lib.rs#1139](../crates/studio-ui/src/lib.rs#L1139), studio-api (1) [read.rs#1090](../crates/studio-api/src/read.rs#L1090) |
| [recipes](../crates/studio-api/src/read.rs#L1662) | Сверить выбор и адаптер | HTTP (1) [endpoints.rs#512](../crates/studio-api/src/endpoints.rs#L512), UI (5) [lib.rs#1293](../crates/studio-ui/src/lib.rs#L1293), studio-api (1) [tests.rs#92](../crates/studio-api/src/custom_photo/tests.rs#L92), studio-cli (1) [selftest.rs#2750](../crates/studio-cli/src/selftest.rs#L2750) |
| [settings_view](../crates/studio-api/src/read.rs#L1712) | Проверить совместимость | HTTP (1) [endpoints.rs#519](../crates/studio-api/src/endpoints.rs#L519), UI (2) [lib.rs#6705](../crates/studio-ui/src/lib.rs#L6705) |
| [projects](../crates/studio-api/src/read.rs#L1731) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#524](../crates/studio-api/src/endpoints.rs#L524), UI (3) [lib.rs#1285](../crates/studio-ui/src/lib.rs#L1285) |
| [project_add](../crates/studio-api/src/read.rs#L1779) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#702](../crates/studio-api/src/endpoints.rs#L702) |
| [project_update](../crates/studio-api/src/read.rs#L1800) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#712](../crates/studio-api/src/endpoints.rs#L712) |
| [project_activate](../crates/studio-api/src/read.rs#L1821) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#721](../crates/studio-api/src/endpoints.rs#L721) |
| [project_delete](../crates/studio-api/src/read.rs#L1839) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#730](../crates/studio-api/src/endpoints.rs#L730) |
| [save_settings_subset](../crates/studio-api/src/read.rs#L1868) | Проверить совместимость | HTTP (1) [endpoints.rs#689](../crates/studio-api/src/endpoints.rs#L689) |
| [history](../crates/studio-api/src/read.rs#L1905) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#676](../crates/studio-api/src/endpoints.rs#L676) |
| [spend_totals](../crates/studio-api/src/read.rs#L1994) | Сохранить сигнатуру | UI (1) [lib.rs#7320](../crates/studio-ui/src/lib.rs#L7320) |
| [task_spend](../crates/studio-api/src/read.rs#L2005) | Сохранить сигнатуру | UI (1) [lib.rs#4464](../crates/studio-ui/src/lib.rs#L4464) |
| [spend_report](../crates/studio-api/src/read.rs#L2030) | Сохранить сигнатуру | UI (1) [lib.rs#6445](../crates/studio-ui/src/lib.rs#L6445) |
| [interview_state](../crates/studio-api/src/read.rs#L2178) | Сохранить сигнатуру | UI (1) [lib.rs#596](../crates/studio-ui/src/lib.rs#L596) |
| [interview_save](../crates/studio-api/src/read.rs#L2204) | Сохранить сигнатуру | UI (1) [lib.rs#863](../crates/studio-ui/src/lib.rs#L863) |
| [keep_stamped](../crates/studio-api/src/read.rs#L2228) | Сохранить сигнатуру | UI (1) [lib.rs#981](../crates/studio-ui/src/lib.rs#L981), studio-api (2) [read.rs#2389](../crates/studio-api/src/read.rs#L2389) |
| [keep_set](../crates/studio-api/src/read.rs#L2250) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#774](../crates/studio-api/src/endpoints.rs#L774), UI (1) [lib.rs#991](../crates/studio-ui/src/lib.rs#L991), studio-cli (3) [selftest.rs#1960](../crates/studio-cli/src/selftest.rs#L1960) |
| [keep_plan](../crates/studio-api/src/read.rs#L2329) | Сохранить сигнатуру | studio-api (1) [read.rs#3243](../crates/studio-api/src/read.rs#L3243) |
| [keep_autoclean](../crates/studio-api/src/read.rs#L2570) | Сохранить сигнатуру | studio-cli (5) [daemon.rs#139](../crates/studio-cli/src/daemon.rs#L139) |
| [keep_info](../crates/studio-api/src/read.rs#L2777) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#766](../crates/studio-api/src/endpoints.rs#L766) |
| [gallery_cleanup](../crates/studio-api/src/read.rs#L2802) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#793](../crates/studio-api/src/endpoints.rs#L793) |
| [gallery_trash](../crates/studio-api/src/read.rs#L2989) | Сохранить сигнатуру | HTTP (2) [endpoints.rs#787](../crates/studio-api/src/endpoints.rs#L787) |
| [gallery_thumb](../crates/studio-api/src/read.rs#L3033) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#936](../crates/studio-api/src/endpoints.rs#L936) |
| [gallery_meta](../crates/studio-api/src/read.rs#L3135) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#819](../crates/studio-api/src/endpoints.rs#L819) |
| [library](../crates/studio-api/src/read.rs#L3221) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#682](../crates/studio-api/src/endpoints.rs#L682) |
| [save_upload](../crates/studio-api/src/read.rs#L3310) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#739](../crates/studio-api/src/endpoints.rs#L739) |
| [open_allowed](../crates/studio-api/src/read.rs#L3326) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#753](../crates/studio-api/src/endpoints.rs#L753) |
| [reviews](../crates/studio-api/src/read.rs#L3347) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#608](../crates/studio-api/src/endpoints.rs#L608), UI (1) [lib.rs#5624](../crates/studio-ui/src/lib.rs#L5624) |
| [review_detail](../crates/studio-api/src/read.rs#L3428) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#612](../crates/studio-api/src/endpoints.rs#L612), UI (1) [lib.rs#5809](../crates/studio-ui/src/lib.rs#L5809), studio-cli (7) [selftest.rs#1407](../crates/studio-cli/src/selftest.rs#L1407) |
| [review_create](../crates/studio-api/src/read.rs#L3459) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#631](../crates/studio-api/src/endpoints.rs#L631), studio-api (1) [mcp.rs#517](../crates/studio-api/src/mcp.rs#L517), studio-cli (6) [selftest.rs#1384](../crates/studio-cli/src/selftest.rs#L1384) |
| [review_set_pair](../crates/studio-api/src/read.rs#L3481) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#641](../crates/studio-api/src/endpoints.rs#L641), UI (1) [lib.rs#5577](../crates/studio-ui/src/lib.rs#L5577), studio-cli (2) [selftest.rs#1390](../crates/studio-cli/src/selftest.rs#L1390) |
| [review_set_item](../crates/studio-api/src/read.rs#L3495) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#651](../crates/studio-api/src/endpoints.rs#L651), UI (1) [lib.rs#5592](../crates/studio-ui/src/lib.rs#L5592), studio-cli (7) [selftest.rs#1458](../crates/studio-cli/src/selftest.rs#L1458) |
| [review_match](../crates/studio-api/src/read.rs#L3509) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#658](../crates/studio-api/src/endpoints.rs#L658), studio-cli (4) [selftest.rs#1519](../crates/studio-cli/src/selftest.rs#L1519) |
| [review_decide](../crates/studio-api/src/read.rs#L3524) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#665](../crates/studio-api/src/endpoints.rs#L665), UI (1) [lib.rs#5608](../crates/studio-ui/src/lib.rs#L5608), studio-cli (4) [selftest.rs#1400](../crates/studio-cli/src/selftest.rs#L1400) |
| [review_reopen](../crates/studio-api/src/read.rs#L3537) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#671](../crates/studio-api/src/endpoints.rs#L671) |
| [lesson_project_files](../crates/studio-api/src/read.rs#L3548) | Сохранить сигнатуру | studio-cli (1) [selftest.rs#1220](../crates/studio-cli/src/selftest.rs#L1220) |
| [lab_candidates](../crates/studio-api/src/read.rs#L3625) | Сохранить сигнатуру | studio-api (2) [read.rs#3739](../crates/studio-api/src/read.rs#L3739), studio-cli (4) [lab.rs#106](../crates/studio-cli/src/lab.rs#L106) |
| [lab_cases](../crates/studio-api/src/read.rs#L3649) | Сохранить сигнатуру | studio-cli (5) [lab.rs#118](../crates/studio-cli/src/lab.rs#L118) |
| [lab_target_path](../crates/studio-api/src/read.rs#L3657) | Сверить выбор и адаптер | studio-api (2) [read.rs#3786](../crates/studio-api/src/read.rs#L3786), studio-cli (8) [lab.rs#108](../crates/studio-cli/src/lab.rs#L108) |
| [lab_tally](../crates/studio-api/src/read.rs#L3716) | Сохранить сигнатуру | studio-api (1) [read.rs#3743](../crates/studio-api/src/read.rs#L3743) |
| [lab_promote](../crates/studio-api/src/read.rs#L3738) | Сохранить сигнатуру | studio-cli (4) [lab.rs#146](../crates/studio-cli/src/lab.rs#L146) |
| [lab_history_tail](../crates/studio-api/src/read.rs#L3863) | Сохранить сигнатуру | studio-cli (1) [lab.rs#127](../crates/studio-cli/src/lab.rs#L127) |
| [lab_rollback](../crates/studio-api/src/read.rs#L3883) | Сверить выбор и адаптер | studio-cli (3) [lab.rs#191](../crates/studio-cli/src/lab.rs#L191) |
| [refine_info](../crates/studio-api/src/read.rs#L3965) | Сверить выбор и адаптер | HTTP (1) [endpoints.rs#478](../crates/studio-api/src/endpoints.rs#L478), studio-api (1) [read.rs#4228](../crates/studio-api/src/read.rs#L4228), studio-cli (3) [selftest.rs#2204](../crates/studio-cli/src/selftest.rs#L2204) |
| [refine_task](../crates/studio-api/src/read.rs#L4217) | Сверить выбор и адаптер | HTTP (1) [endpoints.rs#485](../crates/studio-api/src/endpoints.rs#L485) |
| [review_allows](../crates/studio-api/src/read.rs#L4357) | Сохранить сигнатуру | HTTP (2) [endpoints.rs#817](../crates/studio-api/src/endpoints.rs#L817), studio-api (1) [read.rs#3333](../crates/studio-api/src/read.rs#L3333), studio-cli (4) [selftest.rs#1413](../crates/studio-cli/src/selftest.rs#L1413) |
| [review_prune](../crates/studio-api/src/read.rs#L4425) | Сохранить сигнатуру | studio-api (1) [read.rs#3025](../crates/studio-api/src/read.rs#L3025), studio-cli (1) [selftest.rs#1711](../crates/studio-cli/src/selftest.rs#L1711) |
| [voices_list](../crates/studio-api/src/read.rs#L4505) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#843](../crates/studio-api/src/endpoints.rs#L843), studio-api (8) [mcp.rs#509](../crates/studio-api/src/mcp.rs#L509), studio-cli (1) [selftest.rs#1033](../crates/studio-cli/src/selftest.rs#L1033) |
| [voices_list_in](../crates/studio-api/src/read.rs#L4512) | Сохранить сигнатуру | — |
| [voice_find](../crates/studio-api/src/read.rs#L4544) | Сохранить сигнатуру | — |
| [voice_add](../crates/studio-api/src/read.rs#L4557) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#860](../crates/studio-api/src/endpoints.rs#L860) |
| [voice_update](../crates/studio-api/src/read.rs#L4600) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#869](../crates/studio-api/src/endpoints.rs#L869) |
| [voice_delete](../crates/studio-api/src/read.rs#L4624) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#875](../crates/studio-api/src/endpoints.rs#L875) |
| [voice_args](../crates/studio-api/src/read.rs#L4638) | Сохранить сигнатуру | — |
| [voice_allows](../crates/studio-api/src/read.rs#L4648) | Сохранить сигнатуру | HTTP (2) [endpoints.rs#816](../crates/studio-api/src/endpoints.rs#L816), studio-api (1) [read.rs#3334](../crates/studio-api/src/read.rs#L3334) |
| [dict_list](../crates/studio-api/src/read.rs#L4680) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#880](../crates/studio-api/src/endpoints.rs#L880) |
| [dict_set](../crates/studio-api/src/read.rs#L4710) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#889](../crates/studio-api/src/endpoints.rs#L889) |
| [dict_delete](../crates/studio-api/src/read.rs#L4725) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#901](../crates/studio-api/src/endpoints.rs#L901) |
| [dict_prepare](../crates/studio-api/src/read.rs#L4759) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#909](../crates/studio-api/src/endpoints.rs#L909) |
| [restore](../crates/studio-api/src/read.rs#L4858) | Проверить совместимость | studio-api (4) [tests.rs#94](../crates/studio-api/src/custom_photo/tests.rs#L94), studio-cli (1) [daemon.rs#114](../crates/studio-cli/src/daemon.rs#L114) |
| [enqueue](../crates/studio-api/src/read.rs#L4890) | Проверить совместимость | HTTP (1) [endpoints.rs#1318](../crates/studio-api/src/endpoints.rs#L1318), UI (1) [lib.rs#3834](../crates/studio-ui/src/lib.rs#L3834), studio-api (1) [read.rs#4346](../crates/studio-api/src/read.rs#L4346) |
| [retry_item](../crates/studio-api/src/read.rs#L4962) | Проверить совместимость | studio-api (1) [read.rs#4995](../crates/studio-api/src/read.rs#L4995) |
| [retry](../crates/studio-api/src/read.rs#L4985) | Проверить совместимость | UI (1) [lib.rs#4827](../crates/studio-ui/src/lib.rs#L4827) |
| [cancel](../crates/studio-api/src/read.rs#L5011) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#1352](../crates/studio-api/src/endpoints.rs#L1352), UI (1) [lib.rs#4817](../crates/studio-ui/src/lib.rs#L4817), studio-api (4) [mcp.rs#521](../crates/studio-api/src/mcp.rs#L521), studio-cli (2) [selftest.rs#641](../crates/studio-cli/src/selftest.rs#L641), studio-media (1) [comfy.rs#982](../crates/studio-media/src/comfy.rs#L982) |
| [start_queue](../crates/studio-api/src/read.rs#L5025) | Проверить совместимость | UI (1) [lib.rs#4876](../crates/studio-ui/src/lib.rs#L4876) |
| [pause_queue](../crates/studio-api/src/read.rs#L5035) | Сохранить сигнатуру | UI (1) [lib.rs#4885](../crates/studio-ui/src/lib.rs#L4885) |
| [resume_item](../crates/studio-api/src/read.rs#L5045) | Проверить совместимость | UI (1) [lib.rs#4864](../crates/studio-ui/src/lib.rs#L4864), studio-api (1) [read.rs#5046](../crates/studio-api/src/read.rs#L5046), studio-cli (1) [selftest.rs#953](../crates/studio-cli/src/selftest.rs#L953) |
| [move_item](../crates/studio-api/src/read.rs#L5055) | Сохранить сигнатуру | UI (1) [lib.rs#4903](../crates/studio-ui/src/lib.rs#L4903), studio-api (1) [read.rs#5056](../crates/studio-api/src/read.rs#L5056), studio-cli (2) [selftest.rs#928](../crates/studio-cli/src/selftest.rs#L928) |
| [remove_item](../crates/studio-api/src/read.rs#L5065) | Сохранить сигнатуру | UI (1) [lib.rs#4925](../crates/studio-ui/src/lib.rs#L4925) |
| [clear_finished](../crates/studio-api/src/read.rs#L5075) | Сохранить сигнатуру | UI (2) [lib.rs#3950](../crates/studio-ui/src/lib.rs#L3950), studio-api (1) [read.rs#5076](../crates/studio-api/src/read.rs#L5076) |
| [bulk](../crates/studio-api/src/read.rs#L5097) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#1435](../crates/studio-api/src/endpoints.rs#L1435), UI (1) [lib.rs#4939](../crates/studio-ui/src/lib.rs#L4939) |
| [allowed_output_file](../crates/studio-api/src/read.rs#L5261) | Сохранить сигнатуру | HTTP (3) [endpoints.rs#815](../crates/studio-api/src/endpoints.rs#L815), UI (4) [lib.rs#5097](../crates/studio-ui/src/lib.rs#L5097), studio-api (1) [read.rs#5310](../crates/studio-api/src/read.rs#L5310) |
| [reveal_path](../crates/studio-api/src/read.rs#L5286) | Сохранить сигнатуру | UI (2) [lib.rs#5175](../crates/studio-ui/src/lib.rs#L5175) |
| [open_path](../crates/studio-api/src/read.rs#L5301) | Сохранить сигнатуру | UI (1) [lib.rs#5194](../crates/studio-ui/src/lib.rs#L5194) |
| [generate_prompt](../crates/studio-api/src/read.rs#L6693) | Проверить совместимость | HTTP (1) [endpoints.rs#358](../crates/studio-api/src/endpoints.rs#L358), UI (3) [lib.rs#2947](../crates/studio-ui/src/lib.rs#L2947) |
| [harness_manifest](../crates/studio-api/src/read.rs#L6761) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#382](../crates/studio-api/src/endpoints.rs#L382), UI (1) [lib.rs#3276](../crates/studio-ui/src/lib.rs#L3276) |
| [docs_list](../crates/studio-api/src/read.rs#L6775) | Сохранить сигнатуру | UI (1) [lib.rs#7819](../crates/studio-ui/src/lib.rs#L7819) |
| [docs_read](../crates/studio-api/src/read.rs#L6795) | Сохранить сигнатуру | UI (2) [lib.rs#3424](../crates/studio-ui/src/lib.rs#L3424) |
| [catalog_json](../crates/studio-api/src/read.rs#L6816) | Сверить выбор и адаптер | UI (1) [lib.rs#7830](../crates/studio-ui/src/lib.rs#L7830) |
| [models_registry](../crates/studio-api/src/read.rs#L6840) | Проверить совместимость | HTTP (1) [endpoints.rs#295](../crates/studio-api/src/endpoints.rs#L295) |
| [harness_skills](../crates/studio-api/src/read.rs#L6851) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#291](../crates/studio-api/src/endpoints.rs#L291), UI (1) [lib.rs#590](../crates/studio-ui/src/lib.rs#L590) |
| [export_harness](../crates/studio-api/src/read.rs#L6889) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#428](../crates/studio-api/src/endpoints.rs#L428) |
| [write_any_file](../crates/studio-api/src/read.rs#L6930) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#444](../crates/studio-api/src/endpoints.rs#L444) |
| [apply_harness](../crates/studio-api/src/read.rs#L6978) | Сохранить сигнатуру | HTTP (1) [endpoints.rs#406](../crates/studio-api/src/endpoints.rs#L406), UI (2) [lib.rs#3190](../crates/studio-ui/src/lib.rs#L3190) |

## Порядок изменений

1. Добавить capabilities() рядом с recipes(). Старый список собирать из снимка установленного реестра с проверенными адаптерами. В пустом профиле отделить рекомендации от доступных сценариев.
2. Перевести выбор в UI и обработчиках HTTP на стабильный id. Для старого ключа оставить проверяемое однозначное сопоставление. Не менять существующие ответы recipes() до проверки обоих клиентов.
3. В restore и повторе задания сохранить исходный рецепт. При отсутствии движка объяснить причину и предложить установку. Отдельно проверить отмену, stop_now и выгрузку Film и Tts.
4. Перед enqueue проверять возможность и совместимость входа. Прогнать одинаковые примеры через UI и HTTP для пустого профиля, одного адаптера, двух конкурирующих и удалённого. Сверить очередь, историю и старые задания.
5. До изменения сигнатур проверить кандидатов через поиск ссылок Rust с разрешением типов. Отдельно проверить вызовы внутри макросов и условных сборок.
