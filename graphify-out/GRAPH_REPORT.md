# Graph Report - llmquota  (2026-12-27)

## Corpus Check
- 484 files · ~638,769 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 25 file(s) not represented in the graph (top: (none) 8, .jsonl 7, .cmake 3)

## Summary
- 5898 nodes · 14490 edges · 273 communities (249 shown, 24 thin omitted)
- Extraction: 89% EXTRACTED · 11% INFERRED · 0% AMBIGUOUS · INFERRED: 1612 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `64eeeca9`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- Controller
- formatResetLabel (reset_unknown guard)
- provider_card.rs
- claude.rs
- utilization.ts
- widgets.cpp
- Rust architecture
- settings_menu.rs
- model.rs
- spend.rs
- Xp
- card_menu
- Ctx
- At
- LLMQuota Native Rust and egui Desktop Client (llmquota-egui)
- ProviderCard.tsx
- theme.rs
- Dashboard.tsx
- lib/pulse.ts
- model.hpp
- catalogLabelFor
- index-DojFzsMI.js
- Channel
- Error
- app.rs
- tray.rs
- popup_contents
- strict_number
- pulse_widget.rs
- src/pulse.rs
- unit.test.ts
- Metered next_pick eligibility via usableBackup (backup_enabled + funded); pure meter-only accounts stay eligible
- ProviderCard
- 20 Intentionally Scraperless Cards
- trae.rs
- layout.cpp
- spec.ts
- LLMQuota by Threadbull: local-only fuel gauge for LLM subscriptions for humans and agents
- CardEditor
- compilerOptions
- steps
- Canonical info_only semantics: infoBucket, INFO chip, priority 1000, excluded from plan/nextPick/backup/summary/alerts/cooldowns
- gemini.rs
- core/src/agent.rs
- PulseView
- rules.rs
- record.rs
- mock.rs
- Json
- dates.cpp
- src/main.cpp
- scripts
- r
- text.rs
- algorithm
- hasRoutingHeadroom
- src/scraper/providers/cursor.ts pure mappers (parseCursorPeriodUsage, parseCursorUsageSummary) and scrapeCursor over httpJsonMeta
- src/scraper/providers/ollama-cloud.ts pure parseOllamaBalance(payload, nowMs), normalizeOllamaHost(host) and scrapeOllamaCloud(deps)
- client.rs
- Card JSON specification: identity, url (console) vs website (footer), palette names, order, usage, agent
- Version 0.13.0 highlights (security hardening, derived alerts, 27 scraper cards, info_only/reset_unknown)
- server/src/lib.rs
- compact.rs
- path
- toFileJson
- LlmQuotaApp
- OpenRouter Card (hidden template, LLM router)
- Claude Card (Anthropic, id=anthropic)
- Perplexity Card (hidden, remaining-only INFO rows)
- Work-Package Contracts WP-00 through WP-09
- package.json
- resetCreditsOf
- Tracker
- Verification matrix by change area (typecheck, ui:build, scrape:mock --out, cards:check, npm test, native gates)
- Prebuilt dashboard HTML entry shell (dark theme, #root mount point)
- dist-ui Favicon SVG (Cyan Wave and Pulse Line)
- Card order modes (A-Z, Most available, Most underutilized, Use it or lose it, Custom drag order in localStorage)
- OpenCode Go Scraper (scrapeOpenCodeZen)
- express.rs
- devDependencies
- formatDataAge
- settings.rs
- Kimi Card (Moonshot AI, shown by default)
- Tracked cards master credential and endpoint matrix
- src/scraper/providers/llama-cpp.ts pure parseLlamaPromMetrics(text), buildLlamaRuntimeInfo(input) and scrapeLlamaCpp(deps)
- Resp
- Grok xai-weekly/monthly creditUsagePercent, xai-prepaid (backup_enabled unset), cli-chat-proxy host only and xAI AUP minutes cadence
- Phased roadmap Phases 0-4 and per-scraper definition of done (fake-token fixtures, shown:false until live verified)
- infoBucket Shared Builder
- package.json npm Script Entry Points
- platform/src/autostart.rs
- build-native.mjs
- time.ts
- tick.rs
- Trae Entitlements Scraper Module (src/scraper/providers/trae.ts)
- httpJsonMeta Single-Attempt HTTP Metadata Helper
- Empty Wallet as unavailableBucket Rather Than $0 Metered Row
- h0
- ym
- usage/build.rs
- Ollama Cloud Card (hidden template)
- Sequential Subagent-Driven Development (No Parallel Implementers)
- steps
- Shared Spend TTL Memo (src/scraper/providers/ttl-cache.ts, memoTtl)
- base.rs
- reset_unknown Capacity Flag
- scrape.rs
- S
- kp
- quota.ts
- core/src/cards.rs
- Trae Card (ByteDance, hidden; enterprise seats unsupported)
- Windsurf Card (Codeium / Devin, hidden)
- corpus.rs
- chatgpt.rs
- UsagePulseProvider
- steps
- cursor.rs
- Gemini App Consumer Web Card (shown=false)
- llmquota Rust server rewrite plan
- Hyperbolic Card (prepaid credits in native units, shown=false)
- OpenCode Zen Card (hidden, OpenCode Go subscription; PAYG Zen balance unread)
- Grok Card (xAI consumer subscription, distinct from developer api.x.ai credits, hidden)
- DeepInfra Card
- tracker.rs
- api.ts
- replay.rs
- Cursor Card (Anysphere, shown=false)
- Novita GET /openapi/v1/billing/balance/detail (1/10000 USD units)
- Z.ai Card (GLM Coding Plan, hidden)
- vite
- Lan
- viewer/src/main.rs
- service.cpp
- Fireworks 30-day Spend INFO Window (kind=other, display=note)
- Qwen Card (Alibaba Cloud ModelStudio, hidden)
- Staged llmquota-egui Release Binary Artifact in bin/
- PulseSettings
- s
- estimate_card_height
- bandFor
- Mistral Card (hidden template, Le Chat / Codestral)
- Two-Ledger Design (Live SDD Progress vs Tracked Manifest)
- gemini_login.rs
- Cohere Hidden Template Card
- Nebius AI Studio Card (hidden template, prepaid balance)
- Replicate Card (hidden, metered per-second billing)
- SambaNova Card (hidden, cloud credits)
- SiliconFlow Card (hidden, CN/international credit balance)
- Vertex AI Card (hidden, per-project per-region quotas)
- Gemini via Agy harness reported once per linked Google account with provider gemini and harness agy
- compact.cpp
- client.cpp
- Bucket
- service.rs
- tailwind.config.js
- ERNIE / Baidu Qianfan Hidden Template Card
- Cerebras Hidden Template Card
- GitHub Copilot Card (gh api copilot_internal/user, shown=false)
- Tencent Hunyuan Hidden Template Card
- Lambda Labs Hidden Template Card
- Card density toggle (comfortable up to 4 per row vs compact ~210px) persisted in localStorage
- llmquota-core
- cmath
- UtilWin
- Milestones
- Review Focus
- steps
- Parity test strategy
- writes.rs
- Shared
- model.cpp
- planAlertNotifications
- g0
- jsparse.rs
- WorkerConfig
- CardView
- embedded_fonts.cpp
- parity/src/main.rs
- catalogs.rs
- Route
- Worker
- daemon/src/main.rs
- Bucket
- theme.cpp
- km
- Vp
- zu
- query.rs
- paths.rs
- calculator.rs
- json.rs
- DashboardResponse
- string
- logo.rs
- scrapers/src/cards.rs
- RowValue
- CardSpec
- ModelUsage
- UiPrefs
- LocalSettings
- normalize.rs
- Header Token Pulse Sparkline (60 x 15s Slots, PULSE_RANGES)
- react
- rank
- logos.rs
- draw_popup_contents
- Http
- CardState
- Capacity
- StatusMeta
- Panel
- test_model.cpp
- wp
- locale_compare
- shadow.rs
- zod.rs
- palette.rs
- draw_sparkline
- platform/src/lib.rs
- BaseUrl
- logos.cpp
- CardGroup
- prefs.rs
- refresh.rs
- string
- _d
- ResolvedRenewal
- ProviderModels
- ImDrawList
- fmt_tokens
- StatusKind
- WorkerLink
- StatusKind
- Gp
- int64_t
- sort_groups
- CardWindow
- Summary
- w0
- hashmap
- gemini_app.rs
- Kind
- UsageResetCredit
- Installing and running llmquotad
- Review Focus
- httpJsonMeta Single-Attempt HTTP Metadata Helper
- LLMQuota native client (C++ + Dear ImGui)
- QuotaRenewal
- PopupPlacement
- Review Focus
- begin_viewport_frame
- cards_check.rs
- core/src/lib.rs
- SortMode
- metered_headline
- SortMode
- llmquota parity harness
- 2026-12-26-rust-server-port-design.md
- How each requirement is met
- NumCheck
- StrCheck
- XTickAnchor
- PulseStackSpec
- VAlign
- ce
- M3: scraper engine in Rust (plan)
- TtlCache<T>
- llmquota-parity
- catalogSourceLabel
- secondsUntilSundayUtc

## God Nodes (most connected - your core abstractions)
1. `Xp()` - 262 edges
2. `Ctx` - 223 edges
3. `Dashboard()` - 78 edges
4. `Controller` - 52 edges
5. `js_round()` - 52 edges
6. `s()` - 46 edges
7. `App` - 45 edges
8. `Registry` - 45 edges
9. `strict_number()` - 44 edges
10. `plan_window_bucket()` - 41 edges

## Surprising Connections (you probably didn't know these)
- `Code conventions for contributors` --references--> `pool_order_rank()`  [INFERRED]
  rust/egui/README.md → cpp/src/core/model.cpp
- `What it does` --references--> `launch_daemon()`  [INFERRED]
  rust/egui/README.md → cpp/src/core/service.cpp
- `Code conventions for contributors` --references--> `poolOrderRank()`  [INFERRED]
  rust/egui/README.md → src/lib/windows.ts
- `Agent query layer in src/agent (llmquota CLI, no MCP server, skill-based)` --semantically_similar_to--> `Runtime-only install with tsx as production dependency and package.json version source`  [INFERRED] [semantically similar]
  docs/agent.md → AGENTS.md
- `What it does` --references--> `logo_paths()`  [INFERRED]
  rust/egui/README.md → cpp/src/core/logo.cpp

## Import Cycles
- 1-file cycle: `rust/platform/src/autostart.rs -> rust/platform/src/autostart.rs`
- 2-file cycle: `rust/scrapers/src/usage/local.rs -> rust/scrapers/src/usage/tracker.rs -> rust/scrapers/src/usage/local.rs`
- 2-file cycle: `rust/server/src/express.rs -> rust/server/src/lib.rs -> rust/server/src/express.rs`

## Hyperedges (group relationships)
- **Shared Next-Pick Routing Selection Rules** — src_lib_recommend_recommended_next, src_lib_availability_next_pick_eligible, src_lib_status_pick_top_recommendation, src_lib_availability_account_has_headroom [EXTRACTED 1.00]
- **Browser alert notification pipeline** — src_ui_components_dashboard_dashboard, src_ui_lib_notify_seen_alert_storage, src_ui_lib_notify_ensure_notify_permission, src_ui_lib_notify_notify_alert_arrivals [EXTRACTED 1.00]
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
- **Metered Currency-denominated Balance/Spend Windows** — config_cards_anthropic_backup_window, config_cards_cursor_credits_window, config_cards_deepinfra_spend_window, config_cards_deepseek_balance_window, config_cards_hyperbolic_balance_window, config_cards_kiro_overage_window [EXTRACTED 1.00]
- **Metered Currency Windows** — config_cards_moonshot_kimi_backup_window, config_cards_novita_balance_window, config_cards_ollama_cloud_purchased_window, config_cards_openai_chatgpt_backup_window, config_cards_vercel_ai_balance_window, config_cards_windsurf_overage_window, config_cards_xai_prepaid_window [EXTRACTED 1.00]
- **Native Egui CI Build, Test, and Staged Binary Release Pipeline** — github_workflows_native_egui_ci_workflow, github_workflows_native_egui_multi_os_matrix, github_workflows_native_egui_unit_test_step, github_workflows_native_egui_bin_artifact [EXTRACTED 1.00]
- **Optional Windows (optional: true)** — config_cards_openai_chatgpt_5h_window, config_cards_ollama_cloud_monthly_window, config_cards_ollama_cloud_session_window, config_cards_ollama_cloud_weekly_window, config_cards_ollama_cloud_purchased_window, config_cards_opencode_zen_5h_window, config_cards_opencode_zen_weekly_window, config_cards_opencode_zen_monthly_window, config_cards_perplexity_pro_window, config_cards_perplexity_research_window, config_cards_perplexity_labs_window, config_cards_perplexity_agentic_window, config_cards_together_spend_window, config_cards_trae_usage_window, config_cards_vercel_ai_5h_window, config_cards_windsurf_daily_window, config_cards_windsurf_weekly_window, config_cards_windsurf_monthly_credits_window, config_cards_windsurf_overage_window, config_cards_xai_weekly_window, config_cards_xai_monthly_window, config_cards_xai_prepaid_window [EXTRACTED 1.00]
- **Periodic Fixed Tier Windows** — config_cards_moonshot_kimi_weekly_window, config_cards_moonshot_kimi_monthly_window, config_cards_openai_chatgpt_weekly_window, config_cards_ollama_cloud_monthly_window, config_cards_ollama_cloud_session_window, config_cards_ollama_cloud_weekly_window, config_cards_opencode_zen_weekly_window, config_cards_opencode_zen_monthly_window, config_cards_trae_usage_window, config_cards_vercel_ai_5h_window, config_cards_windsurf_daily_window, config_cards_windsurf_weekly_window, config_cards_windsurf_monthly_credits_window, config_cards_xai_weekly_window, config_cards_xai_monthly_window [EXTRACTED 1.00]
- **ProviderCard display-driven row rendering** — provider_card_provider_card, provider_card_window_row, provider_card_percent_body, provider_card_currency_body, provider_card_metered_line, src_ui_lib_specs_display_of [EXTRACTED 1.00]
- **Remaining Scrapers Four-Plan Linear Series and Shared Helpers** — rs_index_plan_series_order, rs_balances_plan_rs_test_helpers, rs_balances_plan_describe_http_failure, rs_spend_plan_ttl_cache, rs_audit_plan_scraperless_audit_test [EXTRACTED 1.00]
- **Superpowers SDD Orchestration Control Plane (Ledger, Reserved Tasks, Sequential Loop)** — ledger_two_ledgers, ledger_sdd_progress_file, ledger_reserved_task_numbers, ledger_sequential_sdd, ledger_work_package_contracts [EXTRACTED 1.00]
- **Cursor scraper specification-to-implementation delivery chain** — sp_cursor_research, plan_cursor_goal, plan_cursor_module, plan_cursor_card, docs_setup_cursor_auth, docs_setup_cursor_mapping [INFERRED 0.85]
- **Gemini App consumer web scraper specification-to-implementation delivery chain** — sp_gemini_research, plan_gemini_app_goal, plan_gemini_app_module, plan_gemini_app_new_card, docs_setup_gemini_app_cookie, docs_setup_gemini_app_pools [INFERRED 0.85]
- **Grok consumer billing scraper specification-to-implementation delivery chain** — sp_grok_research, plan_grok_goal, plan_grok_module, plan_grok_card, docs_setup_grok_auth, docs_setup_grok_mapping [INFERRED 0.85]
- **Kiro API-key scraper specification-to-implementation delivery chain** — sp_kiro_research, plan_kiro_goal, plan_kiro_module, plan_kiro_card, docs_setup_kiro_api, docs_setup_kiro_mapping [INFERRED 0.85]
- **llama.cpp runtime info scraper specification-to-implementation delivery chain** — sp_llama_research, plan_llama_cpp_goal, plan_llama_cpp_module, plan_llama_cpp_card, docs_setup_llama_info_row, docs_setup_llama_endpoints [INFERRED 0.85]
- **Ollama Cloud balance scraper specification-to-implementation delivery chain** — sp_ollama_research, plan_ollama_cloud_goal, plan_ollama_cloud_module, plan_ollama_cloud_new_card, docs_setup_ollama_auth, docs_setup_ollama_mapping [INFERRED 0.85]
- **Per-card polling and slice merge** — src_ui_components_dashboard_dashboard, src_ui_components_dashboard_merge_provider_slice, src_ui_lib_api_fetch_quota_state, src_ui_lib_api_quotastateresponse [INFERRED 0.85]
- **Cards Tracking Local Token Log Usage** — config_cards_moonshot_card, config_cards_openai_card, config_cards_qwen_card, config_cards_ollama_card [INFERRED 0.85]
- **Core daemon-to-clients state pipeline contract** — doc_arch_data_flow, doc_arch_state_contract, agents_system_snapshot, doc_api_quota_state, doc_agent_resolution_order, doc_dash_summarize_state [INFERRED 0.90]

## Communities (273 total, 24 thin omitted)

### Community 0 - "Controller"
Cohesion: 0.03
Nodes (42): Controller, card_filter, catalog_open, Controller::Controller(), inflight_, last_fetch_, link_, prefs_path_ (+34 more)

### Community 1 - "formatResetLabel (reset_unknown guard)"
Cohesion: 0.67
Nodes (3): formatDuration, formatResetLabel (reset_unknown guard), resetSeconds (resets_at precedence)

### Community 2 - "provider_card.rs"
Cohesion: 0.06
Nodes (60): format_credits(), host_of(), rgb(), AMBER_200(), AMBER_300(), AMBER_300_80, AMBER_400_70, BLUE_300() (+52 more)

### Community 3 - "claude.rs"
Cohesion: 0.04
Nodes (50): parse_minor_money(), io_code(), OauthRefresh, refresh_oauth_token(), run(), with_file_lock(), write_json_atomic(), short_time() (+42 more)

### Community 4 - "utilization.ts"
Cohesion: 0.15
Nodes (22): AVAILABILITY_TIER_ORDER, AvailabilityRank, AvailabilityTier, compareAvailability(), compareExpiring(), compareUtilization(), elapsedPctOf(), ExpiringRank (+14 more)

### Community 5 - "widgets.cpp"
Cohesion: 0.06
Nodes (68): fmt_tokens(), fmt_tokens_short(), status_kind(), status_meta(), big_value_row(), capacity_bar(), caption_line(), caption_of() (+60 more)

### Community 6 - "Rust architecture"
Cohesion: 0.40
Nodes (5): Crate choices, Crates in the workspace, Data directory, Rust architecture, Size budget

### Community 7 - "settings_menu.rs"
Cohesion: 0.06
Nodes (59): ALERT_THRESHOLD_OPTIONS, build_card_shown_body_preserves_full_valid_card_spec(), card_alert_patch(), card_menu(), card_refresh_patch(), card_refresh_state(), card_refresh_state_handles_override_null_and_quiet_schedule(), card_view_patch() (+51 more)

### Community 8 - "model.rs"
Cohesion: 0.05
Nodes (94): AlertItem, antigravity_claude_pools_sort_after_gemini_pools(), band_fill_stops(), bar_elapsed_pct(), bar_rgb(), Bucket, build_card_shown_body(), build_groups() (+86 more)

### Community 9 - "spend.rs"
Cohesion: 0.07
Nodes (63): number(), account_model_suffix(), key_account_name(), KeyAccount, keyed_accounts(), parse_float(), round_money(), Spec (+55 more)

### Community 10 - "Xp"
Cohesion: 0.05
Nodes (69): Xp(), af(), al(), Bf(), br(), da(), El(), er() (+61 more)

### Community 11 - "card_menu"
Cohesion: 0.05
Nodes (44): card_alert_patch(), card_alias_patch(), card_override(), card_refresh_patch(), card_refresh_state(), card_view_patch(), CardRefreshState, effective (+36 more)

### Community 12 - "Ctx"
Cohesion: 0.08
Nodes (56): js_round(), format_age(), format_duration(), format_until(), api_port(), js_number(), locale_fixed(), locale_num() (+48 more)

### Community 13 - "At"
Cohesion: 0.06
Nodes (64): An(), ap(), At(), bc(), bi(), bo(), bp(), bu() (+56 more)

### Community 14 - "LLMQuota Native Rust and egui Desktop Client (llmquota-egui)"
Cohesion: 0.09
Nodes (25): Native egui Dashboard View app.rs (LlmQuotaApp), Auto-Launch scripts/service.mjs via node on Transport Failure, Background Worker Thread with mpsc Channels (Non-Blocking UI), Loopback Transport and Response Classifiers client.rs, Standalone Rust Crate llmquota-egui (native/egui/), eframe 0.31 glow Backend and ureq 2.12 Plain HTTP Stack, Loopback JSON Poll GET /api/quota-state?format=json, Loopback Base URL Validation, No Redirects, No Env Proxy (+17 more)

### Community 15 - "ProviderCard.tsx"
Cohesion: 0.06
Nodes (78): resetCreditsOf(), CatalogSource, catalogSourceLabel(), fmtPct(), fmtTokens(), formatCredits(), formatUsd(), shortModelId() (+70 more)

### Community 16 - "theme.rs"
Cohesion: 0.09
Nodes (51): ACCENT_400(), ACCENT_500(), AMBER_300(), apply_visuals(), BLUE_300(), card_border_stroke(), card_frame(), cubic_pt() (+43 more)

### Community 17 - "Dashboard.tsx"
Cohesion: 0.03
Nodes (107): cardKey, localStorage order/sort/density persistence, moveKey, pulseKeyOf(), CheckField(), NameField(), byLabel(), CardsIcon() (+99 more)

### Community 18 - "lib/pulse.ts"
Cohesion: 0.05
Nodes (48): formatPulseSpan(), formatPulseView(), isValidPulseView(), PULSE_BUCKET_MS, PULSE_BUCKETS, PULSE_DOMAIN_MS, PULSE_QUIET_AFTER_MS, PULSE_QUIET_REFRESH_SECONDS (+40 more)

### Community 19 - "model.hpp"
Cohesion: 0.04
Nodes (43): FetchNow, RetryService, CountdownKind, Expired, Normal, Urgent, PaletteChipStyle, bg (+35 more)

### Community 21 - "index-DojFzsMI.js"
Cohesion: 0.05
Nodes (58): a0(), ad(), ah(), bd, Bd(), bs(), bt, Cd (+50 more)

### Community 22 - "Channel"
Cohesion: 0.06
Nodes (20): Channel, items_, mutex_, ready_, Wait, Closed, Item, Timeout (+12 more)

### Community 23 - "Error"
Cohesion: 0.08
Nodes (26): Error, Http, js_slice(), no_proxy_list(), NODE_DEFAULTS, parse_body(), parse_retry_after(), proxies() (+18 more)

### Community 24 - "app.rs"
Cohesion: 0.06
Nodes (27): app_version_label(), card_matches_filter(), card_state_label(), cards_view_helpers_preserve_extra_and_compute_states(), CardStateTone, Good, ItalicMuted, Muted (+19 more)

### Community 25 - "tray.rs"
Cohesion: 0.09
Nodes (12): argb(), argb_moves_alpha_first(), copy_network_url(), LanControl, open_browser(), open_viewer(), run(), TITLE (+4 more)

### Community 26 - "popup_contents"
Cohesion: 0.07
Nodes (30): clamp_pulse_popup_pos(), Point, x, y, bar_segment_heights(), build_pulse_view(), catalog_label_for(), effective_range_seconds() (+22 more)

### Community 27 - "strict_number"
Cohesion: 0.11
Nodes (43): format_date(), iso(), parse_ms(), future_iso(), strict_number(), timestamp_ms_from(), failing(), get() (+35 more)

### Community 28 - "pulse_widget.rs"
Cohesion: 0.05
Nodes (16): append_span(), AXIS_LEFT, CHART_BOTTOM, CHART_H, CHART_TOP, CHART_W, LEAVE_GRACE_SECS, POPUP_CHART_RESERVE (+8 more)

### Community 29 - "src/pulse.rs"
Cohesion: 0.10
Nodes (29): bar_segment_heights(), bar_segments_preserve_stack_order_minimums_and_sum(), build_pulse_view(), catalog_label_for(), custom_views_crop_the_next_longer_grid(), fmt_axis_tick(), fmt_rate(), fmt_rate_and_axis_ticks_match_js_boundaries() (+21 more)

### Community 30 - "unit.test.ts"
Cohesion: 0.07
Nodes (50): CardSpecSchema, ALERT_THRESHOLD_OPTIONS, computeActiveAlerts(), diffAlertArrivals(), diffAlertEdges(), planAlertNotifications(), resolveAlertThreshold(), accountHasHeadroom() (+42 more)

### Community 31 - "Metered next_pick eligibility via usableBackup (backup_enabled + funded); pure meter-only accounts stay eligible"
Cohesion: 0.10
Nodes (26): Invariant 3: keep secrets/state out of git, logs and reasons; plain files under data/, Injected scraper deps {fetchJson, env, nowMs} and TTL memoization honoring Retry-After, Provider support modules: base.ts (keyedAccounts/httpJsonMeta), credentials.ts, failure-reason.ts, ttl-cache.ts, Secret-safe error reasons via describeHttpFailure (provider + HTTP status only) and redirect/host discipline, src/server modules: index.ts Express, auth.ts guards/token, summary.ts, text-render.ts, windows[] fields: id matches model_id, kind, tier, hours, optional, display (percent|currency|note), limit_label, AVAILABLE requires at least one account with >=10% free in every declared cap kind (stacking rule), Metered next_pick eligibility via usableBackup (backup_enabled + funded); pure meter-only accounts stay eligible (+18 more)

### Community 32 - "ProviderCard"
Cohesion: 0.05
Nodes (45): CountdownTimer, formatHMS, remainingSeconds, HamburgerMenu, CardMenu, CardMenuProps / CardRefreshInfo / CardViewInfo / CardAlertInfo, CurrencyBody, faviconCandidates (+37 more)

### Community 33 - "20 Intentionally Scraperless Cards"
Cohesion: 0.12
Nodes (19): AGENTS.md Scraperless Cards Rule Bullet, docs/cards.md Starter Counts Update (27 Scraper-Backed + 20 Templates), Pinned 'scraperless audit' Test (27 SCRAPERS Keys), docs/setup.md#cards-without-a-quota-api Evidence Section, 20 Intentionally Scraperless Cards, Relaxed SCRAPERS Registry Count Assertions (>= 20), Bedrock Scraperless Due to SigV4 and Billed Cost Explorer Calls, Chutes Scraperless Due to Untyped OpenAPI Response Schema (+11 more)

### Community 34 - "trae.rs"
Cohesion: 0.09
Nodes (36): Body, Form, None, Text, bonus_summary(), parse(), prec(), scrape() (+28 more)

### Community 35 - "layout.cpp"
Cohesion: 0.08
Nodes (32): available_sort_modes(), card_matches_filter(), card_state_label(), column_count(), days_ago_label(), format_short_duration(), format_time_since_secs(), grid_column_count() (+24 more)

### Community 36 - "spec.ts"
Cohesion: 0.09
Nodes (36): addMonths(), CardBilling, daysInMonth(), nextRenewal, nextRenewal(), RenewalCarrier, resolveRenewal (provider_api > declared > derived), ResolvedRenewal (+28 more)

### Community 37 - "LLMQuota by Threadbull: local-only fuel gauge for LLM subscriptions for humans and agents"
Cohesion: 0.13
Nodes (24): AGENTS.md agent hub and role-based documentation router, Invariant 7: native release executables staged in bin/ via native:build and gitignored, Invariant 2: data/state.json belongs to daemon; out-of-band scrapes use --out / SCRAPE_OUT, Invariant 5: one shared rule set in src/lib and calculator.ts; runtime-import-free types/quota.ts, Role-based reading graph routing each agent role to canonical owner docs, Runtime-only install with tsx as production dependency and package.json version source, Single-owner topic map: facts live in one owner doc and are linked elsewhere, System snapshot: daemon writes data/state.json, Express :8787 serves dist-ui, CLI and egui client (+16 more)

### Community 38 - "CardEditor"
Cohesion: 0.50
Nodes (4): CardEditor, toDraft, toPayload, CardList

### Community 39 - "compilerOptions"
Cohesion: 0.08
Nodes (23): compilerOptions, allowImportingTsExtensions, allowSyntheticDefaultImports, baseUrl, esModuleInterop, forceConsistentCasingInFileNames, isolatedModules, jsx (+15 more)

### Community 40 - "steps"
Cohesion: 0.09
Nodes (22): runs-on, steps, strategy, jobs, build, os, name, on (+14 more)

### Community 41 - "Canonical info_only semantics: infoBucket, INFO chip, priority 1000, excluded from plan/nextPick/backup/summary/alerts/cooldowns"
Cohesion: 0.13
Nodes (22): Invariant 1: never fabricate quota numbers or reset times (unavailableBucket, reset_unknown), CLI status vocabulary (available, backup, cooldown, metered, info, unavailable) and info_only/reset_unknown shapes, src/lib pure cross-layer helpers (status, windows, availability, recommend, utilization, alerts, pulse, credits), Scraper conventions: pure RawBucket producers via planWindowBucket/infoBucket/unavailableBucket, downstream enrich/gate, info_only rows render INFO chip and capacity.reset_unknown rows render unknown reset, gateBlockedPlanWindows() in src/lib/availability.ts stamps all account plan windows priority 999 when a cap kind is exhausted, Canonical info_only semantics: infoBucket, INFO chip, priority 1000, excluded from plan/nextPick/backup/summary/alerts/cooldowns, Antigravity poolOrderRank sorts Claude pools after Gemini pools (mirrored as pool_order_rank in native client) (+14 more)

### Community 42 - "gemini.rs"
Cohesion: 0.12
Nodes (44): read_json(), access_token(), Account, account_failure(), account_from_home(), ANTIGRAVITY_USER_AGENT, arr(), cap() (+36 more)

### Community 43 - "core/src/agent.rs"
Cohesion: 0.14
Nodes (40): acct(), active_alerts(), alias_matches(), alias_matching_follows_ts(), build_meta(), cmp_rank(), compact_tally(), elapsed_pct() (+32 more)

### Community 44 - "PulseView"
Cohesion: 0.05
Nodes (38): AxisTick, anchor, frac, label, PulseBucketStat, cached, output, total (+30 more)

### Community 45 - "rules.rs"
Cohesion: 0.19
Nodes (41): account(), account_has_headroom(), account_key(), active_alerts(), bucket_status(), cap_f(), classify_by_label_and_id(), classify_window() (+33 more)

### Community 46 - "record.rs"
Cohesion: 0.11
Nodes (24): bad(), dechunk(), head_response_has_empty_body(), header_lookup_is_case_insensitive(), parse_response(), parses_chunked_response(), parses_content_length_response(), Request (+16 more)

### Community 47 - "mock.rs"
Cohesion: 0.10
Nodes (33): clamp(), Gen, generate(), getrandom_bytes(), MOCK_MODELS, MockModels, Mode, Balance (+25 more)

### Community 48 - "Json"
Cohesion: 0.16
Nodes (29): PutSettings, patch, boolean(), build_card_shown_body(), field(), i64(), Json, list() (+21 more)

### Community 49 - "dates.cpp"
Cohesion: 0.13
Nodes (19): add_months(), Zone::local(), Date, days_between(), digits(), epoch_of(), floor_div(), full_date() (+11 more)

### Community 50 - "src/main.cpp"
Cohesion: 0.07
Nodes (27): apply_points_scale(), Args, base, daemon, attach_console(), cursor_pos_callback(), fail(), Overlay (+19 more)

### Community 51 - "scripts"
Cohesion: 0.25
Nodes (8): scripts, native:build, native:test, test, typecheck, ui, ui:build, ui:preview

### Community 52 - "r"
Cohesion: 0.17
Nodes (37): Ar(), du(), ee(), es(), fu(), b(), c(), E() (+29 more)

### Community 53 - "text.rs"
Cohesion: 0.12
Nodes (31): status_label(), ANSI_RESET, APP_NAME, APP_VERSION, capacity_bar(), card_label(), catalog_source_label(), finite() (+23 more)

### Community 54 - "algorithm"
Cohesion: 0.07
Nodes (25): cubic(), logo_paths(), LogoAnimator, hover_since_, last_, left_at_, wave_at_leave_, LogoMotion (+17 more)

### Community 55 - "hasRoutingHeadroom"
Cohesion: 0.09
Nodes (27): computeActiveAlerts, resolveAlertThreshold, accountHasHeadroom (per cap-kind), accountKey (provider\0account), gateBlockedPlanWindows, hasRoutingHeadroom, nextPickEligible, providerAvailability (+19 more)

### Community 56 - "src/scraper/providers/cursor.ts pure mappers (parseCursorPeriodUsage, parseCursorUsageSummary) and scrapeCursor over httpJsonMeta"
Cohesion: 0.17
Nodes (17): Files never loaded for general context (HANDOFF, DEPLOY.local, superpowers plans, scraper-plan), src/scraper modules: index.ts orchestrator, collect.ts SCRAPERS, cards.ts reconcile, calculator.ts, mock-generator.ts, Placeholder vs declared windows: reconcileCardWindows synthesizes UNAVAILABLE unless optional or lone undeclared placeholder, Declared window never silently dropped; optional:true omitted on plan absence; undeclared placeholder suppresses synthesis, Provider-reported renewals (ChatGPT, Cursor, Kiro, Trae Intl, Windsurf) and non-renewal exclusions (Grok period end, Gemini windowRefreshesAt), Cursor CURSOR_API_KEY (User key crsr_ not Admin) exchanged for ~1h JWT; CURSOR_COOKIE used only when key unset, Cursor legacy monthly pools vs unified cursor-unified-weekly, usage-summary fallback, cursor-credits and cursor-usage placeholder, Windsurf WINDSURF_API_KEY + DEVIN_ORG_ID (org id vs slug paths with 404-only alternate fallback, never switch orgs) (+9 more)

### Community 57 - "src/scraper/providers/ollama-cloud.ts pure parseOllamaBalance(payload, nowMs), normalizeOllamaHost(host) and scrapeOllamaCloud(deps)"
Cohesion: 0.13
Nodes (17): 20 scraperless template cards grouped 2+5+6+5+2 with windows:[] and no SCRAPERS entry, Starter library: 47 cards = 27 scraper-backed (6 shown by default) + 20 hidden scraperless templates, Ollama Cloud OLLAMA_API_KEY Bearer only to ollama.com vs OLLAMA_HOST local proxy without Authorization (key never forwarded), Ollama Cloud 10 req/min per-user shared rate limit, >=60s cache and Retry-After cached backoff; only /api/balance read, Ollama Cloud mapping: modern ollama-monthly from remaining balance_usd vs allowance_usd, legacy session/weekly, ollama-purchased wallet, Pinned scraperless audit test in test/unit.test.ts pinning SCRAPERS at 27 keys, 20 scraperless card reasons: cloud IAM/SigV4/TC3 signing, browser-only cookies, retired SiliconFlow 410, Bedrock billed queries, Gemini App docs updates (.env.example GEMINI_WEB_*, setup.md section, cards.md 47=17+30 counts at time of plan, AGENTS.md bullet) (+9 more)

### Community 58 - "client.rs"
Cohesion: 0.08
Nodes (41): call_with_token_retry(), classify_quota_response(), classify_quota_response_handles_all_states(), Command, FetchNow, PutSettings, RefreshCard, RetryService (+33 more)

### Community 59 - "Card JSON specification: identity, url (console) vs website (footer), palette names, order, usage, agent"
Cohesion: 0.18
Nodes (16): Invariant 4: card registry rules (overrides, shown:false, url vs website, palette, billing), PUT/DELETE /api/cards/:id card writes to data/cards; DELETE shipped card returns 409, POST /api/cards/:id/refresh bucket-only force:true merge honoring backoffs and 409 on mock state, Card refresh rate limits (10 s per card, 30/min overall, HTTP 429 with Retry-After), src/cards modules: spec.ts (zod), vocab.ts (no zod), renewal.ts, registry.ts (mtime cache, overlay CRUD), Extending guide: add card, register scraper, single SOURCES log list, declared windows, billing, classifyRisk thresholds, src/scraper/usage modules: local-usage.ts SOURCES incremental tracker, pulse.ts grid builder, catalogs.ts, build.ts, Dynamic registry re-scan with mtime cache, last-wins overlay and writes only to data/cards (+8 more)

### Community 60 - "Version 0.13.0 highlights (security hardening, derived alerts, 27 scraper cards, info_only/reset_unknown)"
Cohesion: 0.17
Nodes (16): Invariant 8: alerts derived via computeActiveAlerts; only firing state in data/alerts.json, Agent env vars LLMQUOTA_STATE, LLMQUOTA_AGENT_STATE, LLMQUOTA_API, LLMQUOTA_AUTO_REFRESH, LLMQUOTA_MAX_AGE_SEC, LLMQUOTA_REFRESH_TIMEOUT_MS, Agent data resolution order: GET /api/quota-state -> data/state.json -> one-shot scrape when stale, npm run test:agent live-data smoke test (providers, Agy accounts, sorts, unknown query), Edge-only notifications via planAlertNotifications (data/alerts.json silent first-arm) and UI diffAlertArrivals, Derived active alert set via computeActiveAlerts() (threshold and unavailable kinds, info_only excluded), No CORS headers, DNS-rebinding Host guard (403) and non-loopback Origin rejection on mutations, GET /api/quota-state returning {state, summary, cards, card_errors, pulse_settings, alerts} with ?provider= slice (+8 more)

### Community 61 - "server/src/lib.rs"
Cohesion: 0.12
Nodes (14): App, app(), body(), Config, headers(), lan_listeners(), lan_peers_never_get_the_token_or_write(), lan_peers_read_and_lan_hosts_pass_only_while_on() (+6 more)

### Community 62 - "compact.rs"
Cohesion: 0.10
Nodes (19): bucket(), distinct_words(), distinct_words_finds_the_first_difference(), five_hour_and_weekly_with_tones(), fully_unavailable(), percent_value(), pick_plan_windows(), pools_of_one_kind_get_distinct_tags_and_metered_shows_balance() (+11 more)

### Community 63 - "path"
Cohesion: 0.09
Nodes (17): run(), main(), scrape(), find_checkout(), plan_copy(), remove_old_autostart(), run(), run_quiet() (+9 more)

### Community 65 - "LlmQuotaApp"
Cohesion: 0.13
Nodes (5): app_refresh_unlocks_and_settings_dedup_waits_for_snapshot(), LlmQuotaApp, now_epoch(), pulse_key(), semibold_font()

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
Cohesion: 0.24
Nodes (11): 404-Only Organization Path Fallback (windsurfOrgPath / DEVIN_ORG_ID), windsurf-daily (24h) and windsurf-weekly (168h) Optional Windows, hide_daily_quota and hide_weekly_quota Capability Omission Flags, windsurf-monthly-credits Legacy Window and planEnd Renewal, windsurf-overage Metered Overrun USD Row (from Micros), Windsurf Pure Mappers (parseWindsurfQuotaUsage, parseWindsurfLegacyCredits), Strict isQuotaPlan Predicate Reconciliation (is_quota_plan === true), Route A app.devin.ai Daily/Weekly Quota Endpoint (+3 more)

### Community 70 - "package.json"
Cohesion: 0.17
Nodes (12): dependencies, zod@^3.23.8, description, typescript@^5.4.5, engines, node, name, private (+4 more)

### Community 72 - "Tracker"
Cohesion: 0.12
Nodes (14): add_unique(), birth_ms(), list_agy(), mtime_ms(), read_range(), Src, Agy, .ALL (+6 more)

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
Cohesion: 0.20
Nodes (11): Injectable keyedAccounts(baseVar, env), Shared rs* Dependency-Injection Test Helpers, Decision 7: OpenCode Go Windows Hosted on Existing opencode-zen Card, OpenCode Go GET opencode.ai/zen/go/v1/usage Endpoint, opencode-zen 5h, Weekly and Monthly Optional Plan Windows, Undeclared opencode-go-usage Placeholder, OpenCode Go Scraper (scrapeOpenCodeZen), vercel-ai-balance Funded Backup Metered Row (+3 more)

### Community 78 - "express.rs"
Cohesion: 0.13
Nodes (23): base64(), error_headers(), error_page(), escape_html(), etag_matches_express(), html_document(), html_document_matches_finalhandler(), is_fresh() (+15 more)

### Community 79 - "devDependencies"
Cohesion: 0.12
Nodes (16): devDependencies, autoprefixer@^10.4.19, postcss@^8.4.38, react@^18.3.1, react-dom@^18.3.1, tsx@^4.11.0, @types/node@^20.12.12, @types/react@^18.3.3 (+8 more)

### Community 80 - "formatDataAge"
Cohesion: 1.00
Nodes (3): formatDataAge, formatRefreshCacheNotice, readingFreshness

### Community 81 - "settings.rs"
Cohesion: 0.13
Nodes (27): ALERT_THRESHOLD_DEFAULT, ALERT_THRESHOLD_MAX, ALERT_THRESHOLD_MIN, ALIAS_MAX, card_effective_seconds(), clean_alias(), default_alerts(), defaults() (+19 more)

### Community 82 - "Kimi Card (Moonshot AI, shown by default)"
Cohesion: 0.18
Nodes (13): Kimi Card (Moonshot AI, shown by default), Kimi 5h session window (kimi-5h, five_hour rolling_window), Kimi backup balance window (kimi-backup, metered micro-cents to USD), Kimi Monthly window (kimi-monthly, monthly periodic_fixed), Kimi usage logs and catalog (logs: kimi, catalog: api:kimi), Kimi Weekly window (kimi-weekly, weekly periodic_fixed), Moonshot AI (Provider), ChatGPT Card (OpenAI, shown by default) (+5 more)

### Community 83 - "Tracked cards master credential and endpoint matrix"
Cohesion: 0.22
Nodes (13): Three separate Google cards: gemini (Antigravity), google (AI Studio, scraperless), gemini-app (consumer web), Antigravity (gemini) one card per Google account via ~/.gemini-profiles OAuth and retrieveUserQuota merged pools, Tracked cards master credential and endpoint matrix, Gemini App manual GEMINI_WEB_COOKIE (SID, HSID, OSID, etc.), GEMINI_WEB_ACCOUNT_INDEX (/u/N) and GEMINI_WEB_LABEL, Gemini App scraper implementation plan (Task 15): stateless cookie-based consumer web 5h and weekly compute pools, src/scraper/providers/gemini-app.ts pure parseGeminiUsageGraphql(text, nowMs) and buildGeminiUsageUrl(accountIndex) plus scrapeGeminiApp(deps), New hidden card config/cards/gemini-app.json (sky, order 40, gemini-app-5h and gemini-app-weekly optional) and SCRAPERS['gemini-app'], Gemini App transport uses raw deps.fetch + res.text() stripping anti-XSSI )]}' prefix instead of httpJsonMeta (+5 more)

