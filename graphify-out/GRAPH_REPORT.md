# Graph Report - llmquota  (2026-12-26)

## Corpus Check
- 204 files · ~425,182 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 16 file(s) not represented in the graph (top: (none) 6, .cmd 3, .ico 2)

## Summary
- 3619 nodes · 8763 edges · 176 communities (159 shown, 17 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 645 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `47984025`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- unit.test.ts
- ProviderScraper contract
- provider_card.rs
- RawBucket
- normalize.ts
- registry.ts
- server/index.ts
- settings_menu.rs
- Tp
- gemini.ts
- kimi.ts
- Provider
- cursor.ts
- base.ts
- LLMQuota Native Rust and egui Desktop Client (llmquota-egui)
- ProviderCard.tsx
- claude.ts
- Dashboard.tsx
- lib/pulse.ts
- model.rs
- QuotaStateFile
- text-render.ts
- mock-generator.ts
- unavailableBucket
- app.rs
- theme.rs
- scraper/index.ts
- collect.ts
- pulse_widget.rs
- pulse.rs
- windows.ts
- Metered next_pick eligibility via usableBackup (backup_enabled + funded); pure meter-only accounts stay eligible
- ProviderCard
- 20 Intentionally Scraperless Cards
- chatgpt.ts
- UsageTracker
- spec.ts
- LLMQuota by Threadbull: local-only fuel gauge for LLM subscriptions for humans and agents
- Express API server app
- compilerOptions
- steps
- Canonical info_only semantics: infoBucket, INFO chip, priority 1000, excluded from plan/nextPick/backup/summary/alerts/cooldowns
- SortMode
- catalogs.ts
- gemini-login.ts
- index-BR422-Z7.js
- service.rs
- status.ts
- ep
- windsurf.ts
- At
- scripts
- source.ts
- agent-smoke.mjs
- u
- hasRoutingHeadroom
- src/scraper/providers/cursor.ts pure mappers (parseCursorPeriodUsage, parseCursorUsageSummary) and scrapeCursor over httpJsonMeta
- src/scraper/providers/ollama-cloud.ts pure parseOllamaBalance(payload, nowMs), normalizeOllamaHost(host) and scrapeOllamaCloud(deps)
- client.rs
- Card JSON specification: identity, url (console) vs website (footer), palette names, order, usage, agent
- Version 0.13.0 highlights (security hardening, derived alerts, 27 scraper cards, info_only/reset_unknown)
- Qa
- StatusKind
- service.mjs
- loadRegistry (cached card loader)
- hh
- OpenRouter Card (hidden template, LLM router)
- Claude Card (Anthropic, id=anthropic)
- Perplexity Card (hidden, remaining-only INFO rows)
- Work-Package Contracts WP-00 through WP-09
- zod
- generateMockState
- ollama-cloud.ts
- Verification matrix by change area (typecheck, ui:build, scrape:mock --out, cards:check, npm test, native gates)
- Prebuilt dashboard HTML entry shell (dark theme, #root mount point)
- dist-ui Favicon SVG (Cyan Wave and Pulse Line)
- Card order modes (A-Z, Most available, Most underutilized, Use it or lose it, Custom drag order in localStorage)
- OpenCode Go Scraper (scrapeOpenCodeZen)
- draw_sparkline
- package.json
- gateBlockedPlanWindows
- local-usage.ts
- Kimi Card (Moonshot AI, shown by default)
- Tracked cards master credential and endpoint matrix
- src/scraper/providers/llama-cpp.ts pure parseLlamaPromMetrics(text), buildLlamaRuntimeInfo(input) and scrapeLlamaCpp(deps)
- strictNumber
- Grok xai-weekly/monthly creditUsagePercent, xai-prepaid (backup_enabled unset), cli-chat-proxy host only and xAI AUP minutes cadence
- Phased roadmap Phases 0-4 and per-scraper definition of done (fake-token fixtures, shown:false until live verified)
- infoBucket Shared Builder
- main
- estimate_card_height
- build-native.mjs
- time.ts
- vm
- Trae Entitlements Scraper Module (src/scraper/providers/trae.ts)
- httpJsonMeta Single-Attempt HTTP Metadata Helper
- Empty Wallet as unavailableBucket Rather Than $0 Metered Row
- metered_headline
- service.mjs Lean Windows Scraper and API Launcher
- CapacityBar.tsx
- Ollama Cloud Card (hidden template)
- Sequential Subagent-Driven Development (No Parallel Implementers)
- spawn_worker
- Shared Spend TTL Memo (src/scraper/providers/ttl-cache.ts, memoTtl)
- lc
- info_only Bucket Flag
- prefs.rs
- normalizeProviders Per-account Normalization and Ranking
- Qh
- quota.ts
- trae.ts
- Trae Card (ByteDance, hidden; enterprise seats unsupported)
- Windsurf Card (Codeium / Devin, hidden)
- Gp
- classify_quota_response
- run_loop
- clamp_popup_pos
- ze
- Gemini App Consumer Web Card (shown=false)
- llmquota Rust server rewrite plan
- Hyperbolic Card (prepaid credits in native units, shown=false)
- OpenCode Zen Card (hidden, OpenCode Go subscription; PAYG Zen balance unread)
- Grok Card (xAI consumer subscription, distinct from developer api.x.ai credits, hidden)
- DeepInfra Card
- scrapeWindsurf
- ar
- jf
- Cursor Card (Anysphere, shown=false)
- Novita GET /openapi/v1/billing/balance/detail (1/10000 USD units)
- Z.ai Card (GLM Coding Plan, hidden)
- vite
- PulseSparkline
- parseGrokBilling
- scrapeAccount
- Fireworks 30-day Spend INFO Window (kind=other, display=note)
- Qwen Card (Alibaba Cloud ModelStudio, hidden)
- Staged llmquota-egui Release Binary Artifact in bin/
- ref_node_path
- run-service.sh
- gemini-app.ts
- bandFor
- Mistral Card (hidden template, Le Chat / Codestral)
- Two-Ledger Design (Live SDD Progress vs Tracked Manifest)
- top_models
- Cohere Hidden Template Card
- Nebius AI Studio Card (hidden template, prepaid balance)
- Replicate Card (hidden, metered per-second billing)
- SambaNova Card (hidden, cloud credits)
- SiliconFlow Card (hidden, CN/international credit balance)
- Vertex AI Card (hidden, per-project per-region quotas)
- Gemini via Agy harness reported once per linked Google account with provider gemini and harness agy
- zu
- scraper/alerts.ts
- wm
- Sp
- ERNIE / Baidu Qianfan Hidden Template Card
- Cerebras Hidden Template Card
- GitHub Copilot Card (gh api copilot_internal/user, shown=false)
- Tencent Hunyuan Hidden Template Card
- Lambda Labs Hidden Template Card
- Card density toggle (comfortable up to 4 per row vs compact ~210px) persisted in localStorage
- llmquota-egui
- zp
- Milestones
- Review Focus
- readJson
- Parity test strategy
- credentials.ts
- isTraeEnterpriseJwt
- tc
- processAlerts (daemon notifier)
- CardWindowSchema
- d

## God Nodes (most connected - your core abstractions)
1. `Tp()` - 271 edges
2. `Dashboard()` - 67 edges
3. `strictNumber()` - 53 edges
4. `u()` - 51 edges
5. `unavailableBucket()` - 50 edges
6. `LlmQuotaApp` - 46 edges
7. `ep()` - 40 edges
8. `RawBucket` - 38 edges
9. `planWindowBucket()` - 38 edges
10. `roundPct()` - 37 edges

## Surprising Connections (you probably didn't know these)
- `renderText Human-readable CLI Report Renderer` --semantically_similar_to--> `draw_window_row()`  [INFERRED] [semantically similar]
  src/agent/cli.ts → native/egui/src/provider_card.rs
- `6. Porting the existing unit tests` --references--> `UsageTracker`  [INFERRED]
  docs/superpowers/specs/2026-12-26-rust-server-port-design.md → src/scraper/usage/local-usage.ts
- `status_kind()` --semantically_similar_to--> `normalizeProviders Per-account Normalization and Ranking`  [INFERRED] [semantically similar]
  native/egui/src/model.rs → src/agent/normalize.ts
- `pool_order_rank()` --semantically_similar_to--> `normalizeProviders Per-account Normalization and Ranking`  [INFERRED] [semantically similar]
  native/egui/src/model.rs → src/agent/normalize.ts
- `build_groups()` --semantically_similar_to--> `normalizeProviders Per-account Normalization and Ranking`  [INFERRED] [semantically similar]
  native/egui/src/model.rs → src/agent/normalize.ts

## Import Cycles
- None detected.

## Hyperedges (group relationships)
- **Card specification CRUD between UI and API** — card_list_card_list, card_editor_card_editor, src_server_index_endpoint_get_cards, src_server_index_endpoint_put_card, src_server_index_endpoint_delete_card [EXTRACTED 0.95]
- **Local token log tracking, rollups and pulse pipeline** — src_scraper_usage_local_usage_usagetracker, src_scraper_usage_local_usage_rollup, src_scraper_usage_pulse_build_usage_pulse, src_scraper_usage_build_build_provider_models [EXTRACTED 0.95]
- **Shared state validation and summary derivation** — src_server_index_read_state, src_types_state_schema, src_server_index_build_response, src_server_summary_summarize_state, src_server_text_render_render_quota_text [EXTRACTED 0.95]
- **Enrich -> Account Headroom Gate -> Routing Sort Pipeline** — src_scraper_calculator_enrich_bucket, src_lib_availability_gate_blocked_plan_windows, src_lib_status_sort_by_routing_priority, src_scraper_collect_finalize_buckets, src_scraper_mock_generator_generate_mock_state [EXTRACTED 1.00]
- **Card Registry Shipped/User Overlay Write Model** — src_cards_registry_load_registry, src_cards_registry_card_dirs, src_cards_registry_writable_card_dir, src_cards_registry_save_card, src_cards_registry_delete_card, src_cards_spec_card_spec_schema [EXTRACTED 1.00]
- **Pure Active Alert Derivation With Edge-Fired Notification State** — src_lib_alerts_compute_active_alerts, src_lib_alerts_plan_alert_notifications, src_lib_alerts_diff_alert_arrivals, src_scraper_alerts_process_alerts [EXTRACTED 1.00]
- **Shared Next-Pick Routing Selection Rules** — src_lib_recommend_recommended_next, src_lib_availability_next_pick_eligible, src_lib_status_pick_top_recommendation, src_lib_availability_account_has_headroom [EXTRACTED 1.00]
- **Agent CLI Load, Refresh, Normalize and Render Pipeline** — src_agent_cli_main, src_agent_source_load_state, src_agent_source_read_state, src_agent_source_do_refresh, src_agent_normalize_query_state, src_agent_normalize_list_state, src_agent_cli_render_text [EXTRACTED 1.00]
- **Browser alert notification pipeline** — src_ui_components_dashboard_dashboard, src_ui_lib_notify_seen_alert_storage, src_ui_lib_notify_ensure_notify_permission, src_ui_lib_notify_notify_alert_arrivals [EXTRACTED 1.00]
- **Local API write protection chain** — src_server_index_express_app, src_server_auth_host_guard, src_server_auth_origin_guard, src_server_auth_require_write_token, src_server_auth_refreshratelimiter [EXTRACTED 1.00]
- **Drag reorder and localStorage order persistence** — src_ui_components_dashboard_dashboard, card_order_card_key, card_order_move_key, card_order_local_storage_persistence [EXTRACTED 1.00]
- **Portal-based dropdown menus** — hamburger_menu_hamburger_menu, src_ui_components_dashboard_global_menu, provider_card_card_menu [EXTRACTED 1.00]
- **LLMQuota Dashboard UI Sections Depicted in Documentation Screenshot** — docs_images_dashboard_png, docs_images_dashboard_status_summary_panels, docs_images_dashboard_next_pick_banner, docs_images_dashboard_provider_cards, docs_images_dashboard_status_legend, llmquota_wave_logo_concept [EXTRACTED 1.00]
- **Cards Visible by Default (shown omitted)** — config_cards_anthropic_card, config_cards_deepinfra_card, config_cards_deepseek_card, config_cards_gemini_card [EXTRACTED 1.00]
- **LLMQuota Favicon Brand Asset Family Across public and dist-ui** — dist_ui_favicon_16x16_png, dist_ui_favicon_32x32_png, dist_ui_favicon_64x64_png, dist_ui_favicon_svg, public_favicon_16x16_png, public_favicon_32x32_png, public_favicon_64x64_png, public_favicon_svg, llmquota_wave_logo_concept [EXTRACTED 1.00]
- **5-hour Rolling Window plus 168-hour Weekly Periodic Window Pattern** — config_cards_anthropic_5h_window, config_cards_anthropic_weekly_window, config_cards_minimax_5h_window, config_cards_minimax_weekly_window, config_cards_gemini_app_5h_window, config_cards_gemini_app_weekly_window [EXTRACTED 1.00]
- **Hidden Template Cards (shown=false, excluded from dashboard grid and scrapers by default)** — config_cards_azure_openai_card, config_cards_baidu_card, config_cards_bedrock_card, config_cards_cerebras_card, config_cards_chutes_card, config_cards_cohere_card, config_cards_cursor_card, config_cards_fireworks_card, config_cards_gemini_app_card, config_cards_github_copilot_card, config_cards_google_card, config_cards_groq_card, config_cards_huggingface_card, config_cards_hunyuan_card, config_cards_hyperbolic_card, config_cards_kiro_card, config_cards_lambda_card, config_cards_llama_cpp_card, config_cards_lmstudio_card, config_cards_minimax_card [EXTRACTED 1.00]
- **Hidden Card Templates (shown: false)** — config_cards_mistral_card, config_cards_nebius_card, config_cards_novita_card, config_cards_ollama_cloud_card, config_cards_ollama_card, config_cards_opencode_zen_card, config_cards_openrouter_card, config_cards_perplexity_card, config_cards_qwen_card, config_cards_replicate_card, config_cards_requesty_card, config_cards_sambanova_card, config_cards_siliconflow_card, config_cards_together_card, config_cards_trae_card, config_cards_vercel_ai_card, config_cards_vertex_card, config_cards_volcengine_card, config_cards_windsurf_card, config_cards_xai_card, config_cards_zai_card [EXTRACTED 1.00]
- **Evidence-Based Refusal to Scrape Unverifiable Quota Sources** — rs_design_honest_endpoint_bar, rs_design_no_cookie_or_signing, rs_design_bedrock_cost_explorer, rs_design_chutes_untyped, rs_design_siliconflow_retired_decision [EXTRACTED 1.00]
- **Phase 0 shared cross-layer scraper contracts (info_only, reset_unknown, optional placeholders, usableBackup)** — sp_phase0_optional, sp_phase0_info_only, sp_phase0_reset_unknown, sp_phase0_usable_backup, doc_dash_info_only, doc_dash_reset_unknown, doc_dash_gate_blocked [EXTRACTED 1.00]
- **Shared 17 Global Constraints across all six scraper implementation plans** — plan_cursor_constraints, plan_gemini_app_constraints, plan_grok_constraints, plan_kiro_constraints, plan_llama_cpp_constraints, plan_ollama_cloud_constraints [EXTRACTED 1.00]
- **Three distinct non-overlapping Google provider cards** — doc_cards_three_google, docs_setup_antigravity, docs_setup_gemini_app_cookie, sp_gemini_research [EXTRACTED 1.00]
- **Optional INFO Note-only Windows (kind=other, tier=metered, display=note, optional=true)** — config_cards_fireworks_spend_window, config_cards_huggingface_spend_window, config_cards_llama_cpp_runtime_window [EXTRACTED 1.00]
- **Display-note INFO Windows (no percent bars)** — config_cards_perplexity_pro_window, config_cards_perplexity_research_window, config_cards_perplexity_labs_window, config_cards_perplexity_agentic_window, config_cards_together_spend_window [EXTRACTED 1.00]
- **info_only Non-Routing Row Pipeline (Builder to Providers)** — foundation_plan_info_bucket, foundation_plan_info_only_field, perplexity_plan_query_info_rows, rs_spend_plan_spend_only_info_rule, trae_plan_unlimited_pack_info [EXTRACTED 1.00]
- **Local CLI Log Incremental Tracking and Header Pulse Pipeline** — docs_usage_doc_local_cli_logs, docs_usage_doc_usage_tracker, docs_usage_doc_header_token_pulse, docs_usage_doc_model_attribution, docs_usage_doc_pulse_refresh_cadence [EXTRACTED 1.00]
- **Claude and Kimi shared locked OAuth refresh** — src_scraper_providers_claude_oauth_refresh_spec, src_scraper_providers_kimi_oauth_refresh_spec, src_scraper_providers_claude_get_oauth_token, src_scraper_providers_credentials_refresh_oauth_token, src_scraper_providers_credentials_with_file_lock, src_scraper_providers_credentials_write_json_atomic [EXTRACTED 1.00]
- **Metered Currency-denominated Balance/Spend Windows** — config_cards_anthropic_backup_window, config_cards_cursor_credits_window, config_cards_deepinfra_spend_window, config_cards_deepseek_balance_window, config_cards_hyperbolic_balance_window, config_cards_kiro_overage_window [EXTRACTED 1.00]
- **Metered Currency Windows** — config_cards_moonshot_kimi_backup_window, config_cards_novita_balance_window, config_cards_ollama_cloud_purchased_window, config_cards_openai_chatgpt_backup_window, config_cards_vercel_ai_balance_window, config_cards_windsurf_overage_window, config_cards_xai_prepaid_window [EXTRACTED 1.00]
- **Native Clients Mirroring src/lib Domain Rules and Test Fixture** — egui_plan_model_rs, imgui_plan_domain_rule_parity, native_egui_readme_mirror_convention, egui_plan_shared_test_fixture [EXTRACTED 1.00]
- **Native Egui CI Build, Test, and Staged Binary Release Pipeline** — github_workflows_native_egui_ci_workflow, github_workflows_native_egui_multi_os_matrix, github_workflows_native_egui_unit_test_step, github_workflows_native_egui_bin_artifact [EXTRACTED 1.00]
- **Native Client Loopback Token and Network Security Model** — egui_plan_loopback_base_url_validation, egui_plan_session_token_refresh, imgui_plan_loopback_security, native_egui_readme_loopback_security, native_egui_readme_lazy_bearer_writes [EXTRACTED 1.00]
- **Cargo Release Build, npm native:build and bin/ Staging Pipeline** — package_npm_scripts, scripts_build_native_script, scripts_build_native_find_cargo, native_egui_cargo_llmquota_egui, native_egui_src_main_main [EXTRACTED 1.00]
- **Native Client Repo Discovery and Detached Service Auto-start** — native_egui_src_main_main, native_egui_src_service_find_repo_root, native_egui_src_client_run_loop, native_egui_src_service_should_spawn, native_egui_src_service_spawn_service_detached, scripts_service_mjs_lean_launcher [EXTRACTED 1.00]
- **Native UI-Worker Channel and Polling Loop** — native_egui_src_app_llmquotaapp, native_egui_src_client_command_enum, native_egui_src_client_workerevent_enum, native_egui_src_client_spawn_worker, native_egui_src_client_run_loop [EXTRACTED 1.00]
- **Optional Windows (optional: true)** — config_cards_openai_chatgpt_5h_window, config_cards_ollama_cloud_monthly_window, config_cards_ollama_cloud_session_window, config_cards_ollama_cloud_weekly_window, config_cards_ollama_cloud_purchased_window, config_cards_opencode_zen_5h_window, config_cards_opencode_zen_weekly_window, config_cards_opencode_zen_monthly_window, config_cards_perplexity_pro_window, config_cards_perplexity_research_window, config_cards_perplexity_labs_window, config_cards_perplexity_agentic_window, config_cards_together_spend_window, config_cards_trae_usage_window, config_cards_vercel_ai_5h_window, config_cards_windsurf_daily_window, config_cards_windsurf_weekly_window, config_cards_windsurf_monthly_credits_window, config_cards_windsurf_overage_window, config_cards_xai_weekly_window, config_cards_xai_monthly_window, config_cards_xai_prepaid_window [EXTRACTED 1.00]
- **Periodic Fixed Tier Windows** — config_cards_moonshot_kimi_weekly_window, config_cards_moonshot_kimi_monthly_window, config_cards_openai_chatgpt_weekly_window, config_cards_ollama_cloud_monthly_window, config_cards_ollama_cloud_session_window, config_cards_ollama_cloud_weekly_window, config_cards_opencode_zen_weekly_window, config_cards_opencode_zen_monthly_window, config_cards_trae_usage_window, config_cards_vercel_ai_5h_window, config_cards_windsurf_daily_window, config_cards_windsurf_weekly_window, config_cards_windsurf_monthly_credits_window, config_cards_xai_weekly_window, config_cards_xai_monthly_window [EXTRACTED 1.00]
- **ProviderCard display-driven row rendering** — provider_card_provider_card, provider_card_window_row, provider_card_percent_body, provider_card_currency_body, provider_card_metered_line, src_ui_lib_specs_display_of [EXTRACTED 1.00]
- **Usage Pulse Selection, Aggregation and Stacked Bar Rendering Pipeline** — native_egui_src_pulse_select_pulse_view, native_egui_src_pulse_build_pulse_view, native_egui_src_pulse_bar_segment_heights, native_egui_src_pulse_widget_draw_sparkline, native_egui_src_pulse_widget_paint_stacked_bars [EXTRACTED 1.00]
- **Provider scrapers emit RawBucket via shared builders for calculator enrichment** — src_scraper_providers_base_provider_scraper, src_scraper_providers_base_raw_bucket, src_scraper_providers_base_plan_window_bucket, src_scraper_providers_base_metered_bucket, src_scraper_providers_base_info_bucket, src_scraper_providers_base_unavailable_bucket, src_scraper_calculator_enrich_bucket [EXTRACTED 1.00]
- **Remaining Scrapers Four-Plan Linear Series and Shared Helpers** — rs_index_plan_series_order, rs_balances_plan_rs_test_helpers, rs_balances_plan_describe_http_failure, rs_spend_plan_ttl_cache, rs_audit_plan_scraperless_audit_test [EXTRACTED 1.00]
- **Superpowers SDD Orchestration Control Plane (Ledger, Reserved Tasks, Sequential Loop)** — ledger_two_ledgers, ledger_sdd_progress_file, ledger_reserved_task_numbers, ledger_sequential_sdd, ledger_work_package_contracts [EXTRACTED 1.00]
- **TTL-memoized info_only spend scrapers using describeHttpFailure** — src_scraper_providers_fireworks_scrape_fireworks, src_scraper_providers_huggingface_scrape_hugging_face, src_scraper_providers_together_scrape_together, src_scraper_providers_base_info_bucket, src_scraper_providers_ttl_cache_memo_ttl, src_scraper_providers_failure_reason_describe_http_failure [EXTRACTED 1.00]
- **Atomic state.json Write and Rename-tolerant Read Protocol** — src_atomic_write_write_json, src_atomic_write_with_state_file_lock, src_agent_source_read_state, src_agent_source_do_refresh, native_egui_src_client_do_refresh_card [INFERRED 0.80]
- **Mirrored Dashboard Status, Visibility, Sort and Next-pick Rules Across Rust and Agent Layers** — native_egui_src_model_build_groups, native_egui_src_model_sort_groups, native_egui_src_model_status_kind, src_agent_normalize_normalize_providers, src_agent_normalize_recommended_next, src_agent_normalize_active_alerts [INFERRED 0.85]
- **Daemon Pulse Scheduler and Locked State Merge** — src_scraper_index_start_pulse_loop, src_scraper_index_merge_pulse_into_disk_state, src_scraper_index_resolve_output_path, src_lib_pulse_pulse_key_of, src_lib_pulse_pulse_ranges [INFERRED 0.85]
- **Cursor scraper specification-to-implementation delivery chain** — sp_cursor_research, plan_cursor_goal, plan_cursor_module, plan_cursor_card, docs_setup_cursor_auth, docs_setup_cursor_mapping [INFERRED 0.85]
- **Gemini App consumer web scraper specification-to-implementation delivery chain** — sp_gemini_research, plan_gemini_app_goal, plan_gemini_app_module, plan_gemini_app_new_card, docs_setup_gemini_app_cookie, docs_setup_gemini_app_pools [INFERRED 0.85]
- **Grok consumer billing scraper specification-to-implementation delivery chain** — sp_grok_research, plan_grok_goal, plan_grok_module, plan_grok_card, docs_setup_grok_auth, docs_setup_grok_mapping [INFERRED 0.85]
- **Kiro API-key scraper specification-to-implementation delivery chain** — sp_kiro_research, plan_kiro_goal, plan_kiro_module, plan_kiro_card, docs_setup_kiro_api, docs_setup_kiro_mapping [INFERRED 0.85]
- **llama.cpp runtime info scraper specification-to-implementation delivery chain** — sp_llama_research, plan_llama_cpp_goal, plan_llama_cpp_module, plan_llama_cpp_card, docs_setup_llama_info_row, docs_setup_llama_endpoints [INFERRED 0.85]
- **Ollama Cloud balance scraper specification-to-implementation delivery chain** — sp_ollama_research, plan_ollama_cloud_goal, plan_ollama_cloud_module, plan_ollama_cloud_new_card, docs_setup_ollama_auth, docs_setup_ollama_mapping [INFERRED 0.85]
- **Per-card polling and slice merge** — src_ui_components_dashboard_dashboard, src_ui_components_dashboard_merge_provider_slice, src_ui_lib_api_fetch_quota_state, src_ui_lib_api_quotastateresponse [INFERRED 0.85]
- **Raw text fetch scrapers bypassing httpJsonMeta JSON parsing** — src_scraper_providers_gemini_app_scrape_gemini_app, src_scraper_providers_perplexity_scrape_perplexity, src_scraper_providers_llama_cpp_scrape_llama_cpp [INFERRED 0.85]
- **Cross-platform Scraper and API Pair Supervision Contract** — scripts_service_mjs_lean_launcher, scripts_run_service_sh_launcher, scripts_register_startup_task_scheduled_task, scripts_service_mjs_port_served, src_atomic_write_with_state_file_lock [INFERRED 0.85]
- **Cards Tracking Local Token Log Usage** — config_cards_moonshot_card, config_cards_openai_card, config_cards_qwen_card, config_cards_ollama_card [INFERRED 0.85]
- **Zero-balance metered rows suppressed or flagged to protect next_pick** — src_scraper_providers_hyperbolic_scrape_hyperbolic, src_scraper_providers_novita_scrape_novita, src_scraper_providers_openrouter_scrape_open_router, src_scraper_providers_base_unavailable_bucket, src_scraper_providers_base_metered_bucket [INFERRED 0.85]
- **Declared Window Reconciliation & Optional Window Contract** — src_cards_spec_cardwindowschema, src_scraper_cards_reconcile_card_windows, src_scraper_cards_synthesize_unavailable, src_scraper_collect_scrape_one_card [INFERRED 0.90]
- **Core daemon-to-clients state pipeline contract** — doc_arch_data_flow, doc_arch_state_contract, agents_system_snapshot, doc_api_quota_state, doc_agent_resolution_order, doc_dash_summarize_state [INFERRED 0.90]

## Communities (176 total, 17 thin omitted)

### Community 0 - "unit.test.ts"
Cohesion: 0.02
Nodes (65): M3. Scraper engine, classifyRisk(), computeWasteScore(), enrichBucket(), finalizeBuckets(), ARGS, CursorCallRecord, expState() (+57 more)

### Community 1 - "ProviderScraper contract"
Cohesion: 0.06
Nodes (102): isCriticalRow / isHighRow, formatDuration, formatResetLabel (reset_unknown guard), resetSeconds (resets_at precedence), rankUtilization (elapsed% - used%), classifyRisk, computeWasteScore, enrichBucket (+94 more)

### Community 2 - "provider_card.rs"
Cohesion: 0.05
Nodes (73): countdown_kind(), CountdownKind, Expired, Normal, Urgent, display_formatting_marker_and_renewal_helpers(), fmt_pct(), fmt_tokens() (+65 more)

### Community 3 - "RawBucket"
Cohesion: 0.08
Nodes (57): OneCardScrape, accountModelSuffix(), keyAccountName(), keyedAccounts(), meteredBucket(), RawBucket, roundMoney(), CursorQuotaCacheEntry (+49 more)

### Community 4 - "normalize.ts"
Cohesion: 0.06
Nodes (60): accountMatchesQuery(), activeAlerts(), AgentBucket, AgentModelUsage, AgentProviderModels, AgentTokenTally, buildMeta(), compactTally() (+52 more)

### Community 5 - "registry.ts"
Cohesion: 0.11
Nodes (27): matchByProvider(), aliasMatches(), ProviderMeta, providerMeta(), providers(), CardDeleteResult, cardDirs(), CardLoadError (+19 more)

### Community 6 - "server/index.ts"
Cohesion: 0.05
Nodes (57): Crate choices, LAN mode and the security model, defaultAlertSettings, sanitizeAlertSettings, isValidPulseRefresh(), isValidPulseView(), API_TOKEN_PATH, here (+49 more)

### Community 7 - "settings_menu.rs"
Cohesion: 0.07
Nodes (39): Command UI-to-Worker Command Channel Enum, ALERT_THRESHOLD_OPTIONS, build_card_shown_body_preserves_full_valid_card_spec(), card_alert_patch(), card_menu(), card_refresh_patch(), card_refresh_state(), card_refresh_state_handles_override_null_and_quiet_schedule() (+31 more)

### Community 8 - "Tp"
Cohesion: 0.05
Nodes (59): Tp(), _a(), Ad(), Bi(), bl(), bn(), Ca(), Cf() (+51 more)

### Community 9 - "gemini.ts"
Cohesion: 0.08
Nodes (44): futureIso(), accessToken(), accountFailure(), AntigravityModelCatalog, BucketInfo, cap(), CLIENTS, codeAssistFallback() (+36 more)

### Community 10 - "kimi.ts"
Cohesion: 0.08
Nodes (40): parseNumeric(), BoosterWallet, bucket(), currentPeriod(), envWebToken(), fail, fetchKimiWebMonthly(), fetchKimiWebStats() (+32 more)

### Community 11 - "Provider"
Cohesion: 0.09
Nodes (38): MockModelSpec, MockPulseProfile, buildProviderModels, BuildInput, buildProviderModels(), EMPTY_CATALOG, usageSourceFor(), CatalogResult (+30 more)

### Community 12 - "cursor.ts"
Cohesion: 0.10
Nodes (32): decodeJwt(), HttpError, httpJsonMeta(), timestampMsFrom(), asRecord(), createCursorCaches(), CURSOR_QUOTA_CACHE_TTL_MS, CursorCaches (+24 more)

### Community 13 - "base.ts"
Cohesion: 0.08
Nodes (40): failBuckets(), httpJson(), HttpJsonResult, KeyAccount, planWindowBucket(), ProviderScraper, resetSecondsFrom(), unavailableFactory() (+32 more)

### Community 14 - "LLMQuota Native Rust and egui Desktop Client (llmquota-egui)"
Cohesion: 0.05
Nodes (49): Antigravity Per-Account Pulse Matching via cli-*.log Emails, Antigravity fetchAvailableModels Per-Account Catalog, Claude Anthropic Models API Catalog with Observed Fallback, DeepInfra Monthly Token and Spend Line (usage.monthly), DeepSeek Platform Day-Granular Token Source (DEEPSEEK_PLATFORM_TOKEN), Four Disjoint Token Kinds (Fresh Input, Output, Cache Read, Cache Write), Header Token Pulse Sparkline (60 x 15s Slots, PULSE_RANGES), Kimi Model Resolution via kimi.log Startup Lines (+41 more)

### Community 15 - "ProviderCard.tsx"
Cohesion: 0.08
Nodes (45): react, resetCreditsOf(), formatPulseRefresh(), formatPulseView(), windowFor(), windowHours(), windowLabel(), buildRows (+37 more)

### Community 16 - "claude.ts"
Cohesion: 0.07
Nodes (41): MinorMoney, parseMinorMoney(), buildBackupBucket(), buildBuckets(), buildCurlCookieConfig(), CACHE_MAX_AGE_MS, CACHE_PATH, cacheAgeMs() (+33 more)

### Community 17 - "Dashboard.tsx"
Cohesion: 0.04
Nodes (91): cardKey, localStorage order/sort/density persistence, moveKey, isFullyUnavailable(), App(), CardList(), Editing, messageOf() (+83 more)

### Community 18 - "lib/pulse.ts"
Cohesion: 0.09
Nodes (30): formatPulseSpan(), PULSE_BUCKET_MS, PULSE_BUCKETS, PULSE_DOMAIN_MS, PULSE_QUIET_AFTER_MS, PULSE_QUIET_REFRESH_SECONDS, PULSE_RANGES, PULSE_REFRESH_DEFAULT (+22 more)

### Community 19 - "model.rs"
Cohesion: 0.06
Nodes (79): AlertItem, AlertSettings, antigravity_claude_pools_sort_after_gemini_pools(), bar_elapsed_pct(), Bucket, build_card_shown_body(), build_groups(), build_groups_adds_pending_cards_for_shown_specs_without_buckets() (+71 more)

### Community 20 - "QuotaStateFile"
Cohesion: 0.08
Nodes (28): attributeProvider, reset-state script, buildResponse, GET /api/quota-state, GET /api/summary, readState, QuotaSummary, summarizeState (+20 more)

### Community 21 - "text-render.ts"
Cohesion: 0.08
Nodes (49): main(), Options, parseArgs Agent CLI Flag and Sort Parser, parseArgs(), parseSort(), pctLine(), renderText Human-readable CLI Report Renderer, renderText() (+41 more)

### Community 22 - "mock-generator.ts"
Cohesion: 0.09
Nodes (32): writeJsonAtomicWithRetry(), secondsUntilSundayUtc(), SECONDS_PER_HOUR, BucketState, cardLevel(), CardScenario, clampPct(), __dirname (+24 more)

### Community 23 - "unavailableBucket"
Cohesion: 0.14
Nodes (22): Task 3: Fixtures, infoBucket(), parseRetryAfter(), unavailableBucket(), buildLlamaRuntimeInfo(), isPlainRecord(), LlamaCppScraperDeps, llamaCppUnavailable() (+14 more)

### Community 24 - "app.rs"
Cohesion: 0.06
Nodes (41): app_version_label(), available_sort_modes(), card_matches_filter(), card_state_label(), cards_view_helpers_preserve_extra_and_compute_states(), CardStateTone, Good, ItalicMuted (+33 more)

### Community 25 - "theme.rs"
Cohesion: 0.09
Nodes (37): ACCENT_400, ACCENT_500, AMBER_300, BLUE_300, cubic_pt(), draw_density_icon(), draw_pill_chip(), draw_provider_chip() (+29 more)

### Community 26 - "scraper/index.ts"
Cohesion: 0.10
Nodes (28): withStateFileLock(), pulseKeyOf(), collectCardBuckets(), args, collectLocalUsageSnapshot(), collectReal(), __dirname, EMPTY_LOCAL_USAGE (+20 more)

### Community 27 - "collect.ts"
Cohesion: 0.18
Nodes (15): CardWindow, formatDataAge(), formatRefreshCacheNotice(), ReadingFreshness, readingFreshness(), STALE_READING_MS, bucketForWindow(), reconcileCardWindows() (+7 more)

### Community 28 - "pulse_widget.rs"
Cohesion: 0.06
Nodes (24): append_span(), AXIS_700, AXIS_LEFT, CHART_BOTTOM, CHART_H, CHART_TOP, CHART_W, GRID_800 (+16 more)

### Community 29 - "pulse.rs"
Cohesion: 0.11
Nodes (24): bar_segment_heights(), bar_segments_preserve_stack_order_minimums_and_sum(), build_pulse_view(), format_pulse_span(), format_pulse_view(), PULSE_BUCKET_MS, PULSE_BUCKETS, pulse_range_for() (+16 more)

### Community 30 - "windows.ts"
Cohesion: 0.12
Nodes (42): normalizeOne(), normalizeWindow(), RecommendedNext, recommendedNext(), utilizationWindowsFor(), findCard(), sortProviders(), accountHasHeadroom() (+34 more)

### Community 31 - "Metered next_pick eligibility via usableBackup (backup_enabled + funded); pure meter-only accounts stay eligible"
Cohesion: 0.10
Nodes (26): Invariant 3: keep secrets/state out of git, logs and reasons; plain files under data/, Injected scraper deps {fetchJson, env, nowMs} and TTL memoization honoring Retry-After, Provider support modules: base.ts (keyedAccounts/httpJsonMeta), credentials.ts, failure-reason.ts, ttl-cache.ts, Secret-safe error reasons via describeHttpFailure (provider + HTTP status only) and redirect/host discipline, src/server modules: index.ts Express, auth.ts guards/token, summary.ts, text-render.ts, windows[] fields: id matches model_id, kind, tier, hours, optional, display (percent|currency|note), limit_label, AVAILABLE requires at least one account with >=10% free in every declared cap kind (stacking rule), Metered next_pick eligibility via usableBackup (backup_enabled + funded); pure meter-only accounts stay eligible (+18 more)

### Community 32 - "ProviderCard"
Cohesion: 0.06
Nodes (43): CountdownTimer, formatHMS, remainingSeconds, HamburgerMenu, CardMenu, CardMenuProps / CardRefreshInfo / CardViewInfo / CardAlertInfo, CurrencyBody, faviconCandidates (+35 more)

### Community 33 - "20 Intentionally Scraperless Cards"
Cohesion: 0.09
Nodes (26): AGENTS.md Scraperless Cards Rule Bullet, docs/cards.md Starter Counts Update (27 Scraper-Backed + 20 Templates), Pinned 'scraperless audit' Test (27 SCRAPERS Keys), docs/setup.md#cards-without-a-quota-api Evidence Section, 20 Intentionally Scraperless Cards, describeHttpFailure Secret-Free HTTP Failure Mapper, src/scraper/providers/failure-reason.ts Module, Injectable keyedAccounts(baseVar, env) (+18 more)

### Community 34 - "chatgpt.ts"
Cohesion: 0.11
Nodes (27): jwtExpSeconds(), AuthFile, authPath(), buildBackupBucket(), describeWindow(), fail, fetchRenewal(), fetchResetCredits() (+19 more)

### Community 35 - "UsageTracker"
Cohesion: 0.19
Nodes (5): collectAgyConversationAccounts, parseAgyRecord, parseClaudeRecord, readRange(), UsageTracker

### Community 36 - "spec.ts"
Cohesion: 0.14
Nodes (20): CardSpecInput, CardSpecObjectSchema, httpUrl, BillingCycle, PALETTE_NAMES, PaletteName, WINDOW_DISPLAYS, WINDOW_KINDS (+12 more)

### Community 37 - "LLMQuota by Threadbull: local-only fuel gauge for LLM subscriptions for humans and agents"
Cohesion: 0.13
Nodes (24): AGENTS.md agent hub and role-based documentation router, Invariant 7: native release executables staged in bin/ via native:build and gitignored, Invariant 2: data/state.json belongs to daemon; out-of-band scrapes use --out / SCRAPE_OUT, Invariant 5: one shared rule set in src/lib and calculator.ts; runtime-import-free types/quota.ts, Role-based reading graph routing each agent role to canonical owner docs, Runtime-only install with tsx as production dependency and package.json version source, Single-owner topic map: facts live in one owner doc and are linked elsewhere, System snapshot: daemon writes data/state.json, Express :8787 serves dist-ui, CLI and egui client (+16 more)

### Community 38 - "Express API server app"
Cohesion: 0.14
Nodes (24): CardEditor, toDraft, toPayload, CardList, applyPulseSettingsPatch, loadPulseSettingsFile, recordCardRefresh, savePulseSettingsFile (+16 more)

### Community 39 - "compilerOptions"
Cohesion: 0.08
Nodes (23): compilerOptions, allowImportingTsExtensions, allowSyntheticDefaultImports, baseUrl, esModuleInterop, forceConsistentCasingInFileNames, isolatedModules, jsx (+15 more)

### Community 40 - "steps"
Cohesion: 0.09
Nodes (22): runs-on, steps, strategy, jobs, build, os, name, on (+14 more)

### Community 41 - "Canonical info_only semantics: infoBucket, INFO chip, priority 1000, excluded from plan/nextPick/backup/summary/alerts/cooldowns"
Cohesion: 0.13
Nodes (22): Invariant 1: never fabricate quota numbers or reset times (unavailableBucket, reset_unknown), CLI status vocabulary (available, backup, cooldown, metered, info, unavailable) and info_only/reset_unknown shapes, src/lib pure cross-layer helpers (status, windows, availability, recommend, utilization, alerts, pulse, credits), Scraper conventions: pure RawBucket producers via planWindowBucket/infoBucket/unavailableBucket, downstream enrich/gate, info_only rows render INFO chip and capacity.reset_unknown rows render unknown reset, gateBlockedPlanWindows() in src/lib/availability.ts stamps all account plan windows priority 999 when a cap kind is exhausted, Canonical info_only semantics: infoBucket, INFO chip, priority 1000, excluded from plan/nextPick/backup/summary/alerts/cooldowns, Antigravity poolOrderRank sorts Claude pools after Gemini pools (mirrored as pool_order_rank in native client) (+14 more)

### Community 42 - "SortMode"
Cohesion: 0.29
Nodes (6): SortMode, Alpha, Availability, Custom, Expiring, Underutilized

### Community 43 - "catalogs.ts"
Cohesion: 0.20
Nodes (12): getOauthToken(), CATALOG_TTL_MS, fetchAnthropicCatalog(), fetchCatalogs(), fetchCatalogsUncached(), fetchDeepInfraMonthly(), fetchDeepInfraMonthlyUncached(), listModels() (+4 more)

### Community 44 - "gemini-login.ts"
Cohesion: 0.15
Nodes (13): ANTIGRAVITY_SCOPE, argv, BASE_SCOPE, ClientKind, emailArgIdx, jwtPayload(), main(), OAUTH_CLIENTS (+5 more)

### Community 45 - "index-BR422-Z7.js"
Cohesion: 0.06
Nodes (46): Ac(), Ap(), bc, Bp(), bt, $c(), Cd, Dc() (+38 more)

### Community 46 - "service.rs"
Cohesion: 0.15
Nodes (17): base_url_accepts_only_loopback_http(), browser_command(), browser_command_blocks_non_http_urls(), current_os(), fake_fs(), find_repo_root(), has_service(), node_program() (+9 more)

### Community 47 - "status.ts"
Cohesion: 0.12
Nodes (22): NormalizedProvider, MIN_FREE_PCT, bucketStatus, BucketStatus, bucketStatus(), isCooldown(), markCooledDown(), pickTopRecommendation() (+14 more)

### Community 48 - "ep"
Cohesion: 0.11
Nodes (38): Aa(), Al(), As(), Ba(), Bt(), cl(), Da(), dl() (+30 more)

### Community 49 - "windsurf.ts"
Cohesion: 0.22
Nodes (19): asRecord(), parseWindsurfLegacyCredits(), parseWindsurfQuotaUsage(), scrapeWindsurf(), windsurfErrorReason(), windsurfMeteredOverageRow(), WindsurfOrgPath, windsurfOrgPath() (+11 more)

### Community 50 - "At"
Cohesion: 0.11
Nodes (35): Ai(), an(), At(), cc(), co(), cp(), ct(), dc() (+27 more)

### Community 51 - "scripts"
Cohesion: 0.11
Nodes (19): scripts, cards:check, dev, dev:mock, dev:real, gemini-login, native:build, native:test (+11 more)

### Community 52 - "source.ts"
Cohesion: 0.24
Nodes (13): AgentState, doRefresh(), fetchJson(), isStateFile(), LoadedState, LoadOptions, loadState(), readState() (+5 more)

### Community 53 - "agent-smoke.mjs"
Cohesion: 0.11
Nodes (17): agy, agyModel, all, byAccount, call(), cliPath, deepseek, here (+9 more)

### Community 54 - "u"
Cohesion: 0.12
Nodes (32): Ao(), Bs(), cu(), Do(), eu(), fp(), gt(), hc() (+24 more)

### Community 55 - "hasRoutingHeadroom"
Cohesion: 0.13
Nodes (18): accountHasHeadroom (per cap-kind), hasRoutingHeadroom, nextPickEligible, providerAvailability, usableBackup, freePct, meteredHeadline (balance > credits > spend), summarizeMetered (+10 more)

### Community 56 - "src/scraper/providers/cursor.ts pure mappers (parseCursorPeriodUsage, parseCursorUsageSummary) and scrapeCursor over httpJsonMeta"
Cohesion: 0.17
Nodes (17): Files never loaded for general context (HANDOFF, DEPLOY.local, superpowers plans, scraper-plan), src/scraper modules: index.ts orchestrator, collect.ts SCRAPERS, cards.ts reconcile, calculator.ts, mock-generator.ts, Placeholder vs declared windows: reconcileCardWindows synthesizes UNAVAILABLE unless optional or lone undeclared placeholder, Declared window never silently dropped; optional:true omitted on plan absence; undeclared placeholder suppresses synthesis, Provider-reported renewals (ChatGPT, Cursor, Kiro, Trae Intl, Windsurf) and non-renewal exclusions (Grok period end, Gemini windowRefreshesAt), Cursor CURSOR_API_KEY (User key crsr_ not Admin) exchanged for ~1h JWT; CURSOR_COOKIE used only when key unset, Cursor legacy monthly pools vs unified cursor-unified-weekly, usage-summary fallback, cursor-credits and cursor-usage placeholder, Windsurf WINDSURF_API_KEY + DEVIN_ORG_ID (org id vs slug paths with 404-only alternate fallback, never switch orgs) (+9 more)

### Community 57 - "src/scraper/providers/ollama-cloud.ts pure parseOllamaBalance(payload, nowMs), normalizeOllamaHost(host) and scrapeOllamaCloud(deps)"
Cohesion: 0.13
Nodes (17): 20 scraperless template cards grouped 2+5+6+5+2 with windows:[] and no SCRAPERS entry, Starter library: 47 cards = 27 scraper-backed (6 shown by default) + 20 hidden scraperless templates, Ollama Cloud OLLAMA_API_KEY Bearer only to ollama.com vs OLLAMA_HOST local proxy without Authorization (key never forwarded), Ollama Cloud 10 req/min per-user shared rate limit, >=60s cache and Retry-After cached backoff; only /api/balance read, Ollama Cloud mapping: modern ollama-monthly from remaining balance_usd vs allowance_usd, legacy session/weekly, ollama-purchased wallet, Pinned scraperless audit test in test/unit.test.ts pinning SCRAPERS at 27 keys, 20 scraperless card reasons: cloud IAM/SigV4/TC3 signing, browser-only cookies, retired SiliconFlow 410, Bedrock billed queries, Gemini App docs updates (.env.example GEMINI_WEB_*, setup.md section, cards.md 47=17+30 counts at time of plan, AGENTS.md bullet) (+9 more)

### Community 58 - "client.rs"
Cohesion: 0.26
Nodes (14): call_with_token_retry(), do_put_settings(), do_refresh_card(), do_set_card_shown(), fetch_token(), format_refresh_result(), format_retry_after(), format_write_result() (+6 more)

### Community 59 - "Card JSON specification: identity, url (console) vs website (footer), palette names, order, usage, agent"
Cohesion: 0.18
Nodes (16): Invariant 4: card registry rules (overrides, shown:false, url vs website, palette, billing), PUT/DELETE /api/cards/:id card writes to data/cards; DELETE shipped card returns 409, POST /api/cards/:id/refresh bucket-only force:true merge honoring backoffs and 409 on mock state, Card refresh rate limits (10 s per card, 30/min overall, HTTP 429 with Retry-After), src/cards modules: spec.ts (zod), vocab.ts (no zod), renewal.ts, registry.ts (mtime cache, overlay CRUD), Extending guide: add card, register scraper, single SOURCES log list, declared windows, billing, classifyRisk thresholds, src/scraper/usage modules: local-usage.ts SOURCES incremental tracker, pulse.ts grid builder, catalogs.ts, build.ts, Dynamic registry re-scan with mtime cache, last-wins overlay and writes only to data/cards (+8 more)

### Community 60 - "Version 0.13.0 highlights (security hardening, derived alerts, 27 scraper cards, info_only/reset_unknown)"
Cohesion: 0.17
Nodes (16): Invariant 8: alerts derived via computeActiveAlerts; only firing state in data/alerts.json, Agent env vars LLMQUOTA_STATE, LLMQUOTA_AGENT_STATE, LLMQUOTA_API, LLMQUOTA_AUTO_REFRESH, LLMQUOTA_MAX_AGE_SEC, LLMQUOTA_REFRESH_TIMEOUT_MS, Agent data resolution order: GET /api/quota-state -> data/state.json -> one-shot scrape when stale, npm run test:agent live-data smoke test (providers, Agy accounts, sorts, unknown query), Edge-only notifications via planAlertNotifications (data/alerts.json silent first-arm) and UI diffAlertArrivals, Derived active alert set via computeActiveAlerts() (threshold and unavailable kinds, info_only excluded), No CORS headers, DNS-rebinding Host guard (403) and non-loopback Origin rejection on mutations, GET /api/quota-state returning {state, summary, cards, card_errors, pulse_settings, alerts} with ?provider= slice (+8 more)

### Community 61 - "Qa"
Cohesion: 0.20
Nodes (30): cn(), Er(), fs(), gi(), hr(), iu(), nu(), oo() (+22 more)

### Community 62 - "StatusKind"
Cohesion: 0.10
Nodes (22): band_fill_stops(), bar_rgb(), colors_and_palette_fallback(), hex3(), hsl_to_rgb(), marker_color(), palette_chip_style(), palette_rgb() (+14 more)

### Community 63 - "service.mjs"
Cohesion: 0.16
Nodes (13): children, DATA_DIR, DEFS, __dirname, log(), LOG_PATH, pending, ROOT (+5 more)

### Community 64 - "loadRegistry (cached card loader)"
Cohesion: 0.20
Nodes (15): cardDirs (CARD_DIRS precedence), deleteCard (refuses shipped cards), findCard, loadRegistry (cached card loader), saveCard (atomic user override write), writableCardDir (last directory), nextRenewal, resolveRenewal (provider_api > declared > derived) (+7 more)

### Community 65 - "hh"
Cohesion: 0.13
Nodes (24): ah(), bh(), bs(), cr(), Fc(), hh(), Ic(), lh() (+16 more)

### Community 66 - "OpenRouter Card (hidden template, LLM router)"
Cohesion: 0.15
Nodes (15): AI_GATEWAY_API_KEY credential env var, OPENROUTER_API_KEY credential env var, OpenRouter Card (hidden template, LLM router), OpenRouter GET /api/v1/credits, OpenRouter GET /api/v1/auth/key, OpenRouter shared prepaid credit pool across upstream models (no declared windows), OpenRouter (Provider), Requesty Card (hidden LLM router, spend per key) (+7 more)

### Community 67 - "Claude Card (Anthropic, id=anthropic)"
Cohesion: 0.14
Nodes (15): Claude 5h Session Window (claude-5h, rolling_window), Anthropic API Model Catalog (api:anthropic), Claude Backup Balance Window (claude-backup, metered currency), Claude Card (Anthropic, id=anthropic), Claude Token Log Source (logs=claude), Claude Weekly Window (claude-weekly, periodic_fixed 168h), Azure OpenAI Hidden Template Card, AWS Bedrock Hidden Template Card (+7 more)

### Community 68 - "Perplexity Card (hidden, remaining-only INFO rows)"
Cohesion: 0.17
Nodes (15): Perplexity Agentic Research (perplexity-agentic, other/metered display note), PERPLEXITY_SESSION_TOKEN Bearer or PERPLEXITY_COOKIE auth env vars, Perplexity Card (hidden, remaining-only INFO rows), Perplexity Labs (perplexity-labs, other/metered display note), Policy: no percent bars, denominators or reset countdowns inferred for remaining-only counts, Perplexity Pro Search (perplexity-pro, other/metered display note), Perplexity AI (Provider), Perplexity GET /rest/rate-limit/all (+7 more)

### Community 69 - "Work-Package Contracts WP-00 through WP-09"
Cohesion: 0.17
Nodes (15): Globally Reserved SDD Task Numbers 1-22, docs/scraper-plan.md Endpoint Contract Spec, Work-Package Contracts WP-00 through WP-09, 404-Only Organization Path Fallback (windsurfOrgPath / DEVIN_ORG_ID), windsurf-daily (24h) and windsurf-weekly (168h) Optional Windows, hide_daily_quota and hide_weekly_quota Capability Omission Flags, windsurf-monthly-credits Legacy Window and planEnd Renewal, windsurf-overage Metered Overrun USD Row (from Micros) (+7 more)

### Community 70 - "zod"
Cohesion: 0.29
Nodes (7): dependencies, express@^4.19.2, tsx@^4.11.0, zod@^3.23.8, express, tsx, zod

### Community 71 - "generateMockState"
Cohesion: 0.17
Nodes (13): resetCreditsOf, catalogSourceLabel, PULSE_REFRESH_OPTIONS, secondsUntilSundayUtc, mergePulseIntoDiskState (locked merge), resolveOutputPath (--out / SCRAPE_OUT), startDaemon / runOnce, startPulseLoop (per-card scheduler) (+5 more)

### Community 72 - "ollama-cloud.ts"
Cohesion: 0.20
Nodes (14): asRecord(), copyBuckets(), createOllamaCaches(), DEFAULT_OLLAMA_HOST, defaultCaches, failureReason(), normalizeOllamaHost(), OLLAMA_BALANCE_CACHE_TTL_MS (+6 more)

### Community 73 - "Verification matrix by change area (typecheck, ui:build, scrape:mock --out, cards:check, npm test, native gates)"
Cohesion: 0.15
Nodes (14): Invariant 9: typecheck gate and annotated v<version> tags on every shared push, Release and push checklist: clean gates, fresh tag check, npm version, README row, annotated tag, push --follow-tags, Release prohibitions: never push local/runbook or DEPLOY.local.md, never reuse tags or force-push master, keep bin/ uncommitted, Verification matrix by change area (typecheck, ui:build, scrape:mock --out, cards:check, npm test, native gates), Cursor verification gates: focused cursor tests GREEN, npm test, npm run typecheck, npm run cards:check and pre-commit secret scans, Cursor 14 unit tests in test/unit.test.ts via cursorMod namespace import and cursor*-prefixed helpers (zero network I/O), Gemini App verification gates (unit tests, npm test, typecheck, cards:check) and secret scans, Gemini App 13 unit tests via geminiAppMod import covering WP-06 matrix, reconciliations and StateSchema validation (+6 more)

### Community 74 - "Prebuilt dashboard HTML entry shell (dark theme, #root mount point)"
Cohesion: 0.16
Nodes (14): Invariant 6: commit rebuilt dist-ui and keep Vite usePolling true, Invariant 10: Windows logon task LLM Quota Dashboard and stop-service.cmd, Committed CSS bundle /assets/index-CEjFWxTg.css, Prebuilt dashboard HTML entry shell (dark theme, #root mount point), Committed JS module bundle /assets/index-CqbyzrqZ.js, GET /api/health and GET /api/cards diagnostics (card_errors, orphan_providers, cards_without_data, writable_dir), npm run cards:check and resilient zod loading that keeps previous good card on error, Restart-needed table: scraper/server yes, UI yes after ui:build, card JSON no (mtime re-scan) (+6 more)

### Community 75 - "dist-ui Favicon SVG (Cyan Wave and Pulse Line)"
Cohesion: 0.24
Nodes (14): dist-ui 16x16 Favicon PNG (Cyan Wave Mark), dist-ui 32x32 Favicon PNG (Cyan Wave Mark), dist-ui 64x64 Favicon PNG (Cyan Wave Mark), dist-ui Favicon SVG (Cyan Wave and Pulse Line), Next Pick Recommendation Banner (Gemini 2.5 Pro via Antigravity), LLMQuota Dashboard Screenshot in Mock Data Mode, Provider Subscription Quota Cards (Antigravity, DeepSeek, DeepInfra, Kimi, ChatGPT, Claude), Status Legend (High Priority, Active, Cooldown, Metered Standby, Unavailable) (+6 more)

### Community 76 - "Card order modes (A-Z, Most available, Most underutilized, Use it or lose it, Custom drag order in localStorage)"
Cohesion: 0.23
Nodes (14): CLI --sort default|available|underutilized|expiring using shared src/lib/utilization.ts helpers, React UI components (ProviderCard, ProviderChip, CardList, CardEditor, Dashboard, PulseSparkline, HamburgerMenu), Card order modes (A-Z, Most available, Most underutilized, Use it or lose it, Custom drag order in localStorage), HamburgerMenu portal component for card/global menus and checked (settings.json) rows for hand-edited values, Pulse graph ranges 15m/1h/8h/24h via 24h retained events and pre-aggregated views; no graph on zero tokens, Refresh rate (default 20s, options 10/20/60/120/300s) and Smart quiet (5m idle drops to 5-minute checks), Most available sort (rankAvailability): remaining % on highest-level window (monthly>weekly>5h), then metered balance, Use it or lose it sort (rankExpiring, --sort expiring): least time left among plan windows with >=10% free (+6 more)

### Community 77 - "OpenCode Go Scraper (scrapeOpenCodeZen)"
Cohesion: 0.18
Nodes (14): reset_unknown Capacity Flag, PRIORITY.UNKNOWN_RESET (50) Risk Rule, Decision 7: OpenCode Go Windows Hosted on Existing opencode-zen Card, Idle Token Pass Window reset_unknown Handling, OpenCode Go GET opencode.ai/zen/go/v1/usage Endpoint, opencode-zen 5h, Weekly and Monthly Optional Plan Windows, Undeclared opencode-go-usage Placeholder, OpenCode Go Scraper (scrapeOpenCodeZen) (+6 more)

### Community 78 - "draw_sparkline"
Cohesion: 0.25
Nodes (11): fmt_axis_tick(), fmt_rate(), fmt_rate_and_axis_ticks_match_js_boundaries(), draw_popup_chart(), draw_popup_contents(), draw_sparkline(), effective_range_seconds(), effective_range_seconds_prefers_configured_range_over_bucket_len() (+3 more)

### Community 79 - "package.json"
Cohesion: 0.09
Nodes (29): description, devDependencies, autoprefixer@^10.4.19, concurrently@^8.2.2, postcss@^8.4.38, react@^18.3.1, react-dom@^18.3.1, tailwindcss@^3.4.4 (+21 more)

### Community 80 - "gateBlockedPlanWindows"
Cohesion: 0.15
Nodes (16): accountKey (provider\0account), gateBlockedPlanWindows, formatDataAge, formatRefreshCacheNotice, readingFreshness, pulseKeyOf (provider\0account), bucketKey / isNextPick, recommendedNext (+8 more)

### Community 81 - "local-usage.ts"
Cohesion: 0.12
Nodes (21): addTo(), AGY_BRAIN_APPS, collectAgyConversationAccounts(), HOME, KIMI_LOG_PATH, LOG_SOURCE_LABEL, LOOKBACK_HOURS, MAX_READ_BYTES (+13 more)

### Community 82 - "Kimi Card (Moonshot AI, shown by default)"
Cohesion: 0.18
Nodes (13): Kimi Card (Moonshot AI, shown by default), Kimi 5h session window (kimi-5h, five_hour rolling_window), Kimi backup balance window (kimi-backup, metered micro-cents to USD), Kimi Monthly window (kimi-monthly, monthly periodic_fixed), Kimi usage logs and catalog (logs: kimi, catalog: api:kimi), Kimi Weekly window (kimi-weekly, weekly periodic_fixed), Moonshot AI (Provider), ChatGPT Card (OpenAI, shown by default) (+5 more)

### Community 83 - "Tracked cards master credential and endpoint matrix"
Cohesion: 0.22
Nodes (13): Three separate Google cards: gemini (Antigravity), google (AI Studio, scraperless), gemini-app (consumer web), Antigravity (gemini) one card per Google account via ~/.gemini-profiles OAuth and retrieveUserQuota merged pools, Tracked cards master credential and endpoint matrix, Gemini App manual GEMINI_WEB_COOKIE (SID, HSID, OSID, etc.), GEMINI_WEB_ACCOUNT_INDEX (/u/N) and GEMINI_WEB_LABEL, Gemini App scraper implementation plan (Task 15): stateless cookie-based consumer web 5h and weekly compute pools, src/scraper/providers/gemini-app.ts pure parseGeminiUsageGraphql(text, nowMs) and buildGeminiUsageUrl(accountIndex) plus scrapeGeminiApp(deps), New hidden card config/cards/gemini-app.json (sky, order 40, gemini-app-5h and gemini-app-weekly optional) and SCRAPERS['gemini-app'], Gemini App transport uses raw deps.fetch + res.text() stripping anti-XSSI )]}' prefix instead of httpJsonMeta (+5 more)

