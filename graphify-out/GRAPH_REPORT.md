# Graph Report - llmquota  (2026-12-26)

## Corpus Check
- 214 files · ~417,741 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 16 file(s) not represented in the graph (top: (none) 6, .cmd 3, .ico 2)

## Summary
- 3020 nodes · 7114 edges · 165 communities (142 shown, 23 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 522 edges (avg confidence: 0.84)
- Token cost: 0 input · 0 output

## Community Hubs (Navigation)
- Usage Tracker Ingestion
- Server Settings Auth
- Local Usage Attribution
- Web UI Provider Card
- Shared Quota Types
- Agent Normalization Renewal
- Kimi Credentials Scraper
- Claude Scraper Parsing
- Plan Window Math
- Ollama Cloud Scraper
- Card Registry Summary
- Gemini Scraper Pools
- Agent CLI Metered
- Status Recommendation Rules
- Pulse Data and Web Sparkline
- Shared Windows Availability
- Scraper Collection Registry
- Agent State Source
- Web UI Card Styles
- Risk Enrichment Tests
- Provider Scraper Base
- DeepSeek Platform Usage
- HTTP Scraper Helpers
- Web UI Dashboard Order
- Text Render Formatting
- Mock State Generator
- Info Unavailable Buckets
- Raw Bucket Providers
- ChatGPT Scraper Auth
- Shared Card Spec Schema
- Model Catalogs OAuth
- Gemini Login Trae
- Web UI Card List
- Windsurf Quota Scraper
- Web UI API Client
- Grok XAI Scraper
- Shared Countdown Time Helpers
- Web UI Capacity Bar
- Web UI Entry Root
- Daemon Orchestration Tick
- Web UI Alerts Notifications
- Web UI Status Legend
- Web UI Card Editor Form
- Agent Smoke Tests
- Service Launcher Script
- Native Build Staging
- Kiro Scraper Parsing
- Native egui Preferences
- Native egui Data Grouping
- Native egui Root App
- Native egui Poll Parsing
- Native egui Worker Loop
- Native egui Popup Hover
- Native egui Test Server
- Native egui State Tone
- Native egui Top Models
- Native egui Card Renderer
- Native egui Pulse Data
- Native egui Sort Modes
- Native egui Status Meta
- Native egui Menus
- Native egui Models Display
- Native egui Renewal Logic
- Native egui Window Format
- Native egui App Helpers
- Native egui Theme Palette
- Native egui Header Chips
- Native egui Views Layout
- Native egui Worker Thread
- Shared App Brand Version
- Native egui Service Launch
- Native egui HTTP Client
- Native egui Sparkline Popup
- Scraper Registry Windows
- Risk Enrichment Cooldown
- Native egui Build Entry
- Vite Build Dependencies
- POSIX Service Script
- Autoprefixer Dependency
- Concurrently Dependency
- PostCSS Dependency
- React Types Dependency
- Native egui Package
- Native egui Pulse Widget
- TypeScript Compiler Config
- Native CI Workflow
- Package Scripts
- Runtime Dependencies
- Dev Dependencies
- Ollama Card Specs
- Agent Skill Workflow Docs
- Spend Only Scraper Plans
- Cross UI Info Only Rules
- Agent Query Payloads
- Trae Doubao Card Specs
- Windsurf Card Specs
- Web UI Hamburger Menus
- Web UI API Fetch Vite
- Gemini Google Card Specs
- Local Runtime Card Specs
- OpenCode Zen Card Spec
- Grok Card Spec
- DeepInfra DeepSeek Card Specs
- Windsurf Scraper Helpers
- Web UI Card Ordering
- Cursor Card Spec
- Novita Card Spec
- Z.ai Card Spec
- Web UI Pulse Sparkline
- Grok Billing Helpers
- Z.ai Scraper Helpers
- Fireworks HF Card Specs
- Qwen Card Spec
- Native Release Packaging
- Native egui Client Docs
- Web UI Capacity Bands
- Mistral Card Spec
- SDD Ledger Design
- Cohere Groq Templates
- Nebius Card Spec
- Replicate Card Spec
- SambaNova Card Spec
- SiliconFlow Card Spec
- Vertex AI Card
- Antigravity Query Attribution
- Baidu ERNIE Template
- Cerebras Template Card
- GitHub Copilot Card
- Tencent Hunyuan Template
- Lambda Labs Template
- Web UI Density Toggle Doc
- Status Summary Docs
- Scraperless Card Coverage
- Project Architecture Docs
- HTTP API Server
- Window Semantics Invariants
- Routing Headroom Rules
- Cursor Renewal Plans
- Ollama Scraperless Plans
- Card Registry Docs
- API Security Alerts Docs
- Card Persistence Alerts
- Router Gateway Cards
- Claude Kiro Card Specs
- Perplexity Spend Card Specs
- Windsurf Endpoint Plans
- Mock Gating Keys
- Release Verification Gates
- Deployment Service Docs
- Brand Favicon Screenshot
- Web UI Behavior Docs
- Reset Unknown Providers
- Kimi ChatGPT Card Specs
- Gemini App Card Plans
- Llama.cpp Probe Spec
- Grok Billing Plans
- Kiro Roadmap Plans
- Info Bucket Perplexity
- Trae Entitlements Plans
- Perplexity HTTP Retry Plans
- Hyperbolic Empty Wallet Rules
- State Refresh Launchers

## God Nodes (most connected - your core abstractions)
1. `Dashboard` - 67 edges
2. `strictNumber()` - 53 edges
3. `unavailableBucket()` - 49 edges
4. `LlmQuotaApp Root egui Application` - 46 edges
5. `planWindowBucket()` - 38 edges
6. `Provider` - 37 edges
7. `RawBucket` - 37 edges
8. `roundPct()` - 37 edges
9. `NormalizedQuotaBucket` - 35 edges
10. `roundMoney()` - 32 edges

## Surprising Connections (you probably didn't know these)

> Note: Two separate UIs coexist by design — the React web UI (`src/ui/`) and the native Rust/egui UI (`native/egui/`). Their presentation code is purposefully redundant; cross-community similarity edges between Web UI and Native egui code (or native and CLI/agent mirrors) are expected parity mirrors, not accidental duplication.
- `draw_window_row Quota Window Row Renderer` --semantically_similar_to--> `renderText Human-readable CLI Report Renderer`  [INFERRED] [semantically similar]
  native/egui/src/provider_card.rs → src/agent/cli.ts
- `SortMode` --semantically_similar_to--> `live CLI contract smoke assertions`  [INFERRED] [semantically similar]
  src/ui/lib/cardOrder.ts → test/agent-smoke.mjs
- `status_kind Status Precedence Classifier` --semantically_similar_to--> `normalizeProviders Per-account Normalization and Ranking`  [INFERRED] [semantically similar]
  native/egui/src/model.rs → src/agent/normalize.ts
- `prefs::save Atomic Tmp-Rename Preferences Saver` --semantically_similar_to--> `writeJsonAtomicWithRetry Tmp-Rename Writer with EPERM Retry`  [INFERRED] [semantically similar]
  native/egui/src/prefs.rs → src/atomic-write.ts
- `sort_groups Card Sort Modes Mirror` --semantically_similar_to--> `normalizeProviders Per-account Normalization and Ranking`  [INFERRED] [semantically similar]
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

## Communities (165 total, 23 thin omitted)

### Community 35 - "Usage Tracker Ingestion"
Cohesion: 0.12
Nodes (11): UsageTracker, attributeProvider(), collectAgyConversationAccounts(), readRange(), attributeProvider, collectAgyConversationAccounts, parseAgyRecord, parseClaudeRecord (+3 more)

### Community 6 - "Server Settings Auth"
Cohesion: 0.05
Nodes (51): RefreshRateLimiter, PulseSettings, PulseSettingsView, RateLimitVerdict, PulseSettingsFile, PulseSettingsPatch, AlertSettings, PulseCardSchedule (+43 more)

### Community 11 - "Local Usage Attribution"
Cohesion: 0.07
Nodes (46): Props, ModelRollup, Source, KimiModelInfo, BuildInput, ProviderModels, MockModelSpec, MockPulseProfile (+38 more)

### Community 15 - "Web UI Provider Card"
Cohesion: 0.09
Nodes (41): CardMenuProps, CardAlertInfo, CardRefreshInfo, CardViewInfo, DragProps, formatPulseRefresh(), formatPulseView(), pulseRangeFor() (+33 more)

### Community 20 - "Shared Quota Types"
Cohesion: 0.08
Nodes (35): DashboardSummary, QuotaSummary, NormalizedQuotaBucket, DashboardResponse, QuotaStateResponse, QuotaStateFile, ActiveAlert, StatusGroup (+27 more)

### Community 4 - "Agent Normalization Renewal"
Cohesion: 0.07
Nodes (61): ProviderMeta, CardBilling, AgentBucket, RenewalCarrier, AvailabilityRank, ExpiringRank, UtilizationRank, AgentModelUsage (+53 more)

### Community 10 - "Kimi Credentials Scraper"
Cohesion: 0.07
Nodes (47): KimiUsageResponse, BoosterWallet, KimiWebStats, AtomicJsonWriteOptions, KimiCredentialFile, KimiWebBalance, KimiWebCredential, Money (+39 more)

### Community 16 - "Claude Scraper Parsing"
Cohesion: 0.07
Nodes (43): ClaudeScrapeResult, MinorMoney, ClaudeCacheReason, ClaudeExtraUsage, ClaudeOverageSpendLimit, ClaudePrepaidCredits, ClaudeScraperDeps, ClaudeSpend (+35 more)

### Community 12 - "Plan Window Math"
Cohesion: 0.10
Nodes (48): CursorScraperDeps, CursorCaches, CursorQuotaCacheEntry, CursorTokenCacheEntry, TraeFetchJson, clamp(), decodeJwt(), jwtExpSeconds() (+40 more)

### Community 72 - "Ollama Cloud Scraper"
Cohesion: 0.18
Nodes (14): OllamaScraperDeps, OllamaCacheEntry, OllamaCaches, asRecord(), copyBuckets(), createOllamaCaches(), failureReason(), normalizeOllamaHost() (+6 more)

### Community 5 - "Card Registry Summary"
Cohesion: 0.07
Nodes (50): CardSaveResult, CardDeleteResult, CardLoadError, CardRegistry, CardSource, ProviderAvailability, BucketSpec, activeAlerts() (+42 more)

### Community 9 - "Gemini Scraper Pools"
Cohesion: 0.07
Nodes (51): GeminiAccount, ProfileFile, AntigravityModelCatalog, BucketInfo, FetchAvailableModelsResponse, GeminiClientKind, GeminiTier, LoadCodeAssistResponse (+43 more)

### Community 45 - "Agent CLI Metered"
Cohesion: 0.15
Nodes (18): ListPayload, QueryPayload, MeteredSummary, MeteredHeadline, Options, AgentSort, MeteredHeadlineKind, llmquota CLI main Entry Point (+10 more)

### Community 47 - "Status Recommendation Rules"
Cohesion: 0.17
Nodes (17): NormalizedWindow, BucketTemplate, UnavailableSpec, NormalizedProvider, RiskComputation, BucketStatus, TierType, WasteRiskLevel (+9 more)

### Community 18 - "Pulse Data and Web Sparkline"
Cohesion: 0.07
Nodes (36): UsagePulseProvider, PulseRangeSpec, PulseStack, UsagePulse, UsagePulseModel, UsagePulseView, Bucket, ModelStat (+28 more)

### Community 30 - "Shared Windows Availability"
Cohesion: 0.19
Nodes (25): RecommendedNext, ClassifiableBucket, OrderableBucket, SuppressibleBucket, WindowSpec, recommendedNext(), providerMeta(), accountHasHeadroom() (+17 more)

### Community 27 - "Scraper Collection Registry"
Cohesion: 0.12
Nodes (26): LoadedCard, ReadingFreshness, CardRefreshMeta, ClaudeWithMetaFn, ZaiWindow, formatDataAge(), formatRefreshCacheNotice(), readingFreshness() (+18 more)

### Community 52 - "Agent State Source"
Cohesion: 0.18
Nodes (16): ReadStateResult, AgentState, LoadedState, LoadOptions, StateSource, doRefresh(), fetchJson(), isStateFile() (+8 more)

### Community 32 - "Web UI Card Styles"
Cohesion: 0.10
Nodes (26): Props, CardLike, CountdownTimer, formatHMS, remainingSeconds, CurrencyBody, faviconCandidates, MeteredLine (+18 more)

### Community 0 - "Risk Enrichment Tests"
Cohesion: 0.02
Nodes (67): TrackerIngestBridge, CursorCallRecord, GeminiAppCallRecord, GrokCallRecord, KiroCallRecord, LlamaCppCallRecord, LlamaCppRawBucket, OllamaCloudCallRecord (+59 more)

### Community 1 - "Provider Scraper Base"
Cohesion: 0.06
Nodes (94): ClaudeAuthError, OauthRefreshSpec, HTTP_TIMEOUT_MS, accountModelSuffix, decodeJwt, failBuckets, HttpError (status, body, retryAfterSeconds), httpJson (retrying JSON fetch) (+86 more)

### Community 104 - "DeepSeek Platform Usage"
Cohesion: 0.27
Nodes (9): AmountBizData, DayUsage, ModelUsage, PlatformEnvelope, UsageItem, dayKey(), fetchDeepSeekPlatformUsage(), platformToken() (+1 more)

### Community 13 - "HTTP Scraper Helpers"
Cohesion: 0.07
Nodes (42): HttpError, HttpJsonResult, KeyAccount, ProviderScraper, CopilotQuotaSnapshot, CopilotUserResponse, ChecklistResponse, UsageItem (+34 more)

### Community 17 - "Web UI Dashboard Order"
Cohesion: 0.08
Nodes (40): PulseSettingsPatch, CardDensity, SortMode, Dashboard, Header, diffAlertArrivals(), pulseKeyOf(), byLabel() (+32 more)

### Community 21 - "Text Render Formatting"
Cohesion: 0.12
Nodes (32): CatalogSource, pctLine(), cardLabel(), resetCreditsOf(), catalogSourceLabel(), fmtPct(), fmtTokens(), formatCredits() (+24 more)

### Community 22 - "Mock State Generator"
Cohesion: 0.09
Nodes (32): BucketState, CardScenario, MockPulseRange, writeJsonAtomicWithRetry(), secondsUntilSundayUtc(), cardLevel(), clampPct(), freshWindow() (+24 more)

### Community 23 - "Info Unavailable Buckets"
Cohesion: 0.12
Nodes (29): GeminiAppScraperDeps, GeminiRecord, GeminiWindowTarget, LlamaCppScraperDeps, LlamaTextResponse, PerplexityScraperDeps, infoBucket(), parseRetryAfter() (+21 more)

### Community 3 - "Raw Bucket Providers"
Cohesion: 0.08
Nodes (61): OneCardScrape, RawBucket, DeepSeekBalanceResponse, FireworksScraperDeps, Reason, HuggingFaceScraperDeps, HyperbolicScraperDeps, KiroScraperDeps (+53 more)

### Community 34 - "ChatGPT Scraper Auth"
Cohesion: 0.12
Nodes (24): AuthFile, ResetCredit, SpendControlLimit, SubscriptionResponse, WhamCredits, WhamResetCredits, WhamUsage, Window (+16 more)

### Community 36 - "Shared Card Spec Schema"
Cohesion: 0.17
Nodes (22): CardSpec, CardSpecInput, CardWindow, BillingCycle, PaletteName, WindowDisplay, WindowKind, WindowTier (+14 more)

### Community 43 - "Model Catalogs OAuth"
Cohesion: 0.15
Nodes (18): CatalogResult, UsageItem, getOauthToken(), fetchAnthropicCatalog(), fetchCatalogsUncached(), fetchDeepInfraMonthly(), fetchDeepInfraMonthlyUncached(), listModels() (+10 more)

### Community 44 - "Gemini Login Trae"
Cohesion: 0.11
Nodes (20): ClientKind, gemini-login main OAuth flow, jwtPayload(), openBrowser(), slugFromEmail(), writeProfile(), ANTIGRAVITY_SCOPE, argv (+12 more)

### Community 48 - "Web UI Card List"
Cohesion: 0.15
Nodes (16): Editing, CardLoadError, LoadedCard, Palette, StatusMeta, isFullyUnavailable(), CardList(), messageOf() (+8 more)

### Community 49 - "Windsurf Quota Scraper"
Cohesion: 0.23
Nodes (19): WindsurfOrgPath, roundMoney(), asRecord(), parseWindsurfLegacyCredits(), parseWindsurfQuotaUsage(), scrapeWindsurf(), windsurfErrorReason(), windsurfMeteredOverageRow() (+11 more)

### Community 65 - "Web UI API Client"
Cohesion: 0.27
Nodes (13): ApiError, HealthStatus, apiFetch(), deleteCard(), failure(), fetchHealth(), fetchPulseSettings(), fetchQuotaState() (+5 more)

### Community 85 - "Grok XAI Scraper"
Cohesion: 0.33
Nodes (12): GrokPeriod, extractGrokOauthToken(), grokBillingErrorReason(), grokPlaceholder(), grokPlanRow(), grokProductNotes(), grokWalletRow(), isRecord() (+4 more)

### Community 92 - "Shared Countdown Time Helpers"
Cohesion: 0.27
Nodes (9): DurationOptions, Props, normalizeWindow(), formatResetLabel(), resetSeconds(), secondsUntilIso(), CountdownTimer(), formatHMS() (+1 more)

### Community 99 - "Web UI Capacity Bar"
Cohesion: 0.29
Nodes (9): FillBand, Props, bandFor(), CapacityBar(), hslToHex(), markerColor(), parseHex(), rgbToHue() (+1 more)

### Community 26 - "Daemon Orchestration Tick"
Cohesion: 0.10
Nodes (27): tick (daemon orchestration tick), withStateFileLock(), collectLocalUsageSnapshot(), collectReal(), mergePulseIntoDiskState(), pulseStateForWrite(), runOnce(), safeCall() (+19 more)

### Community 108 - "Web UI Alerts Notifications"
Cohesion: 0.28
Nodes (7): GlobalMenu(), ensureNotifyPermission(), loadSeenAlertIds(), notificationsSupported(), notifyAlertArrivals(), saveSeenAlertIds(), ALERTS_SEEN_KEY

### Community 109 - "Web UI Status Legend"
Cohesion: 0.22
Nodes (9): Legend(), statusMeta(), Legend, statusMeta, fallbackSpec, specFor, calculator risk & bucketStatus tests, provider scraper parsing & registry tests (+1 more)

### Community 125 - "Web UI Card Editor Form"
Cohesion: 0.33
Nodes (4): blankWindow(), CardEditor(), toDraft(), toPayload()

### Community 53 - "Agent Smoke Tests"
Cohesion: 0.11
Nodes (17): call(), run(), agy, agyModel, all, byAccount, cliPath, deepseek (+9 more)

### Community 63 - "Service Launcher Script"
Cohesion: 0.17
Nodes (13): log(), rotateIfStale(), stamp(), start(), stopAll(), writePrefixed(), children, DATA_DIR (+5 more)

### Community 91 - "Native Build Staging"
Cohesion: 0.17
Nodes (10): binDir, build, cargoDir, { cmd: cargo, envPath }, dest, env, manifest, repoRoot (+2 more)

### Community 93 - "Kiro Scraper Parsing"
Cohesion: 0.41
Nodes (11): asRecord(), kiroBonusSummary(), kiroHttpErrorReason(), kiroOverageLimitLabel(), kiroOverageStatus(), kiroResetEndMs(), kiroSubscriptionTitle(), kiroUsageUnavailable() (+3 more)

### Community 106 - "Native egui Preferences"
Cohesion: 0.42
Nodes (6): UiPrefs Local UI Preferences Struct, prefs::load Preferences Loader, prefs::save Atomic Tmp-Rename Preferences Saver, load_missing_or_corrupt_returns_default_and_round_trips(), normalize_sort_mode(), temp_dir()

### Community 19 - "Native egui Data Grouping"
Cohesion: 0.13
Nodes (34): Bucket Quota Window Data Struct, CardSpec Card JSON Struct, CardWindow, QuotaRenewal, UsageResetCredit, mk_bucket(), build_groups Card Grouping and Window Suppression, pool_order_rank Antigravity Pool Ordering Mirror (+26 more)

### Community 54 - "Native egui Root App"
Cohesion: 0.17
Nodes (8): LlmQuotaApp Root egui Application, View, WorkerHandle, pulse_key Provider and Account Composite Key, app_refresh_unlocks_and_settings_dedup_waits_for_snapshot(), Cards, Dashboard, now_epoch()

### Community 114 - "Native egui Poll Parsing"
Cohesion: 0.29
Nodes (7): PollOutcome, classify_quota_response Poll HTTP Classifier, classify_quota_response_handles_all_states(), dashboard_snapshot_accepts_fractional_activity_milliseconds(), Offline, Ready, StatePending

### Community 115 - "Native egui Worker Loop"
Cohesion: 0.36
Nodes (7): WorkerEvent, run_loop Worker Poll and Command Loop, send_status(), ActionDone, Snapshot, Status, WorkerEvent Worker-to-UI Event Channel Enum

### Community 116 - "Native egui Popup Hover"
Cohesion: 0.25
Nodes (5): HoverState, clamp_popup_pos(), clamp_popup_pos_keeps_popup_within_screen_margins(), esc_closes_focused_popup_until_blur(), hover_grace_keeps_popup_open_until_150ms_elapsed()

### Community 137 - "Native egui State Tone"
Cohesion: 0.50
Nodes (4): CardStateTone, Good, ItalicMuted, Muted

### Community 143 - "Native egui Top Models"
Cohesion: 0.67
Nodes (3): PulseModelStat, top_models(), top_models_sorts_descending_and_caps_at_four()

### Community 2 - "Native egui Card Renderer"
Cohesion: 0.08
Nodes (60): PaletteChipStyle, CardView, c3(), c4(), scale_rgb(), mono_semibold_font(), palette_chip_style Card Palette Color Mirror, draw_provider_chip() (+52 more)

### Community 29 - "Native egui Pulse Data"
Cohesion: 0.12
Nodes (26): PulseBucketStat, PulseTotals, PulseView, XAxisTick, XTickAnchor, build_pulse_view Pulse Bucket Aggregator, select_pulse_view Pulse Range Selector, bar_segment_heights Square-Root Segment Split (+18 more)

### Community 42 - "Native egui Sort Modes"
Cohesion: 0.14
Nodes (21): CardGroup, CardRow, SortMode, UtilWin, sort_groups Card Sort Modes Mirror, cmp_by_label(), cmp_desc_f64(), elapsed_pct_of() (+13 more)

### Community 62 - "Native egui Status Meta"
Cohesion: 0.14
Nodes (16): StatusKind, StatusMetaView, status_kind Status Precedence Classifier, status_meta Status Visual Metadata Mirror, status_label(), status_meta_and_palette_chip_style_match_web(), status_precedence_and_labels(), Cooldown (+8 more)

### Community 7 - "Native egui Menus"
Cohesion: 0.08
Nodes (45): Command, PopupPlacement, compute_popup_placement Menu Viewport Placement, row_text_rect(), card_refresh_patch Per-card Settings JSON Patch Builders, card_alert_patch(), card_view_patch(), card_menu Per-card Refresh and Alert Settings Menu (+37 more)

### Community 8 - "Native egui Models Display"
Cohesion: 0.07
Nodes (48): AlertItem, AlertSettings, CountdownKind, DashboardResponse, ModelUsage, ModelUsageWindows, MonthlyModelUsage, MonthlyUsage (+40 more)

### Community 90 - "Native egui Renewal Logic"
Cohesion: 0.35
Nodes (11): CardBilling, ResolvedRenewal, naive_date_in(), today_naive_date(), next_renewal Billing Cycle Date Calculator, resolve_renewal Renewal Source Precedence, add_months(), days_in_month() (+3 more)

### Community 97 - "Native egui Window Format"
Cohesion: 0.29
Nodes (11): Capacity, MeteredHeadline, metered_headline(), reset_seconds Reset Countdown Calculator, format_duration(), format_reset_label(), reset_countdown_unknown_and_rfc3339_offset(), BalanceUsd (+3 more)

### Community 24 - "Native egui App Helpers"
Cohesion: 0.13
Nodes (25): mk_bucket(), mk_card(), card_matches_filter Card Registry Search, estimate_card_height Card Height Estimator, orphan_provider_ids Unmatched Bucket Providers, pulse_view_and_note Per-card Pulse Window & Note, version_label_from_package_json Version Display Helper, build_card_shown_body Full Card PUT Body Builder (+17 more)

### Community 25 - "Native egui Theme Palette"
Cohesion: 0.12
Nodes (28): rgb(), setup_fonts_and_theme Fonts and Dark Visuals Setup, ACCENT_400, ACCENT_500, AMBER_300, BLUE_300, cubic_pt(), draw_refresh_icon() (+20 more)

### Community 50 - "Native egui Header Chips"
Cohesion: 0.23
Nodes (10): tint_over(), mono_font(), semibold_font(), theme::draw_provider_chip Palette Provider Chip Widget, draw_pill_chip(), paint_chip(), web_icon_button(), web_text_button() (+2 more)

### Community 61 - "Native egui Views Layout"
Cohesion: 0.21
Nodes (6): mono_semibold_font(), card_frame(), panel_card_frame(), card_border_stroke(), card_state_label Card Registry State Badge, plural_word()

### Community 102 - "Native egui Worker Thread"
Cohesion: 0.40
Nodes (7): recv_until(), spawn_worker Background HTTP Worker Spawner, PutSettings, fetch_now_reemits_pending_status_and_write_completes_after_pending_poll(), offline_worker_emits_status_without_root_and_stops_on_drop(), worker_put_writes_use_lazy_token_retry_no_origin_and_reload_on_success(), worker_refuses_redirects_and_hides_error_bodies()

### Community 110 - "Shared App Brand Version"
Cohesion: 0.22
Nodes (8): APP_VERSION / APP_VERSION_LABEL, APP_NAME, APP_TITLE, APP_VENDOR, APP_VERSION_LABEL, React root bootstrap, TypeScript compilerOptions, Vite build & path alias config

### Community 46 - "Native egui Service Launch"
Cohesion: 0.18
Nodes (18): find_repo_root Checkout Discovery for Auto-start, open_url_detached Validated External URL Launcher, resolve_node_program Node Binary Resolver, should_spawn Service Respawn Throttle, spawn_service_detached Detached Service Process Spawn, validate_base_url Loopback HTTP Base URL Guard, base_url_accepts_only_loopback_http(), browser_command() (+10 more)

### Community 58 - "Native egui HTTP Client"
Cohesion: 0.32
Nodes (13): call_with_token_retry Bearer Token Retry Wrapper, do_put_settings PUT /api/settings, do_refresh_card POST /api/cards/:id/refresh, do_set_card_shown PUT /api/cards/:id, fetch_token /api/session Token Fetch, format_refresh_result(), format_retry_after(), format_write_result() (+5 more)

### Community 78 - "Native egui Sparkline Popup"
Cohesion: 0.25
Nodes (11): draw_sparkline Pulse Sparkline and Hover Chart Popup, paint_stacked_bars Stacked Token Bar Painter, fmt_axis_tick(), fmt_rate(), fmt_rate_and_axis_ticks_match_js_boundaries(), draw_popup_chart(), draw_popup_contents(), effective_range_seconds() (+3 more)

### Community 80 - "Scraper Registry Windows"
Cohesion: 0.19
Nodes (14): SCRAPERS Registry Map, CardWindowSchema, formatDataAge, formatRefreshCacheNotice, readingFreshness, hiddenProviderIds (shown === false), bucketForWindow, reconcileCardWindows (+6 more)

### Community 81 - "Risk Enrichment Cooldown"
Cohesion: 0.18
Nodes (14): PRIORITY Constants, bucketStatus, markCooledDown, isCriticalRow / isHighRow, formatDuration, formatResetLabel (reset_unknown guard), resetSeconds (resets_at precedence), elapsedPctOf (+6 more)

### Community 89 - "Native egui Build Entry"
Cohesion: 0.23
Nodes (11): main Native Client Entry Point, parse_args CLI Argument Parser, attach_parent_console_if_needed(), llmquota-egui Cargo Package Manifest, llmquota_egui Library Crate Root, attach_parent_console_if_needed Windows Console Attach, package.json Project Manifest and Version 0.13.0, package.json npm Script Entry Points (+3 more)

### Community 130 - "Vite Build Dependencies"
Cohesion: 0.40
Nodes (4): vite@^6.4.6, @vitejs/plugin-react@^4.7.0, vite, @vitejs/plugin-react

### Community 138 - "POSIX Service Script"
Cohesion: 0.67
Nodes (3): kill_children(), on_stop(), run-service.sh script

### Community 28 - "Native egui Pulse Widget"
Cohesion: 0.10
Nodes (24): append_span(), AXIS_700, AXIS_LEFT, CHART_BOTTOM, CHART_H, CHART_TOP, CHART_W, GRID_800 (+16 more)

### Community 39 - "TypeScript Compiler Config"
Cohesion: 0.08
Nodes (23): compilerOptions, allowImportingTsExtensions, allowSyntheticDefaultImports, baseUrl, esModuleInterop, forceConsistentCasingInFileNames, isolatedModules, jsx (+15 more)

### Community 40 - "Native CI Workflow"
Cohesion: 0.09
Nodes (22): runs-on, steps, strategy, jobs, build, os, name, on (+14 more)

### Community 51 - "Package Scripts"
Cohesion: 0.11
Nodes (19): scripts, cards:check, dev, dev:mock, dev:real, gemini-login, native:build, native:test (+11 more)

### Community 70 - "Runtime Dependencies"
Cohesion: 0.16
Nodes (14): dependencies, express@^4.19.2, tsx@^4.11.0, zod@^3.23.8, description, engines, node, name (+6 more)

### Community 79 - "Dev Dependencies"
Cohesion: 0.14
Nodes (14): devDependencies, react@^18.3.1, react-dom@^18.3.1, tailwindcss@^3.4.4, @types/express@^4.17.21, @types/node@^20.12.12, @types/react-dom@^18.3.0, typescript@^5.4.5 (+6 more)

### Community 100 - "Ollama Card Specs"
Cohesion: 0.22
Nodes (10): Ollama Local Card (hidden, free/unlimited token usage tracking only), Ollama Cloud Card (hidden template), Ollama Cloud Monthly credits (optional periodic_fixed), Ollama (Cloud Provider), Ollama Cloud Purchased credits (metered currency, optional), Ollama Cloud Session 5h (optional five_hour periodic_fixed), Ollama Cloud Weekly (optional periodic_fixed), Ollama Local Runtime API (http://127.0.0.1:11434/) (+2 more)

### Community 101 - "Agent Skill Workflow Docs"
Cohesion: 0.20
Nodes (10): feat/quota-scrapers Feature Branch, Kimi Subagent model Alias Constraint, Read-Only Live Verification Protecting data/state.json, Sequential Subagent-Driven Development (No Parallel Implementers), Superpowers TDD and Subagent-Driven Development Skills, Refresh Writes Only data/agent-state.json via One-Shot Scrape, llmquota Agent CLI Skill Contract, CLI Flags (--list, --json, --refresh, --sort available/underutilized/expiring) (+2 more)

### Community 103 - "Spend Only Scraper Plans"
Cohesion: 0.24
Nodes (10): Decision 6: Spend-Only Providers Use infoBucket Not Metered spend_usd, Fireworks AI 30-Day Spend Scraper (scrapeFireworks), Fireworks Account Slug Discovery and FIREWORKS_ACCOUNT_SLUG, hashKey SHA-256 Credential Hash Prefix for Cache Keys, Hugging Face usage-v2 Nano-USD Billable Spend Formula, Hugging Face Inference Spend Scraper (scrapeHuggingFace), Spend-Only INFO Rows Never Routable as Capacity, Together Project API Key Requirement and UTC Yesterday Lag (+2 more)

### Community 105 - "Cross UI Info Only Rules"
Cohesion: 0.22
Nodes (9): info_only Bucket Flag, PRIORITY.INFO_ONLY (1000) and 'info' BucketStatus, src/types/quota.ts Runtime-Import-Free Contract, UI, Text Report and Agent Rendering of info_only and reset_unknown, Dark Surface Theme Tokens (bg-surface-950, #0E1013), Web UI Module Entry Point (/src/ui/main.tsx), Vite Web UI HTML Entry Shell (index.html), Rule That Native Client Never Reads or Writes data/state.json Directly (+1 more)

### Community 107 - "Agent Query Payloads"
Cohesion: 0.25
Nodes (9): DashboardResponse /api/quota-state Payload Struct, PulseSettingsView Settings and Schedule Struct, activeAlerts Derived Active Alert Set for Agents, listState Active Provider Listing Payload, matchByProvider Alias-based Provider Lookup, providerEntryKey NUL-delimited Provider Account Key, queryState Model/Account/Provider Query Resolution, recommendedNext Shared Top Recommendation Wrapper (+1 more)

### Community 111 - "Trae Doubao Card Specs"
Cohesion: 0.25
Nodes (8): Trae Card (ByteDance, hidden; enterprise seats unsupported), TRAE_COOKIE with TRAE_REGION=cn (credits mode), Trae CN aggregate reset unknown (reset_unknown semantics), TRAE_ACCESS_TOKEN with TRAE_REGION=intl (USD basic+bonus allowance, optional TRAE_GLOBAL_CLUSTER / TRAE_DEVICE_ID), ByteDance (Trae Provider), Trae Plan allowance (trae-usage, monthly periodic_fixed optional), Doubao Card (Volcengine Ark, hidden, console-only quota), ByteDance Volcengine Ark (Provider)

### Community 112 - "Windsurf Card Specs"
Cohesion: 0.36
Nodes (8): Windsurf Card (Codeium / Devin, hidden), Windsurf Daily (windsurf-daily, 24h periodic_fixed optional), Windsurf Monthly credits (windsurf-monthly-credits, optional), Windsurf On-demand credits (windsurf-overage, metered currency optional), Codeium / Windsurf (Provider), Windsurf Devin quotas Route A (daily + weekly), Windsurf legacy monthly prompt credits Route B, Windsurf Weekly (windsurf-weekly, periodic_fixed optional)

### Community 113 - "Web UI Hamburger Menus"
Cohesion: 0.25
Nodes (8): HamburgerMenu, CardMenu, CardMenuProps / CardRefreshInfo / CardViewInfo / CardAlertInfo, GlobalMenu, ensureNotifyPermission, notificationsSupported, notifyAlertArrivals, loadSeenAlertIds / saveSeenAlertIds

### Community 117 - "Web UI API Fetch Vite"
Cohesion: 0.29
Nodes (8): apiFetch, deleteCard, fetchHealth, refreshCard, saveCard, updatePulseSettings, getSessionToken, Vite dev server (usePolling watch, /api proxy)

### Community 118 - "Gemini Google Card Specs"
Cohesion: 0.38
Nodes (7): Antigravity agy Agent Harness, Gemini App 5h Session Window (optional, rolling_window), Gemini App Consumer Web Card (shown=false), Gemini App Weekly Window (optional, periodic_fixed 168h), Antigravity Card (id=gemini, label=Antigravity), Gemini AI Studio / API Card (id=google, shown=false), Google Code Assist Quota Source

### Community 120 - "Local Runtime Card Specs"
Cohesion: 0.29
Nodes (7): Chutes Hidden Template Card, Hyperbolic Credits Balance Window (metered currency), Hyperbolic Card (prepaid credits in native units, shown=false), llama.cpp Local Runtime Card (127.0.0.1:9931, shown=false), llama.cpp Runtime Status INFO Window (slot/context load note), LM Studio Local Runtime Card (no quota, shown=false), UNAVAILABLE Status Semantics for Empty Balance / Missing Quota

### Community 121 - "OpenCode Zen Card Spec"
Cohesion: 0.29
Nodes (7): OpenCode Zen 5 hour window (optional rolling_window), OpenCode Zen Card (hidden, OpenCode Go subscription; PAYG Zen balance unread), OpenCode Zen Monthly window (optional periodic_fixed), OpenCode Zen Weekly window (optional periodic_fixed), OPENCODE_API_KEY credential env var, OpenCode GET opencode.ai/zen/go/v1/usage, OpenCode (Provider)

### Community 122 - "Grok Card Spec"
Cohesion: 0.33
Nodes (7): Grok billing endpoint cli-chat-proxy.grok.com/v1/billing, Grok Card (xAI consumer subscription, distinct from developer api.x.ai credits, hidden), Grok Monthly window (xai-monthly, legacy optional periodic_fixed), Grok Prepaid wallet (xai-prepaid, metered currency optional), xAI (Provider), Grok Weekly window (xai-weekly, optional periodic_fixed), Grok CLI OAuth credential flow

### Community 123 - "DeepInfra DeepSeek Card Specs"
Cohesion: 0.33
Nodes (6): DeepInfra Model Catalog (api:deepinfra, monthly usage), DeepInfra Card, DeepInfra Balance & Spend Window (metered currency), DeepSeek Platform Catalog (api:deepseek, platform=deepseek), DeepSeek Metered Balance Window, DeepSeek Card

### Community 124 - "Windsurf Scraper Helpers"
Cohesion: 0.40
Nodes (6): windsurfOrgPath, windsurfOverageFromMicros, parseWindsurfLegacyCredits, parseWindsurfQuotaUsage, windsurfPlanEndRenewal, scrapeWindsurf

### Community 126 - "Web UI Card Ordering"
Cohesion: 0.40
Nodes (5): cardKey, moveKey, sortGroups, utilizationWindowsForGroup, utilization expiring sort tests

### Community 127 - "Cursor Card Spec"
Cohesion: 0.60
Nodes (5): Cursor Other Models Monthly Window (optional), Cursor Card (Anysphere, shown=false), Cursor Prepaid Credits Window (optional, metered), Cursor Models Monthly Window (optional), Cursor Unified Weekly Window (optional)

### Community 128 - "Novita Card Spec"
Cohesion: 0.50
Nodes (5): NOVITA_API_KEY credential env var, Novita GET /openapi/v1/billing/balance/detail (1/10000 USD units), Novita Balance window (novita-balance, metered currency), Novita AI Card (hidden template), Novita (Provider)

### Community 129 - "Z.ai Card Spec"
Cohesion: 0.40
Nodes (5): ZAI_API_KEY credential env var, Z.ai Card (GLM Coding Plan, hidden), GLM 5h/weekly credit windows (described in notes, absent from windows array), api.z.ai community-observed monitor endpoint, Zhipu AI (Provider)

### Community 131 - "Web UI Pulse Sparkline"
Cohesion: 0.40
Nodes (5): buildView, PulseSparkline, StackedBars, STACKS (Okabe-Ito stack colors), fmtTokens (re-export)

### Community 132 - "Grok Billing Helpers"
Cohesion: 0.40
Nodes (5): extractGrokOauthToken, grokPlanRow, grokWalletRow, parseGrokBilling, scrapeXai

### Community 133 - "Z.ai Scraper Helpers"
Cohesion: 0.50
Nodes (5): extractWindowObjects, normalizeWindow, scrapeAccount, scrapeZai, windowKind

### Community 134 - "Fireworks HF Card Specs"
Cohesion: 0.50
Nodes (4): Fireworks AI Card (shown=false), Fireworks 30-day Spend INFO Window (kind=other, display=note), Hugging Face Card (HF_TOKEN billing usage, shown=false), Hugging Face Inference Spend INFO Window (kind=other, display=note)

### Community 135 - "Qwen Card Spec"
Cohesion: 0.50
Nodes (4): Qwen Card (Alibaba Cloud ModelStudio, hidden), Qwen local token logs (catalog local:qwen, logs qwen), No public ModelStudio Token Plan quota endpoint, Alibaba Cloud (Qwen Provider)

### Community 136 - "Native Release Packaging"
Cohesion: 0.67
Nodes (4): Staged llmquota-egui Release Binary Artifact in bin/, Native Egui GitHub Actions Workflow, Multi-OS Build Matrix (Ubuntu, Windows, macOS), Native Rust Unit Test Step (npm run native:test)

### Community 14 - "Native egui Client Docs"
Cohesion: 0.05
Nodes (49): Antigravity Per-Account Pulse Matching via cli-*.log Emails, Antigravity fetchAvailableModels Per-Account Catalog, Claude Anthropic Models API Catalog with Observed Fallback, DeepInfra Monthly Token and Spend Line (usage.monthly), DeepSeek Platform Day-Granular Token Source (DEEPSEEK_PLATFORM_TOKEN), Four Disjoint Token Kinds (Fresh Input, Output, Cache Read, Cache Write), Header Token Pulse Sparkline (60 x 15s Slots, PULSE_RANGES), Kimi Model Resolution via kimi.log Startup Lines (+41 more)

### Community 140 - "Web UI Capacity Bands"
Cohesion: 1.00
Nodes (3): bandFor, CapacityBar, markerColor

### Community 141 - "Mistral Card Spec"
Cohesion: 0.67
Nodes (3): Mistral Card (hidden template, Le Chat / Codestral), Mistral per-key spend reporting, Mistral AI (Provider)

### Community 142 - "SDD Ledger Design"
Cohesion: 0.67
Nodes (3): Live SDD Ledger (.superpowers/sdd/progress.md), Tracked Orchestration Manifest (quota-scrapers-ledger.md), Two-Ledger Design (Live SDD Progress vs Tracked Manifest)

### Community 31 - "Status Summary Docs"
Cohesion: 0.10
Nodes (26): Invariant 3: keep secrets/state out of git, logs and reasons; plain files under data/, Injected scraper deps {fetchJson, env, nowMs} and TTL memoization honoring Retry-After, Provider support modules: base.ts (keyedAccounts/httpJsonMeta), credentials.ts, failure-reason.ts, ttl-cache.ts, Secret-safe error reasons via describeHttpFailure (provider + HTTP status only) and redirect/host discipline, src/server modules: index.ts Express, auth.ts guards/token, summary.ts, text-render.ts, windows[] fields: id matches model_id, kind, tier, hours, optional, display (percent|currency|note), limit_label, AVAILABLE requires at least one account with >=10% free in every declared cap kind (stacking rule), Metered next_pick eligibility via usableBackup (backup_enabled + funded); pure meter-only accounts stay eligible (+18 more)

### Community 33 - "Scraperless Card Coverage"
Cohesion: 0.09
Nodes (26): AGENTS.md Scraperless Cards Rule Bullet, docs/cards.md Starter Counts Update (27 Scraper-Backed + 20 Templates), Pinned 'scraperless audit' Test (27 SCRAPERS Keys), docs/setup.md#cards-without-a-quota-api Evidence Section, 20 Intentionally Scraperless Cards, describeHttpFailure Secret-Free HTTP Failure Mapper, src/scraper/providers/failure-reason.ts Module, Injectable keyedAccounts(baseVar, env) (+18 more)

### Community 37 - "Project Architecture Docs"
Cohesion: 0.13
Nodes (24): AGENTS.md agent hub and role-based documentation router, Invariant 7: native release executables staged in bin/ via native:build and gitignored, Invariant 2: data/state.json belongs to daemon; out-of-band scrapes use --out / SCRAPE_OUT, Invariant 5: one shared rule set in src/lib and calculator.ts; runtime-import-free types/quota.ts, Role-based reading graph routing each agent role to canonical owner docs, Runtime-only install with tsx as production dependency and package.json version source, Single-owner topic map: facts live in one owner doc and are linked elsewhere, System snapshot: daemon writes data/state.json, Express :8787 serves dist-ui, CLI and egui client (+16 more)

### Community 38 - "HTTP API Server"
Cohesion: 0.14
Nodes (24): CardEditor, toDraft, toPayload, CardList, applyPulseSettingsPatch, loadPulseSettingsFile, recordCardRefresh, savePulseSettingsFile (+16 more)

### Community 41 - "Window Semantics Invariants"
Cohesion: 0.13
Nodes (22): Invariant 1: never fabricate quota numbers or reset times (unavailableBucket, reset_unknown), CLI status vocabulary (available, backup, cooldown, metered, info, unavailable) and info_only/reset_unknown shapes, src/lib pure cross-layer helpers (status, windows, availability, recommend, utilization, alerts, pulse, credits), Scraper conventions: pure RawBucket producers via planWindowBucket/infoBucket/unavailableBucket, downstream enrich/gate, info_only rows render INFO chip and capacity.reset_unknown rows render unknown reset, gateBlockedPlanWindows() in src/lib/availability.ts stamps all account plan windows priority 999 when a cap kind is exhausted, Canonical info_only semantics: infoBucket, INFO chip, priority 1000, excluded from plan/nextPick/backup/summary/alerts/cooldowns, Antigravity poolOrderRank sorts Claude pools after Gemini pools (mirrored as pool_order_rank in native client) (+14 more)

### Community 55 - "Routing Headroom Rules"
Cohesion: 0.13
Nodes (18): accountHasHeadroom (per cap-kind), hasRoutingHeadroom, nextPickEligible, providerAvailability, usableBackup, freePct, meteredHeadline (balance > credits > spend), summarizeMetered (+10 more)

### Community 56 - "Cursor Renewal Plans"
Cohesion: 0.17
Nodes (17): Files never loaded for general context (HANDOFF, DEPLOY.local, superpowers plans, scraper-plan), src/scraper modules: index.ts orchestrator, collect.ts SCRAPERS, cards.ts reconcile, calculator.ts, mock-generator.ts, Placeholder vs declared windows: reconcileCardWindows synthesizes UNAVAILABLE unless optional or lone undeclared placeholder, Declared window never silently dropped; optional:true omitted on plan absence; undeclared placeholder suppresses synthesis, Provider-reported renewals (ChatGPT, Cursor, Kiro, Trae Intl, Windsurf) and non-renewal exclusions (Grok period end, Gemini windowRefreshesAt), Cursor CURSOR_API_KEY (User key crsr_ not Admin) exchanged for ~1h JWT; CURSOR_COOKIE used only when key unset, Cursor legacy monthly pools vs unified cursor-unified-weekly, usage-summary fallback, cursor-credits and cursor-usage placeholder, Windsurf WINDSURF_API_KEY + DEVIN_ORG_ID (org id vs slug paths with 404-only alternate fallback, never switch orgs) (+9 more)

### Community 57 - "Ollama Scraperless Plans"
Cohesion: 0.13
Nodes (17): 20 scraperless template cards grouped 2+5+6+5+2 with windows:[] and no SCRAPERS entry, Starter library: 47 cards = 27 scraper-backed (6 shown by default) + 20 hidden scraperless templates, Ollama Cloud OLLAMA_API_KEY Bearer only to ollama.com vs OLLAMA_HOST local proxy without Authorization (key never forwarded), Ollama Cloud 10 req/min per-user shared rate limit, >=60s cache and Retry-After cached backoff; only /api/balance read, Ollama Cloud mapping: modern ollama-monthly from remaining balance_usd vs allowance_usd, legacy session/weekly, ollama-purchased wallet, Pinned scraperless audit test in test/unit.test.ts pinning SCRAPERS at 27 keys, 20 scraperless card reasons: cloud IAM/SigV4/TC3 signing, browser-only cookies, retired SiliconFlow 410, Bedrock billed queries, Gemini App docs updates (.env.example GEMINI_WEB_*, setup.md section, cards.md 47=17+30 counts at time of plan, AGENTS.md bullet) (+9 more)

### Community 59 - "Card Registry Docs"
Cohesion: 0.18
Nodes (16): Invariant 4: card registry rules (overrides, shown:false, url vs website, palette, billing), PUT/DELETE /api/cards/:id card writes to data/cards; DELETE shipped card returns 409, POST /api/cards/:id/refresh bucket-only force:true merge honoring backoffs and 409 on mock state, Card refresh rate limits (10 s per card, 30/min overall, HTTP 429 with Retry-After), src/cards modules: spec.ts (zod), vocab.ts (no zod), renewal.ts, registry.ts (mtime cache, overlay CRUD), Extending guide: add card, register scraper, single SOURCES log list, declared windows, billing, classifyRisk thresholds, src/scraper/usage modules: local-usage.ts SOURCES incremental tracker, pulse.ts grid builder, catalogs.ts, build.ts, Dynamic registry re-scan with mtime cache, last-wins overlay and writes only to data/cards (+8 more)

### Community 60 - "API Security Alerts Docs"
Cohesion: 0.17
Nodes (16): Invariant 8: alerts derived via computeActiveAlerts; only firing state in data/alerts.json, Agent env vars LLMQUOTA_STATE, LLMQUOTA_AGENT_STATE, LLMQUOTA_API, LLMQUOTA_AUTO_REFRESH, LLMQUOTA_MAX_AGE_SEC, LLMQUOTA_REFRESH_TIMEOUT_MS, Agent data resolution order: GET /api/quota-state -> data/state.json -> one-shot scrape when stale, npm run test:agent live-data smoke test (providers, Agy accounts, sorts, unknown query), Edge-only notifications via planAlertNotifications (data/alerts.json silent first-arm) and UI diffAlertArrivals, Derived active alert set via computeActiveAlerts() (threshold and unavailable kinds, info_only excluded), No CORS headers, DNS-rebinding Host guard (403) and non-loopback Origin rejection on mutations, GET /api/quota-state returning {state, summary, cards, card_errors, pulse_settings, alerts} with ?provider= slice (+8 more)

### Community 64 - "Card Persistence Alerts"
Cohesion: 0.15
Nodes (16): cardDirs (CARD_DIRS precedence), deleteCard (refuses shipped cards), findCard, loadRegistry (cached card loader), saveCard (atomic user override write), writableCardDir (last directory), toFileJson, Minimal .env Loader (+8 more)

### Community 66 - "Router Gateway Cards"
Cohesion: 0.15
Nodes (15): AI_GATEWAY_API_KEY credential env var, OPENROUTER_API_KEY credential env var, OpenRouter Card (hidden template, LLM router), OpenRouter GET /api/v1/credits, OpenRouter GET /api/v1/auth/key, OpenRouter shared prepaid credit pool across upstream models (no declared windows), OpenRouter (Provider), Requesty Card (hidden LLM router, spend per key) (+7 more)

### Community 67 - "Claude Kiro Card Specs"
Cohesion: 0.14
Nodes (15): Claude 5h Session Window (claude-5h, rolling_window), Anthropic API Model Catalog (api:anthropic), Claude Backup Balance Window (claude-backup, metered currency), Claude Card (Anthropic, id=anthropic), Claude Token Log Source (logs=claude), Claude Weekly Window (claude-weekly, periodic_fixed 168h), Azure OpenAI Hidden Template Card, AWS Bedrock Hidden Template Card (+7 more)

### Community 68 - "Perplexity Spend Card Specs"
Cohesion: 0.17
Nodes (15): Perplexity Agentic Research (perplexity-agentic, other/metered display note), PERPLEXITY_SESSION_TOKEN Bearer or PERPLEXITY_COOKIE auth env vars, Perplexity Card (hidden, remaining-only INFO rows), Perplexity Labs (perplexity-labs, other/metered display note), Policy: no percent bars, denominators or reset countdowns inferred for remaining-only counts, Perplexity Pro Search (perplexity-pro, other/metered display note), Perplexity AI (Provider), Perplexity GET /rest/rate-limit/all (+7 more)

### Community 69 - "Windsurf Endpoint Plans"
Cohesion: 0.17
Nodes (15): Globally Reserved SDD Task Numbers 1-22, docs/scraper-plan.md Endpoint Contract Spec, Work-Package Contracts WP-00 through WP-09, 404-Only Organization Path Fallback (windsurfOrgPath / DEVIN_ORG_ID), windsurf-daily (24h) and windsurf-weekly (168h) Optional Windows, hide_daily_quota and hide_weekly_quota Capability Omission Flags, windsurf-monthly-credits Legacy Window and planEnd Renewal, windsurf-overage Metered Overrun USD Row (from Micros) (+7 more)

### Community 71 - "Mock Gating Keys"
Cohesion: 0.15
Nodes (15): accountKey (provider\0account), gateBlockedPlanWindows, resetCreditsOf, pulseKeyOf (provider\0account), bucketKey / isNextPick, recommendedNext, pickTopRecommendation, sortByRoutingPriority (+7 more)

### Community 73 - "Release Verification Gates"
Cohesion: 0.15
Nodes (14): Invariant 9: typecheck gate and annotated v<version> tags on every shared push, Release and push checklist: clean gates, fresh tag check, npm version, README row, annotated tag, push --follow-tags, Release prohibitions: never push local/runbook or DEPLOY.local.md, never reuse tags or force-push master, keep bin/ uncommitted, Verification matrix by change area (typecheck, ui:build, scrape:mock --out, cards:check, npm test, native gates), Cursor verification gates: focused cursor tests GREEN, npm test, npm run typecheck, npm run cards:check and pre-commit secret scans, Cursor 14 unit tests in test/unit.test.ts via cursorMod namespace import and cursor*-prefixed helpers (zero network I/O), Gemini App verification gates (unit tests, npm test, typecheck, cards:check) and secret scans, Gemini App 13 unit tests via geminiAppMod import covering WP-06 matrix, reconciliations and StateSchema validation (+6 more)

### Community 74 - "Deployment Service Docs"
Cohesion: 0.16
Nodes (14): Invariant 6: commit rebuilt dist-ui and keep Vite usePolling true, Invariant 10: Windows logon task LLM Quota Dashboard and stop-service.cmd, Committed CSS bundle /assets/index-CEjFWxTg.css, Prebuilt dashboard HTML entry shell (dark theme, #root mount point), Committed JS module bundle /assets/index-CqbyzrqZ.js, GET /api/health and GET /api/cards diagnostics (card_errors, orphan_providers, cards_without_data, writable_dir), npm run cards:check and resilient zod loading that keeps previous good card on error, Restart-needed table: scraper/server yes, UI yes after ui:build, card JSON no (mtime re-scan) (+6 more)

### Community 75 - "Brand Favicon Screenshot"
Cohesion: 0.24
Nodes (14): dist-ui 16x16 Favicon PNG (Cyan Wave Mark), dist-ui 32x32 Favicon PNG (Cyan Wave Mark), dist-ui 64x64 Favicon PNG (Cyan Wave Mark), dist-ui Favicon SVG (Cyan Wave and Pulse Line), Next Pick Recommendation Banner (Gemini 2.5 Pro via Antigravity), LLMQuota Dashboard Screenshot in Mock Data Mode, Provider Subscription Quota Cards (Antigravity, DeepSeek, DeepInfra, Kimi, ChatGPT, Claude), Status Legend (High Priority, Active, Cooldown, Metered Standby, Unavailable) (+6 more)

### Community 76 - "Web UI Behavior Docs"
Cohesion: 0.23
Nodes (14): CLI --sort default|available|underutilized|expiring using shared src/lib/utilization.ts helpers, React UI components (ProviderCard, ProviderChip, CardList, CardEditor, Dashboard, PulseSparkline, HamburgerMenu), Card order modes (A-Z, Most available, Most underutilized, Use it or lose it, Custom drag order in localStorage), HamburgerMenu portal component for card/global menus and checked (settings.json) rows for hand-edited values, Pulse graph ranges 15m/1h/8h/24h via 24h retained events and pre-aggregated views; no graph on zero tokens, Refresh rate (default 20s, options 10/20/60/120/300s) and Smart quiet (5m idle drops to 5-minute checks), Most available sort (rankAvailability): remaining % on highest-level window (monthly>weekly>5h), then metered balance, Use it or lose it sort (rankExpiring, --sort expiring): least time left among plan windows with >=10% free (+6 more)

### Community 77 - "Reset Unknown Providers"
Cohesion: 0.18
Nodes (14): reset_unknown Capacity Flag, PRIORITY.UNKNOWN_RESET (50) Risk Rule, Decision 7: OpenCode Go Windows Hosted on Existing opencode-zen Card, Idle Token Pass Window reset_unknown Handling, OpenCode Go GET opencode.ai/zen/go/v1/usage Endpoint, opencode-zen 5h, Weekly and Monthly Optional Plan Windows, Undeclared opencode-go-usage Placeholder, OpenCode Go Scraper (scrapeOpenCodeZen) (+6 more)

### Community 82 - "Kimi ChatGPT Card Specs"
Cohesion: 0.18
Nodes (13): Kimi Card (Moonshot AI, shown by default), Kimi 5h session window (kimi-5h, five_hour rolling_window), Kimi backup balance window (kimi-backup, metered micro-cents to USD), Kimi Monthly window (kimi-monthly, monthly periodic_fixed), Kimi usage logs and catalog (logs: kimi, catalog: api:kimi), Kimi Weekly window (kimi-weekly, weekly periodic_fixed), Moonshot AI (Provider), ChatGPT Card (OpenAI, shown by default) (+5 more)

### Community 83 - "Gemini App Card Plans"
Cohesion: 0.22
Nodes (13): Three separate Google cards: gemini (Antigravity), google (AI Studio, scraperless), gemini-app (consumer web), Antigravity (gemini) one card per Google account via ~/.gemini-profiles OAuth and retrieveUserQuota merged pools, Tracked cards master credential and endpoint matrix, Gemini App manual GEMINI_WEB_COOKIE (SID, HSID, OSID, etc.), GEMINI_WEB_ACCOUNT_INDEX (/u/N) and GEMINI_WEB_LABEL, Gemini App scraper implementation plan (Task 15): stateless cookie-based consumer web 5h and weekly compute pools, src/scraper/providers/gemini-app.ts pure parseGeminiUsageGraphql(text, nowMs) and buildGeminiUsageUrl(accountIndex) plus scrapeGeminiApp(deps), New hidden card config/cards/gemini-app.json (sky, order 40, gemini-app-5h and gemini-app-weekly optional) and SCRAPERS['gemini-app'], Gemini App transport uses raw deps.fetch + res.text() stripping anti-XSSI )]}' prefix instead of httpJsonMeta (+5 more)

### Community 84 - "Llama.cpp Probe Spec"
Cohesion: 0.22
Nodes (13): llama.cpp probe flow: GET /health (public, 503 loading) -> GET /props -> conditional /slots and plain-text /metrics (skip on 501), llama.cpp LLAMA_CPP_BASE_URL clean http(s) validation (no userinfo, default 9931) and LLAMA_CPP_API_KEY over LLAMA_API_KEY, llama.cpp emits ONE info_only runtime status note row (model alias, slots busy, n_ctx, sleeping, deferred) never a quota bar, llama.cpp scope cuts: no inference, no POST /props, no /models, never pass fail_on_no_slot (even =0), never persist prompt/model_path, config/cards/llama-cpp.json declaring optional llama-cpp-runtime note window (keeps url 127.0.0.1:9931, teal, order 445) and SCRAPERS['llama-cpp'], llama.cpp plan Global Constraints (shared 17 rules, no inference calls, no prompt/path leakage, no metrics-to-history rollups), llama.cpp docs updates (.env.example LLAMA_CPP_BASE_URL/API_KEY, setup.md section, AGENTS.md bullet; no cards.md change), llama.cpp runtime scraper implementation plan (Task 21): one read-only info_only runtime row for hidden llama-cpp card (+5 more)

### Community 86 - "Grok Billing Plans"
Cohesion: 0.24
Nodes (12): Grok GROK_OAUTH_TOKEN wins over read-only ~/.grok/auth.json oidc entry; never refreshes single-use tokens or mixes accounts, Grok xai-weekly/monthly creditUsagePercent, xai-prepaid (backup_enabled unset), cli-chat-proxy host only and xAI AUP minutes cadence, config/cards/xai.json hidden card with 3 optional windows (xai-weekly, xai-monthly, xai-prepaid) and SCRAPERS['xai'], Grok plan Global Constraints (shared 17 rules, AUP compliance, consumer OAuth never sent to api.x.ai), Grok docs updates (.env.example GROK_* blanks with AUP warnings, setup.md Grok section, AGENTS.md bullet), Grok consumer billing scraper implementation plan (Task 13) on hidden card xai, src/scraper/providers/xai.ts pure extractGrokOauthToken(authJson, nowMs), parseGrokBilling(payload, nowMs, opts) and scrapeXai(deps), Grok read-only OAuth resolution (GROK_OAUTH_TOKEN env wins, else ~/.grok/auth.json oidc entry, never writes or refreshes) (+4 more)

### Community 87 - "Kiro Roadmap Plans"
Cohesion: 0.23
Nodes (12): Kiro GetUsageLimits POST q.us-east-1.amazonaws.com with tokentype API_KEY, nextDateReset monthly renewal, kiro-usage placeholder, Kiro kiro-monthly plan-only (currentUsage - currentOverages)/usageLimit and kiro-overage postpaid spend_usd (backup_enabled unset), config/cards/kiro.json kiro-monthly (optional:false) and kiro-overage (optional:true), SCRAPERS['kiro'] and undeclared kiro-usage placeholder, Kiro plan Global Constraints (shared 17 rules, postpaid spend_usd never backup_enabled, no OAuth SQLite in MVP), Kiro docs updates (.env.example KIRO_API_KEY, setup.md Kiro section, AGENTS.md Kiro bullet), Kiro scraper implementation plan (Task 9): paid-plan monthly credits and optional postpaid overage spend via KIRO_API_KEY, src/scraper/providers/kiro.ts pure parseKiroUsageLimits(payload, nowMs) and scrapeKiro(deps) over httpJsonMeta, Kiro plan Plan Notes and Reconciliations (nextDateReset epoch seconds validation, bonus expiresAt never reset, strictNumber) (+4 more)

### Community 88 - "Info Bucket Perplexity"
Cohesion: 0.17
Nodes (12): balance_count and balance_unit_label Capacity Fields, finalizeBuckets Downstream Enrichment Boundary, infoBucket Shared Builder, Shared Pure Rules in src/lib/ and calculator.ts, strictNumber and timestampMsFrom Parsers, Undeclared perplexity-usage Failure Placeholder, Forbidden Perplexity Credit/User/SSE Routes in MVP, Four Optional Note Windows (perplexity-pro, research, labs, agentic) (+4 more)

### Community 94 - "Trae Entitlements Plans"
Cohesion: 0.20
Nodes (12): Cloud-IDE-JWT Authorization Scheme and Cloud-IDE Headers, Trae CN Cookie Exchange Route (GetUserToken to v2 Entitlements), isTraeEnterpriseJwt Local Enterprise JWT Guard, Undeclared trae-entitlements Failure Placeholder, Trae International USD Allowance Route (TRAE_REGION=intl), Forbidden Trae ExchangeToken and ide_user_ent_usage Endpoints, parseTraeCnEntitlements Aggregate vs Pack-Sum Mapper, parseTraeIntlEntitlements Combined Basic+Bonus USD Mapper (+4 more)

### Community 95 - "Perplexity HTTP Retry Plans"
Cohesion: 0.18
Nodes (11): httpJsonMeta Single-Attempt HTTP Metadata Helper, parseRetryAfter Header Parser, PERPLEXITY_SESSION_TOKEN Bearer Precedence over PERPLEXITY_COOKIE, Cloudflare cf-mitigated Challenge and 429 Retry-After Handling, Perplexity GET /rest/rate-limit/all Endpoint, Raw fetch + res.text() Transport Instead of httpJsonMeta, Perplexity Scraper Module (src/scraper/providers/perplexity.ts), SCRAPERS['perplexity'] Registration (18 to 19 keys) (+3 more)

### Community 96 - "Hyperbolic Empty Wallet Rules"
Cohesion: 0.20
Nodes (11): info_only Routing, Summary, Alert and Availability Exclusions, Empty Wallet as unavailableBucket Rather Than $0 Metered Row, Hyperbolic Raw Credits as balance_credits (Never Converted to USD), Hyperbolic Balance Scraper (scrapeHyperbolic), Decision 4: Empty Wallet UNAVAILABLE Because $0 Metered Rows Are Next-Pick Eligible, Decision 5: Hyperbolic Credits Reported Raw Without USD Conversion, Respect available:false Sibling Gating and Metered-Last Rule, Derived Active Alerts Mirrored in CLI alerts Array (+3 more)

### Community 98 - "State Refresh Launchers"
Cohesion: 0.25
Nodes (11): register-startup-task.ps1 Windows Logon Scheduled Task, run-service.sh POSIX Scraper and API Pair Supervisor, service.mjs Lean Windows Scraper and API Launcher, portServed Port 8787 Occupancy Check, rotateIfStale Daily service.log Rotation, Agent CONFIG Paths and Refresh Policy, doRefresh One-shot Scraper Subprocess Runner, loadState Staleness-aware State Loader (+3 more)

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
- **306 isolated node(s):** `Offline`, `StatePending`, `ActionDone`, `Status`, `Good` (+301 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 850 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **23 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `llmquota CLI main Entry Point` connect `Agent CLI Metered` to `Agent Normalization Renewal`, `Agent State Source`, `Native egui Build Entry`, `State Refresh Launchers`, `Agent Query Payloads`?**
  _High betweenness centrality (0.239) - this node is a cross-community bridge._
- **Are the 5 inferred relationships involving `Dashboard` (e.g. with `loadCardDensity()` and `availability & headroom gating tests`) actually correct?**
  _`Dashboard` has 5 INFERRED edges - model-reasoned connections that need verification._
- **What connects `Offline`, `StatePending`, `ActionDone` to the rest of the system?**
  _306 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Usage Tracker Ingestion` be split into smaller, more focused modules?**
  _Cohesion score 0.12 - nodes in this community are weakly interconnected._
- **Why does `renderText Human-readable CLI Report Renderer` connect `Agent CLI Metered` to `Native egui Card Renderer`?**
  _High betweenness centrality (0.098) - this node is a cross-community bridge._

### Low-confidence Hints
_AMBIGUOUS edges — the extractor was unsure. Verify before acting on these._

- **What is the exact relationship between `fallbackSpec` and `provider scraper parsing & registry tests`?**
  _Edge tagged AMBIGUOUS (relation: conceptually_related_to) - confidence is low._
- **What is the exact relationship between `llama.cpp Runtime Status INFO Window (slot/context load note)` and `UNAVAILABLE Status Semantics for Empty Balance / Missing Quota`?**
  _Edge tagged AMBIGUOUS (relation: conceptually_related_to) - confidence is low._