### Community 84 - "src/scraper/providers/llama-cpp.ts pure parseLlamaPromMetrics(text), buildLlamaRuntimeInfo(input) and scrapeLlamaCpp(deps)"
Cohesion: 0.22
Nodes (13): llama.cpp probe flow: GET /health (public, 503 loading) -> GET /props -> conditional /slots and plain-text /metrics (skip on 501), llama.cpp LLAMA_CPP_BASE_URL clean http(s) validation (no userinfo, default 9931) and LLAMA_CPP_API_KEY over LLAMA_API_KEY, llama.cpp emits ONE info_only runtime status note row (model alias, slots busy, n_ctx, sleeping, deferred) never a quota bar, llama.cpp scope cuts: no inference, no POST /props, no /models, never pass fail_on_no_slot (even =0), never persist prompt/model_path, config/cards/llama-cpp.json declaring optional llama-cpp-runtime note window (keeps url 127.0.0.1:9931, teal, order 445) and SCRAPERS['llama-cpp'], llama.cpp plan Global Constraints (shared 17 rules, no inference calls, no prompt/path leakage, no metrics-to-history rollups), llama.cpp docs updates (.env.example LLAMA_CPP_BASE_URL/API_KEY, setup.md section, AGENTS.md bullet; no cards.md change), llama.cpp runtime scraper implementation plan (Task 21): one read-only info_only runtime row for hidden llama-cpp card (+5 more)