### Community 84 - "src/scraper/providers/llama-cpp.ts pure parseLlamaPromMetrics(text), buildLlamaRuntimeInfo(input) and scrapeLlamaCpp(deps)"
Cohesion: 0.22
Nodes (13): llama.cpp probe flow: GET /health (public, 503 loading) -> GET /props -> conditional /slots and plain-text /metrics (skip on 501), llama.cpp LLAMA_CPP_BASE_URL clean http(s) validation (no userinfo, default 9931) and LLAMA_CPP_API_KEY over LLAMA_API_KEY, llama.cpp emits ONE info_only runtime status note row (model alias, slots busy, n_ctx, sleeping, deferred) never a quota bar, llama.cpp scope cuts: no inference, no POST /props, no /models, never pass fail_on_no_slot (even =0), never persist prompt/model_path, config/cards/llama-cpp.json declaring optional llama-cpp-runtime note window (keeps url 127.0.0.1:9931, teal, order 445) and SCRAPERS['llama-cpp'], llama.cpp plan Global Constraints (shared 17 rules, no inference calls, no prompt/path leakage, no metrics-to-history rollups), llama.cpp docs updates (.env.example LLAMA_CPP_BASE_URL/API_KEY, setup.md section, AGENTS.md bullet; no cards.md change), llama.cpp runtime scraper implementation plan (Task 21): one read-only info_only runtime row for hidden llama-cpp card (+5 more)

