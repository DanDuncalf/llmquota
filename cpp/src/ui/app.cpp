#include "ui/app.hpp"

#include <algorithm>
#include <cmath>
#include <format>
#include <unordered_map>

#include <imgui_stdlib.h>

#include "core/layout.hpp"
#include "core/pulse.hpp"
#include "core/service.hpp"
#include "ui/card.hpp"
#include "ui/menus.hpp"
#include "ui/pulse_widget.hpp"
#include "ui/widgets.hpp"

namespace lq::ui {

namespace {
const PulseSettingsView kDefaultPulse{};

Panel panel(float width, bool compact = true) {
    return Panel(width, col::surface850, col::surface700.with_alpha(153), 12.0f, compact ? ImVec2(12, 12) : ImVec2(16, 16));
}

void right_aligned(float width) { ImGui::SetCursorScreenPos(ImVec2(right_edge() - width, ImGui::GetCursorScreenPos().y)); }
}  // namespace

void App::draw() {
    c_.drain_events();
    const ImGuiViewport* vp = ImGui::GetMainViewport();
    ImGui::SetNextWindowPos(vp->WorkPos);
    ImGui::SetNextWindowSize(vp->WorkSize);
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0, 0));
    ImGui::Begin("LLMQuota", nullptr,
                 ImGuiWindowFlags_NoTitleBar | ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoCollapse | ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoBringToFrontOnFocus |
                     ImGuiWindowFlags_NoMove);
    ImGui::PopStyleVar();

    const float full_w = ImGui::GetContentRegionAvail().x;
    const float min_pad = full_w >= 328.0f ? 24.0f : 8.0f;
    const float avail = std::max(full_w - min_pad * 2.0f, 160.0f);
    const float content_w = c_.prefs().compact ? avail : std::min(avail, 1500.0f);
    const float side_pad = std::max((full_w - content_w) * 0.5f, min_pad);

    vspace(24);
    const float x0 = ImGui::GetCursorScreenPos().x + side_pad;
    ImGui::SetCursorScreenPos(ImVec2(x0, ImGui::GetCursorScreenPos().y));
    ImGui::BeginGroup();
    {
        RightEdge edge(x0 + content_w);
        header(content_w);
        feedback(content_w);
        if (c_.view == View::Cards) {
            cards_view(content_w);
        } else {
            status_panels(content_w);
            next_pick(content_w);
            card_grid(content_w);
            legend(content_w);
        }
    }
    ImGui::EndGroup();
    vspace(24);
    ImGui::End();
    // Countdowns tick every second.
    request_frame_after(1.0 - std::fmod(ImGui::GetTime(), 1.0));
}