### Community 85 - "Resp"
Cohesion: 0.21
Nodes (6): App, json(), Resp, App, apply_patch(), is_json()

### Community 86 - "Grok xai-weekly/monthly creditUsagePercent, xai-prepaid (backup_enabled unset), cli-chat-proxy host only and xAI AUP minutes cadence"
Cohesion: 0.24
Nodes (12): Grok GROK_OAUTH_TOKEN wins over read-only ~/.grok/auth.json oidc entry; never refreshes single-use tokens or mixes accounts, Grok xai-weekly/monthly creditUsagePercent, xai-prepaid (backup_enabled unset), cli-chat-proxy host only and xAI AUP minutes cadence, config/cards/xai.json hidden card with 3 optional windows (xai-weekly, xai-monthly, xai-prepaid) and SCRAPERS['xai'], Grok plan Global Constraints (shared 17 rules, AUP compliance, consumer OAuth never sent to api.x.ai), Grok docs updates (.env.example GROK_* blanks with AUP warnings, setup.md Grok section, AGENTS.md bullet), Grok consumer billing scraper implementation plan (Task 13) on hidden card xai, src/scraper/providers/xai.ts pure extractGrokOauthToken(authJson, nowMs), parseGrokBilling(payload, nowMs, opts) and scrapeXai(deps), Grok read-only OAuth resolution (GROK_OAUTH_TOKEN env wins, else ~/.grok/auth.json oidc entry, never writes or refreshes) (+4 more)