### Community 85 - "strictNumber"
Cohesion: 0.17
Nodes (27): clamp(), roundPct(), strictNumber(), usedPct(), asRecord(), kiroBonusSummary(), kiroHttpErrorReason(), kiroOverageLimitLabel() (+19 more)

### Community 86 - "Grok xai-weekly/monthly creditUsagePercent, xai-prepaid (backup_enabled unset), cli-chat-proxy host only and xAI AUP minutes cadence"
Cohesion: 0.24
Nodes (12): Grok GROK_OAUTH_TOKEN wins over read-only ~/.grok/auth.json oidc entry; never refreshes single-use tokens or mixes accounts, Grok xai-weekly/monthly creditUsagePercent, xai-prepaid (backup_enabled unset), cli-chat-proxy host only and xAI AUP minutes cadence, config/cards/xai.json hidden card with 3 optional windows (xai-weekly, xai-monthly, xai-prepaid) and SCRAPERS['xai'], Grok plan Global Constraints (shared 17 rules, AUP compliance, consumer OAuth never sent to api.x.ai), Grok docs updates (.env.example GROK_* blanks with AUP warnings, setup.md Grok section, AGENTS.md bullet), Grok consumer billing scraper implementation plan (Task 13) on hidden card xai, src/scraper/providers/xai.ts pure extractGrokOauthToken(authJson, nowMs), parseGrokBilling(payload, nowMs, opts) and scrapeXai(deps), Grok read-only OAuth resolution (GROK_OAUTH_TOKEN env wins, else ~/.grok/auth.json oidc entry, never writes or refreshes) (+4 more)