void App::header(float content_w) {
    const DashboardResponse* d = c_.snapshot();
    const std::size_t card_count = d ? d->cards.size() : 0;
    const std::int64_t default_refresh = d && d->pulse_settings ? d->pulse_settings->settings.refresh_seconds : 20;
    const PulseSettingsView& pulse = d && d->pulse_settings ? *d->pulse_settings : kDefaultPulse;

    auto draw_left = [&] {
        Flow flow(10.0f);
        // Threadbull logo and wordmark: opens threadbull.com.
        const ImVec2 title = text_size("LLMQuota", 20.0f, Face::Bold);
        const ImVec2 by = text_size("by Threadbull", 12.0f, Face::Bold);
        const ImVec2 logo_sz(6 + 28 + 8 + std::max(title.x, by.x) + 6, std::max(28.0f, title.y + by.y) + 8);
        flow.next(logo_sz.x);
        const ImVec2 lp = ImGui::GetCursorScreenPos();
        if (ImGui::InvisibleButton("##logo", logo_sz)) open_url_detached("https://threadbull.com");
        hand_cursor();
        tooltip("Threadbull \xE2\x80\x94 threadbull.com");
        ImDrawList* dl = ImGui::GetWindowDrawList();
        const float ly = lp.y + (logo_sz.y - 28) / 2;
        draw_threadbull_logo(dl, ImRect(ImVec2(lp.x + 6, ly), ImVec2(lp.x + 34, ly + 28)));
        const float ty = lp.y + (logo_sz.y - title.y - by.y) / 2;
        draw_text(dl, ImVec2(lp.x + 42, ty), "LLMQuota", 20.0f, col::zinc100, Face::Bold);
        draw_text(dl, ImVec2(lp.x + 42, ty + title.y), "by Threadbull", 12.0f, col::zinc400, Face::Bold);

        const std::string version = version_label(LLMQUOTA_VERSION);
        flow.next(text_size(version, 10.0f, Face::Mono).x + 16);
        ImGui::SetCursorScreenPos(ImVec2(ImGui::GetCursorScreenPos().x, lp.y + (logo_sz.y - 18) / 2));
        text_chip("version", version, 10.0f, Color{0, 0, 0, 0}, col::surface600, col::zinc400, Face::Mono);
        tooltip("Dashboard version");
        if (d && !d->state.source.empty()) {
            const bool mock = d->state.source == "mock";
            const char* label = mock ? "mock data" : "\xE2\x97\x8F live";
            flow.next(text_size(label, 12.0f).x + 16);
            ImGui::SetCursorScreenPos(ImVec2(ImGui::GetCursorScreenPos().x, lp.y + (logo_sz.y - 20) / 2));
            if (mock) {
                text_chip("source", label, 12.0f, hex(0x3F3F46, 102), hex(0x52525B, 128), col::zinc300);
                tooltip("Mock data \xE2\x80\x94 no provider was scraped for this snapshot");
            } else {
                text_chip("source", label, 12.0f, col::emerald500.with_alpha(38), col::emerald500.with_alpha(102),
                          col::emerald300);
                tooltip("Live data scraped from the provider APIs");
            }
        }
        ImGui::SetCursorScreenPos(ImVec2(lp.x, std::max(ImGui::GetCursorScreenPos().y, lp.y + logo_sz.y + 4)));
        vspace(4);
        text_wrapped("One card per subscription \xC2\xB7 cards are JSON specifications \xC2\xB7 drag a card to set your own order",
                     14.0f, col::zinc400);
    };

    auto draw_right = [&] {
        // Dashboard | Cards (N)
        const std::string cards_label = std::format("Cards ({})", card_count);
        const float w_dash = text_size("Dashboard", 12.0f).x + 24, w_cards = text_size(cards_label, 12.0f).x + 24;
        right_aligned(w_dash + w_cards);
        ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(0, 4));
        if (text_button("view_dash", "Dashboard", c_.view == View::Dashboard, true, 6, ImVec2(12, 6),
                        "Dashboard \xE2\x80\x94 every card and its quota windows"))
            c_.view = View::Dashboard;
        ImGui::SameLine();
        if (text_button("view_cards", cards_label, c_.view == View::Cards, true, 6, ImVec2(12, 6),
                        "Card registry \xE2\x80\x94 show or hide card specs"))
            c_.view = View::Cards;
        ImGui::PopStyleVar();
        vspace(4);

        if (c_.view == View::Dashboard) {
            const SortMode mode = c_.sort_mode();
            float combo_w = 0;
            for (SortMode m : available_sort_modes(true)) combo_w = std::max(combo_w, text_size(sort_mode_label(m), 12.0f).x);
            combo_w += 40.0f;
            right_aligned(28 + 6 + combo_w + 6 + 28 + 6 + 28);
            ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(6, 4));
            if (icon_button("refresh", false, !c_.refreshing(),
                            c_.refreshing() ? "Refreshing\xE2\x80\xA6" : "Refresh now \xE2\x80\x94 reload quota state from the daemon",
                            draw_refresh_icon))
                c_.send(cmd::FetchNow{});
            ImGui::SameLine();
            {
                FontScope f(Face::Regular, 12.0f);
                ImGui::SetCursorPosY(ImGui::GetCursorPosY() + (28 - ImGui::GetFrameHeight()) / 2);
                ImGui::SetNextItemWidth(combo_w);
                ImGui::PushStyleColor(ImGuiCol_FrameBg, col::surface800.vec4());
                ImGui::PushStyleColor(ImGuiCol_Border, col::surface700.vec4());
                ImGui::PushStyleVar(ImGuiStyleVar_FrameBorderSize, 1.0f);
                if (ImGui::BeginCombo("##sort", sort_mode_label(mode))) {
                    // Like the web page's <select>: only the hovered row is
                    // highlighted; the current choice already shows in the box.
                    const Highlight hl = selection_highlight();
                    ImGui::PushStyleColor(ImGuiCol_HeaderHovered, hl.bg.vec4());
                    ImGui::PushStyleColor(ImGuiCol_HeaderActive, hl.bg.vec4());
                    for (SortMode m : available_sort_modes(!c_.prefs().custom_order.empty())) {
                        ImGui::PushID(static_cast<int>(m));
                        const ImVec2 at = ImGui::GetCursorScreenPos();
                        const bool clicked = ImGui::Selectable("##option", false, ImGuiSelectableFlags_None,
                                                               ImVec2(0, ImGui::GetTextLineHeight()));
                        const bool hovered = ImGui::IsItemHovered();
                        draw_text(ImGui::GetWindowDrawList(), at, sort_mode_label(m), 12.0f, hovered ? hl.fg : col::zinc200);
                        if (clicked) c_.set_sort_mode(m);
                        ImGui::PopID();
                    }
                    ImGui::PopStyleColor(2);
                    ImGui::EndCombo();
                }
                ImGui::PopStyleVar();
                ImGui::PopStyleColor(2);
                tooltip(sort_mode_title(mode));
            }
            ImGui::SameLine();
            const bool compact = c_.prefs().compact;
            if (icon_button("density", compact, true,
                            compact ? "Comfortable cards \xE2\x80\x94 larger cards, 4 per row"
                                    : "Compact cards \xE2\x80\x94 narrow cards, more per row",
                            [compact](ImDrawList* dl, ImRect r, ImU32 c) { draw_density_icon(dl, r, compact, c); }))
                c_.toggle_density();
            ImGui::SameLine();
            if (auto cmd = global_menu(pulse, c_.settings_pending())) c_.send(std::move(*cmd));
            ImGui::PopStyleVar();
            vspace(4);
        }

        const std::string time_tip = std::format(
            "Each card auto-refreshes on its own schedule (global default {}s; override per card in its \xE2\x98\xB0 menu, "
            "or change the global defaults in the \xE2\x98\xB0 next to it)",
            default_refresh);
        const std::string fetched = format_time_since_secs(c_.seconds_since_fetch());
        right_aligned(segs_size({{"fetched:", 12}, {fetched, 12, {}, Face::Mono}}, 4).x);
        ImGui::BeginGroup();
        segs({{"fetched:", 12, col::zinc500}, {fetched, 12, col::zinc300, Face::Mono}}, VAlign::Center, 4);
        ImGui::EndGroup();
        tooltip(time_tip);
        if (d)
            if (auto st = time_since_rfc3339(d->state.generated_at, now_epoch())) {
                right_aligned(segs_size({{"state:", 12}, {*st, 12, {}, Face::Mono}}, 4).x);
                ImGui::BeginGroup();
                segs({{"state:", 12, col::zinc500}, {*st, 12, col::zinc400, Face::Mono}}, VAlign::Center, 4);
                ImGui::EndGroup();
                tooltip(time_tip);
            }
    };

    if (content_w >= 760.0f) {
        const ImVec2 start = ImGui::GetCursorScreenPos();
        const float left_w = std::max(content_w - 300.0f, 260.0f);
        ImGui::BeginGroup();
        {
            RightEdge edge(start.x + left_w);
            draw_left();
        }
        ImGui::EndGroup();
        const float left_bottom = ImGui::GetItemRectMax().y;
        ImGui::SetCursorScreenPos(ImVec2(start.x + left_w, start.y));
        ImGui::BeginGroup();
        draw_right();
        ImGui::EndGroup();
        const float bottom = std::max(left_bottom, ImGui::GetItemRectMax().y);
        ImGui::SetCursorScreenPos(ImVec2(start.x, bottom));
        ImGui::Dummy(ImVec2(content_w, 0));
    } else {
        draw_left();
        vspace(10);
        draw_right();
    }
}