### Community 87 - "Phased roadmap Phases 0-4 and per-scraper definition of done (fake-token fixtures, shown:false until live verified)"
Cohesion: 0.23
Nodes (12): Kiro GetUsageLimits POST q.us-east-1.amazonaws.com with tokentype API_KEY, nextDateReset monthly renewal, kiro-usage placeholder, Kiro kiro-monthly plan-only (currentUsage - currentOverages)/usageLimit and kiro-overage postpaid spend_usd (backup_enabled unset), config/cards/kiro.json kiro-monthly (optional:false) and kiro-overage (optional:true), SCRAPERS['kiro'] and undeclared kiro-usage placeholder, Kiro plan Global Constraints (shared 17 rules, postpaid spend_usd never backup_enabled, no OAuth SQLite in MVP), Kiro docs updates (.env.example KIRO_API_KEY, setup.md Kiro section, AGENTS.md Kiro bullet), Kiro scraper implementation plan (Task 9): paid-plan monthly credits and optional postpaid overage spend via KIRO_API_KEY, src/scraper/providers/kiro.ts pure parseKiroUsageLimits(payload, nowMs) and scrapeKiro(deps) over httpJsonMeta, Kiro plan Plan Notes and Reconciliations (nextDateReset epoch seconds validation, bonus expiresAt never reset, strictNumber) (+4 more)