### Community 87 - "Phased roadmap Phases 0-4 and per-scraper definition of done (fake-token fixtures, shown:false until live verified)"
Cohesion: 0.23
Nodes (12): Kiro GetUsageLimits POST q.us-east-1.amazonaws.com with tokentype API_KEY, nextDateReset monthly renewal, kiro-usage placeholder, Kiro kiro-monthly plan-only (currentUsage - currentOverages)/usageLimit and kiro-overage postpaid spend_usd (backup_enabled unset), config/cards/kiro.json kiro-monthly (optional:false) and kiro-overage (optional:true), SCRAPERS['kiro'] and undeclared kiro-usage placeholder, Kiro plan Global Constraints (shared 17 rules, postpaid spend_usd never backup_enabled, no OAuth SQLite in MVP), Kiro docs updates (.env.example KIRO_API_KEY, setup.md Kiro section, AGENTS.md Kiro bullet), Kiro scraper implementation plan (Task 9): paid-plan monthly credits and optional postpaid overage spend via KIRO_API_KEY, src/scraper/providers/kiro.ts pure parseKiroUsageLimits(payload, nowMs) and scrapeKiro(deps) over httpJsonMeta, Kiro plan Plan Notes and Reconciliations (nextDateReset epoch seconds validation, bonus expiresAt never reset, strictNumber) (+4 more)