void App::feedback(float content_w) {
    if (!c_.ready()) {
        vspace(12);
        Panel p(content_w, col::red500.with_alpha(26), col::red500.with_alpha(102), 12.0f, ImVec2(12, 12));
        const float btn_w = text_size("Retry service", 12.0f).x + 20;
        const ImVec2 st = text_size(c_.status_text(), 13.0f, Face::Bold);
        split_row(ImVec2(std::min(st.x, avail_width() - btn_w - 8), st.y), ImVec2(btn_w, st.y + 8), VAlign::Center,
                  [&] { text_wrapped(c_.status_text(), 13.0f, col::red300, Face::Bold); },
                  [&](bool) {
                      if (text_button("retry", "Retry service", false, true, 6, ImVec2(10, 4),
                                      "Re-check API and start llmquotad immediately if offline"))
                          c_.send(cmd::RetryService{});
                  });
        if (!c_.snapshot()) {
            vspace(4);
            text_wrapped("Waiting for LLMQuota data. If the service is not running, it is being started automatically "
                         "(first scrape can take 30-60s).",
                         12.0f, col::zinc400);
        }
    }
    if (!c_.notice().empty()) {
        vspace(8);
        Panel p(content_w, col::surface850, col::surface700.with_alpha(153), 12.0f, ImVec2(12, 12));
        const float btn_w = text_size("Dismiss", 12.0f).x + 16;
        const ImVec2 n = text_size(c_.notice(), 11.0f, Face::Mono);
        bool dismiss = false;
        split_row(ImVec2(std::min(n.x, avail_width() - btn_w - 8), n.y), ImVec2(btn_w, n.y + 4), VAlign::Center,
                  [&] { text_wrapped(c_.notice(), 11.0f, col::zinc300, Face::Mono); },
                  [&](bool) { dismiss = text_button("dismiss", "Dismiss", false, true, 6, ImVec2(8, 2), "Dismiss message"); });
        if (dismiss) c_.dismiss_notice();
    }
}