### Community 88 - "infoBucket Shared Builder"
Cohesion: 0.20
Nodes (10): balance_count and balance_unit_label Capacity Fields, infoBucket Shared Builder, info_only Bucket Flag, PRIORITY.INFO_ONLY (1000) and 'info' BucketStatus, src/types/quota.ts Runtime-Import-Free Contract, strictNumber and timestampMsFrom Parsers, Forbidden Perplexity Credit/User/SSE Routes in MVP, Four Optional Note Windows (perplexity-pro, research, labs, agentic) (+2 more)

### Community 89 - "package.json npm Script Entry Points"
Cohesion: 0.40
Nodes (5): package.json Project Manifest and Version 0.13.0, package.json npm Script Entry Points, postcss.config.js Tailwind and Autoprefixer Pipeline, findCargo Cargo Binary Locator, build-native.mjs Release Build and bin/ Staging Script

### Community 90 - "platform/src/autostart.rs"
Cohesion: 0.11
Nodes (13): AGENT_LABEL, disable(), domain(), enable(), entry(), is_enabled(), plist_path(), register() (+5 more)

### Community 91 - "build-native.mjs"
Cohesion: 0.11
Nodes (13): binDir, build, buildImgui(), cargoDir, { cmd: cargo, envPath }, env, findCmake(), imgui (+5 more)

### Community 92 - "time.ts"
Cohesion: 0.24
Nodes (10): DurationOptions, formatDuration(), formatResetLabel(), resetSeconds(), secondsUntilIso(), secondsUntilSundayUtc(), CountdownTimer(), formatHMS() (+2 more)

### Community 93 - "tick.rs"
Cohesion: 0.13
Nodes (13): key_of(), merge_pulse(), pulse_pass(), run(), seed_published_pulse(), collect_card_buckets(), Engine, PULSE_BUCKET_MS (+5 more)

### Community 94 - "Trae Entitlements Scraper Module (src/scraper/providers/trae.ts)"
Cohesion: 0.15
Nodes (16): Globally Reserved SDD Task Numbers 1-22, docs/scraper-plan.md Endpoint Contract Spec, Work-Package Contracts WP-00 through WP-09, Cloud-IDE-JWT Authorization Scheme and Cloud-IDE Headers, Trae CN Cookie Exchange Route (GetUserToken to v2 Entitlements), isTraeEnterpriseJwt Local Enterprise JWT Guard, Undeclared trae-entitlements Failure Placeholder, Trae International USD Allowance Route (TRAE_REGION=intl) (+8 more)

### Community 95 - "httpJsonMeta Single-Attempt HTTP Metadata Helper"
Cohesion: 0.15
Nodes (13): finalizeBuckets Downstream Enrichment Boundary, parseRetryAfter Header Parser, Shared Pure Rules in src/lib/ and calculator.ts, PERPLEXITY_SESSION_TOKEN Bearer Precedence over PERPLEXITY_COOKIE, Cloudflare cf-mitigated Challenge and 429 Retry-After Handling, Undeclared perplexity-usage Failure Placeholder, parsePerplexityRateLimits Pure Mapper, Perplexity GET /rest/rate-limit/all Endpoint (+5 more)

### Community 96 - "Empty Wallet as unavailableBucket Rather Than $0 Metered Row"
Cohesion: 0.20
Nodes (11): info_only Routing, Summary, Alert and Availability Exclusions, Empty Wallet as unavailableBucket Rather Than $0 Metered Row, Hyperbolic Raw Credits as balance_credits (Never Converted to USD), Hyperbolic Balance Scraper (scrapeHyperbolic), Decision 4: Empty Wallet UNAVAILABLE Because $0 Metered Rows Are Next-Pick Eligible, Decision 5: Hyperbolic Credits Reported Raw Without USD Conversion, Respect available:false Sibling Gating and Metered-Last Rule, Derived Active Alerts Mirrored in CLI alerts Array (+3 more)

### Community 97 - "h0"
Cohesion: 0.10
Nodes (29): am(), Bc(), bm(), d0(), Dd(), Ds(), gl(), h0() (+21 more)

### Community 98 - "ym"
Cohesion: 0.11
Nodes (30): As(), Bo(), Eh(), em(), Fs(), Gc(), gm(), Gs() (+22 more)

### Community 99 - "usage/build.rs"
Cohesion: 0.13
Nodes (15): AccountCatalog, build(), Input, usage_rows(), labels_json(), fetch(), PlatformUsage, tally_for() (+7 more)