### Community 88 - "infoBucket Shared Builder"
Cohesion: 0.17
Nodes (12): balance_count and balance_unit_label Capacity Fields, finalizeBuckets Downstream Enrichment Boundary, infoBucket Shared Builder, Shared Pure Rules in src/lib/ and calculator.ts, strictNumber and timestampMsFrom Parsers, Undeclared perplexity-usage Failure Placeholder, Forbidden Perplexity Credit/User/SSE Routes in MVP, Four Optional Note Windows (perplexity-pro, research, labs, agentic) (+4 more)

### Community 89 - "main"
Cohesion: 0.15
Nodes (11): llmquota-egui Cargo Package Manifest, app_refresh_unlocks_and_settings_dedup_waits_for_snapshot(), attach_parent_console_if_needed Windows Console Attach, attach_parent_console_if_needed(), main(), parse_args(), package.json Project Manifest and Version 0.13.0, package.json npm Script Entry Points (+3 more)

### Community 90 - "estimate_card_height"
Cohesion: 0.32
Nodes (12): estimate_card_height(), add_months(), CardBilling, days_in_month(), local_date_and_renewal_timezone_boundaries(), naive_date_in(), next_renewal(), parse_strict_ymd() (+4 more)

### Community 91 - "build-native.mjs"
Cohesion: 0.17
Nodes (10): binDir, build, cargoDir, { cmd: cargo, envPath }, dest, env, manifest, repoRoot (+2 more)

