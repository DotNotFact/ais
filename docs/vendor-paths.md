# Переносимость · AIS 2.0

Проверено 155 файлов crates/**/*.rs. Единица подсчёта — строка. Группы пересекаются.

Проверка vendor-gate без учёта регистра даёт 272 строк. С учётом регистра на D приходится 211, на C — 54, объединение — 262. Из общего числа с буквами дисков при поиске без учёта регистра комментариев 57, тестовых строк 201, остальных 14.

В [ревью](AIS-2.0-REVIEW.md) приведён общий поиск двух дисков и адреса 127.0.0.1 с учётом регистра. Его результат — 375 строк, из них отдельно с адресом — 114.

| Признак | Строки |
|---|---:|
| drive | 272 |
| drive / | 18 |
| loopback | 114 |
| localhost | 78 |
| profile | 7 |
| port | 108 |

## Что проверить первым

В settings.rs проверить начальные значения корня, программ, шрифта и директории уроков. В projects.rs разделить пример в ошибке и запись начального проекта. В mcp.rs ссылка на подробный отзыв и описание инструмента могут указывать на чужой диск после переноса. В classify.rs проверить распознавание процесса по данным фактического запуска. В selftest.rs разделить фикстуры и поиск кеша на машине.

## План развязки

1. Высокая сложность. Проверить строки default? вручную. Убрать привязку к машине из обязательных путей. Собирать пути от выбранного корня, отделить данные и модули. Прогнать с пустым профилем, кириллицей и сменой буквы диска.
2. Средняя сложность. Разделить сетевой адрес и порт. Сохранить привязку к loopback. Использовать настроенный адрес локального сервиса или полученный при запуске свободный порт. Проверить занятый порт и отказ подключения.
3. Низкая сложность. Обновить комментарии и примеры. Строки test дают кандидатов на список исключений. Разрешать только изолированные фикстуры после проверки. Гейт не изменён.

default? означает код вне распознанного теста. Недостижимость кода без проверки сборок не утверждается. Признак profile ищет пути профилей и переменные пользователя. port ищет числовые адреса и назначения, возможны ложные совпадения. Признак drive воспроизводит поиск C и D из гейта. Пути из пользовательских значений и сами значения в отчёт не переносятся.