### Community 100 - "Ollama Cloud Card (hidden template)"
Cohesion: 0.22
Nodes (10): Ollama Local Card (hidden, free/unlimited token usage tracking only), Ollama Cloud Card (hidden template), Ollama Cloud Monthly credits (optional periodic_fixed), Ollama (Cloud Provider), Ollama Cloud Purchased credits (metered currency, optional), Ollama Cloud Session 5h (optional five_hour periodic_fixed), Ollama Cloud Weekly (optional periodic_fixed), Ollama Local Runtime API (http://127.0.0.1:11434/) (+2 more)

### Community 101 - "Sequential Subagent-Driven Development (No Parallel Implementers)"
Cohesion: 0.20
Nodes (10): feat/quota-scrapers Feature Branch, Kimi Subagent model Alias Constraint, Read-Only Live Verification Protecting data/state.json, Sequential Subagent-Driven Development (No Parallel Implementers), Superpowers TDD and Subagent-Driven Development Skills, Refresh Writes Only data/agent-state.json via One-Shot Scrape, llmquota Agent CLI Skill Contract, CLI Flags (--list, --json, --refresh, --sort available/underutilized/expiring) (+2 more)

### Community 102 - "steps"
Cohesion: 0.07
Nodes (29): runs-on, steps, strategy, GH_TOKEN, name, os, jobs, build (+21 more)

### Community 103 - "Shared Spend TTL Memo (src/scraper/providers/ttl-cache.ts, memoTtl)"
Cohesion: 0.24
Nodes (10): Decision 6: Spend-Only Providers Use infoBucket Not Metered spend_usd, Fireworks AI 30-Day Spend Scraper (scrapeFireworks), Fireworks Account Slug Discovery and FIREWORKS_ACCOUNT_SLUG, hashKey SHA-256 Credential Hash Prefix for Cache Keys, Hugging Face usage-v2 Nano-USD Billable Spend Formula, Hugging Face Inference Spend Scraper (scrapeHuggingFace), Spend-Only INFO Rows Never Routable as Capacity, Together Project API Key Requirement and UTC Yesterday Lag (+2 more)

### Community 104 - "base.rs"
Cohesion: 0.18
Nodes (21): base64url(), Bucket, decode_jwt(), head(), info_bucket(), jwt_exp_seconds(), jwt_payload(), locale_fixed_matches_icu() (+13 more)

### Community 105 - "reset_unknown Capacity Flag"
Cohesion: 0.28
Nodes (9): reset_unknown Capacity Flag, UI, Text Report and Agent Rendering of info_only and reset_unknown, PRIORITY.UNKNOWN_RESET (50) Risk Rule, Dark Surface Theme Tokens (bg-surface-950, #0E1013), Web UI Module Entry Point (/src/ui/main.tsx), Vite Web UI HTML Entry Shell (index.html), Idle Token Pass Window reset_unknown Handling, vercel-ai-5h Token Pass Window and Capped Headroom Formula (+1 more)

### Community 106 - "scrape.rs"
Cohesion: 0.09
Nodes (19): c(), CARDS_CHECK, Case, CASES, QUERY, RESET_STATE, run(), copy_dir() (+11 more)

### Community 107 - "S"
Cohesion: 0.13
Nodes (27): card_schema(), http_url(), window_schema(), provider_id(), pulse_model(), read_state(), schema(), token_tally() (+19 more)

### Community 108 - "kp"
Cohesion: 0.15
Nodes (29): Di(), Dn(), En(), Ep(), gs(), Hn(), hs(), _i() (+21 more)

### Community 109 - "quota.ts"
Cohesion: 0.10
Nodes (35): formatPulseRefresh(), ActiveAlert, AlertSettings, DashboardSummary, ModelUsage, NormalizedQuotaBucket, Provider, ProviderModels (+27 more)

### Community 110 - "core/src/cards.rs"
Cohesion: 0.11
Nodes (21): BILLING_CYCLES, Cache, CACHE, card_dirs(), defaults_and_key_order(), file_text(), fingerprint(), ids() (+13 more)

### Community 111 - "Trae Card (ByteDance, hidden; enterprise seats unsupported)"
Cohesion: 0.25
Nodes (8): Trae Card (ByteDance, hidden; enterprise seats unsupported), TRAE_COOKIE with TRAE_REGION=cn (credits mode), Trae CN aggregate reset unknown (reset_unknown semantics), TRAE_ACCESS_TOKEN with TRAE_REGION=intl (USD basic+bonus allowance, optional TRAE_GLOBAL_CLUSTER / TRAE_DEVICE_ID), ByteDance (Trae Provider), Trae Plan allowance (trae-usage, monthly periodic_fixed optional), Doubao Card (Volcengine Ark, hidden, console-only quota), ByteDance Volcengine Ark (Provider)

### Community 112 - "Windsurf Card (Codeium / Devin, hidden)"
Cohesion: 0.36
Nodes (8): Windsurf Card (Codeium / Devin, hidden), Windsurf Daily (windsurf-daily, 24h periodic_fixed optional), Windsurf Monthly credits (windsurf-monthly-credits, optional), Windsurf On-demand credits (windsurf-overage, metered currency optional), Codeium / Windsurf (Provider), Windsurf Devin quotas Route A (daily + weekly), Windsurf legacy monthly prompt credits Route B, Windsurf Weekly (windsurf-weekly, periodic_fixed optional)

### Community 113 - "corpus.rs"
Cohesion: 0.17
Nodes (26): all(), BEARER, built_assets(), card_writes(), corpus_is_about_four_hundred_requests(), FIXTURES, get(), HOST (+18 more)

### Community 114 - "chatgpt.rs"
Cohesion: 0.19
Nodes (22): ACCOUNTS_BASE_URL, auth_path(), backup_bucket(), credit_number(), describe_window(), fail(), fetch_renewal(), fetch_reset_credits() (+14 more)

### Community 115 - "UsagePulseProvider"
Cohesion: 0.09
Nodes (24): StatusGroup, count, providers, UsagePulse, bucket_ms, buckets, providers, UsagePulseModel (+16 more)

### Community 116 - "steps"
Cohesion: 0.07
Nodes (26): concurrency, cancel-in-progress, group, run, LLMQUOTA_LAN, jobs, parity, os (+18 more)

### Community 117 - "cursor.rs"
Cohesion: 0.17
Nodes (23): to_fixed(), decode_uri_component(), encode_uri_component(), cycle_hours(), derived_cookie(), error_reason(), EXCHANGE_URL, JWT_MIN_REMAINING_MS (+15 more)

### Community 118 - "Gemini App Consumer Web Card (shown=false)"
Cohesion: 0.38
Nodes (7): Antigravity agy Agent Harness, Gemini App 5h Session Window (optional, rolling_window), Gemini App Consumer Web Card (shown=false), Gemini App Weekly Window (optional, periodic_fixed 168h), Antigravity Card (id=gemini, label=Antigravity), Gemini AI Studio / API Card (id=google, shown=false), Google Code Assist Quota Source

### Community 119 - "llmquota Rust server rewrite plan"
Cohesion: 0.22
Nodes (9): Behaviors outside the HTTP routes, Decisions, Existing tests, HTTP endpoints, llmquota Rust server rewrite plan, Risks, Sources, Summary (+1 more)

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

### Community 124 - "tracker.rs"
Cohesion: 0.23
Nodes (21): model_key(), agy_log_maps_conversations_to_the_signed_in_email(), attribute_provider(), attributes_models_like_ts(), collect_agy_accounts(), date_ms(), DISCOVERY_PRUNE_MS, get() (+13 more)

### Community 125 - "api.ts"
Cohesion: 0.15
Nodes (22): isFullyUnavailable(), CardList(), Editing, messageOf(), ApiError, apiFetch(), CardLoadError, deleteCard() (+14 more)

### Community 126 - "replay.rs"
Cohesion: 0.15
Nodes (9): Cassette, cassette_serves_in_order_then_repeats(), crate_json(), LOGGED_HEADERS, original_url(), original_url_roundtrip(), Replay, SECRET_HEADERS (+1 more)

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
Cohesion: 0.33
Nodes (4): vite@^6.4.6, @vitejs/plugin-react@^4.7.0, vite, @vitejs/plugin-react

### Community 131 - "Lan"
Cohesion: 0.13
Nodes (8): disabled_lan_allows_no_extra_hosts(), hostname(), is_loopback_peer(), Lan, lan_addresses(), loopback_peers(), primary_ipv4(), switch_persists_and_restores()

### Community 132 - "viewer/src/main.rs"
Cohesion: 0.14
Nodes (19): Content, Error, Url, error_page(), error_page_escapes_markup(), load_state(), main(), only_the_known_page_messages_count() (+11 more)

### Community 133 - "service.cpp"
Cohesion: 0.19
Nodes (15): browser_command(), current_exe(), current_os(), daemon_data_dir(), find_daemon(), find_on_path(), IsFile, launch_daemon() (+7 more)

### Community 134 - "Fireworks 30-day Spend INFO Window (kind=other, display=note)"
Cohesion: 0.50
Nodes (4): Fireworks AI Card (shown=false), Fireworks 30-day Spend INFO Window (kind=other, display=note), Hugging Face Card (HF_TOKEN billing usage, shown=false), Hugging Face Inference Spend INFO Window (kind=other, display=note)

### Community 135 - "Qwen Card (Alibaba Cloud ModelStudio, hidden)"
Cohesion: 0.50
Nodes (4): Qwen Card (Alibaba Cloud ModelStudio, hidden), Qwen local token logs (catalog local:qwen, logs qwen), No public ModelStudio Token Plan quota endpoint, Alibaba Cloud (Qwen Provider)

### Community 136 - "Staged llmquota-egui Release Binary Artifact in bin/"
Cohesion: 0.67
Nodes (4): Staged llmquota-egui Release Binary Artifact in bin/, Native Egui GitHub Actions Workflow, Multi-OS Build Matrix (Ubuntu, Windows, macOS), Native Rust Unit Test Step (npm run native:test)

### Community 137 - "PulseSettings"
Cohesion: 0.10
Nodes (22): AlertSettings, cards, enabled, notify_unavailable, toast, used_pct_threshold, CardOverrides, PulseCardSchedule (+14 more)

### Community 138 - "s"
Cohesion: 0.14
Nodes (23): Aa(), ai(), ao(), au(), Bl(), Ci(), ct(), cu() (+15 more)

### Community 139 - "estimate_card_height"
Cohesion: 0.13
Nodes (21): estimate_card_height(), add_months(), CardBilling, countdown_kind(), CountdownKind, Expired, Normal, Urgent (+13 more)

### Community 140 - "bandFor"
Cohesion: 1.00
Nodes (3): bandFor, CapacityBar, markerColor

### Community 141 - "Mistral Card (hidden template, Le Chat / Codestral)"
Cohesion: 0.67
Nodes (3): Mistral Card (hidden template, Le Chat / Codestral), Mistral per-key spend reporting, Mistral AI (Provider)

### Community 142 - "Two-Ledger Design (Live SDD Progress vs Tracked Manifest)"
Cohesion: 0.67
Nodes (3): Live SDD Ledger (.superpowers/sdd/progress.md), Tracked Orchestration Manifest (quota-scrapers-ledger.md), Two-Ledger Design (Live SDD Progress vs Tracked Manifest)

### Community 143 - "gemini_login.rs"
Cohesion: 0.13
Nodes (14): AGY_SCOPE, AUTH_URL, BASE_SCOPE, callback(), exchange(), Flow, jwt_email(), open_browser() (+6 more)

### Community 151 - "compact.cpp"
Cohesion: 0.17
Nodes (10): distinct_words(), first_chars(), fully_unavailable(), percent_value(), pick_plan_windows(), row_summary(), tag_of(), trim_hours() (+2 more)

### Community 152 - "client.cpp"
Cohesion: 0.23
Nodes (13): classify_quota_response(), Clock, Worker::Worker(), format_refresh_result(), format_retry_after(), format_write_result(), is_valid_card_id(), put_settings() (+5 more)

### Community 153 - "Bucket"
Cohesion: 0.20
Nodes (16): bar_elapsed_pct(), build_groups(), card_meta(), classify_window(), contains(), describe_window(), display_of(), elapsed_pct_of() (+8 more)

### Community 154 - "service.rs"
Cohesion: 0.13
Nodes (16): Args, attach_parent_console_if_needed(), main(), parse_args(), base_url_accepts_only_loopback_http(), browser_command(), browser_command_blocks_non_http_urls(), current_os() (+8 more)

### Community 155 - "tailwind.config.js"
Cohesion: 0.18
Nodes (10): tailwindcss@^3.4.4, tailwindcss, ACCENT, channels(), colors, mirror(), PALETTES, SHADES (+2 more)

### Community 162 - "llmquota-core"
Cohesion: 0.50
Nodes (8): llmquota-app, llmquota-cli, llmquota-core, llmquota-egui, llmquota-platform, llmquota-scrapers, llmquota-server, llmquotad

### Community 164 - "cmath"
Cohesion: 0.09
Nodes (15): card_from(), mk_bucket(), "next renewal rolls the declared anchor forward", "renewal dates follow the local zone", "renewal precedence: provider date, then declared billing, then estimate", "RFC 3339 parser", ymd(), "zones, dates and formatting" (+7 more)

### Community 165 - "UtilWin"
Cohesion: 0.16
Nodes (20): best_of(), highest_level_windows(), lead_bucket(), metered_score(), plan_windows(), rank_availability(), rank_expiring(), rank_utilization() (+12 more)

### Community 166 - "Milestones"
Cohesion: 0.17
Nodes (12): M0. Parity harness and golden recording, M10. Retire the TypeScript runtime (after one release), M1. Read-only server, M2. Writes, M3. Scraper engine, M4. Providers, in four batches, M5. CLI, M6. Daemon, tray and auto-start (+4 more)

### Community 167 - "Review Focus"
Cohesion: 0.22
Nodes (9): Global Constraints, Review Focus, Rust port M0a: HTTP parity harness Implementation Plan, Scope split (ruling), Task 1: Workspace and raw HTTP client, Task 2: Determinism seams and TS sandbox, Task 3: Fixtures, Task 4: Corpus, runner, record/check/diff (+1 more)

### Community 168 - "steps"
Cohesion: 0.09
Nodes (21): runs-on, steps, strategy, jobs, build, os, name, on (+13 more)

### Community 169 - "Parity test strategy"
Cohesion: 0.25
Nodes (8): 1. HTTP parity suite (`rust/parity/`), 2. Determinism seams, 3. Fixture data directories, 4. Request corpus, 5. Mocked provider APIs and scraper parity, 6. Porting the existing unit tests, 7. CLI and soak checks, Parity test strategy

### Community 170 - "writes.rs"
Cohesion: 0.12
Nodes (13): decode_component(), load_or_create_token(), query_values(), LIMIT, Limiter, PARSE_FRAMES, RateLimiter, refresh_value() (+5 more)

### Community 171 - "Shared"
Cohesion: 0.10
Nodes (14): Logo, height, rgba, width, LogoFetcher, base_, Shared, entries (+6 more)

### Community 172 - "model.cpp"
Cohesion: 0.21
Nodes (15): band_fill_stops(), bar_rgb(), catalog_source_label(), hex3(), hsl_to_rgb(), marker_color(), marker_color_for(), palette_500() (+7 more)

### Community 173 - "planAlertNotifications"
Cohesion: 0.67
Nodes (3): diffAlertArrivals (browser localStorage), diffAlertEdges, planAlertNotifications

### Community 174 - "g0"
Cohesion: 0.12
Nodes (21): _0(), bn(), C0(), cd(), e0(), g0(), Gd(), Jp() (+13 more)

### Community 175 - "jsparse.rs"
Cohesion: 0.26
Nodes (5): matches_v8_messages(), MAX_CONTEXT, MIN_LEN_FOR_CONTEXT, P, parse()

### Community 176 - "WorkerConfig"
Cohesion: 0.11
Nodes (16): ActionDone, card_id, message, RefreshCard, card_id, SetCardShown, body, card_id (+8 more)

### Community 177 - "CardView"
Cohesion: 0.11
Nodes (14): CardOutcome, dropped_key, natural_height, CardView, alias, compact, dragging, drop_target (+6 more)

### Community 178 - "embedded_fonts.cpp"
Cohesion: 0.15
Nodes (11): Blob, data, size, dejavu_mono(), dejavu_mono_bold(), dejavu_sans(), dejavu_sans_bold(), add_face() (+3 more)

### Community 179 - "parity/src/main.rs"
Cohesion: 0.25
Nodes (16): agent_cmd(), Args, blob_dir(), check(), compare(), DEFAULT_TZS, describe(), golden_dir() (+8 more)

### Community 180 - "catalogs.rs"
Cohesion: 0.26
Nodes (14): anthropic(), by_display_name(), by_id(), Cache, Catalog, Catalogs, codex(), fetch() (+6 more)

### Community 181 - "Route"
Cohesion: 0.13
Nodes (19): allowed_methods(), decode_param(), find(), matches(), matching_is_case_insensitive_with_optional_slash(), options_lists_methods_in_registration_order(), Route, CardDelete (+11 more)

### Community 182 - "Worker"
Cohesion: 0.11
Nodes (12): PollKind, Offline, Ready, StatePending, PollOutcome, data, kind, Snapshot (+4 more)

### Community 183 - "daemon/src/main.rs"
Cohesion: 0.20
Nodes (11): Args, attach_parent_console(), load_env_file(), main(), parse_args(), redirect_output(), rotate_if_stale(), run_daemon() (+3 more)

### Community 184 - "Bucket"
Cohesion: 0.11
Nodes (18): Bucket, account, capacity, display_name, info_only, last_updated, model_id, notes (+10 more)

### Community 185 - "theme.cpp"
Cohesion: 0.14
Nodes (14): App::apply_theme(), apply_style(), Color::u32(), Color::vec4(), hex(), Highlight, bg, fg (+6 more)

### Community 186 - "km"
Cohesion: 0.22
Nodes (18): bh(), d(), Ed(), gh(), a(), f(), gr(), km() (+10 more)

### Community 187 - "Vp"
Cohesion: 0.15
Nodes (11): Kp(), Qp(), Vp(), Ee(), I(), M(), oe(), se() (+3 more)

### Community 188 - "zu"
Cohesion: 0.24
Nodes (18): Gt(), gu(), hi(), Ht(), ji(), Ki(), mu(), Nr() (+10 more)

### Community 189 - "query.rs"
Cohesion: 0.26
Nodes (13): Config, HELP, io_message(), is_state(), load_state(), Loaded, num(), Opts (+5 more)

### Community 190 - "paths.rs"
Cohesion: 0.20
Nodes (10): load(), merge(), parse(), parses_like_env_ts(), has_assets(), is_checkout(), Layout, layout_order() (+2 more)

### Community 191 - "calculator.rs"
Cohesion: 0.17
Nodes (15): classify_risk(), enrich(), EXHAUSTED_PCT, mark_cooled_down(), PRIORITY_CRITICAL, PRIORITY_EXHAUSTED, PRIORITY_HIGH, PRIORITY_INFO_ONLY (+7 more)

### Community 192 - "json.rs"
Cohesion: 0.21
Nodes (10): keys_keep_insertion_order_and_pretty_matches(), newline(), num(), numbers_print_like_javascript(), stringify(), stringify_pretty(), write_str(), write_value() (+2 more)

### Community 193 - "DashboardResponse"
Cohesion: 0.12
Nodes (16): CardBilling, cycle, date, note, DashboardResponse, alerts, cards, pulse_settings (+8 more)

### Community 194 - "string"
Cohesion: 0.15
Nodes (15): CardMeta, base_label, console_url, palette, fmt_pct(), format_credits(), format_usd(), host_of() (+7 more)

### Community 195 - "logo.rs"
Cohesion: 0.18
Nodes (9): App, cache(), encode_component(), fetch(), host_of(), host_of_matches_url_host(), MAX_BYTES, MISS_TTL (+1 more)

### Community 196 - "scrapers/src/cards.rs"
Cohesion: 0.34
Nodes (8): account_key(), bucket_for_window(), finalize(), gate_blocked_plan_windows(), reconcile(), s(), synthesize_unavailable(), windows()

### Community 197 - "RowValue"
Cohesion: 0.13
Nodes (13): RowSummary, unavailable, values, RowTone, Danger, Money, Normal, Warn (+5 more)

### Community 198 - "CardSpec"
Cohesion: 0.13
Nodes (15): CardSpec, aliases, billing, company, id, label, notes, order (+7 more)

### Community 199 - "ModelUsage"
Cohesion: 0.13
Nodes (15): ModelUsage, display_name, h1, h24, h5, in_catalog, last_seen, model (+7 more)

### Community 200 - "UiPrefs"
Cohesion: 0.14
Nodes (10): UiPrefs, cards_height, cards_width, custom_order, hide_unavailable, layout, list_width, on_top (+2 more)

### Community 201 - "LocalSettings"
Cohesion: 0.13
Nodes (13): LocalSettings, footer, has_custom_order, hide_unavailable, on_top, sort_mode, theme, OnTop (+5 more)

### Community 202 - "normalize.rs"
Cohesion: 0.20
Nodes (10): base64(), etag_matches_express(), express_etag(), init_version(), mask_node_modules(), root_spellings_become_placeholder(), slash_after_root(), stack_frames_are_masked() (+2 more)

### Community 203 - "Header Token Pulse Sparkline (60 x 15s Slots, PULSE_RANGES)"
Cohesion: 0.14
Nodes (15): Antigravity Per-Account Pulse Matching via cli-*.log Emails, Antigravity fetchAvailableModels Per-Account Catalog, Claude Anthropic Models API Catalog with Observed Fallback, DeepInfra Monthly Token and Spend Line (usage.monthly), DeepSeek Platform Day-Granular Token Source (DEEPSEEK_PLATFORM_TOKEN), Four Disjoint Token Kinds (Fresh Input, Output, Cache Read, Cache Write), Header Token Pulse Sparkline (60 x 15s Slots, PULSE_RANGES), Kimi Model Resolution via kimi.log Startup Lines (+7 more)

### Community 204 - "react"
Cohesion: 0.17
Nodes (10): react, App(), applyTheme(), loadThemePref(), systemTheme(), THEME_KEY, THEME_OPTIONS, ThemePref (+2 more)

### Community 205 - "rank"
Cohesion: 0.16
Nodes (12): max(), metered_score(), plan_windows(), rank(), score(), Sort, Available, Default (+4 more)

### Community 206 - "logos.rs"
Cohesion: 0.24
Nodes (11): decode_png(), decodes_a_tiny_png(), encode_segment(), fetch(), Logo, LogoFetcher, State, Missing (+3 more)

### Community 207 - "draw_popup_contents"
Cohesion: 0.23
Nodes (13): AXIS_700(), draw_popup_chart(), draw_popup_contents(), GRID_800(), popup_model_list_does_not_fill_the_available_height(), SURFACE_600(), SURFACE_800(), TICK_600() (+5 more)

### Community 208 - "Http"
Cohesion: 0.23
Nodes (6): Http, base_, HttpResult, body, retry_after, status

### Community 209 - "CardState"
Cohesion: 0.14
Nodes (10): CardState, text, tone, CardStateTone, Good, ItalicMuted, Muted, PulseViewNote (+2 more)

### Community 210 - "Capacity"
Cohesion: 0.14
Nodes (14): Capacity, backup_enabled, balance_count, balance_credits, balance_unit_label, balance_usd, limit_label, limit_window_hours (+6 more)

### Community 211 - "StatusMeta"
Cohesion: 0.14
Nodes (14): StatusMeta, accent, bg, border, description, Icon, Bolt, Coin (+6 more)

### Community 212 - "Panel"
Cohesion: 0.14
Nodes (10): Panel, border_, fill_, inner_w_, min_h_, pad_, rounding_, splitter_ (+2 more)

### Community 213 - "test_model.cpp"
Cohesion: 0.14
Nodes (13): "antigravity claude pools sort after gemini pools", "build_groups adds pending cards for shown specs without buckets", "card shown body keeps the full spec", "classify fallback and value text rules", "colours and palette fallback", "countdowns: unknown reset and RFC 3339 offsets", "fixture: groups, visibility, suppression and order", "number formatting" (+5 more)

### Community 214 - "wp"
Cohesion: 0.23
Nodes (14): co(), Cr(), ec(), eo(), lc(), nn(), p(), pe() (+6 more)

### Community 215 - "locale_compare"
Cohesion: 0.26
Nodes (6): locale_compare(), build(), matches_typescript_vectors(), PulseEvent, range_models(), RANGES

### Community 216 - "shadow.rs"
Cohesion: 0.29
Nodes (11): bucket(), compare(), Finding, Drift, Field, Missing, get(), run() (+3 more)

### Community 217 - "zod.rs"
Cohesion: 0.36
Nodes (12): error_message(), invalid_type(), is_url(), issue(), issue_lines(), js_len(), n(), parse() (+4 more)

### Community 218 - "palette.rs"
Cohesion: 0.31
Nodes (11): is_light(), LIGHT, MIRROR, mirror(), mirror_key(), mirror_rgb(), mirror_swaps_shades_and_keeps_alpha(), rgba() (+3 more)

### Community 219 - "draw_sparkline"
Cohesion: 0.19
Nodes (9): clamp_popup_pos(), clamp_popup_pos_keeps_popup_within_screen_margins(), draw_sparkline(), effective_range_seconds(), effective_range_seconds_prefers_configured_range_over_bucket_len(), esc_closes_focused_popup_until_blur(), hover_grace_keeps_popup_open_until_150ms_elapsed(), HoverState (+1 more)

### Community 220 - "platform/src/lib.rs"
Cohesion: 0.16
Nodes (7): launch_daemon(), Probe, probe(), Nothing, Other, Ours, spawn_detached()

### Community 221 - "BaseUrl"
Cohesion: 0.17
Nodes (8): BaseUrl, host, port, url, BaseUrlResult, error, value, loopback()

### Community 222 - "logos.cpp"
Cohesion: 0.23
Nodes (3): decode_png(), encode_segment(), LogoFetcher::LogoFetcher()

### Community 223 - "CardGroup"
Cohesion: 0.15
Nodes (13): CardGroup, account, all_buckets, console_url, key, palette, provider, rows (+5 more)

### Community 224 - "prefs.rs"
Cohesion: 0.28
Nodes (7): load(), load_missing_or_corrupt_returns_default_and_round_trips(), normalize_choice(), normalize_sort_mode(), save(), temp_dir(), UiPrefs

### Community 225 - "refresh.rs"
Cohesion: 0.24
Nodes (5): App, cache_notice(), data_age(), Meta, scrape_card_now()

### Community 226 - "string"
Cohesion: 0.18
Nodes (11): AlertItem, id, message, MonthlyModelUsage, cost_usd, model, tokens, MonthlyUsage (+3 more)

### Community 227 - "_d"
Cohesion: 0.20
Nodes (12): _d(), Kc(), kd(), Kh(), md(), mr(), ph(), vh() (+4 more)

### Community 228 - "ResolvedRenewal"
Cohesion: 0.18
Nodes (7): ResolvedRenewal, auto_renew, cycle, date, note, plan, source

### Community 229 - "ProviderModels"
Cohesion: 0.18
Nodes (11): ProviderModels, account, catalog, catalog_labels, catalog_source, last_activity, monthly, note (+3 more)

### Community 230 - "ImDrawList"
Cohesion: 0.42
Nodes (8): draw_layout_icon(), draw_menu_icon(), draw_monitor_icon(), draw_moon_icon(), draw_settings_icon(), draw_sun_icon(), draw_theme_icon(), draw_threadbull_logo()

### Community 231 - "fmt_tokens"
Cohesion: 0.22
Nodes (8): AlertSettings, default_alert_threshold(), default_refresh_seconds(), default_view_seconds(), fmt_tokens(), fmt_tokens_short(), PulseSettings, short_tokens_keep_three_digits_and_aliases_ignore_blanks()

### Community 232 - "StatusKind"
Cohesion: 0.18
Nodes (11): status_label(), StatusKind, Cooldown, Critical, High, Info, Low, Metered (+3 more)

### Community 233 - "WorkerLink"
Cohesion: 0.20
Nodes (9): Command, shared_, config, done, link, WorkerEvent, WorkerLink, commands (+1 more)

### Community 234 - "StatusKind"
Cohesion: 0.20
Nodes (10): StatusKind, Cooldown, Critical, High, Info, Low, Metered, Moderate (+2 more)

### Community 235 - "Gp"
Cohesion: 0.47
Nodes (9): Gp(), ce(), d(), de(), ge(), Ne(), s(), U() (+1 more)

### Community 236 - "int64_t"
Cohesion: 0.31
Nodes (5): countdown_kind(), format_duration(), format_hms(), format_reset_label(), reset_seconds()

### Community 237 - "sort_groups"
Cohesion: 0.28
Nodes (5): Controller::rebuild_groups(), label_less(), sort_groups(), sort_mode_from(), sort_mode_str()

### Community 238 - "CardWindow"
Cohesion: 0.22
Nodes (9): CardWindow, display, hours, id, kind, label, limit_label, optional (+1 more)

### Community 239 - "Summary"
Cohesion: 0.22
Nodes (9): Summary, available, backup, critical, exhausted, high, metered, top_recommendation (+1 more)

### Community 240 - "w0"
Cohesion: 0.22
Nodes (9): Ao(), j0(), k0(), vl(), Vs(), w0(), Xc(), xr() (+1 more)

### Community 242 - "gemini_app.rs"
Cohesion: 0.47
Nodes (7): parse(), placeholder(), scrape(), SHAPE, TARGETS, unavailable(), usage_url()

### Community 243 - "Kind"
Cohesion: 0.25
Nodes (7): MeteredHeadline, Kind, BalanceUsd, Credits, None, SpendUsd, value

### Community 244 - "UsageResetCredit"
Cohesion: 0.25
Nodes (8): UsageResetCredit, description, expires_at, granted_at, id, reset_type, status, title

### Community 245 - "Installing and running llmquotad"
Cohesion: 0.25
Nodes (7): Building from source, Install from a release, Installing and running llmquotad, LAN mode, Switching over from the Node service, Tray menu, Where files live

### Community 246 - "Review Focus"
Cohesion: 0.25
Nodes (7): Global Constraints, Review Focus, Rust port M0b: scraper parity harness Implementation Plan, Task 1: Replay server, fetch preload and shim, Task 2: Scenario runner and the first scenario, Task 3: Fake-home scenario, Task 4 (M0c): shared vectors

### Community 247 - "httpJsonMeta Single-Attempt HTTP Metadata Helper"
Cohesion: 0.29
Nodes (8): httpJsonMeta Single-Attempt HTTP Metadata Helper, describeHttpFailure Secret-Free HTTP Failure Mapper, src/scraper/providers/failure-reason.ts Module, Novita /openapi/v1/billing/balance/detail Endpoint (1/10000 USD), Novita AI Prepaid Balance Scraper (scrapeNovita), Hidden Shipped Template Cards Staying shown: false (47 Cards), Decision 2: Inject fetchJson (httpJsonMeta Type) Instead of Raw fetch, Unenforced 1 MiB Route B Body Cap Residual in httpJsonMeta

### Community 248 - "LLMQuota native client (C++ + Dear ImGui)"
Cohesion: 0.29
Nodes (6): Build and test, Layout, LLMQuota native client (C++ + Dear ImGui), Run, UI preferences, What it does

### Community 249 - "QuotaRenewal"
Cohesion: 0.29
Nodes (7): QuotaRenewal, at, auto_renew, cycle, note, plan, source

### Community 250 - "PopupPlacement"
Cohesion: 0.29
Nodes (7): PopupPlacement, max_scroll_height, open_up, used_height, width, x, y

### Community 251 - "Review Focus"
Cohesion: 0.29
Nodes (7): Review Focus, Task 1: Workspace members and the Express shell, Task 2: JSON writer and card registry, Task 3: State schema and settings view, Task 4: Rules and the quota-state JSON, Task 5: Text renderer, Task 6: Whole read surface green, CI

### Community 252 - "begin_viewport_frame"
Cohesion: 0.48
Nodes (4): begin_viewport_frame(), bottom_id(), grow_id(), pane_bottom()

### Community 253 - "cards_check.rs"
Cohesion: 0.38
Nodes (3): pad_end(), run(), path_str()

### Community 254 - "core/src/lib.rs"
Cohesion: 0.43
Nodes (5): ALPHABET, base64url_decode(), base64url_encode(), random_bytes(), round_trip_and_known_values()

### Community 255 - "SortMode"
Cohesion: 0.29
Nodes (6): SortMode, Alpha, Availability, Custom, Expiring, Underutilized

### Community 256 - "metered_headline"
Cohesion: 0.43
Nodes (6): metered_headline(), MeteredHeadline, BalanceUsd, Credits, None, SpendUsd

### Community 257 - "SortMode"
Cohesion: 0.33
Nodes (6): SortMode, Alpha, Availability, Custom, Expiring, Underutilized

### Community 258 - "llmquota parity harness"
Cohesion: 0.33
Nodes (5): After an intended change, Goldens and fixtures, How it works, llmquota parity harness, Run it

### Community 260 - "How each requirement is met"
Cohesion: 0.40
Nodes (5): How each requirement is met, LAN mode and the security model, The daemon (`llmquotad`), The desktop viewer (`llmquota-app`), The tray menu

### Community 261 - "NumCheck"
Cohesion: 0.40
Nodes (5): NumCheck, Int, Max, Min, Positive

### Community 262 - "StrCheck"
Cohesion: 0.40
Nodes (5): StrCheck, Max, Min, Regex, Url

### Community 263 - "XTickAnchor"
Cohesion: 0.40
Nodes (5): XAxisTick, XTickAnchor, End, Middle, Start

### Community 264 - "PulseStackSpec"
Cohesion: 0.50
Nodes (4): PulseStackSpec, key, label, rgb

### Community 265 - "VAlign"
Cohesion: 0.50
Nodes (4): VAlign, Bottom, Center, Top

### Community 266 - "ce"
Cohesion: 0.50
Nodes (4): ce(), G(), M(), ye()

### Community 267 - "M3: scraper engine in Rust (plan)"
Cohesion: 0.50
Nodes (3): Design, M3: scraper engine in Rust (plan), Tasks

## Ambiguous Edges - Review These
- `llama.cpp Runtime Status INFO Window (slot/context load note)` → `UNAVAILABLE Status Semantics for Empty Balance / Missing Quota`  [AMBIGUOUS]
  config/cards/llama-cpp.json · relation: conceptually_related_to
- `Z.ai Card (GLM Coding Plan, hidden)` → `GLM 5h/weekly credit windows (described in notes, absent from windows array)`  [AMBIGUOUS]
  config/cards/zai.json · relation: implements
- `fallbackSpec` → `provider scraper parsing & registry tests`  [AMBIGUOUS]
  test/unit.test.ts · relation: conceptually_related_to
- `OpenRouter Card (hidden template, LLM router)` → `OpenRouter shared prepaid credit pool across upstream models (no declared windows)`  [AMBIGUOUS]
  config/cards/openrouter.json · relation: implements

## Knowledge Gaps
- **802 isolated node(s):** `Item`, `Timeout`, `Closed`, `mutex_`, `ready_` (+797 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1819 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **24 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Code conventions for contributors` connect `algorithm` to `ProviderCard.tsx`, `Bucket`?**
  _High betweenness centrality (0.138) - this node is a cross-community bridge._
- **Are the 26 inferred relationships involving `Xp()` (e.g. with `bi()` and `bu()`) actually correct?**
  _`Xp()` has 26 INFERRED edges - model-reasoned connections that need verification._
- **What connects `Item`, `Timeout`, `Closed` to the rest of the system?**
  _802 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Controller` be split into smaller, more focused modules?**
  _Cohesion score 0.03341523341523341 - nodes in this community are weakly interconnected._
- **Why does `poolOrderRank()` connect `ProviderCard.tsx` to `algorithm`?**
  _High betweenness centrality (0.137) - this node is a cross-community bridge._

### Low-confidence Hints
_AMBIGUOUS edges — the extractor was unsure. Verify before acting on these._

- **What is the exact relationship between `llama.cpp Runtime Status INFO Window (slot/context load note)` and `UNAVAILABLE Status Semantics for Empty Balance / Missing Quota`?**
  _Edge tagged AMBIGUOUS (relation: conceptually_related_to) - confidence is low._
- **What is the exact relationship between `Z.ai Card (GLM Coding Plan, hidden)` and `GLM 5h/weekly credit windows (described in notes, absent from windows array)`?**
  _Edge tagged AMBIGUOUS (relation: implements) - confidence is low._