void App::status_panels(float content_w) {
    const DashboardResponse* d = c_.snapshot();
    if (!d) return;
    const Summary& s = d->summary;
    struct PanelDef {
        const char* label;
        std::size_t count;
        const std::vector<std::string>* providers;
        Color accent;
    };
    auto n = [](std::int64_t v) { return static_cast<std::size_t>(std::max<std::int64_t>(v, 0)); };
    const std::array<PanelDef, 7> panels = {{
        {"Available", s.available.providers.size(), &s.available.providers, col::zinc100},
        {"Paid backup", s.backup.providers.size(), &s.backup.providers, col::sky300},
        {"Critical", n(s.critical.count), &s.critical.providers, col::amber300},
        {"High", n(s.high.count), &s.high.providers, col::orange300},
        {"Cooldown", n(s.exhausted.count), &s.exhausted.providers, col::red300},
        {"Unavailable", n(s.unavailable.count), &s.unavailable.providers, col::zinc400},
        {"Metered", n(s.metered.count), &s.metered.providers, col::blue300},
    }};
    vspace(16);
    const std::size_t cols = status_panel_columns(content_w);
    const float gap = 8.0f;
    const float col_w = std::max((content_w - gap * static_cast<float>(cols - 1)) / static_cast<float>(cols), 130.0f);
    const ImVec2 start = ImGui::GetCursorScreenPos();
    float row_y = start.y, row_bottom = start.y;
    for (std::size_t i = 0; i < panels.size(); ++i) {
        if (i % cols == 0 && i > 0) row_y = row_bottom + gap;
        const PanelDef& pd = panels[i];
        ImGui::SetCursorScreenPos(ImVec2(start.x + static_cast<float>(i % cols) * (col_w + gap), row_y));
        ImGui::PushID(pd.label);
        {
            Panel p(col_w, col::surface850, col::surface700.with_alpha(153), 12.0f, ImVec2(12, 12), 72.0f);
            std::string upper = pd.label;
            std::ranges::transform(upper, upper.begin(), [](unsigned char ch) { return static_cast<char>(std::toupper(ch)); });
            const std::string count = std::to_string(pd.count);
            split_row(text_size(upper, 10.0f), text_size(count, 18.0f, Face::MonoBold), VAlign::Center,
                      [&] { text(upper, 10.0f, col::zinc500); }, [&](bool) { text(count, 18.0f, pd.accent, Face::MonoBold); });
            vspace(6);
            if (pd.providers->empty()) {
                text("none", 11.0f, col::zinc600);
            } else {
                Flow flow(4.0f);
                for (const std::string& prov : *pd.providers) {
                    const CardSpec* spec = d->card(prov);
                    const std::string label = spec && !spec->label.empty() ? spec->label : prov;
                    flow.next(text_size(label, 10.0f, Face::Bold).x + 12.0f);
                    provider_chip(prov.c_str(), label, spec ? spec->palette : "zinc", spec ? spec->url : std::nullopt,
                                  spec ? spec->notes : std::nullopt, true);
                }
            }
        }
        tooltip(std::format("{}: {}", pd.label, plural_word(pd.count, "provider")));
        ImGui::PopID();
        row_bottom = std::max(row_bottom, ImGui::GetItemRectMax().y);
    }
    ImGui::SetCursorScreenPos(ImVec2(start.x, row_bottom));
    ImGui::Dummy(ImVec2(content_w, 0));
}