### Community 92 - "time.ts"
Cohesion: 0.31
Nodes (7): DurationOptions, resetSeconds(), secondsUntilIso(), CountdownTimer(), formatHMS(), Props, remainingSeconds()

### Community 93 - "vm"
Cohesion: 0.10
Nodes (22): Bc(), bi(), Eh(), Ei(), Em(), gm(), Hc(), im() (+14 more)

### Community 94 - "Trae Entitlements Scraper Module (src/scraper/providers/trae.ts)"
Cohesion: 0.20
Nodes (12): Cloud-IDE-JWT Authorization Scheme and Cloud-IDE Headers, Trae CN Cookie Exchange Route (GetUserToken to v2 Entitlements), isTraeEnterpriseJwt Local Enterprise JWT Guard, Undeclared trae-entitlements Failure Placeholder, Trae International USD Allowance Route (TRAE_REGION=intl), Forbidden Trae ExchangeToken and ide_user_ent_usage Endpoints, parseTraeCnEntitlements Aggregate vs Pack-Sum Mapper, parseTraeIntlEntitlements Combined Basic+Bonus USD Mapper (+4 more)

### Community 95 - "httpJsonMeta Single-Attempt HTTP Metadata Helper"
Cohesion: 0.18
Nodes (11): httpJsonMeta Single-Attempt HTTP Metadata Helper, parseRetryAfter Header Parser, PERPLEXITY_SESSION_TOKEN Bearer Precedence over PERPLEXITY_COOKIE, Cloudflare cf-mitigated Challenge and 429 Retry-After Handling, Perplexity GET /rest/rate-limit/all Endpoint, Raw fetch + res.text() Transport Instead of httpJsonMeta, Perplexity Scraper Module (src/scraper/providers/perplexity.ts), SCRAPERS['perplexity'] Registration (18 to 19 keys) (+3 more)