| Исходник | Признак | Область |
|---|---|---|
| [crates/studio-api/src/acp.rs#246](../crates/studio-api/src/acp.rs#L246) | drive | comment |
| [crates/studio-api/src/acp.rs#1075](../crates/studio-api/src/acp.rs#L1075) | drive / | comment |
| [crates/studio-api/src/acp.rs#1690](../crates/studio-api/src/acp.rs#L1690) | drive / | test |
| [crates/studio-api/src/acp.rs#1703](../crates/studio-api/src/acp.rs#L1703) | drive / | test |
| [crates/studio-api/src/acp.rs#1704](../crates/studio-api/src/acp.rs#L1704) | drive / | test |
| [crates/studio-api/src/acp.rs#1708](../crates/studio-api/src/acp.rs#L1708) | drive / | test |
| [crates/studio-api/src/acp.rs#1709](../crates/studio-api/src/acp.rs#L1709) | drive / | test |
| [crates/studio-api/src/acp.rs#1713](../crates/studio-api/src/acp.rs#L1713) | drive / | test |
| [crates/studio-api/src/acp.rs#1714](../crates/studio-api/src/acp.rs#L1714) | drive / | test |
| [crates/studio-api/src/acp.rs#1718](../crates/studio-api/src/acp.rs#L1718) | drive / | test |
| [crates/studio-api/src/acp.rs#1719](../crates/studio-api/src/acp.rs#L1719) | drive / | test |
| [crates/studio-api/src/acp.rs#1837](../crates/studio-api/src/acp.rs#L1837) | loopback | test |
| [crates/studio-api/src/endpoints.rs#1088](../crates/studio-api/src/endpoints.rs#L1088) | localhost | comment |
| [crates/studio-api/src/endpoints.rs#1605](../crates/studio-api/src/endpoints.rs#L1605) | port | comment |
| [crates/studio-api/src/endpoints.rs#1693](../crates/studio-api/src/endpoints.rs#L1693) | loopback | test |
| [crates/studio-api/src/endpoints.rs#1715](../crates/studio-api/src/endpoints.rs#L1715) | loopback | test |
| [crates/studio-api/src/endpoints.rs#1748](../crates/studio-api/src/endpoints.rs#L1748) | loopback | test |
| [crates/studio-api/src/endpoints.rs#1785](../crates/studio-api/src/endpoints.rs#L1785) | localhost | test |
| [crates/studio-api/src/endpoints.rs#1881](../crates/studio-api/src/endpoints.rs#L1881) | port | comment |
| [crates/studio-api/src/endpoints.rs#1920](../crates/studio-api/src/endpoints.rs#L1920) | localhost | test |
| [crates/studio-api/src/endpoints.rs#1939](../crates/studio-api/src/endpoints.rs#L1939) | localhost | test |
| [crates/studio-api/src/endpoints.rs#1960](../crates/studio-api/src/endpoints.rs#L1960) | loopback | test |
| [crates/studio-api/src/endpoints.rs#1975](../crates/studio-api/src/endpoints.rs#L1975) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2001](../crates/studio-api/src/endpoints.rs#L2001) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2019](../crates/studio-api/src/endpoints.rs#L2019) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2035](../crates/studio-api/src/endpoints.rs#L2035) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2053](../crates/studio-api/src/endpoints.rs#L2053) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2062](../crates/studio-api/src/endpoints.rs#L2062) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2088](../crates/studio-api/src/endpoints.rs#L2088) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2122](../crates/studio-api/src/endpoints.rs#L2122) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2144](../crates/studio-api/src/endpoints.rs#L2144) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2168](../crates/studio-api/src/endpoints.rs#L2168) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2188](../crates/studio-api/src/endpoints.rs#L2188) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2204](../crates/studio-api/src/endpoints.rs#L2204) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2217](../crates/studio-api/src/endpoints.rs#L2217) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2230](../crates/studio-api/src/endpoints.rs#L2230) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2254](../crates/studio-api/src/endpoints.rs#L2254) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2278](../crates/studio-api/src/endpoints.rs#L2278) | loopback | test |
| [crates/studio-api/src/endpoints.rs#2291](../crates/studio-api/src/endpoints.rs#L2291) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2329](../crates/studio-api/src/endpoints.rs#L2329) | loopback, localhost | comment |
| [crates/studio-api/src/endpoints.rs#2332](../crates/studio-api/src/endpoints.rs#L2332) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2334](../crates/studio-api/src/endpoints.rs#L2334) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2337](../crates/studio-api/src/endpoints.rs#L2337) | loopback | test |
| [crates/studio-api/src/endpoints.rs#2339](../crates/studio-api/src/endpoints.rs#L2339) | loopback | test |
| [crates/studio-api/src/endpoints.rs#2352](../crates/studio-api/src/endpoints.rs#L2352) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2453](../crates/studio-api/src/endpoints.rs#L2453) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2513](../crates/studio-api/src/endpoints.rs#L2513) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2525](../crates/studio-api/src/endpoints.rs#L2525) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2535](../crates/studio-api/src/endpoints.rs#L2535) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2543](../crates/studio-api/src/endpoints.rs#L2543) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2551](../crates/studio-api/src/endpoints.rs#L2551) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2710](../crates/studio-api/src/endpoints.rs#L2710) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2725](../crates/studio-api/src/endpoints.rs#L2725) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2847](../crates/studio-api/src/endpoints.rs#L2847) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2889](../crates/studio-api/src/endpoints.rs#L2889) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2906](../crates/studio-api/src/endpoints.rs#L2906) | localhost | test |
| [crates/studio-api/src/endpoints.rs#2943](../crates/studio-api/src/endpoints.rs#L2943) | localhost | test |
| [crates/studio-api/src/endpoints.rs#3020](../crates/studio-api/src/endpoints.rs#L3020) | localhost | test |
| [crates/studio-api/src/endpoints.rs#3068](../crates/studio-api/src/endpoints.rs#L3068) | localhost | test |
| [crates/studio-api/src/endpoints.rs#3084](../crates/studio-api/src/endpoints.rs#L3084) | localhost | test |
| [crates/studio-api/src/endpoints.rs#3112](../crates/studio-api/src/endpoints.rs#L3112) | loopback | test |
| [crates/studio-api/src/endpoints.rs#3115](../crates/studio-api/src/endpoints.rs#L3115) | localhost | test |
| [crates/studio-api/src/engine.rs#1085](../crates/studio-api/src/engine.rs#L1085) | loopback | test |
| [crates/studio-api/src/health.rs#172](../crates/studio-api/src/health.rs#L172) | drive | comment |
| [crates/studio-api/src/health.rs#426](../crates/studio-api/src/health.rs#L426) | loopback, port | default? |
| [crates/studio-api/src/health.rs#593](../crates/studio-api/src/health.rs#L593) | drive | test |
| [crates/studio-api/src/http/client.rs#103](../crates/studio-api/src/http/client.rs#L103) | localhost | default? |
| [crates/studio-api/src/http/client.rs#126](../crates/studio-api/src/http/client.rs#L126) | loopback | comment |
| [crates/studio-api/src/http/client.rs#129](../crates/studio-api/src/http/client.rs#L129) | loopback | default? |
| [crates/studio-api/src/http/client.rs#207](../crates/studio-api/src/http/client.rs#L207) | loopback | default? |
| [crates/studio-api/src/http/client.rs#421](../crates/studio-api/src/http/client.rs#L421) | localhost, port | test |
| [crates/studio-api/src/http/client.rs#422](../crates/studio-api/src/http/client.rs#L422) | loopback, port | test |
| [crates/studio-api/src/http/client.rs#442](../crates/studio-api/src/http/client.rs#L442) | drive | test |
| [crates/studio-api/src/http/client.rs#443](../crates/studio-api/src/http/client.rs#L443) | drive | test |
| [crates/studio-api/src/http/client.rs#445](../crates/studio-api/src/http/client.rs#L445) | drive | comment |
| [crates/studio-api/src/http/client.rs#463](../crates/studio-api/src/http/client.rs#L463) | loopback | test |
| [crates/studio-api/src/http/client.rs#471](../crates/studio-api/src/http/client.rs#L471) | loopback | test |
| [crates/studio-api/src/http/mod.rs#9](../crates/studio-api/src/http/mod.rs#L9) | loopback | comment |
| [crates/studio-api/src/http/mod.rs#25](../crates/studio-api/src/http/mod.rs#L25) | loopback, localhost | comment |
| [crates/studio-api/src/http/request.rs#523](../crates/studio-api/src/http/request.rs#L523) | loopback, localhost, port | test |
| [crates/studio-api/src/http/request.rs#529](../crates/studio-api/src/http/request.rs#L529) | loopback, port | test |
| [crates/studio-api/src/http/request.rs#530](../crates/studio-api/src/http/request.rs#L530) | localhost, port | test |
| [crates/studio-api/src/http/router.rs#11](../crates/studio-api/src/http/router.rs#L11) | loopback, localhost | comment |
| [crates/studio-api/src/http/router.rs#140](../crates/studio-api/src/http/router.rs#L140) | localhost | default? |
| [crates/studio-api/src/http/router.rs#217](../crates/studio-api/src/http/router.rs#L217) | port | comment |
| [crates/studio-api/src/http/router.rs#220](../crates/studio-api/src/http/router.rs#L220) | localhost, port | test |
| [crates/studio-api/src/http/router.rs#221](../crates/studio-api/src/http/router.rs#L221) | loopback, port | test |
| [crates/studio-api/src/http/router.rs#268](../crates/studio-api/src/http/router.rs#L268) | loopback, localhost | comment |
| [crates/studio-api/src/http/router.rs#269](../crates/studio-api/src/http/router.rs#L269) | loopback, localhost | test |
| [crates/studio-api/src/http/router.rs#271](../crates/studio-api/src/http/router.rs#L271) | port | test |
| [crates/studio-api/src/http/router.rs#283](../crates/studio-api/src/http/router.rs#L283) | localhost, port | test |
| [crates/studio-api/src/http/router.rs#286](../crates/studio-api/src/http/router.rs#L286) | localhost, port | test |
| [crates/studio-api/src/http/router.rs#293](../crates/studio-api/src/http/router.rs#L293) | loopback, localhost, port | test |
| [crates/studio-api/src/http/router.rs#319](../crates/studio-api/src/http/router.rs#L319) | localhost, port | test |
| [crates/studio-api/src/http/router.rs#331](../crates/studio-api/src/http/router.rs#L331) | localhost, port | test |
| [crates/studio-api/src/http/router.rs#361](../crates/studio-api/src/http/router.rs#L361) | localhost, port | test |
| [crates/studio-api/src/http/router.rs#371](../crates/studio-api/src/http/router.rs#L371) | localhost, port | test |
| [crates/studio-api/src/http/server.rs#1](../crates/studio-api/src/http/server.rs#L1) | loopback | comment |
| [crates/studio-api/src/http/server.rs#45](../crates/studio-api/src/http/server.rs#L45) | loopback | comment |
| [crates/studio-api/src/http/server.rs#46](../crates/studio-api/src/http/server.rs#L46) | port | comment |
| [crates/studio-api/src/http/server.rs#49](../crates/studio-api/src/http/server.rs#L49) | loopback, localhost | comment |
| [crates/studio-api/src/http/server.rs#58](../crates/studio-api/src/http/server.rs#L58) | localhost | default? |
| [crates/studio-api/src/http/server.rs#64](../crates/studio-api/src/http/server.rs#L64) | localhost | default? |
| [crates/studio-api/src/http/server.rs#65](../crates/studio-api/src/http/server.rs#L65) | loopback | default? |
| [crates/studio-api/src/http/server.rs#76](../crates/studio-api/src/http/server.rs#L76) | loopback | comment |
| [crates/studio-api/src/http/server.rs#132](../crates/studio-api/src/http/server.rs#L132) | loopback | default? |
| [crates/studio-api/src/http/server.rs#248](../crates/studio-api/src/http/server.rs#L248) | port | comment |
| [crates/studio-api/src/http/server.rs#306](../crates/studio-api/src/http/server.rs#L306) | loopback | test |
| [crates/studio-api/src/http/server.rs#327](../crates/studio-api/src/http/server.rs#L327) | loopback | test |
| [crates/studio-api/src/http/server.rs#358](../crates/studio-api/src/http/server.rs#L358) | loopback, localhost | comment |
| [crates/studio-api/src/http/server.rs#360](../crates/studio-api/src/http/server.rs#L360) | localhost | test |
| [crates/studio-api/src/http/server.rs#364](../crates/studio-api/src/http/server.rs#L364) | loopback | test |
| [crates/studio-api/src/http/server.rs#374](../crates/studio-api/src/http/server.rs#L374) | localhost | test |
| [crates/studio-api/src/http/server.rs#378](../crates/studio-api/src/http/server.rs#L378) | localhost | test |
| [crates/studio-api/src/http/server.rs#391](../crates/studio-api/src/http/server.rs#L391) | loopback | test |
| [crates/studio-api/src/http/server.rs#392](../crates/studio-api/src/http/server.rs#L392) | localhost | test |
| [crates/studio-api/src/http/server.rs#393](../crates/studio-api/src/http/server.rs#L393) | loopback | test |
| [crates/studio-api/src/http/server.rs#424](../crates/studio-api/src/http/server.rs#L424) | localhost | test |
| [crates/studio-api/src/http/server.rs#604](../crates/studio-api/src/http/server.rs#L604) | localhost | test |
| [crates/studio-api/src/http/server.rs#605](../crates/studio-api/src/http/server.rs#L605) | loopback | test |
| [crates/studio-api/src/http/server.rs#641](../crates/studio-api/src/http/server.rs#L641) | loopback | test |
| [crates/studio-api/src/http/server.rs#650](../crates/studio-api/src/http/server.rs#L650) | loopback | test |
| [crates/studio-api/src/http/server.rs#661](../crates/studio-api/src/http/server.rs#L661) | loopback | test |
| [crates/studio-api/src/http/server.rs#737](../crates/studio-api/src/http/server.rs#L737) | localhost | test |
| [crates/studio-api/src/http/server.rs#744](../crates/studio-api/src/http/server.rs#L744) | localhost | test |
| [crates/studio-api/src/lib.rs#1](../crates/studio-api/src/lib.rs#L1) | loopback | comment |
| [crates/studio-api/src/lib.rs#25](../crates/studio-api/src/lib.rs#L25) | loopback | comment |
| [crates/studio-api/src/mcp.rs#1213](../crates/studio-api/src/mcp.rs#L1213) | drive | default? |
| [crates/studio-api/src/mcp.rs#1560](../crates/studio-api/src/mcp.rs#L1560) | drive | default? |
| [crates/studio-api/src/mcp.rs#1846](../crates/studio-api/src/mcp.rs#L1846) | port | comment |
| [crates/studio-api/src/mcp.rs#1864](../crates/studio-api/src/mcp.rs#L1864) | loopback | test |
| [crates/studio-api/src/mcp.rs#2335](../crates/studio-api/src/mcp.rs#L2335) | drive | test |
| [crates/studio-api/src/mcp.rs#2385](../crates/studio-api/src/mcp.rs#L2385) | loopback | test |
| [crates/studio-api/src/read.rs#337](../crates/studio-api/src/read.rs#L337) | port | comment |
| [crates/studio-api/src/read.rs#338](../crates/studio-api/src/read.rs#L338) | port | comment |
| [crates/studio-api/src/read.rs#7117](../crates/studio-api/src/read.rs#L7117) | port | comment |
| [crates/studio-api/src/read.rs#7295](../crates/studio-api/src/read.rs#L7295) | loopback | test |
| [crates/studio-api/src/read.rs#7768](../crates/studio-api/src/read.rs#L7768) | port | comment |
| [crates/studio-api/src/read.rs#8038](../crates/studio-api/src/read.rs#L8038) | drive | test |
| [crates/studio-api/src/read.rs#8045](../crates/studio-api/src/read.rs#L8045) | drive | test |
| [crates/studio-api/src/read.rs#9564](../crates/studio-api/src/read.rs#L9564) | drive / | test |
| [crates/studio-api/src/read.rs#9676](../crates/studio-api/src/read.rs#L9676) | loopback | test |
| [crates/studio-api/src/read.rs#10033](../crates/studio-api/src/read.rs#L10033) | drive | comment |
| [crates/studio-api/src/worker.rs#233](../crates/studio-api/src/worker.rs#L233) | port | comment |
| [crates/studio-api/src/worker.rs#964](../crates/studio-api/src/worker.rs#L964) | drive | test |
| [crates/studio-cli/src/ask.rs#294](../crates/studio-cli/src/ask.rs#L294) | loopback | test |
| [crates/studio-cli/src/daemon.rs#302](../crates/studio-cli/src/daemon.rs#L302) | port | comment |
| [crates/studio-cli/src/daemon.rs#316](../crates/studio-cli/src/daemon.rs#L316) | loopback | test |
| [crates/studio-cli/src/daemon.rs#354](../crates/studio-cli/src/daemon.rs#L354) | loopback | test |
| [crates/studio-cli/src/daemon.rs#357](../crates/studio-cli/src/daemon.rs#L357) | loopback | test |
| [crates/studio-cli/src/daemon.rs#362](../crates/studio-cli/src/daemon.rs#L362) | loopback | test |
| [crates/studio-cli/src/health.rs#62](../crates/studio-cli/src/health.rs#L62) | port | default? |
| [crates/studio-cli/src/health.rs#64](../crates/studio-cli/src/health.rs#L64) | port | default? |
| [crates/studio-cli/src/health.rs#134](../crates/studio-cli/src/health.rs#L134) | port | default? |
| [crates/studio-cli/src/lab.rs#514](../crates/studio-cli/src/lab.rs#L514) | loopback | test |
| [crates/studio-cli/src/main.rs#4](../crates/studio-cli/src/main.rs#L4) | loopback | comment |
| [crates/studio-cli/src/main.rs#60](../crates/studio-cli/src/main.rs#L60) | loopback | default? |
| [crates/studio-cli/src/make.rs#658](../crates/studio-cli/src/make.rs#L658) | port | comment |
| [crates/studio-cli/src/make.rs#662](../crates/studio-cli/src/make.rs#L662) | loopback | test |
| [crates/studio-cli/src/motion_check.rs#109](../crates/studio-cli/src/motion_check.rs#L109) | drive | test |
| [crates/studio-cli/src/ps.rs#240](../crates/studio-cli/src/ps.rs#L240) | loopback, port | test |
| [crates/studio-cli/src/ps.rs#241](../crates/studio-cli/src/ps.rs#L241) | loopback, port | test |
| [crates/studio-cli/src/ps.rs#244](../crates/studio-cli/src/ps.rs#L244) | localhost, port | test |
| [crates/studio-cli/src/ps.rs#245](../crates/studio-cli/src/ps.rs#L245) | localhost, port | test |
| [crates/studio-cli/src/ps.rs#248](../crates/studio-cli/src/ps.rs#L248) | loopback, port | test |
| [crates/studio-cli/src/ps.rs#249](../crates/studio-cli/src/ps.rs#L249) | loopback, port | test |
| [crates/studio-cli/src/ps.rs#252](../crates/studio-cli/src/ps.rs#L252) | loopback, port | test |
| [crates/studio-cli/src/ps.rs#253](../crates/studio-cli/src/ps.rs#L253) | loopback | test |
| [crates/studio-cli/src/selftest.rs#1154](../crates/studio-cli/src/selftest.rs#L1154) | drive | comment |
| [crates/studio-cli/src/selftest.rs#1668](../crates/studio-cli/src/selftest.rs#L1668) | drive | default? |
| [crates/studio-cli/src/selftest.rs#1672](../crates/studio-cli/src/selftest.rs#L1672) | drive | default? |
| [crates/studio-cli/src/selftest.rs#2595](../crates/studio-cli/src/selftest.rs#L2595) | loopback, port | default? |
| [crates/studio-cli/src/selftest.rs#2613](../crates/studio-cli/src/selftest.rs#L2613) | drive | comment |
| [crates/studio-cli/src/selftest.rs#2616](../crates/studio-cli/src/selftest.rs#L2616) | drive | default? |
| [crates/studio-cli/src/selftest.rs#2657](../crates/studio-cli/src/selftest.rs#L2657) | port | default? |
| [crates/studio-cli/src/selftest.rs#2725](../crates/studio-cli/src/selftest.rs#L2725) | loopback | default? |
| [crates/studio-core/src/build_job.rs#1011](../crates/studio-core/src/build_job.rs#L1011) | drive | test |
| [crates/studio-core/src/build_job.rs#1019](../crates/studio-core/src/build_job.rs#L1019) | drive | test |
| [crates/studio-core/src/build_job.rs#1076](../crates/studio-core/src/build_job.rs#L1076) | drive | test |
| [crates/studio-core/src/build_job.rs#1080](../crates/studio-core/src/build_job.rs#L1080) | drive | test |
| [crates/studio-core/src/build_job.rs#1084](../crates/studio-core/src/build_job.rs#L1084) | drive | test |
| [crates/studio-core/src/build_job.rs#1088](../crates/studio-core/src/build_job.rs#L1088) | drive | test |
| [crates/studio-core/src/build_job.rs#1157](../crates/studio-core/src/build_job.rs#L1157) | drive | test |
| [crates/studio-core/src/build_job.rs#1179](../crates/studio-core/src/build_job.rs#L1179) | drive | test |
| [crates/studio-core/src/build_job.rs#1388](../crates/studio-core/src/build_job.rs#L1388) | drive | test |
| [crates/studio-core/src/build_job.rs#1392](../crates/studio-core/src/build_job.rs#L1392) | drive | test |
| [crates/studio-core/src/build_job.rs#1447](../crates/studio-core/src/build_job.rs#L1447) | drive | test |
| [crates/studio-core/src/build_job.rs#1616](../crates/studio-core/src/build_job.rs#L1616) | drive | test |
| [crates/studio-core/src/build_job.rs#1630](../crates/studio-core/src/build_job.rs#L1630) | drive | test |
| [crates/studio-core/src/build_job.rs#1682](../crates/studio-core/src/build_job.rs#L1682) | drive, profile | test |
| [crates/studio-core/src/keep.rs#163](../crates/studio-core/src/keep.rs#L163) | drive | test |
| [crates/studio-core/src/keep.rs#166](../crates/studio-core/src/keep.rs#L166) | drive / | test |
| [crates/studio-core/src/keep.rs#168](../crates/studio-core/src/keep.rs#L168) | drive | test |
| [crates/studio-core/src/keep.rs#169](../crates/studio-core/src/keep.rs#L169) | drive | test |
| [crates/studio-core/src/load.rs#106](../crates/studio-core/src/load.rs#L106) | drive | comment |
| [crates/studio-core/src/models.rs#4](../crates/studio-core/src/models.rs#L4) | drive | comment |
| [crates/studio-core/src/models.rs#5](../crates/studio-core/src/models.rs#L5) | drive | comment |
| [crates/studio-core/src/models.rs#11](../crates/studio-core/src/models.rs#L11) | drive / | comment |
| [crates/studio-core/src/models.rs#126](../crates/studio-core/src/models.rs#L126) | drive / | test |
| [crates/studio-core/src/projects.rs#71](../crates/studio-core/src/projects.rs#L71) | drive | comment |
| [crates/studio-core/src/projects.rs#72](../crates/studio-core/src/projects.rs#L72) | drive | default? |
| [crates/studio-core/src/projects.rs#111](../crates/studio-core/src/projects.rs#L111) | drive | comment |
| [crates/studio-core/src/projects.rs#160](../crates/studio-core/src/projects.rs#L160) | drive / | comment |
| [crates/studio-core/src/projects.rs#184](../crates/studio-core/src/projects.rs#L184) | drive | default? |
| [crates/studio-core/src/projects.rs#329](../crates/studio-core/src/projects.rs#L329) | drive | comment |
| [crates/studio-core/src/projects.rs#737](../crates/studio-core/src/projects.rs#L737) | drive, drive / | comment |
| [crates/studio-core/src/projects.rs#765](../crates/studio-core/src/projects.rs#L765) | drive | comment |
| [crates/studio-core/src/projects.rs#795](../crates/studio-core/src/projects.rs#L795) | drive | comment |
| [crates/studio-core/src/projects.rs#822](../crates/studio-core/src/projects.rs#L822) | drive | test |
| [crates/studio-core/src/projects.rs#823](../crates/studio-core/src/projects.rs#L823) | drive | test |
| [crates/studio-core/src/projects.rs#831](../crates/studio-core/src/projects.rs#L831) | drive | test |
| [crates/studio-core/src/projects.rs#836](../crates/studio-core/src/projects.rs#L836) | drive | test |
| [crates/studio-core/src/projects.rs#875](../crates/studio-core/src/projects.rs#L875) | drive | test |
| [crates/studio-core/src/projects.rs#1096](../crates/studio-core/src/projects.rs#L1096) | drive | comment |
| [crates/studio-core/src/projects.rs#1099](../crates/studio-core/src/projects.rs#L1099) | drive | test |
| [crates/studio-core/src/projects.rs#1102](../crates/studio-core/src/projects.rs#L1102) | drive | test |
| [crates/studio-core/src/projects.rs#1103](../crates/studio-core/src/projects.rs#L1103) | drive | test |
| [crates/studio-core/src/projects.rs#1108](../crates/studio-core/src/projects.rs#L1108) | drive | test |
| [crates/studio-core/src/projects.rs#1117](../crates/studio-core/src/projects.rs#L1117) | drive | test |
| [crates/studio-core/src/projects.rs#1120](../crates/studio-core/src/projects.rs#L1120) | drive | test |
| [crates/studio-core/src/projects.rs#1122](../crates/studio-core/src/projects.rs#L1122) | drive | test |
| [crates/studio-core/src/projects.rs#1123](../crates/studio-core/src/projects.rs#L1123) | drive | test |
| [crates/studio-core/src/projects.rs#1133](../crates/studio-core/src/projects.rs#L1133) | drive | test |
| [crates/studio-core/src/projects.rs#1152](../crates/studio-core/src/projects.rs#L1152) | drive | test |
| [crates/studio-core/src/projects.rs#1156](../crates/studio-core/src/projects.rs#L1156) | drive | test |
| [crates/studio-core/src/projects.rs#1211](../crates/studio-core/src/projects.rs#L1211) | drive | test |
| [crates/studio-core/src/projects.rs#1212](../crates/studio-core/src/projects.rs#L1212) | drive | test |
| [crates/studio-core/src/projects.rs#1274](../crates/studio-core/src/projects.rs#L1274) | drive | test |
| [crates/studio-core/src/projects.rs#1275](../crates/studio-core/src/projects.rs#L1275) | drive / | test |
| [crates/studio-core/src/projects.rs#1285](../crates/studio-core/src/projects.rs#L1285) | drive | test |
| [crates/studio-core/src/projects.rs#1326](../crates/studio-core/src/projects.rs#L1326) | drive | test |
| [crates/studio-core/src/projects.rs#1332](../crates/studio-core/src/projects.rs#L1332) | drive | test |
| [crates/studio-core/src/projects.rs#1385](../crates/studio-core/src/projects.rs#L1385) | drive | test |
| [crates/studio-core/src/projects.rs#1397](../crates/studio-core/src/projects.rs#L1397) | drive | test |
| [crates/studio-core/src/recipe.rs#194](../crates/studio-core/src/recipe.rs#L194) | drive | comment |
| [crates/studio-core/src/recipe.rs#195](../crates/studio-core/src/recipe.rs#L195) | drive | comment |
| [crates/studio-core/src/recipe.rs#280](../crates/studio-core/src/recipe.rs#L280) | drive | comment |
| [crates/studio-core/src/recipe.rs#454](../crates/studio-core/src/recipe.rs#L454) | drive | test |
| [crates/studio-core/src/recipe.rs#457](../crates/studio-core/src/recipe.rs#L457) | drive | test |
| [crates/studio-core/src/recipe.rs#458](../crates/studio-core/src/recipe.rs#L458) | drive | test |
| [crates/studio-core/src/recipe.rs#463](../crates/studio-core/src/recipe.rs#L463) | drive | test |
| [crates/studio-core/src/recipe.rs#470](../crates/studio-core/src/recipe.rs#L470) | drive | comment |
| [crates/studio-core/src/recipe.rs#484](../crates/studio-core/src/recipe.rs#L484) | drive | test |
| [crates/studio-core/src/recipe.rs#488](../crates/studio-core/src/recipe.rs#L488) | drive | test |
| [crates/studio-core/src/recipe.rs#492](../crates/studio-core/src/recipe.rs#L492) | drive | test |
| [crates/studio-core/src/sandbox.rs#4](../crates/studio-core/src/sandbox.rs#L4) | drive | comment |
| [crates/studio-core/src/sandbox.rs#84](../crates/studio-core/src/sandbox.rs#L84) | drive | comment |
| [crates/studio-core/src/sandbox.rs#87](../crates/studio-core/src/sandbox.rs#L87) | drive | comment |
| [crates/studio-core/src/sandbox.rs#128](../crates/studio-core/src/sandbox.rs#L128) | drive | comment |
| [crates/studio-core/src/sandbox.rs#139](../crates/studio-core/src/sandbox.rs#L139) | drive | comment |
| [crates/studio-core/src/sandbox.rs#140](../crates/studio-core/src/sandbox.rs#L140) | drive | comment |
| [crates/studio-core/src/sandbox.rs#141](../crates/studio-core/src/sandbox.rs#L141) | drive | comment |
| [crates/studio-core/src/sandbox.rs#164](../crates/studio-core/src/sandbox.rs#L164) | drive | comment |
| [crates/studio-core/src/sandbox.rs#238](../crates/studio-core/src/sandbox.rs#L238) | drive | test |
| [crates/studio-core/src/sandbox.rs#239](../crates/studio-core/src/sandbox.rs#L239) | drive | test |
| [crates/studio-core/src/sandbox.rs#241](../crates/studio-core/src/sandbox.rs#L241) | drive | test |
| [crates/studio-core/src/sandbox.rs#242](../crates/studio-core/src/sandbox.rs#L242) | drive | comment |
| [crates/studio-core/src/sandbox.rs#243](../crates/studio-core/src/sandbox.rs#L243) | drive | test |
| [crates/studio-core/src/sandbox.rs#245](../crates/studio-core/src/sandbox.rs#L245) | drive | test |
| [crates/studio-core/src/sandbox.rs#247](../crates/studio-core/src/sandbox.rs#L247) | drive | test |
| [crates/studio-core/src/sandbox.rs#248](../crates/studio-core/src/sandbox.rs#L248) | drive | comment |
| [crates/studio-core/src/sandbox.rs#249](../crates/studio-core/src/sandbox.rs#L249) | drive | test |
| [crates/studio-core/src/sandbox.rs#254](../crates/studio-core/src/sandbox.rs#L254) | drive | comment |
| [crates/studio-core/src/sandbox.rs#255](../crates/studio-core/src/sandbox.rs#L255) | drive | comment |
| [crates/studio-core/src/sandbox.rs#257](../crates/studio-core/src/sandbox.rs#L257) | drive | test |
| [crates/studio-core/src/sandbox.rs#259](../crates/studio-core/src/sandbox.rs#L259) | drive | test |
| [crates/studio-core/src/sandbox.rs#261](../crates/studio-core/src/sandbox.rs#L261) | drive | comment |
| [crates/studio-core/src/sandbox.rs#262](../crates/studio-core/src/sandbox.rs#L262) | drive | comment |
| [crates/studio-core/src/sandbox.rs#263](../crates/studio-core/src/sandbox.rs#L263) | drive | test |
| [crates/studio-core/src/sandbox.rs#265](../crates/studio-core/src/sandbox.rs#L265) | drive | test |
| [crates/studio-core/src/sandbox.rs#302](../crates/studio-core/src/sandbox.rs#L302) | drive | comment |
| [crates/studio-core/src/sandbox.rs#303](../crates/studio-core/src/sandbox.rs#L303) | drive | comment |
| [crates/studio-core/src/sandbox.rs#305](../crates/studio-core/src/sandbox.rs#L305) | drive | test |
| [crates/studio-core/src/sandbox.rs#306](../crates/studio-core/src/sandbox.rs#L306) | drive | test |
| [crates/studio-core/src/sandbox.rs#309](../crates/studio-core/src/sandbox.rs#L309) | drive | test |
| [crates/studio-core/src/sandbox.rs#310](../crates/studio-core/src/sandbox.rs#L310) | drive | test |
| [crates/studio-core/src/sandbox.rs#312](../crates/studio-core/src/sandbox.rs#L312) | drive | test |
| [crates/studio-core/src/sandbox.rs#314](../crates/studio-core/src/sandbox.rs#L314) | drive | test |
| [crates/studio-core/src/sandbox.rs#343](../crates/studio-core/src/sandbox.rs#L343) | drive | test |
| [crates/studio-core/src/sandbox.rs#344](../crates/studio-core/src/sandbox.rs#L344) | drive | test |
| [crates/studio-core/src/sandbox.rs#389](../crates/studio-core/src/sandbox.rs#L389) | drive | test |
| [crates/studio-core/src/sandbox.rs#392](../crates/studio-core/src/sandbox.rs#L392) | drive | test |
| [crates/studio-core/src/sandbox.rs#398](../crates/studio-core/src/sandbox.rs#L398) | drive, profile | test |
| [crates/studio-core/src/sandbox.rs#410](../crates/studio-core/src/sandbox.rs#L410) | drive | test |
| [crates/studio-core/src/sandbox.rs#413](../crates/studio-core/src/sandbox.rs#L413) | drive | test |
| [crates/studio-core/src/sandbox.rs#430](../crates/studio-core/src/sandbox.rs#L430) | drive | test |
| [crates/studio-core/src/sandbox.rs#456](../crates/studio-core/src/sandbox.rs#L456) | drive | test |
| [crates/studio-core/src/sandbox.rs#457](../crates/studio-core/src/sandbox.rs#L457) | drive | test |
| [crates/studio-core/src/sandbox.rs#459](../crates/studio-core/src/sandbox.rs#L459) | drive | test |
| [crates/studio-core/src/sandbox.rs#460](../crates/studio-core/src/sandbox.rs#L460) | drive | comment |
| [crates/studio-core/src/sandbox.rs#461](../crates/studio-core/src/sandbox.rs#L461) | drive | test |
| [crates/studio-core/src/sandbox.rs#471](../crates/studio-core/src/sandbox.rs#L471) | drive | test |
| [crates/studio-core/src/sandbox.rs#475](../crates/studio-core/src/sandbox.rs#L475) | drive | test |
| [crates/studio-core/src/sandbox.rs#476](../crates/studio-core/src/sandbox.rs#L476) | drive | test |
| [crates/studio-core/src/settings.rs#146](../crates/studio-core/src/settings.rs#L146) | drive | comment |
| [crates/studio-core/src/settings.rs#245](../crates/studio-core/src/settings.rs#L245) | loopback, port | comment |
| [crates/studio-core/src/settings.rs#289](../crates/studio-core/src/settings.rs#L289) | drive | comment |
| [crates/studio-core/src/settings.rs#298](../crates/studio-core/src/settings.rs#L298) | port | comment |
| [crates/studio-core/src/settings.rs#299](../crates/studio-core/src/settings.rs#L299) | port | comment |
| [crates/studio-core/src/settings.rs#300](../crates/studio-core/src/settings.rs#L300) | port | comment |
| [crates/studio-core/src/settings.rs#522](../crates/studio-core/src/settings.rs#L522) | drive | default? |
| [crates/studio-core/src/settings.rs#523](../crates/studio-core/src/settings.rs#L523) | loopback, port | default? |
| [crates/studio-core/src/settings.rs#524](../crates/studio-core/src/settings.rs#L524) | loopback, port | default? |
| [crates/studio-core/src/settings.rs#530](../crates/studio-core/src/settings.rs#L530) | drive | default? |
| [crates/studio-core/src/settings.rs#542](../crates/studio-core/src/settings.rs#L542) | drive | default? |
| [crates/studio-core/src/settings.rs#544](../crates/studio-core/src/settings.rs#L544) | drive | default? |
| [crates/studio-core/src/settings.rs#545](../crates/studio-core/src/settings.rs#L545) | drive | default? |
| [crates/studio-core/src/settings.rs#546](../crates/studio-core/src/settings.rs#L546) | port | default? |
| [crates/studio-core/src/settings.rs#631](../crates/studio-core/src/settings.rs#L631) | drive | comment |
| [crates/studio-core/src/settings.rs#1047](../crates/studio-core/src/settings.rs#L1047) | drive | comment |
| [crates/studio-core/src/settings.rs#1221](../crates/studio-core/src/settings.rs#L1221) | drive | test |
| [crates/studio-core/src/settings.rs#1225](../crates/studio-core/src/settings.rs#L1225) | drive | comment |
| [crates/studio-core/src/settings.rs#1287](../crates/studio-core/src/settings.rs#L1287) | drive / | test |
| [crates/studio-core/src/settings.rs#1312](../crates/studio-core/src/settings.rs#L1312) | loopback, port | test |
| [crates/studio-core/src/settings.rs#1313](../crates/studio-core/src/settings.rs#L1313) | loopback, port | test |
| [crates/studio-core/src/settings.rs#1317](../crates/studio-core/src/settings.rs#L1317) | loopback, port | test |
| [crates/studio-core/src/settings.rs#1318](../crates/studio-core/src/settings.rs#L1318) | drive | test |
| [crates/studio-core/src/settings.rs#1330](../crates/studio-core/src/settings.rs#L1330) | drive | test |
| [crates/studio-core/src/settings.rs#1334](../crates/studio-core/src/settings.rs#L1334) | drive | test |
| [crates/studio-core/src/settings.rs#1338](../crates/studio-core/src/settings.rs#L1338) | drive | test |
| [crates/studio-core/src/settings.rs#1341](../crates/studio-core/src/settings.rs#L1341) | port | test |
| [crates/studio-core/src/settings.rs#1453](../crates/studio-core/src/settings.rs#L1453) | loopback, port | test |
| [crates/studio-core/src/settings.rs#1454](../crates/studio-core/src/settings.rs#L1454) | loopback, port | test |
| [crates/studio-core/src/settings.rs#1457](../crates/studio-core/src/settings.rs#L1457) | drive | test |
| [crates/studio-core/src/settings.rs#1469](../crates/studio-core/src/settings.rs#L1469) | drive | test |
| [crates/studio-core/src/settings.rs#1476](../crates/studio-core/src/settings.rs#L1476) | drive | test |
| [crates/studio-core/src/settings.rs#1480](../crates/studio-core/src/settings.rs#L1480) | drive | test |
| [crates/studio-core/src/settings.rs#1483](../crates/studio-core/src/settings.rs#L1483) | port | test |
| [crates/studio-core/src/settings.rs#1491](../crates/studio-core/src/settings.rs#L1491) | drive | test |
| [crates/studio-core/src/settings.rs#1492](../crates/studio-core/src/settings.rs#L1492) | drive | test |
| [crates/studio-core/src/settings.rs#1496](../crates/studio-core/src/settings.rs#L1496) | port | test |
| [crates/studio-core/src/settings.rs#1505](../crates/studio-core/src/settings.rs#L1505) | drive | test |
| [crates/studio-core/src/settings.rs#1533](../crates/studio-core/src/settings.rs#L1533) | loopback, port | test |
| [crates/studio-core/src/settings.rs#1548](../crates/studio-core/src/settings.rs#L1548) | loopback, port | test |
| [crates/studio-core/src/settings.rs#1595](../crates/studio-core/src/settings.rs#L1595) | drive | test |
| [crates/studio-core/src/settings.rs#1606](../crates/studio-core/src/settings.rs#L1606) | drive | test |
| [crates/studio-core/src/settings.rs#1812](../crates/studio-core/src/settings.rs#L1812) | drive | test |
| [crates/studio-core/src/settings.rs#1926](../crates/studio-core/src/settings.rs#L1926) | port | test |
| [crates/studio-core/src/voices.rs#218](../crates/studio-core/src/voices.rs#L218) | drive | test |
| [crates/studio-core/src/voices.rs#224](../crates/studio-core/src/voices.rs#L224) | drive | test |
| [crates/studio-core/tests/public_api.rs#2](../crates/studio-core/tests/public_api.rs#L2) | drive | comment |
| [crates/studio-core/tests/public_api.rs#13](../crates/studio-core/tests/public_api.rs#L13) | drive | comment |
| [crates/studio-core/tests/public_api.rs#107](../crates/studio-core/tests/public_api.rs#L107) | drive | test |
| [crates/studio-core/tests/public_api.rs#135](../crates/studio-core/tests/public_api.rs#L135) | drive | test |
| [crates/studio-core/tests/public_api.rs#136](../crates/studio-core/tests/public_api.rs#L136) | drive | test |
| [crates/studio-market/src/catalog.rs#186](../crates/studio-market/src/catalog.rs#L186) | drive | comment |
| [crates/studio-market/src/catalog.rs#197](../crates/studio-market/src/catalog.rs#L197) | drive | default? |
| [crates/studio-market/src/catalog.rs#707](../crates/studio-market/src/catalog.rs#L707) | drive | test |
| [crates/studio-market/src/catalog.rs#750](../crates/studio-market/src/catalog.rs#L750) | drive | test |
| [crates/studio-market/src/catalog.rs#755](../crates/studio-market/src/catalog.rs#L755) | drive, profile | test |
| [crates/studio-market/src/catalog.rs#771](../crates/studio-market/src/catalog.rs#L771) | drive, profile | test |
| [crates/studio-market/tests/catalog_data.rs#4](../crates/studio-market/tests/catalog_data.rs#L4) | drive | comment |
| [crates/studio-market/tests/catalog_data.rs#58](../crates/studio-market/tests/catalog_data.rs#L58) | drive | test |
| [crates/studio-market/tests/catalog_data.rs#59](../crates/studio-market/tests/catalog_data.rs#L59) | drive | test |
| [crates/studio-media/src/claude.rs#367](../crates/studio-media/src/claude.rs#L367) | drive | test |
| [crates/studio-media/src/claude.rs#379](../crates/studio-media/src/claude.rs#L379) | drive | test |
| [crates/studio-media/src/comfy.rs#174](../crates/studio-media/src/comfy.rs#L174) | loopback, port | comment |
| [crates/studio-media/src/config.rs#5](../crates/studio-media/src/config.rs#L5) | loopback, port | comment |
| [crates/studio-media/src/config.rs#6](../crates/studio-media/src/config.rs#L6) | loopback, port | comment |
| [crates/studio-media/src/config.rs#16](../crates/studio-media/src/config.rs#L16) | loopback, port | comment |
| [crates/studio-media/src/config.rs#20](../crates/studio-media/src/config.rs#L20) | loopback, port | default? |
| [crates/studio-media/src/film.rs#190](../crates/studio-media/src/film.rs#L190) | drive | test |
| [crates/studio-media/src/http.rs#133](../crates/studio-media/src/http.rs#L133) | port | comment |
| [crates/studio-media/src/http.rs#324](../crates/studio-media/src/http.rs#L324) | loopback | default? |
| [crates/studio-media/src/lib.rs#6](../crates/studio-media/src/lib.rs#L6) | drive | comment |
| [crates/studio-media/src/lib.rs#15](../crates/studio-media/src/lib.rs#L15) | port | comment |
| [crates/studio-media/src/llm.rs#102](../crates/studio-media/src/llm.rs#L102) | loopback, port | comment |
| [crates/studio-media/src/ws.rs#61](../crates/studio-media/src/ws.rs#L61) | localhost | comment |
| [crates/studio-media/src/ws.rs#111](../crates/studio-media/src/ws.rs#L111) | loopback | default? |
| [crates/studio-media/src/ws.rs#167](../crates/studio-media/src/ws.rs#L167) | localhost | comment |
| [crates/studio-media/tests/comfy_client.rs#113](../crates/studio-media/tests/comfy_client.rs#L113) | loopback | test |
| [crates/studio-media/tests/comfy_client.rs#561](../crates/studio-media/tests/comfy_client.rs#L561) | loopback | test |
| [crates/studio-media/tests/comfy_client.rs#669](../crates/studio-media/tests/comfy_client.rs#L669) | loopback | test |
| [crates/studio-media/tests/comfy_client.rs#683](../crates/studio-media/tests/comfy_client.rs#L683) | loopback | test |
| [crates/studio-media/tests/comfy_client.rs#732](../crates/studio-media/tests/comfy_client.rs#L732) | loopback | test |
| [crates/studio-media/tests/common/mod.rs#94](../crates/studio-media/tests/common/mod.rs#L94) | loopback | test |
| [crates/studio-media/tests/common/mod.rs#135](../crates/studio-media/tests/common/mod.rs#L135) | loopback | test |
| [crates/studio-media/tests/common/mod.rs#155](../crates/studio-media/tests/common/mod.rs#L155) | loopback | test |
| [crates/studio-media/tests/llm.rs#310](../crates/studio-media/tests/llm.rs#L310) | loopback | test |
| [crates/studio-media/tests/llm.rs#331](../crates/studio-media/tests/llm.rs#L331) | loopback | test |
| [crates/studio-media/tests/llm.rs#384](../crates/studio-media/tests/llm.rs#L384) | loopback | test |
| [crates/studio-media/tests/llm.rs#433](../crates/studio-media/tests/llm.rs#L433) | loopback | test |
| [crates/studio-media/tests/llm.rs#586](../crates/studio-media/tests/llm.rs#L586) | loopback, port | test |
| [crates/studio-media/tests/llm.rs#589](../crates/studio-media/tests/llm.rs#L589) | loopback, port | test |
| [crates/studio-media/tests/tts.rs#24](../crates/studio-media/tests/tts.rs#L24) | drive | test |
| [crates/studio-media/tests/tts.rs#45](../crates/studio-media/tests/tts.rs#L45) | drive | test |
| [crates/studio-media/tests/tts.rs#46](../crates/studio-media/tests/tts.rs#L46) | drive | test |
| [crates/studio-media/tests/tts.rs#50](../crates/studio-media/tests/tts.rs#L50) | drive | test |
| [crates/studio-media/tests/tts.rs#51](../crates/studio-media/tests/tts.rs#L51) | drive | test |
| [crates/studio-media/tests/tts.rs#60](../crates/studio-media/tests/tts.rs#L60) | drive | test |
| [crates/studio-media/tests/tts.rs#63](../crates/studio-media/tests/tts.rs#L63) | drive | test |
| [crates/studio-media/tests/tts.rs#84](../crates/studio-media/tests/tts.rs#L84) | drive | test |
| [crates/studio-media/tests/tts.rs#94](../crates/studio-media/tests/tts.rs#L94) | drive | test |
| [crates/studio-media/tests/tts.rs#111](../crates/studio-media/tests/tts.rs#L111) | drive | test |
| [crates/studio-media/tests/tts.rs#140](../crates/studio-media/tests/tts.rs#L140) | drive | test |
| [crates/studio-media/tests/tts.rs#152](../crates/studio-media/tests/tts.rs#L152) | drive | test |
| [crates/studio-media/tests/tts.rs#163](../crates/studio-media/tests/tts.rs#L163) | drive | test |
| [crates/studio-media/tests/tts.rs#190](../crates/studio-media/tests/tts.rs#L190) | drive | test |
| [crates/studio-media/tests/tts.rs#206](../crates/studio-media/tests/tts.rs#L206) | drive | test |
| [crates/studio-media/tests/tts.rs#222](../crates/studio-media/tests/tts.rs#L222) | drive | test |
| [crates/studio-media/tests/tts.rs#241](../crates/studio-media/tests/tts.rs#L241) | drive | test |
| [crates/studio-media/tests/tts.rs#254](../crates/studio-media/tests/tts.rs#L254) | drive | test |
| [crates/studio-media/tests/tts.rs#256](../crates/studio-media/tests/tts.rs#L256) | drive | test |
| [crates/studio-media/tests/tts.rs#265](../crates/studio-media/tests/tts.rs#L265) | drive | test |
| [crates/studio-media/tests/tts.rs#270](../crates/studio-media/tests/tts.rs#L270) | drive | test |
| [crates/studio-media/tests/tts.rs#379](../crates/studio-media/tests/tts.rs#L379) | drive | test |
| [crates/studio-media/tests/tts.rs#380](../crates/studio-media/tests/tts.rs#L380) | drive | test |
| [crates/studio-media/tests/tts.rs#381](../crates/studio-media/tests/tts.rs#L381) | drive | test |
| [crates/studio-media/tests/tts.rs#382](../crates/studio-media/tests/tts.rs#L382) | drive | test |
| [crates/studio-media/tests/tts.rs#389](../crates/studio-media/tests/tts.rs#L389) | drive | test |
| [crates/studio-media/tests/tts.rs#396](../crates/studio-media/tests/tts.rs#L396) | drive | test |
| [crates/studio-proc/src/classify.rs#6](../crates/studio-proc/src/classify.rs#L6) | drive | comment |
| [crates/studio-proc/src/classify.rs#36](../crates/studio-proc/src/classify.rs#L36) | drive | comment |
| [crates/studio-proc/src/classify.rs#91](../crates/studio-proc/src/classify.rs#L91) | drive | comment |
| [crates/studio-proc/src/classify.rs#159](../crates/studio-proc/src/classify.rs#L159) | drive | comment |
| [crates/studio-proc/src/classify.rs#160](../crates/studio-proc/src/classify.rs#L160) | drive | comment |
| [crates/studio-proc/src/classify.rs#163](../crates/studio-proc/src/classify.rs#L163) | drive | default? |
| [crates/studio-proc/src/classify.rs#201](../crates/studio-proc/src/classify.rs#L201) | drive | test |
| [crates/studio-proc/src/classify.rs#202](../crates/studio-proc/src/classify.rs#L202) | drive | test |
| [crates/studio-proc/src/classify.rs#209](../crates/studio-proc/src/classify.rs#L209) | drive | test |
| [crates/studio-proc/src/classify.rs#210](../crates/studio-proc/src/classify.rs#L210) | drive | test |
| [crates/studio-proc/src/classify.rs#215](../crates/studio-proc/src/classify.rs#L215) | drive | test |
| [crates/studio-proc/src/classify.rs#219](../crates/studio-proc/src/classify.rs#L219) | drive | test |
| [crates/studio-proc/src/classify.rs#225](../crates/studio-proc/src/classify.rs#L225) | drive | test |
| [crates/studio-proc/src/classify.rs#226](../crates/studio-proc/src/classify.rs#L226) | drive | test |
| [crates/studio-proc/src/classify.rs#234](../crates/studio-proc/src/classify.rs#L234) | drive, profile | test |
| [crates/studio-proc/src/classify.rs#241](../crates/studio-proc/src/classify.rs#L241) | drive | test |
| [crates/studio-proc/src/classify.rs#242](../crates/studio-proc/src/classify.rs#L242) | drive | test |
| [crates/studio-proc/src/classify.rs#249](../crates/studio-proc/src/classify.rs#L249) | drive | test |
| [crates/studio-proc/src/classify.rs#250](../crates/studio-proc/src/classify.rs#L250) | drive | test |
| [crates/studio-proc/src/classify.rs#258](../crates/studio-proc/src/classify.rs#L258) | drive | test |
| [crates/studio-proc/src/classify.rs#265](../crates/studio-proc/src/classify.rs#L265) | drive | test |
| [crates/studio-proc/src/classify.rs#266](../crates/studio-proc/src/classify.rs#L266) | drive | test |
| [crates/studio-proc/src/classify.rs#274](../crates/studio-proc/src/classify.rs#L274) | drive | test |
| [crates/studio-proc/src/classify.rs#279](../crates/studio-proc/src/classify.rs#L279) | drive | test |
| [crates/studio-proc/src/classify.rs#288](../crates/studio-proc/src/classify.rs#L288) | drive | test |
| [crates/studio-proc/src/classify.rs#307](../crates/studio-proc/src/classify.rs#L307) | drive | test |
| [crates/studio-proc/src/classify.rs#311](../crates/studio-proc/src/classify.rs#L311) | drive | test |
| [crates/studio-proc/src/classify.rs#312](../crates/studio-proc/src/classify.rs#L312) | drive | test |
| [crates/studio-proc/src/classify.rs#316](../crates/studio-proc/src/classify.rs#L316) | drive | test |
| [crates/studio-proc/src/classify.rs#319](../crates/studio-proc/src/classify.rs#L319) | drive | test |
| [crates/studio-proc/src/classify.rs#326](../crates/studio-proc/src/classify.rs#L326) | drive | test |
| [crates/studio-proc/src/classify.rs#328](../crates/studio-proc/src/classify.rs#L328) | drive | test |
| [crates/studio-proc/src/classify.rs#331](../crates/studio-proc/src/classify.rs#L331) | drive | test |
| [crates/studio-proc/src/classify.rs#333](../crates/studio-proc/src/classify.rs#L333) | drive | test |
| [crates/studio-proc/src/classify.rs#339](../crates/studio-proc/src/classify.rs#L339) | drive | test |
| [crates/studio-proc/src/classify.rs#342](../crates/studio-proc/src/classify.rs#L342) | drive | test |
| [crates/studio-proc/src/classify.rs#350](../crates/studio-proc/src/classify.rs#L350) | drive | comment |
| [crates/studio-proc/src/classify.rs#356](../crates/studio-proc/src/classify.rs#L356) | drive | test |
| [crates/studio-proc/src/classify.rs#363](../crates/studio-proc/src/classify.rs#L363) | drive | test |
| [crates/studio-proc/src/classify.rs#367](../crates/studio-proc/src/classify.rs#L367) | drive | test |
| [crates/studio-proc/src/classify.rs#372](../crates/studio-proc/src/classify.rs#L372) | drive | test |
| [crates/studio-proc/src/classify.rs#373](../crates/studio-proc/src/classify.rs#L373) | drive | test |
| [crates/studio-proc/src/classify.rs#379](../crates/studio-proc/src/classify.rs#L379) | drive | test |
| [crates/studio-proc/src/classify.rs#380](../crates/studio-proc/src/classify.rs#L380) | drive | test |
| [crates/studio-proc/src/classify.rs#391](../crates/studio-proc/src/classify.rs#L391) | drive | test |
| [crates/studio-proc/src/classify.rs#392](../crates/studio-proc/src/classify.rs#L392) | drive | test |
| [crates/studio-proc/src/classify.rs#394](../crates/studio-proc/src/classify.rs#L394) | drive | test |
| [crates/studio-proc/src/classify.rs#395](../crates/studio-proc/src/classify.rs#L395) | drive | test |
| [crates/studio-proc/src/classify.rs#397](../crates/studio-proc/src/classify.rs#L397) | drive | test |
| [crates/studio-proc/src/config.rs#30](../crates/studio-proc/src/config.rs#L30) | localhost, port | comment |
| [crates/studio-proc/src/config.rs#31](../crates/studio-proc/src/config.rs#L31) | port | comment |
| [crates/studio-proc/src/config.rs#78](../crates/studio-proc/src/config.rs#L78) | port | default? |
| [crates/studio-proc/src/config.rs#105](../crates/studio-proc/src/config.rs#L105) | port | comment |
| [crates/studio-proc/src/config.rs#108](../crates/studio-proc/src/config.rs#L108) | port | comment |
| [crates/studio-proc/src/config.rs#110](../crates/studio-proc/src/config.rs#L110) | port | comment |
| [crates/studio-proc/src/config.rs#112](../crates/studio-proc/src/config.rs#L112) | port | comment |
| [crates/studio-proc/src/config.rs#196](../crates/studio-proc/src/config.rs#L196) | port | comment |
| [crates/studio-proc/src/config.rs#259](../crates/studio-proc/src/config.rs#L259) | loopback, port | comment |
| [crates/studio-proc/src/config.rs#268](../crates/studio-proc/src/config.rs#L268) | localhost, port | comment |
| [crates/studio-proc/src/config.rs#296](../crates/studio-proc/src/config.rs#L296) | loopback, port | test |
| [crates/studio-proc/src/config.rs#297](../crates/studio-proc/src/config.rs#L297) | loopback, port | test |
| [crates/studio-proc/src/config.rs#298](../crates/studio-proc/src/config.rs#L298) | localhost, port | test |
| [crates/studio-proc/src/config.rs#299](../crates/studio-proc/src/config.rs#L299) | port | test |
| [crates/studio-proc/src/config.rs#300](../crates/studio-proc/src/config.rs#L300) | localhost, port | test |
| [crates/studio-proc/src/config.rs#302](../crates/studio-proc/src/config.rs#L302) | localhost | test |
| [crates/studio-proc/src/config.rs#313](../crates/studio-proc/src/config.rs#L313) | drive | test |
| [crates/studio-proc/src/config.rs#314](../crates/studio-proc/src/config.rs#L314) | port | test |
| [crates/studio-proc/src/config.rs#315](../crates/studio-proc/src/config.rs#L315) | port | test |
| [crates/studio-proc/src/config.rs#317](../crates/studio-proc/src/config.rs#L317) | port | test |
| [crates/studio-proc/src/config.rs#318](../crates/studio-proc/src/config.rs#L318) | port | test |
| [crates/studio-proc/src/config.rs#333](../crates/studio-proc/src/config.rs#L333) | port | comment |
| [crates/studio-proc/src/config.rs#334](../crates/studio-proc/src/config.rs#L334) | port | test |
| [crates/studio-proc/src/config.rs#359](../crates/studio-proc/src/config.rs#L359) | drive | test |
| [crates/studio-proc/src/config.rs#384](../crates/studio-proc/src/config.rs#L384) | drive | test |
| [crates/studio-proc/src/config.rs#397](../crates/studio-proc/src/config.rs#L397) | port | test |
| [crates/studio-proc/src/config.rs#404](../crates/studio-proc/src/config.rs#L404) | port | test |
| [crates/studio-proc/src/config.rs#416](../crates/studio-proc/src/config.rs#L416) | loopback, port | test |
| [crates/studio-proc/src/config.rs#420](../crates/studio-proc/src/config.rs#L420) | port | test |
| [crates/studio-proc/src/inventory.rs#289](../crates/studio-proc/src/inventory.rs#L289) | drive, loopback | test |
| [crates/studio-proc/src/inventory.rs#295](../crates/studio-proc/src/inventory.rs#L295) | loopback | test |
| [crates/studio-proc/src/inventory.rs#311](../crates/studio-proc/src/inventory.rs#L311) | drive | test |
| [crates/studio-proc/src/lib.rs#15](../crates/studio-proc/src/lib.rs#L15) | port | comment |
| [crates/studio-proc/src/manager.rs#462](../crates/studio-proc/src/manager.rs#L462) | drive | test |
| [crates/studio-proc/src/ports.rs#1](../crates/studio-proc/src/ports.rs#L1) | port | comment |
| [crates/studio-proc/src/ports.rs#135](../crates/studio-proc/src/ports.rs#L135) | port | test |
| [crates/studio-proc/src/ports.rs#139](../crates/studio-proc/src/ports.rs#L139) | port | test |
| [crates/studio-proc/src/ports.rs#148](../crates/studio-proc/src/ports.rs#L148) | port | test |
| [crates/studio-proc/src/ports.rs#149](../crates/studio-proc/src/ports.rs#L149) | port | test |
| [crates/studio-proc/src/ports.rs#155](../crates/studio-proc/src/ports.rs#L155) | port | test |
| [crates/studio-proc/src/ports.rs#159](../crates/studio-proc/src/ports.rs#L159) | port | test |
| [crates/studio-proc/src/ports.rs#169](../crates/studio-proc/src/ports.rs#L169) | port | test |
| [crates/studio-proc/src/ports.rs#177](../crates/studio-proc/src/ports.rs#L177) | port | test |
| [crates/studio-proc/src/tools.rs#299](../crates/studio-proc/src/tools.rs#L299) | loopback | test |
| [crates/studio-proc/src/watchdog.rs#244](../crates/studio-proc/src/watchdog.rs#L244) | loopback | test |
| [crates/studio-proc/tests/common/mod.rs#42](../crates/studio-proc/tests/common/mod.rs#L42) | loopback | comment |
| [crates/studio-proc/tests/common/mod.rs#50](../crates/studio-proc/tests/common/mod.rs#L50) | loopback | test |
| [crates/studio-proc/tests/job_tree_orphans.rs#24](../crates/studio-proc/tests/job_tree_orphans.rs#L24) | loopback | test |
| [crates/studio-proc/tests/ports_test.rs#1](../crates/studio-proc/tests/ports_test.rs#L1) | port | comment |
| [crates/studio-proc/tests/ports_test.rs#15](../crates/studio-proc/tests/ports_test.rs#L15) | loopback | test |
| [crates/studio-proc/tests/ports_test.rs#21](../crates/studio-proc/tests/ports_test.rs#L21) | loopback, port | test |
| [crates/studio-proc/tests/ports_test.rs#48](../crates/studio-proc/tests/ports_test.rs#L48) | loopback | test |
| [crates/studio-proc/tests/ports_test.rs#52](../crates/studio-proc/tests/ports_test.rs#L52) | port | comment |
| [crates/studio-proc/tests/ports_test.rs#63](../crates/studio-proc/tests/ports_test.rs#L63) | loopback | test |
| [crates/studio-proc/tests/ports_test.rs#69](../crates/studio-proc/tests/ports_test.rs#L69) | loopback, port | test |
| [crates/studio-queue/src/item.rs#285](../crates/studio-queue/src/item.rs#L285) | drive | test |
| [crates/studio-queue/src/item.rs#290](../crates/studio-queue/src/item.rs#L290) | drive | test |
| [crates/studio-queue/src/item.rs#301](../crates/studio-queue/src/item.rs#L301) | drive | test |
| [crates/studio-theme/src/templates.rs#182](../crates/studio-theme/src/templates.rs#L182) | profile | comment |
| [crates/studio-ui/src/create.rs#3](../crates/studio-ui/src/create.rs#L3) | drive | comment |
| [crates/studio-ui/src/health.rs#72](../crates/studio-ui/src/health.rs#L72) | drive | test |
| [crates/studio-ui/src/lib.rs#1128](../crates/studio-ui/src/lib.rs#L1128) | profile | comment |
| [crates/studio-ui/src/queue.rs#3](../crates/studio-ui/src/queue.rs#L3) | drive | comment |
| [crates/studio-ui/src/results.rs#3](../crates/studio-ui/src/results.rs#L3) | drive | comment |
| [crates/studio-ui/src/results.rs#111](../crates/studio-ui/src/results.rs#L111) | drive | test |
| [crates/studio-ui/src/results.rs#157](../crates/studio-ui/src/results.rs#L157) | drive | test |
| [crates/studio-ui/src/results.rs#170](../crates/studio-ui/src/results.rs#L170) | drive | test |
| [crates/studio-ui/src/results.rs#177](../crates/studio-ui/src/results.rs#L177) | drive | test |
| [crates/studio-ui/src/settings.rs#3](../crates/studio-ui/src/settings.rs#L3) | drive | comment |
| [crates/studio-ui/tests/ui.rs#2061](../crates/studio-ui/tests/ui.rs#L2061) | drive | test |