void App::next_pick(float content_w) {
    const DashboardResponse* d = c_.snapshot();
    if (!d || !d->summary.top_recommendation) return;
    const Bucket& top = *d->summary.top_recommendation;
    const CardSpec* spec = d->card(top.provider);
    const std::string provider = spec && !spec->label.empty() ? spec->label : top.provider;
    const std::string model = top.display_name.empty() ? top.model_id : top.display_name;
    const std::string tail = top.metered() ? provider
                                           : provider + " \xC2\xB7 " + fmt_pct(std::max(0.0, 100.0 - top.capacity.used_pct), 1) + " free";
    vspace(8);
    {
        Panel p = panel(content_w);
        ImGui::BeginGroup();
        segs({{"NEXT PICK", 10, col::zinc500}, {"\xE2\x98\x85 " + model, 14, col::emerald300, Face::Bold}, {tail, 11, col::zinc500}},
             VAlign::Center, 12.0f);
        ImGui::EndGroup();
    }
    tooltip("The model the router would pick right now (lowest priority with at least 10% headroom in every cap)");
}

void App::card_grid(float content_w) {
    vspace(24);
    const DashboardResponse* d = c_.snapshot();
    const auto& groups = c_.groups();
    if (groups.empty()) {
        card_rects_.clear();
        if (c_.ready() && d) {
            Panel p = panel(content_w, false);
            vspace(24);
            for (auto [s, size, color, face] : {std::tuple{"No buckets in state.", 14.0f, col::zinc300, Face::Bold},
                                               std::tuple{"Wait for the next scraper tick, run npm run reset-state, or switch "
                                                          "to Cards to show hidden cards.",
                                                          12.0f, col::zinc500, Face::Regular}}) {
                const float w = std::min(text_size(s, size, face).x, p.inner_width());
                ImGui::SetCursorScreenPos(ImVec2(ImGui::GetCursorScreenPos().x + (p.inner_width() - w) / 2,
                                                 ImGui::GetCursorScreenPos().y));
                text_wrapped(s, size, color, face);
                vspace(4);
            }
            vspace(20);
        }
        return;
    }
    if (!d) return;

    // Drag and drop: which card is held, and which one it hovers.
    std::optional<std::string> dragging;
    if (const ImGuiPayload* p = ImGui::GetDragDropPayload(); p && p->IsDataType(kCardPayload))
        dragging = std::string(static_cast<const char*>(p->Data), static_cast<std::size_t>(p->DataSize));
    if (dragging && ImGui::IsKeyPressed(ImGuiKey_Escape)) {
        ImGui::ClearDragDrop();
        dragging.reset();
    }
    std::optional<std::string> hover_target;
    if (dragging) {
        ImGui::SetMouseCursor(ImGuiMouseCursor_ResizeAll);
        const ImVec2 mouse = ImGui::GetMousePos();
        for (const auto& [key, r] : card_rects_)
            if (key != *dragging && r.Contains(mouse)) hover_target = key;
    }

    const bool compact = c_.prefs().compact;
    const std::size_t cols = grid_column_count(content_w, compact);
    const float gap = compact ? 12.0f : 16.0f;
    const float min_w = compact ? 210.0f : 280.0f;
    const float card_w = std::max((content_w - gap * static_cast<float>(cols - 1)) / static_cast<float>(cols), min_w);
    const float max_h = compact ? 640.0f : 720.0f;  // taller cards scroll inside

    std::unordered_map<std::string, const ProviderModels*> models;
    for (const auto& pm : d->state.provider_models) models[pulse_key(pm.provider, pm.account)] = &pm;
    std::unordered_map<std::string, const UsagePulseProvider*> pulses;
    if (d->state.usage_pulse)
        for (const auto& pp : d->state.usage_pulse->providers) pulses[pulse_key(pp.provider, pp.account)] = &pp;
    const PulseSettingsView& pulse_settings = d->pulse_settings ? *d->pulse_settings : kDefaultPulse;
    const Bucket* top = d->summary.top_recommendation ? &*d->summary.top_recommendation : nullptr;
    static const std::map<std::string, std::string> no_labels;

    std::map<std::string, ImRect> rects;
    std::optional<std::pair<std::string, std::string>> drop;
    const ImVec2 start = ImGui::GetCursorScreenPos();
    float y = start.y;
    for (std::size_t row = 0; row * cols < groups.size(); ++row) {
        float row_h = 0.0f;
        for (std::size_t i = row * cols; i < std::min(groups.size(), (row + 1) * cols); ++i) {
            auto it = natural_heights_.find(groups[i].key);
            row_h = std::max(row_h, it == natural_heights_.end() ? 300.0f : it->second);
        }
        row_h = std::min(row_h, max_h);
        for (std::size_t i = row * cols; i < std::min(groups.size(), (row + 1) * cols); ++i) {
            const CardGroup& g = groups[i];
            const std::string key = pulse_key(g.provider, g.account);
            const CardSpec* spec = d->card(g.provider);
            const auto mi = models.find(key);
            const ProviderModels* pm = mi == models.end() ? nullptr : mi->second;
            const auto pi = pulses.find(key);
            const PulseViewNote vn = pulse_view_and_note(g.provider, d->pulse_settings ? &*d->pulse_settings : nullptr);
            const bool busy = c_.card_busy(g.provider) || c_.settings_pending();
            const ImVec2 pos(start.x + static_cast<float>(i - row * cols) * (card_w + gap), y);
            ImGui::SetCursorScreenPos(pos);
            bool catalog_open = c_.catalog_open.contains(g.key);
            std::optional<Command> menu_cmd;
            const CardOutcome out = draw_card(
                CardView{g, spec, top, pm, compact, card_w, row_h, dragging == g.key, hover_target == g.key}, catalog_open,
                [&] {
                    if (pi != pulses.end())
                        draw_sparkline(select_pulse_view(*pi->second, vn.view_seconds), vn.note, pm ? pm->catalog_labels : no_labels);
                    if (pi != pulses.end() && select_pulse_view(*pi->second, vn.view_seconds).totals.total > 0.0) ImGui::SameLine();
                    menu_cmd = card_menu(g.provider, spec, pulse_settings, busy);
                });
            if (catalog_open)
                c_.catalog_open.insert(g.key);
            else
                c_.catalog_open.erase(g.key);
            if (menu_cmd) c_.send(std::move(*menu_cmd));
            if (out.dropped_key) drop = std::pair{*out.dropped_key, g.key};
            if (std::abs(natural_heights_[g.key] - out.natural_height) > 0.5f) {
                natural_heights_[g.key] = out.natural_height;
                request_frame_after(0.0);
            }
            rects.emplace(g.key, ImRect(pos, ImVec2(pos.x + card_w, pos.y + row_h)));
        }
        y += row_h + gap;
    }
    card_rects_ = std::move(rects);
    ImGui::SetCursorScreenPos(ImVec2(start.x, y - gap));
    ImGui::Dummy(ImVec2(content_w, 0));
    if (drop) c_.move_card(drop->first, drop->second);
}