### Community 96 - "Empty Wallet as unavailableBucket Rather Than $0 Metered Row"
Cohesion: 0.20
Nodes (11): info_only Routing, Summary, Alert and Availability Exclusions, Empty Wallet as unavailableBucket Rather Than $0 Metered Row, Hyperbolic Raw Credits as balance_credits (Never Converted to USD), Hyperbolic Balance Scraper (scrapeHyperbolic), Decision 4: Empty Wallet UNAVAILABLE Because $0 Metered Rows Are Next-Pick Eligible, Decision 5: Hyperbolic Credits Reported Raw Without USD Conversion, Respect available:false Sibling Gating and Metered-Last Rule, Derived Active Alerts Mirrored in CLI alerts Array (+3 more)

### Community 97 - "metered_headline"
Cohesion: 0.26
Nodes (12): Capacity, format_duration(), format_reset_label(), reset_countdown_unknown_and_rfc3339_offset(), reset_seconds(), finite_opt(), metered_headline(), MeteredHeadline (+4 more)

### Community 98 - "service.mjs Lean Windows Scraper and API Launcher"
Cohesion: 0.25
Nodes (11): register-startup-task.ps1 Windows Logon Scheduled Task, run-service.sh POSIX Scraper and API Pair Supervisor, service.mjs Lean Windows Scraper and API Launcher, portServed Port 8787 Occupancy Check, rotateIfStale Daily service.log Rotation, Agent CONFIG Paths and Refresh Policy, doRefresh One-shot Scraper Subprocess Runner, loadState Staleness-aware State Loader (+3 more)

### Community 99 - "CapacityBar.tsx"
Cohesion: 0.29
Nodes (9): bandFor(), CapacityBar(), FILL_BANDS, FillBand, hslToHex(), markerColor(), parseHex(), Props (+1 more)