void App::legend(float content_w) {
    const DashboardResponse* d = c_.snapshot();
    if (!d) return;
    const std::int64_t default_refresh = d->pulse_settings ? d->pulse_settings->settings.refresh_seconds : 20;
    const std::array<std::pair<StatusKind, Color>, 5> items = {{{StatusKind::Critical, col::amber300},
                                                                {StatusKind::Moderate, col::emerald300},
                                                                {StatusKind::Cooldown, col::red300},
                                                                {StatusKind::Metered, col::blue300},
                                                                {StatusKind::Unavailable, col::zinc400}}};
    vspace(32);
    hline(col::surface700);
    vspace(16);
    text("STATUS LEGEND", 12.0f, col::zinc500);
    vspace(10);
    const std::size_t cols = legend_column_count(content_w);
    const float gap = 12.0f;
    const float col_w = std::max((content_w - gap * static_cast<float>(cols - 1)) / static_cast<float>(cols), 160.0f);
    const ImVec2 start = ImGui::GetCursorScreenPos();
    float row_y = start.y, row_bottom = start.y;
    for (std::size_t i = 0; i < items.size(); ++i) {
        if (i % cols == 0 && i > 0) row_y = row_bottom + gap;
        const StatusMeta m = status_meta(items[i].first);
        ImGui::SetCursorScreenPos(ImVec2(start.x + static_cast<float>(i % cols) * (col_w + gap), row_y));
        ImGui::PushID(static_cast<int>(i));
        {
            Panel p(col_w, col::surface850, col::surface700.with_alpha(153), 12.0f, ImVec2(12, 12), 56.0f);
            const ImVec2 ip = ImGui::GetCursorScreenPos();
            draw_status_icon(ImGui::GetWindowDrawList(), m.icon, ImVec2(ip.x + 10, ip.y + 10), 18.0f, from(m.accent));
            ImGui::SetCursorScreenPos(ImVec2(ip.x + 30, ip.y));
            ImGui::BeginGroup();
            text(m.label, 14.0f, items[i].second, Face::Bold);
            text_wrapped(m.description, 12.0f, col::zinc500);
            ImGui::EndGroup();
        }
        tooltip(m.description);
        ImGui::PopID();
        row_bottom = std::max(row_bottom, ImGui::GetItemRectMax().y);
    }
    ImGui::SetCursorScreenPos(ImVec2(start.x, row_bottom));
    vspace(16);
    text_wrapped(std::format("Per-card auto-refresh (default {}s) \xC2\xB7 routed to lowest routing_priority \xC2\xB7 token usage "
                             "read from local CLI logs (Claude Code, Codex, Kimi Code, Qwen)",
                             default_refresh),
                 11.0f, col::zinc600);
}

void App::cards_view(float content_w) {
    vspace(20);
    const DashboardResponse* d = c_.snapshot();
    if (!d) {
        Panel p = panel(content_w);
        text("Waiting for quota state before listing cards...", 12.0f, col::zinc400);
        return;
    }
    std::unordered_map<std::string_view, std::vector<const Bucket*>> by_provider;
    for (const Bucket& b : d->state.buckets) by_provider[b.provider].push_back(&b);
    const auto with_data = std::ranges::count_if(d->cards, [&](const CardSpec& c) { return by_provider.contains(c.id); });
    const auto shown = std::ranges::count_if(d->cards, &CardSpec::shown);
    const std::size_t waiting = d->cards.size() - static_cast<std::size_t>(with_data);
    const std::string summary = std::format("{} \xC2\xB7 {} shown \xC2\xB7 {} with data \xC2\xB7 {} waiting",
                                            plural_word(d->cards.size(), "card"), shown, with_data, waiting);
    split_row(ImVec2(std::max(text_size("Cards", 18.0f, Face::Bold).x, text_size(summary, 11.0f).x), 40.0f), ImVec2(240, 26),
              VAlign::Center,
              [&] {
                  text("Cards", 18.0f, col::zinc100, Face::Bold);
                  text(summary, 11.0f, col::zinc500);
              },
              [&](bool) {
                  FontScope f(Face::Regular, 12.0f);
                  ImGui::SetNextItemWidth(240);
                  ImGui::PushStyleColor(ImGuiCol_FrameBg, col::surface800.vec4());
                  ImGui::InputTextWithHint("##filter", "filter by id, label, company or alias\xE2\x80\xA6", &c_.card_filter);
                  ImGui::PopStyleColor();
              });
    vspace(12);

    std::optional<std::pair<std::string, Json>> toggle;
    {
        Panel p = panel(content_w);
        std::vector<const CardSpec*> visible;
        for (const CardSpec& c : d->cards)
            if (card_matches_filter(c, c_.card_filter)) visible.push_back(&c);
        if (d->cards.empty()) {
            text("No cards loaded. Check the card directories, or create one.", 11.0f, col::zinc500);
        } else if (visible.empty()) {
            text(std::format("No card matches \"{}\".", c_.card_filter), 11.0f, col::zinc500);
        } else if (ImGui::BeginTable("registry", 6, ImGuiTableFlags_SizingStretchProp | ImGuiTableFlags_PadOuterX,
                                     ImVec2(p.inner_width(), 0))) {
            ImGui::TableSetupColumn("CARD", ImGuiTableColumnFlags_WidthStretch, 2.4f);
            ImGui::TableSetupColumn("ID", ImGuiTableColumnFlags_WidthStretch, 1.4f);
            ImGui::TableSetupColumn("WINDOWS", ImGuiTableColumnFlags_WidthStretch, 0.8f);
            ImGui::TableSetupColumn("SOURCE", ImGuiTableColumnFlags_WidthStretch, 0.8f);
            ImGui::TableSetupColumn("STATE", ImGuiTableColumnFlags_WidthStretch, 1.4f);
            ImGui::TableSetupColumn("ACTION", ImGuiTableColumnFlags_WidthFixed, 56.0f);
            ImGui::TableNextRow();
            for (const char* h : {"CARD", "ID", "WINDOWS", "SOURCE", "STATE", "ACTION"}) {
                ImGui::TableNextColumn();
                text(h, 10.0f, col::zinc500);
            }
            for (const CardSpec* card : visible) {
                ImGui::PushID(card->id.c_str());
                ImGui::TableNextRow(ImGuiTableRowFlags_None, 26.0f);
                ImGui::TableNextColumn();
                {
                    RightEdge edge(ImGui::GetCursorScreenPos().x + ImGui::GetContentRegionAvail().x);
                    provider_chip("chip", card->label.empty() ? card->id : card->label, card->palette.empty() ? "zinc" : card->palette,
                                  std::nullopt, std::nullopt, true);
                    if (card->company && !card->company->empty()) {
                        ImGui::SameLine(0, 6);
                        text_truncated(*card->company, 11.0f, col::zinc500);
                    }
                }
                ImGui::TableNextColumn();
                text(card->id, 11.0f, col::zinc400, Face::Mono);
                ImGui::TableNextColumn();
                text(card->windows.empty() ? std::string("dynamic") : std::to_string(card->windows.size()), 11.0f, col::zinc400);
                ImGui::TableNextColumn();
                std::string src = card->source.value_or("shipped");
                const Color src_col = src == "shipped" ? col::sky300 : col::amber300;
                std::ranges::transform(src, src.begin(), [](unsigned char ch) { return static_cast<char>(std::toupper(ch)); });
                text(src, 10.0f, src_col);
                ImGui::TableNextColumn();
                const auto bi = by_provider.find(card->id);
                const CardState state = card_state_label(*card, bi == by_provider.end() ? std::vector<const Bucket*>{} : bi->second);
                text(state.text, 11.0f, state.tone == CardStateTone::Good ? col::emerald300 : col::zinc500);
                ImGui::TableNextColumn();
                auto body = build_card_shown_body(card->id, *card, !card->shown);
                const bool busy = c_.card_busy(card->id) || !body;
                const bool show = !card->shown;
                ImGui::PushStyleColor(ImGuiCol_Button, (show ? col::emerald500.with_alpha(26) : col::surface800).vec4());
                ImGui::PushStyleColor(ImGuiCol_ButtonHovered, (show ? col::emerald500.with_alpha(51) : col::surface700).vec4());
                ImGui::PushStyleColor(ImGuiCol_Border, (show ? col::emerald500.with_alpha(102) : col::surface700).vec4());
                ImGui::PushStyleColor(ImGuiCol_Text, (show ? col::emerald300 : col::zinc300).vec4());
                ImGui::PushStyleVar(ImGuiStyleVar_FrameBorderSize, 1.0f);
                ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2(8, 3));
                ImGui::BeginDisabled(busy);
                bool clicked;
                {
                    FontScope f(Face::Regular, 11.0f);
                    clicked = ImGui::Button(show ? "Show" : "Hide");
                }
                ImGui::EndDisabled();
                ImGui::PopStyleVar(2);
                ImGui::PopStyleColor(4);
                if (!busy) hand_cursor();
                tooltip(show ? "Show this card on the dashboard" : "Hide this card from the dashboard (stays in this list)");
                if (clicked && body) toggle = std::pair{card->id, std::move(*body)};
                ImGui::PopID();
            }
            ImGui::EndTable();
        }
    }

    const auto orphans = orphan_provider_ids(d->cards, d->state.buckets);
    if (!orphans.empty()) {
        vspace(12);
        Panel p = panel(content_w);
        text("PROVIDERS WITH DATA BUT NO CARD", 10.0f, col::zinc500);
        vspace(4);
        text_wrapped("These buckets still render with a generic card. Create a card to give them a label, palette, console "
                     "link and declared windows.",
                     11.0f, col::zinc500);
        vspace(6);
        Flow flow(6.0f);
        for (const std::string& id : orphans) {
            flow.next(text_size(id, 10.0f, Face::Bold).x + 12);
            provider_chip(id.c_str(), id, "zinc", std::nullopt, std::nullopt, true);
        }
    }
    vspace(12);
    text_wrapped("Cards are read from config/cards/ (shipped) and data/cards/ (yours); later wins. Changes apply without a "
                 "restart or UI rebuild.",
                 10.0f, col::zinc600);
    if (toggle) c_.send(cmd::SetCardShown{toggle->first, std::move(toggle->second)});
}

}  // namespace lq::ui