### Community 100 - "Ollama Cloud Card (hidden template)"
Cohesion: 0.22
Nodes (10): Ollama Local Card (hidden, free/unlimited token usage tracking only), Ollama Cloud Card (hidden template), Ollama Cloud Monthly credits (optional periodic_fixed), Ollama (Cloud Provider), Ollama Cloud Purchased credits (metered currency, optional), Ollama Cloud Session 5h (optional five_hour periodic_fixed), Ollama Cloud Weekly (optional periodic_fixed), Ollama Local Runtime API (http://127.0.0.1:11434/) (+2 more)

### Community 101 - "Sequential Subagent-Driven Development (No Parallel Implementers)"
Cohesion: 0.20
Nodes (10): feat/quota-scrapers Feature Branch, Kimi Subagent model Alias Constraint, Read-Only Live Verification Protecting data/state.json, Sequential Subagent-Driven Development (No Parallel Implementers), Superpowers TDD and Subagent-Driven Development Skills, Refresh Writes Only data/agent-state.json via One-Shot Scrape, llmquota Agent CLI Skill Contract, CLI Flags (--list, --json, --refresh, --sort available/underutilized/expiring) (+2 more)

### Community 102 - "spawn_worker"
Cohesion: 0.25
Nodes (8): PutSettings, fetch_now_reemits_pending_status_and_write_completes_after_pending_poll(), LoopbackServer, offline_worker_emits_status_without_root_and_stops_on_drop(), recv_until(), spawn_worker(), worker_put_writes_use_lazy_token_retry_no_origin_and_reload_on_success(), worker_refuses_redirects_and_hides_error_bodies()

### Community 103 - "Shared Spend TTL Memo (src/scraper/providers/ttl-cache.ts, memoTtl)"
Cohesion: 0.24
Nodes (10): Decision 6: Spend-Only Providers Use infoBucket Not Metered spend_usd, Fireworks AI 30-Day Spend Scraper (scrapeFireworks), Fireworks Account Slug Discovery and FIREWORKS_ACCOUNT_SLUG, hashKey SHA-256 Credential Hash Prefix for Cache Keys, Hugging Face usage-v2 Nano-USD Billable Spend Formula, Hugging Face Inference Spend Scraper (scrapeHuggingFace), Spend-Only INFO Rows Never Routable as Capacity, Together Project API Key Requirement and UTC Yesterday Lag (+2 more)

### Community 104 - "lc"
Cohesion: 0.17
Nodes (20): ac(), ap(), cs(), ic(), lc(), lu(), mi(), Nl() (+12 more)

### Community 105 - "info_only Bucket Flag"
Cohesion: 0.22
Nodes (9): info_only Bucket Flag, PRIORITY.INFO_ONLY (1000) and 'info' BucketStatus, src/types/quota.ts Runtime-Import-Free Contract, UI, Text Report and Agent Rendering of info_only and reset_unknown, Dark Surface Theme Tokens (bg-surface-950, #0E1013), Web UI Module Entry Point (/src/ui/main.tsx), Vite Web UI HTML Entry Shell (index.html), Rule That Native Client Never Reads or Writes data/state.json Directly (+1 more)

### Community 106 - "prefs.rs"
Cohesion: 0.18
Nodes (6): load(), load_missing_or_corrupt_returns_default_and_round_trips(), normalize_sort_mode(), save(), temp_dir(), UiPrefs

### Community 107 - "normalizeProviders Per-account Normalization and Ranking"
Cohesion: 0.31
Nodes (9): activeAlerts Derived Active Alert Set for Agents, listState Active Provider Listing Payload, matchByProvider Alias-based Provider Lookup, normalizeProviders Per-account Normalization and Ranking, providerEntryKey NUL-delimited Provider Account Key, queryState Model/Account/Provider Query Resolution, recommendedNext Shared Top Recommendation Wrapper, aliasMatches Loose Provider Alias Rule (+1 more)

### Community 108 - "Qh"
Cohesion: 0.13
Nodes (19): ad(), cd(), ch(), dh(), Es(), fh(), Ht(), ir() (+11 more)

### Community 109 - "quota.ts"
Cohesion: 0.20
Nodes (16): buildPulseSchedule, buildPulseSettingsView, computeCardSchedule, buildRangeModels, buildUsagePulse, buildRangeModels(), buildUsagePulse(), PulseEvent (+8 more)

### Community 110 - "trae.ts"
Cohesion: 0.30
Nodes (18): asRecord(), isRecord(), isTraeEnterpriseJwt(), nonBlankString(), optionalTraeAmount(), parseTraeCnEntitlements(), parseTraeIntlEntitlements(), scrapeTrae() (+10 more)

### Community 111 - "Trae Card (ByteDance, hidden; enterprise seats unsupported)"
Cohesion: 0.25
Nodes (8): Trae Card (ByteDance, hidden; enterprise seats unsupported), TRAE_COOKIE with TRAE_REGION=cn (credits mode), Trae CN aggregate reset unknown (reset_unknown semantics), TRAE_ACCESS_TOKEN with TRAE_REGION=intl (USD basic+bonus allowance, optional TRAE_GLOBAL_CLUSTER / TRAE_DEVICE_ID), ByteDance (Trae Provider), Trae Plan allowance (trae-usage, monthly periodic_fixed optional), Doubao Card (Volcengine Ark, hidden, console-only quota), ByteDance Volcengine Ark (Provider)

### Community 112 - "Windsurf Card (Codeium / Devin, hidden)"
Cohesion: 0.36
Nodes (8): Windsurf Card (Codeium / Devin, hidden), Windsurf Daily (windsurf-daily, 24h periodic_fixed optional), Windsurf Monthly credits (windsurf-monthly-credits, optional), Windsurf On-demand credits (windsurf-overage, metered currency optional), Codeium / Windsurf (Provider), Windsurf Devin quotas Route A (daily + weekly), Windsurf legacy monthly prompt credits Route B, Windsurf Weekly (windsurf-weekly, periodic_fixed optional)

### Community 113 - "Gp"
Cohesion: 0.15
Nodes (17): al(), Cs(), fn(), Fp(), Gp(), Kp(), ld(), lr() (+9 more)

### Community 114 - "classify_quota_response"
Cohesion: 0.22
Nodes (9): classify_quota_response(), classify_quota_response_handles_all_states(), dashboard_snapshot_accepts_fractional_activity_milliseconds(), PollOutcome, Offline, Ready, StatePending, llmquota_egui Library Crate Root (+1 more)

### Community 115 - "run_loop"
Cohesion: 0.16
Nodes (14): Command, FetchNow, RefreshCard, RetryService, SetCardShown, run_loop(), send_status(), WorkerEvent (+6 more)

### Community 116 - "clamp_popup_pos"
Cohesion: 0.25
Nodes (5): clamp_popup_pos(), clamp_popup_pos_keeps_popup_within_screen_margins(), esc_closes_focused_popup_until_blur(), hover_grace_keeps_popup_open_until_150ms_elapsed(), HoverState

### Community 117 - "ze"
Cohesion: 0.18
Nodes (17): bu(), ds(), du(), ei(), fu(), Go(), gr(), hp() (+9 more)

### Community 118 - "Gemini App Consumer Web Card (shown=false)"
Cohesion: 0.38
Nodes (7): Antigravity agy Agent Harness, Gemini App 5h Session Window (optional, rolling_window), Gemini App Consumer Web Card (shown=false), Gemini App Weekly Window (optional, periodic_fixed 168h), Antigravity Card (id=gemini, label=Antigravity), Gemini AI Studio / API Card (id=google, shown=false), Google Code Assist Quota Source

### Community 119 - "llmquota Rust server rewrite plan"
Cohesion: 0.12
Nodes (17): Behaviors outside the HTTP routes, Crates in the workspace, Data directory, Decisions, Existing tests, How each requirement is met, HTTP endpoints, llmquota Rust server rewrite plan (+9 more)

### Community 120 - "Hyperbolic Card (prepaid credits in native units, shown=false)"
Cohesion: 0.29
Nodes (7): Chutes Hidden Template Card, Hyperbolic Credits Balance Window (metered currency), Hyperbolic Card (prepaid credits in native units, shown=false), llama.cpp Local Runtime Card (127.0.0.1:9931, shown=false), llama.cpp Runtime Status INFO Window (slot/context load note), LM Studio Local Runtime Card (no quota, shown=false), UNAVAILABLE Status Semantics for Empty Balance / Missing Quota

### Community 121 - "OpenCode Zen Card (hidden, OpenCode Go subscription; PAYG Zen balance unread)"
Cohesion: 0.29
Nodes (7): OpenCode Zen 5 hour window (optional rolling_window), OpenCode Zen Card (hidden, OpenCode Go subscription; PAYG Zen balance unread), OpenCode Zen Monthly window (optional periodic_fixed), OpenCode Zen Weekly window (optional periodic_fixed), OPENCODE_API_KEY credential env var, OpenCode GET opencode.ai/zen/go/v1/usage, OpenCode (Provider)

### Community 122 - "Grok Card (xAI consumer subscription, distinct from developer api.x.ai credits, hidden)"
Cohesion: 0.33
Nodes (7): Grok billing endpoint cli-chat-proxy.grok.com/v1/billing, Grok Card (xAI consumer subscription, distinct from developer api.x.ai credits, hidden), Grok Monthly window (xai-monthly, legacy optional periodic_fixed), Grok Prepaid wallet (xai-prepaid, metered currency optional), xAI (Provider), Grok Weekly window (xai-weekly, optional periodic_fixed), Grok CLI OAuth credential flow

### Community 123 - "DeepInfra Card"
Cohesion: 0.33
Nodes (6): DeepInfra Model Catalog (api:deepinfra, monthly usage), DeepInfra Card, DeepInfra Balance & Spend Window (metered currency), DeepSeek Platform Catalog (api:deepseek, platform=deepseek), DeepSeek Metered Balance Window, DeepSeek Card

### Community 124 - "scrapeWindsurf"
Cohesion: 0.40
Nodes (6): windsurfOrgPath, windsurfOverageFromMicros, parseWindsurfLegacyCredits, parseWindsurfQuotaUsage, windsurfPlanEndRenewal, scrapeWindsurf

### Community 125 - "ar"
Cohesion: 0.17
Nodes (13): ar(), Cp(), Dp(), ed(), _i(), ll, Lp(), _p() (+5 more)

### Community 126 - "jf"
Cohesion: 0.22
Nodes (16): au(), ga(), Ho(), jf(), Jt(), ka(), ko(), li() (+8 more)

### Community 127 - "Cursor Card (Anysphere, shown=false)"
Cohesion: 0.60
Nodes (5): Cursor Other Models Monthly Window (optional), Cursor Card (Anysphere, shown=false), Cursor Prepaid Credits Window (optional, metered), Cursor Models Monthly Window (optional), Cursor Unified Weekly Window (optional)

### Community 128 - "Novita GET /openapi/v1/billing/balance/detail (1/10000 USD units)"
Cohesion: 0.50
Nodes (5): NOVITA_API_KEY credential env var, Novita GET /openapi/v1/billing/balance/detail (1/10000 USD units), Novita Balance window (novita-balance, metered currency), Novita AI Card (hidden template), Novita (Provider)

### Community 129 - "Z.ai Card (GLM Coding Plan, hidden)"
Cohesion: 0.40
Nodes (5): ZAI_API_KEY credential env var, Z.ai Card (GLM Coding Plan, hidden), GLM 5h/weekly credit windows (described in notes, absent from windows array), api.z.ai community-observed monitor endpoint, Zhipu AI (Provider)

### Community 130 - "vite"
Cohesion: 0.40
Nodes (4): vite@^6.4.6, @vitejs/plugin-react@^4.7.0, vite, @vitejs/plugin-react

### Community 131 - "PulseSparkline"
Cohesion: 0.40
Nodes (5): buildView, PulseSparkline, StackedBars, STACKS (Okabe-Ito stack colors), fmtTokens (re-export)

### Community 132 - "parseGrokBilling"
Cohesion: 0.40
Nodes (5): extractGrokOauthToken, grokPlanRow, grokWalletRow, parseGrokBilling, scrapeXai

### Community 133 - "scrapeAccount"
Cohesion: 0.50
Nodes (5): extractWindowObjects, normalizeWindow, scrapeAccount, scrapeZai, windowKind

### Community 134 - "Fireworks 30-day Spend INFO Window (kind=other, display=note)"
Cohesion: 0.50
Nodes (4): Fireworks AI Card (shown=false), Fireworks 30-day Spend INFO Window (kind=other, display=note), Hugging Face Card (HF_TOKEN billing usage, shown=false), Hugging Face Inference Spend INFO Window (kind=other, display=note)

### Community 135 - "Qwen Card (Alibaba Cloud ModelStudio, hidden)"
Cohesion: 0.50
Nodes (4): Qwen Card (Alibaba Cloud ModelStudio, hidden), Qwen local token logs (catalog local:qwen, logs qwen), No public ModelStudio Token Plan quota endpoint, Alibaba Cloud (Qwen Provider)

### Community 136 - "Staged llmquota-egui Release Binary Artifact in bin/"
Cohesion: 0.67
Nodes (4): Staged llmquota-egui Release Binary Artifact in bin/, Native Egui GitHub Actions Workflow, Multi-OS Build Matrix (Ubuntu, Windows, macOS), Native Rust Unit Test Step (npm run native:test)

### Community 137 - "ref_node_path"
Cohesion: 0.17
Nodes (7): CONFIG, here, REPO_ROOT, here, here, registry, STATE_PATH

### Community 138 - "run-service.sh"
Cohesion: 0.67
Nodes (3): kill_children(), on_stop(), run-service.sh script

### Community 139 - "gemini-app.ts"
Cohesion: 0.25
Nodes (13): asGeminiRecord(), buildGeminiUsageUrl(), findGeminiPlanUsageInfo(), GEMINI_TARGETS, geminiAppPlaceholder(), GeminiAppScraperDeps, geminiAppUnavailable(), GeminiRecord (+5 more)

### Community 140 - "bandFor"
Cohesion: 1.00
Nodes (3): bandFor, CapacityBar, markerColor

### Community 141 - "Mistral Card (hidden template, Le Chat / Codestral)"
Cohesion: 0.67
Nodes (3): Mistral Card (hidden template, Le Chat / Codestral), Mistral per-key spend reporting, Mistral AI (Provider)

### Community 142 - "Two-Ledger Design (Live SDD Progress vs Tracked Manifest)"
Cohesion: 0.67
Nodes (3): Live SDD Ledger (.superpowers/sdd/progress.md), Tracked Orchestration Manifest (quota-scrapers-ledger.md), Two-Ledger Design (Live SDD Progress vs Tracked Manifest)

### Community 143 - "top_models"
Cohesion: 0.67
Nodes (3): PulseModelStat, top_models(), top_models_sorts_descending_and_caps_at_four()

### Community 151 - "zu"
Cohesion: 0.19
Nodes (14): Bo(), es(), Ft(), gn(), gu(), Lt(), $n(), nc() (+6 more)

### Community 152 - "scraper/alerts.ts"
Cohesion: 0.23
Nodes (12): ALERT_THRESHOLD_OPTIONS, computeActiveAlerts(), diffAlertArrivals(), diffAlertEdges(), planAlertNotifications(), resolveAlertThreshold(), isSuppressedWindow(), ALERTS_PATH (+4 more)

### Community 153 - "wm"
Cohesion: 0.19
Nodes (13): am(), cm(), _d(), dm(), fm(), Fs(), hm(), pm() (+5 more)

### Community 154 - "Sp"
Cohesion: 0.22
Nodes (7): Sp(), ae(), Ce(), he(), J(), le(), M()

### Community 165 - "zp"
Cohesion: 0.39
Nodes (12): Pp(), zp(), a(), be(), d(), f(), fe(), ge() (+4 more)

### Community 166 - "Milestones"
Cohesion: 0.18
Nodes (11): M0. Parity harness and golden recording, M10. Retire the TypeScript runtime (after one release), M1. Read-only server, M2. Writes, M4. Providers, in four batches, M5. CLI, M6. Daemon, tray and auto-start, M7. Desktop viewer (+3 more)

### Community 167 - "Review Focus"
Cohesion: 0.20
Nodes (8): Global Constraints, Review Focus, Rust port M0a: HTTP parity harness Implementation Plan, Scope split (ruling), Task 1: Workspace and raw HTTP client, Task 2: Determinism seams and TS sandbox, Task 4: Corpus, runner, record/check/diff, Task 5: Goldens and stability

### Community 168 - "readJson"
Cohesion: 0.25
Nodes (9): CLAUDE_CONFIG(), readCache(), readOrgUuid(), readJson(), accountFromHome(), discoverGeminiAccounts(), emailFromCreds(), jwtPayload() (+1 more)

### Community 169 - "Parity test strategy"
Cohesion: 0.25
Nodes (8): 1. HTTP parity suite (`rust/parity/`), 2. Determinism seams, 3. Fixture data directories, 4. Request corpus, 5. Mocked provider APIs and scraper parity, 6. Porting the existing unit tests, 7. CLI and soak checks, Parity test strategy

### Community 170 - "credentials.ts"
Cohesion: 0.29
Nodes (7): writeCache(), AtomicJsonWriteOptions, refreshOauthToken(), withFileLock(), writeJsonAtomic(), resolveKimiAccessToken(), writeKimiCredential()

### Community 171 - "isTraeEnterpriseJwt"
Cohesion: 0.33
Nodes (7): isTraeEnterpriseJwt, parseTraeCnEntitlements, parseTraeIntlEntitlements, scrapeTraeCn, scrapeTraeIntl, scrapeTrae, jwtPayload

### Community 172 - "tc"
Cohesion: 0.47
Nodes (6): ec(), Jo(), lp(), rc(), si(), tc()

### Community 173 - "processAlerts (daemon notifier)"
Cohesion: 0.33
Nodes (6): computeActiveAlerts, diffAlertArrivals (browser localStorage), diffAlertEdges, planAlertNotifications, resolveAlertThreshold, processAlerts (daemon notifier)

### Community 174 - "CardWindowSchema"
Cohesion: 0.60
Nodes (5): CardWindowSchema, bucketForWindow, reconcileCardWindows, synthesizeUnavailable, scrapeOneCard

### Community 175 - "d"
Cohesion: 0.50
Nodes (4): d(), gh(), mh(), u()

## Ambiguous Edges - Review These
- `fallbackSpec` → `provider scraper parsing & registry tests`  [AMBIGUOUS]
  test/unit.test.ts · relation: conceptually_related_to
- `llama.cpp Runtime Status INFO Window (slot/context load note)` → `UNAVAILABLE Status Semantics for Empty Balance / Missing Quota`  [AMBIGUOUS]
  config/cards/llama-cpp.json · relation: conceptually_related_to
- `Z.ai Card (GLM Coding Plan, hidden)` → `GLM 5h/weekly credit windows (described in notes, absent from windows array)`  [AMBIGUOUS]
  config/cards/zai.json · relation: implements
- `OpenRouter Card (hidden template, LLM router)` → `OpenRouter shared prepaid credit pool across upstream models (no declared windows)`  [AMBIGUOUS]
  config/cards/openrouter.json · relation: implements

## Knowledge Gaps
- **306 isolated node(s):** `llmquota-egui`, `Dashboard`, `Cards`, `Muted`, `ItalicMuted` (+301 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 982 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **17 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `main()` connect `text-render.ts` to `normalize.ts`, `source.ts`, `main`, `service.mjs Lean Windows Scraper and API Launcher`, `normalizeProviders Per-account Normalization and Ranking`?**
  _High betweenness centrality (0.175) - this node is a cross-community bridge._
- **Are the 26 inferred relationships involving `Tp()` (e.g. with `As()` and `bn()`) actually correct?**
  _`Tp()` has 26 INFERRED edges - model-reasoned connections that need verification._
- **What connects `llmquota-egui`, `Dashboard`, `Cards` to the rest of the system?**
  _306 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `unit.test.ts` be split into smaller, more focused modules?**
  _Cohesion score 0.01689083515796059 - nodes in this community are weakly interconnected._
- **Why does `renderText Human-readable CLI Report Renderer` connect `text-render.ts` to `provider_card.rs`?**
  _High betweenness centrality (0.084) - this node is a cross-community bridge._

### Low-confidence Hints
_AMBIGUOUS edges — the extractor was unsure. Verify before acting on these._

- **What is the exact relationship between `fallbackSpec` and `provider scraper parsing & registry tests`?**
  _Edge tagged AMBIGUOUS (relation: conceptually_related_to) - confidence is low._
- **What is the exact relationship between `llama.cpp Runtime Status INFO Window (slot/context load note)` and `UNAVAILABLE Status Semantics for Empty Balance / Missing Quota`?**
  _Edge tagged AMBIGUOUS (relation: conceptually_related_to) - confidence is low._