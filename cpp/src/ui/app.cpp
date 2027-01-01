#include "ui/app.hpp"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstring>
#include <format>
#include <unordered_map>

#include <imgui_stdlib.h>

#include "core/compact.hpp"
#include "core/dial.hpp"
#include "core/layout.hpp"
#include "core/pulse.hpp"
#include "core/service.hpp"
#include "ui/card.hpp"
#include "ui/menus.hpp"
#include "ui/pulse_widget.hpp"
#include "ui/widgets.hpp"

namespace lq::ui {
namespace {
// The alert threshold (% used) marked on a card's dials: its own, else the
// global one; nullopt while alerts are off.
std::optional<double> alert_mark(const PulseSettingsView& pulse, const std::string& provider) {
    const AlertSettings& a = pulse.settings.alerts;
    if (!a.enabled) return std::nullopt;
    if (auto it = a.cards.find(provider); it != a.cards.end() && it->second) return static_cast<double>(*it->second);
    return static_cast<double>(a.used_pct_threshold);
}
}  // namespace


namespace {
const PulseSettingsView kDefaultPulse{};

Panel panel(float width, bool compact = true) {
    return Panel(width, col::surface850, col::surface700.with_alpha(153), 12.0f, compact ? ImVec2(12, 12) : ImVec2(16, 16));
}

}  // namespace

void App::draw() {
    c_.drain_events();
    apply_theme();
    set_popups_grow_window(small());
    const ImGuiViewport* vp = ImGui::GetMainViewport();
    ImGui::SetNextWindowPos(vp->WorkPos);
    ImGui::SetNextWindowSize(vp->WorkSize);
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0, 0));
    ImGui::Begin("LLMQuota", nullptr,
                 ImGuiWindowFlags_NoTitleBar | ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoCollapse | ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoBringToFrontOnFocus |
                     ImGuiWindowFlags_NoMove);
    ImGui::PopStyleVar();

    const float full_w = ImGui::GetContentRegionAvail().x;
    const bool list = c_.view == View::Dashboard && c_.prefs().list_layout();
    const float min_pad = list || full_w < 328.0f ? 8.0f : 16.0f;
    const float avail = std::max(full_w - min_pad * 2.0f, 160.0f);
    const float content_w = c_.view == View::Cards ? std::min(avail, 1500.0f) : list ? std::min(avail, 440.0f) : avail;
    const float side_pad = std::max((full_w - content_w) * 0.5f, min_pad);

    vspace(8);
    const float x0 = ImGui::GetCursorScreenPos().x + side_pad;
    ImGui::SetCursorScreenPos(ImVec2(x0, ImGui::GetCursorScreenPos().y));
    ImGui::BeginGroup();
    {
        RightEdge edge(x0 + content_w);
        header(content_w);
        server_banner(content_w);
        feedback(content_w);
        if (c_.view == View::Cards)
            cards_view(content_w);
        else if (list)
            compact_list(content_w);
        else
            card_grid(content_w);
    }
    ImGui::EndGroup();
    dialogs();
    provider_picker();
    vspace(12);
    float bottom = ImGui::GetCursorScreenPos().y + notice_bar_h_;
    // An open pane (Settings) may reach below the list: the window grows for it.
    for (const ImGuiPopupData& pd : ImGui::GetCurrentContext()->OpenPopupStack)
        if (pd.Window && pd.Window->WasActive) bottom = std::max(bottom, pd.Window->Rect().Max.y + 8.0f);
    wanted_height_ = bottom - vp->WorkPos.y;
    ImGui::End();
    notice_bar();
    // Countdowns tick every second.
    request_frame_after(1.0 - std::fmod(ImGui::GetTime(), 1.0));
}

namespace {
// A notice that reports a failure stays until dismissed; others fade.
bool notice_is_error(std::string_view text) {
    std::string t(text);
    std::ranges::transform(t, t.begin(), [](unsigned char ch) { return static_cast<char>(std::tolower(ch)); });
    for (const char* w : {"fail", "error", "could not", "couldn't", "can't", "cannot", "http ", "denied", "refused", "invalid",
                          "in use", "not found", "not allowed", "too many"})
        if (t.find(w) != std::string::npos) return true;
    return false;
}
}  // namespace

// The status bar at the bottom of the window: a note fades after 5 s, an
// error stays until dismissed.
void App::notice_bar() {
    const std::string& n = c_.notice();
    const double now = ImGui::GetTime();
    if (n != notice_seen_) {
        notice_seen_ = n;
        notice_since_ = now;
    }
    notice_bar_h_ = 0.0f;
    if (n.empty()) return;
    const bool error = notice_is_error(n);
    if (!error && now - notice_since_ >= 5.0) {
        c_.dismiss_notice();
        return;
    }
    if (!error) request_frame_after(5.0 - (now - notice_since_));
    const ImGuiViewport* vp = ImGui::GetMainViewport();
    ImGui::SetNextWindowPos(ImVec2(vp->WorkPos.x, vp->WorkPos.y + vp->WorkSize.y), ImGuiCond_Always, ImVec2(0.0f, 1.0f));
    ImGui::SetNextWindowSize(ImVec2(vp->WorkSize.x, 0.0f));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(8, 6));
    ImGui::PushStyleColor(ImGuiCol_WindowBg, col::surface950.vec4());
    ImGui::Begin("##notice_bar", nullptr,
                 ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_AlwaysAutoResize |
                     ImGuiWindowFlags_NoFocusOnAppearing);
    const Color fill = error ? col::red500.with_alpha(26) : col::amber400.with_alpha(26);
    const Color edge = error ? col::red500.with_alpha(102) : col::amber400.with_alpha(102);
    const Color fg = error ? col::red300 : col::amber200;
    bool dismiss = false;
    {
        Panel p(vp->WorkSize.x - 16.0f, fill, edge, 8.0f, ImVec2(10, 6));
        const float btn_w = text_size("Dismiss", 12.0f).x + 16;
        const ImVec2 sz = text_size(n, 11.5f);
        split_row(ImVec2(std::min(sz.x, avail_width() - btn_w - 8), sz.y), ImVec2(btn_w, sz.y + 4), VAlign::Center,
                  [&] { text_wrapped(n, 11.5f, fg); },
                  [&](bool) { dismiss = text_button("dismiss", "Dismiss", false, true, 6, ImVec2(8, 2), "Dismiss message"); });
    }
    notice_bar_h_ = ImGui::GetWindowSize().y;
    ImGui::End();
    ImGui::PopStyleColor();
    ImGui::PopStyleVar();
    if (dismiss) c_.dismiss_notice();
}

void App::header(float content_w) {
    const DashboardResponse* d = c_.snapshot();
    const std::size_t card_count = d ? d->cards.size() : 0;
    const PulseSettingsView& pulse = d && d->pulse_settings ? *d->pulse_settings : kDefaultPulse;
    const bool list = c_.prefs().list_layout();
    const ImVec2 start = ImGui::GetCursorScreenPos();
    const float row_h = 28.0f;
    ImDrawList* dl = ImGui::GetWindowDrawList();

    // Logo and name: opens threadbull.com.
    const ImVec2 title = text_size("LLMQuota", 14.0f, Face::Bold);
    const ImVec2 logo_sz(18 + 6 + title.x + 4, row_h);
    if (ImGui::InvisibleButton("##logo", logo_sz)) open_url_detached("https://threadbull.com");
    const LogoMotion motion = logo_anim_.update(ImGui::IsItemHovered(), ImGui::GetTime());
    if (motion.animating) request_frame_after(0.0);
    hand_cursor();
    tooltip("LLMQuota by Threadbull \xE2\x80\x94 threadbull.com");
    draw_threadbull_logo(dl, ImRect(ImVec2(start.x, start.y + 5), ImVec2(start.x + 18, start.y + 23)), motion.loop, motion.wave);
    draw_text(dl, ImVec2(start.x + 24, start.y + (row_h - title.y) / 2), "LLMQuota", 14.0f, col::zinc100, Face::Bold);
    // This app's version, and the server's when it differs.
    const std::string app_ver = version_label(LLMQUOTA_VERSION);
    const auto mismatch = server_version_mismatch(app_ver, c_.server_version());
    float ver_x = start.x + logo_sz.x + 2;
    {
        const ImVec2 vs = text_size(app_ver, 10.0f);
        ImGui::SetCursorScreenPos(ImVec2(ver_x, start.y + (row_h - vs.y) / 2 + 1));
        ImGui::Dummy(vs);
        tooltip("This app's version: " + app_ver);
        draw_text(dl, ImVec2(ver_x, start.y + (row_h - vs.y) / 2 + 1), app_ver, 10.0f, col::zinc500);
        ver_x += vs.x + 6;
    }
    if (mismatch) {
        const std::string warn = "server version " + *mismatch + " \xE2\x9A\xA0";
        const ImVec2 ws = text_size(warn, 10.0f);
        ImGui::SetCursorScreenPos(ImVec2(ver_x, start.y + (row_h - ws.y) / 2 + 1));
        ImGui::Dummy(ws);
        tooltip(std::format("The versions don't match: this app is {} and the server is {}. Update the older one.", app_ver, *mismatch));
        draw_text(dl, ImVec2(ver_x, start.y + (row_h - ws.y) / 2 + 1), warn, 10.0f, col::amber300);
        ver_x += ws.x + 6;
    }
    // Which server is on screen, with two or more.
    const float switch_w = switcher(ImVec2(ver_x, start.y));

    // Right to left: Cards (or Dashboard), Settings, expand, sort controls.
    // The small list has no Cards button: it is reached from the full cards.
    const bool show_view = !(list && c_.view == View::Dashboard);
    const char* view_label = c_.view == View::Dashboard ? "Cards" : "Dashboard";
    const float view_w = show_view ? text_size(view_label, 12.0f).x + 20 : -6.0f;
    float x = start.x + content_w - view_w;
    ImGui::SetCursorScreenPos(ImVec2(x, start.y + 1));
    if (!show_view) {
    } else if (c_.view == View::Dashboard) {
        if (text_button("view_cards", view_label, false, true, 6, ImVec2(10, 5),
                        std::format("Card registry ({}) \xE2\x80\x94 show or hide card specs", card_count)))
            c_.view = View::Cards, hover_.reset();
    } else if (text_button("view_dash", view_label, false, true, 6, ImVec2(10, 5), "Back to the dashboard")) {
        c_.view = View::Dashboard;
    }

    x -= 6 + 30;
    ImGui::SetCursorScreenPos(ImVec2(x, start.y));
    std::vector<std::string> footer{std::format("LLMQuota {} \xC2\xB7 {}", version_label(LLMQUOTA_VERSION),
                                                d && d->state.source == "mock" ? "mock data" : "live data")};
    const std::string fetched = format_time_since_secs(c_.seconds_since_fetch());
    if (auto st = d ? time_since_rfc3339(d->state.generated_at, now_epoch()) : std::nullopt)
        footer.push_back(std::format("fetched {} \xC2\xB7 state {}", fetched, *st));
    else
        footer.push_back("fetched " + fetched);
    const LocalSettings local{c_.prefs().hide_unavailable, c_.prefs().card_style, c_.prefs().theme, c_.prefs().on_top,
                              std::move(footer), c_.server_rows(), c_.access(), c_.prefs().active_alias(), c_.read_only()};
    if (auto action = settings_menu(pulse, c_.settings_pending(), local)) {
        if (auto* cmd = std::get_if<Command>(&*action)) c_.send(std::move(*cmd));
        else if (auto* hide = std::get_if<act::HideUnavailable>(&*action)) c_.set_hide_unavailable(hide->hide);
        else if (auto* style = std::get_if<act::CardStyle>(&*action)) c_.set_card_style(style->style);
        else if (auto* gv = std::get_if<act::GraphView>(&*action)) c_.set_graph_view(std::nullopt, gv->seconds);
        else if (auto* theme = std::get_if<act::Theme>(&*action)) c_.set_theme(theme->theme);
        else if (auto* top = std::get_if<act::OnTop>(&*action)) c_.set_on_top(top->on_top);
        else if (std::holds_alternative<act::Reload>(*action)) c_.send(cmd::FetchNow{});
        else server_action(std::move(*action));
    }

    if (c_.view == View::Dashboard) {
        x -= 6 + 28;
        ImGui::SetCursorScreenPos(ImVec2(x, start.y));
        if (icon_button("layout", false, true, list ? "Show the full cards" : "Back to the compact list",
                        [list](ImDrawList* idl, ImRect r, ImU32 c) { draw_layout_icon(idl, r, list, c); })) {
            c_.toggle_layout();
            hover_.reset();
            drag_key_.reset();
        }
        const float sw = sort_controls_width(c_.sort_mode(), c_.sort_reversed(), list);
        x -= 6 + sw;
        ImGui::SetCursorScreenPos(ImVec2(x, start.y));
        const auto sr = sort_controls(c_.sort_mode(), c_.sort_reversed(), !c_.prefs().order().empty(), list);
        if (sr.mode) c_.set_sort_mode(*sr.mode);
        if (sr.toggle_reversed) c_.toggle_sort_reversed();
    }
    // The one update time on screen: when the scraper last wrote state.json.
    // Left out while a version warning or narrow toolbar needs the room.
    if (auto age = d && !mismatch ? time_since_rfc3339(d->state.generated_at, now_epoch()) : std::nullopt) {
        const std::string upd = "updated " + *age;
        const ImVec2 us = text_size(upd, 10.0f);
        const ImVec2 up(ver_x + switch_w, start.y + (row_h - us.y) / 2 + 1);
        if (up.x + us.x < x - 8.0f) draw_text(dl, up, upd, 10.0f, col::zinc500);
        request_frame_after(1.0);
    }
    ImGui::SetCursorScreenPos(ImVec2(start.x, start.y + row_h));
    ImGui::Dummy(ImVec2(content_w, 0));
}

void App::apply_theme() {
    const std::string& t = c_.prefs().theme;
    if (t == "system" && (system_checked_at_ < 0 || ImGui::GetTime() - system_checked_at_ > 2.0)) {
        system_light_ = system_prefers_light();
        system_checked_at_ = ImGui::GetTime();
    }
    const bool light = t == "light" || (t == "system" && system_light_);
    if (light_ != light) {
        light_ = light;
        apply_style(light);
    }
}

ImTextureData* App::logo_texture(const std::string& card_id) {
    // Textures are kept per server: a switch back shows them again.
    const std::string server = c_.prefs().active_server;
    const std::string tex_key = server + "\n" + card_id;
    if (auto it = logo_tex_.find(tex_key); it != logo_tex_.end()) return it->second.get();
    auto fetcher = logos_.find(server);
    if (fetcher == logos_.end()) fetcher = logos_.emplace(server, LogoFetcher(c_.target_base(), c_.target_key())).first;
    auto logo = fetcher->second.take(card_id);
    if (!logo) return nullptr;
    auto tex = std::make_unique<ImTextureData>();
    tex->Create(ImTextureFormat_RGBA32, logo->width, logo->height);
    std::memcpy(tex->GetPixels(), logo->rgba.data(), logo->rgba.size());
    tex->UseColors = true;
    tex->SetStatus(ImTextureStatus_WantCreate);
    ImGui::RegisterUserTexture(tex.get());
    return logo_tex_.emplace(tex_key, std::move(tex)).first->second.get();
}

void App::empty_state(float content_w) {
    if (!c_.ready() || !c_.snapshot()) return;
    Panel p = panel(content_w, false);
    vspace(16);
    for (auto [s, size, color, face] :
         {std::tuple{"No buckets in state.", 14.0f, col::zinc300, Face::Bold},
          std::tuple{"Wait for the next scraper tick, or open Cards to show hidden cards.", 12.0f, col::zinc500, Face::Regular}}) {
        const float w = std::min(text_size(s, size, face).x, p.inner_width());
        ImGui::SetCursorScreenPos(ImVec2(ImGui::GetCursorScreenPos().x + (p.inner_width() - w) / 2, ImGui::GetCursorScreenPos().y));
        text_wrapped(s, size, color, face);
        vspace(4);
    }
    vspace(12);
}

ImVec2 hover_card_pos(ImRect anchor, ImVec2 size, ImRect screen) {
    const float m = 8.0f;
    float x, y;
    if (anchor.Max.x + m + size.x <= screen.Max.x - m) {
        x = anchor.Max.x + m;
        y = anchor.Min.y - m;
    } else if (anchor.Min.x - m - size.x >= screen.Min.x + m) {
        x = anchor.Min.x - m - size.x;
        y = anchor.Min.y - m;
    } else if (anchor.Max.y + 4 + size.y <= screen.Max.y - m) {
        x = screen.Max.x - m - size.x;
        y = anchor.Max.y + 4;
    } else {
        x = screen.Max.x - m - size.x;
        y = anchor.Min.y - 4 - size.y;
    }
    x = std::clamp(x, screen.Min.x + m, std::max(screen.Max.x - m - size.x, screen.Min.x + m));
    y = std::clamp(y, screen.Min.y + m, std::max(screen.Max.y - m - size.y, screen.Min.y + m));
    return {x, y};
}

void App::compact_list(float content_w) {
    vspace(8);
    const DashboardResponse* d = c_.snapshot();
    const auto& groups = c_.groups();
    if (groups.empty() || !d) {
        hover_.reset();
        empty_state(content_w);
        return;
    }
    std::unordered_map<std::string, const ProviderModels*> models;
    for (const auto& pm : d->state.provider_models) models[pulse_key(pm.provider, pm.account)] = &pm;
    std::unordered_map<std::string, const UsagePulseProvider*> pulses;
    if (d->state.usage_pulse)
        for (const auto& pp : d->state.usage_pulse->providers) pulses[pulse_key(pp.provider, pp.account)] = &pp;
    const Bucket* top = d->summary.top_recommendation ? &*d->summary.top_recommendation : nullptr;
    static const std::map<std::string, std::string> no_labels;
    const std::int64_t now = now_epoch();
    const ImVec2 mouse = ImGui::GetMousePos();

    constexpr float kRowH = 32.0f, kSparkW = 72.0f;
    constexpr const char* kCompactRowPayload = "LLMQ_ROW";
    std::optional<std::string> dragging;
    if (const ImGuiPayload* pl = ImGui::GetDragDropPayload(); pl && pl->IsDataType(kCompactRowPayload))
        dragging = std::string(static_cast<const char*>(pl->Data), static_cast<std::size_t>(pl->DataSize));
    if (dragging && ImGui::IsKeyPressed(ImGuiKey_Escape)) {
        ImGui::ClearDragDrop();
        dragging.reset();
    }
    std::optional<std::size_t> dragged_idx;
    if (dragging) {
        for (std::size_t i = 0; i < groups.size(); ++i)
            if (groups[i].key == *dragging) dragged_idx = i;
    }
    std::optional<std::string> hover_target;
    if (dragging) {
        for (const auto& [k, r] : card_rects_)
            if (k != *dragging && r.Contains(mouse)) hover_target = k;
        if (!hover_target && !groups.empty()) {
            if (auto it = card_rects_.find(groups.front().key); it != card_rects_.end() && mouse.y < it->second.Min.y && groups.front().key != *dragging)
                hover_target = groups.front().key;
            else if (auto it2 = card_rects_.find(groups.back().key); it2 != card_rects_.end() && mouse.y > it2->second.Max.y && groups.back().key != *dragging)
                hover_target = groups.back().key;
        }
    }
    std::map<std::string, ImRect> rects;
    std::optional<std::pair<std::string, std::string>> drop;
    float list_x = ImGui::GetCursorScreenPos().x;

    std::optional<std::pair<std::string, ImRect>> row_hit;
    bool over_spark = false;
    const bool list_win_hovered = ImGui::IsWindowHovered(ImGuiHoveredFlags_AllowWhenBlockedByPopup |
                                                        ImGuiHoveredFlags_AllowWhenBlockedByActiveItem |
                                                        ImGuiHoveredFlags_ChildWindows);
    {
        Panel p(content_w, col::surface850, col::surface700, 8.0f, ImVec2(0, 0));
        ImDrawList* dl = ImGui::GetWindowDrawList();
        for (std::size_t i = 0; i < groups.size(); ++i) {
            const CardGroup& g = groups[i];
            const CardSpec* spec = d->card(g.provider);
            const std::string key = pulse_key(g.provider, g.account);
            const RowSummary summary = row_summary(spec, g, now);
            ImGui::PushID(g.key.c_str());
            const ImVec2 rp = ImGui::GetCursorScreenPos();
            if (i == 0) list_x = rp.x;
            const ImRect rect(rp, ImVec2(rp.x + content_w, rp.y + kRowH));
            rects.emplace(g.key, rect);
            const float cy = rect.GetCenter().y;

            // Precompute geometry & hit zones before InvisibleButton so
            // BeginDragDropSource can attach immediately to "##row".
            const ImRect logo(ImVec2(rect.Min.x + 10, cy - 8), ImVec2(rect.Min.x + 26, cy + 8));
            const ImRect logo_hit(ImVec2(logo.Min.x - 3, rect.Min.y), ImVec2(logo.Max.x + 3, rect.Max.y));
            const std::string label = spec && !spec->label.empty() ? spec->label : g.sort_label;
            std::optional<std::string> console;
            if (spec && spec->url && !spec->url->empty()) console = *spec->url;
            else if (!spec && g.console_url && !g.console_url->empty()) console = *g.console_url;

            float x_calc = rect.Max.x - 10;
            if (summary.values.empty()) {
                const char* t = summary.unavailable ? "unavailable" : "\xE2\x80\x94";
                x_calc -= text_size(t, 11.0f).x;
            }
            for (auto it = summary.values.rbegin(); it != summary.values.rend(); ++it) {
                x_calc -= text_size(it->text, 12.0f, Face::Mono).x;
                if (!it->tag.empty()) x_calc -= 2 + text_size(it->tag, 10.0f, Face::Mono).x;
                x_calc -= 8;
            }
            const float values_left = std::min(x_calc, rect.Max.x - 10 - 104);
            const ImRect spark(ImVec2(values_left - 4 - kSparkW, cy - 10), ImVec2(values_left - 4, cy + 10));
            const auto pi = pulses.find(key);
            std::optional<PulseView> pv;
            PulseViewNote vn;
            bool has_spark = false;
            if (pi != pulses.end()) {
                vn = pulse_view_and_note(g.provider, d->pulse_settings ? &*d->pulse_settings : nullptr);
                pv = select_pulse_view(*pi->second, vn.view_seconds);
                has_spark = std::isfinite(pv->totals.total) && pv->totals.total > 0.0;
            }
            const float name_left = logo.Max.x + 8;
            const ImRect name(ImVec2(name_left, rect.Min.y), ImVec2(std::max(spark.Min.x - 6, name_left), rect.Max.y));
            const ImVec2 ls = text_size(label, 12.0f);
            float name_end = name_left + ls.x;
            const auto alias = d->pulse_settings ? d->pulse_settings->settings.alias(g.provider, g.account) : std::nullopt;
            std::string acct;
            if (alias || (g.account && !g.account->empty())) {
                acct = " \xC2\xB7 " + (alias ? *alias : *g.account);
                name_end += text_size(acct, 12.0f).x;
            }
            const bool is_next = std::ranges::any_of(g.all_buckets, [&](const Bucket& b) { return is_next_pick(b, top); });
            if (is_next) name_end += 4 + text_size("\xE2\x98\x85", 10.0f).x;
            const ImRect name_hit(ImVec2(name_left, rect.Min.y), ImVec2(std::clamp(name_end + 4.0f, name_left, name.Max.x), rect.Max.y));

            ImGui::SetNextItemAllowOverlap();
            ImGui::InvisibleButton("##row", rect.GetSize());
            const bool row_hovered = list_win_hovered && !overlay_hovered_ && rect.Contains(mouse);
            const bool row_clicked = ImGui::IsItemClicked();
            const ImVec2 click_pos = ImGui::GetIO().MouseClickedPos[0];
            const bool click_in_excluded = (console && logo_hit.Contains(click_pos)) ||
                                           (has_spark && spark.Contains(click_pos)) ||
                                           name_hit.Contains(click_pos);
            if (!click_in_excluded && ImGui::BeginDragDropSource(ImGuiDragDropFlags_SourceNoPreviewTooltip)) {
                ImGui::SetDragDropPayload(kCompactRowPayload, g.key.data(), g.key.size());
                ImGui::EndDragDropSource();
            }
            if (ImGui::BeginDragDropTarget()) {
                if (const ImGuiPayload* payload = ImGui::AcceptDragDropPayload(kCompactRowPayload)) {
                    drop = std::pair{std::string(static_cast<const char*>(payload->Data), static_cast<std::size_t>(payload->DataSize)), g.key};
                }
                ImGui::EndDragDropTarget();
            }

            const bool is_dragged = dragging && *dragging == g.key;
            const bool is_drop_target = hover_target && *hover_target == g.key;
            if (is_dragged)
                dl->AddRectFilled(rect.Min, rect.Max, col::surface900.u32());
            else if (is_drop_target || (!dragging && hover_ && hover_->first == g.key))
                dl->AddRectFilled(rect.Min, rect.Max, col::surface800.u32());
            if (i > 0) dl->AddLine(rect.Min, ImVec2(rect.Max.x, rect.Min.y), col::surface700.u32());
            const float row_alpha = is_dragged ? 0.32f : (summary.unavailable ? 0.6f : 1.0f);
            auto fade = [&](Color c) { return row_alpha < 1.0f ? c.with_alpha(static_cast<std::uint8_t>(c.a * row_alpha)) : c; };

            // The logo opens the provider's console (the hover card has no footer here).
            const bool over_logo = !dragging && console && logo_hit.Contains(mouse) && row_hovered;
            if (over_logo) {
                ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
                ImGui::SetTooltip("Open the %s console", label.c_str());
                if (row_clicked) open_url_detached(*console);
            }
            if (ImTextureData* tex = logo_texture(g.provider)) {
                dl->AddImage(tex->GetTexRef(), logo.Min, logo.Max, ImVec2(0, 0), ImVec2(1, 1),
                             IM_COL32(255, 255, 255, static_cast<int>(255 * row_alpha)));
            } else {
                dl->AddRectFilled(logo.Min, logo.Max, fade(col::surface600).u32(), 4.0f);
                const std::string letter = label.empty() ? std::string() : std::string(1, static_cast<char>(std::toupper(static_cast<unsigned char>(label[0]))));
                draw_text_clipped(dl, logo, letter, 9.0f, fade(col::zinc200), Face::Bold, 0.5f);
            }

            // Values, right to left.
            float x = rect.Max.x - 10;
            std::string titles;
            if (summary.values.empty()) {
                const char* t = summary.unavailable ? "unavailable" : "\xE2\x80\x94";
                const ImVec2 sz = text_size(t, 11.0f);
                x -= sz.x;
                draw_text(dl, ImVec2(x, cy - sz.y / 2), t, 11.0f, fade(col::zinc500));
            }
            for (auto it = summary.values.rbegin(); it != summary.values.rend(); ++it) {
                const Color c = it->tone == RowTone::Warn ? col::amber300
                                : it->tone == RowTone::Danger ? hex(0xF87171)
                                : it->tone == RowTone::Money ? col::blue300
                                                             : col::zinc100;
                const ImVec2 vs = text_size(it->text, 12.0f, Face::Mono);
                x -= vs.x;
                draw_text(dl, ImVec2(x, cy - vs.y / 2), it->text, 12.0f, fade(c), Face::Mono);
                if (!it->tag.empty()) {
                    const ImVec2 ts = text_size(it->tag, 10.0f, Face::Mono);
                    x -= 2 + ts.x;
                    draw_text(dl, ImVec2(x, cy - ts.y / 2 + 1), it->tag, 10.0f, fade(col::zinc500), Face::Mono);
                }
                x -= 8;
                titles = it->title + (titles.empty() ? "" : "\n" + titles);
            }

            // Sparkline, then the name in what is left.
            if (pv) {
                const auto mi = models.find(key);
                ImGui::SetCursorScreenPos(spark.Min);
                if (is_dragged) ImGui::PushStyleVar(ImGuiStyleVar_Alpha, 0.32f);
                draw_sparkline(*pv, vn.note, mi != models.end() ? mi->second->catalog_labels : no_labels);
                if (is_dragged) ImGui::PopStyleVar();
            }
            dl->PushClipRect(name.Min, name.Max, true);
            draw_text(dl, ImVec2(name_left, cy - ls.y / 2), label, 12.0f, fade(col::zinc200));
            float nx = name_left + ls.x;
            if (!acct.empty()) {
                draw_text(dl, ImVec2(nx, cy - ls.y / 2), acct, 12.0f, fade(alias ? col::zinc300 : col::zinc500));
                nx += text_size(acct, 12.0f).x;
            }
            if (is_next)
                draw_text(dl, ImVec2(nx + 4, cy - text_size("\xE2\x98\x85", 10.0f).y / 2), "\xE2\x98\x85", 10.0f, fade(col::amber300));
            dl->PopClipRect();

            // Drop-target insertion line.
            if (is_drop_target) {
                const float line_y = (dragged_idx && i < *dragged_idx) ? rect.Min.y + 1.0f : rect.Max.y - 1.0f;
                dl->AddLine(ImVec2(rect.Min.x, line_y), ImVec2(rect.Max.x, line_y), col::amber300.u32(), 2.0f);
            }

            const bool in_spark = has_spark && spark.Contains(mouse);  // no graph drawn, no graph tooltip
            const bool over_name = !dragging && name_hit.Contains(mouse);
            if (!dragging && (row_hovered || row_clicked)) {
                if (in_spark || over_logo)
                    over_spark = true;
                else if (over_name)
                    row_hit = std::pair{g.key, rect};
                else if (row_hovered)
                    ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
            }
            // Never stack a native-style tooltip rollover over an open hover card.
            if (!dragging && !titles.empty() && row_hovered && !hover_ && !in_spark && mouse.x >= values_left) ImGui::SetTooltip("%s", titles.c_str());
            ImGui::SetCursorScreenPos(ImVec2(rp.x, rp.y + kRowH));
            ImGui::PopID();
        }
    }

    card_rects_ = std::move(rects);
    std::optional<std::string> active_drag;
    if (const ImGuiPayload* pl = ImGui::GetDragDropPayload(); pl && pl->IsDataType(kCompactRowPayload))
        active_drag = std::string(static_cast<const char*>(pl->Data), static_cast<std::size_t>(pl->DataSize));
    if (active_drag && !dragging) request_frame_after(0.0);
    if (!active_drag) {
        drag_key_.reset();
    } else if (drag_key_ != active_drag) {
        drag_key_ = active_drag;
        hover_.reset();
        overlay_.reset();
        const auto it = card_rects_.find(*active_drag);
        if (it != card_rects_.end()) {
            const ImVec2 click = ImGui::GetIO().MouseClickedPos[0];
            drag_offset_.x = std::clamp(click.x - it->second.Min.x, 0.0f, it->second.GetWidth());
            drag_offset_.y = std::clamp(click.y - it->second.Min.y, 0.0f, it->second.GetHeight());
        } else {
            drag_offset_ = ImVec2(content_w * 0.5f, kRowH * 0.5f);
        }
    }
    if (active_drag && !drop) {
        hover_.reset();
        overlay_.reset();
        ImGui::SetMouseCursor(ImGuiMouseCursor_ResizeNS);
        const auto git = std::ranges::find_if(groups, [&](const CardGroup& cg) { return cg.key == *active_drag; });
        if (git != groups.end()) {
            const CardGroup& g = *git;
            const CardSpec* spec = d->card(g.provider);
            const RowSummary summary = row_summary(spec, g, now);
            const std::string label = spec && !spec->label.empty() ? spec->label : g.sort_label;
            const ImVec2 ghost_pos(list_x, mouse.y - drag_offset_.y);
            constexpr float kPad = 12.0f;
            ImGui::SetNextWindowPos(ImVec2(ghost_pos.x - kPad, ghost_pos.y - kPad), ImGuiCond_Always);
            ImGui::SetNextWindowSize(ImVec2(content_w + kPad * 2.0f, kRowH + kPad * 2.0f), ImGuiCond_Always);
            ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0.0f, 0.0f));
            ImGui::PushStyleVar(ImGuiStyleVar_WindowBorderSize, 0.0f);
            ImGui::PushStyleColor(ImGuiCol_WindowBg, ImVec4(0, 0, 0, 0));
            constexpr ImGuiWindowFlags kGhostFlags =
                ImGuiWindowFlags_Tooltip | ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoInputs |
                ImGuiWindowFlags_NoNav | ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoSavedSettings |
                ImGuiWindowFlags_NoFocusOnAppearing | ImGuiWindowFlags_NoBackground;
            if (ImGui::Begin("##compact_drag_ghost", nullptr, kGhostFlags)) {
                ImDrawList* gdl = ImGui::GetWindowDrawList();
                const ImVec2 gmax(ghost_pos.x + content_w, ghost_pos.y + kRowH);
                gdl->AddRectFilled(ImVec2(ghost_pos.x - 6.0f, ghost_pos.y - 1.0f), ImVec2(gmax.x + 6.0f, gmax.y + 9.0f), IM_COL32(0, 0, 0, 20), 10.0f);
                gdl->AddRectFilled(ImVec2(ghost_pos.x - 3.0f, ghost_pos.y), ImVec2(gmax.x + 3.0f, gmax.y + 6.0f), IM_COL32(0, 0, 0, 30), 8.0f);
                gdl->AddRectFilled(ImVec2(ghost_pos.x - 1.0f, ghost_pos.y + 1.0f), ImVec2(gmax.x + 1.0f, gmax.y + 3.0f), IM_COL32(0, 0, 0, 42), 7.0f);
                ImGui::PushStyleVar(ImGuiStyleVar_Alpha, 0.82f);
                gdl->AddRectFilled(ghost_pos, gmax, col::surface850.with_alpha(230).u32(), 6.0f);
                gdl->AddRect(ghost_pos, gmax, col::surface600.u32(), 6.0f);
                const float cy = ghost_pos.y + kRowH * 0.5f;
                const ImRect logo(ImVec2(ghost_pos.x + 10, cy - 8), ImVec2(ghost_pos.x + 26, cy + 8));
                if (ImTextureData* tex = logo_texture(g.provider)) {
                    gdl->AddImage(tex->GetTexRef(), logo.Min, logo.Max, ImVec2(0, 0), ImVec2(1, 1), IM_COL32(255, 255, 255, 210));
                } else {
                    gdl->AddRectFilled(logo.Min, logo.Max, col::surface600.u32(), 4.0f);
                    const std::string letter = label.empty() ? std::string() : std::string(1, static_cast<char>(std::toupper(static_cast<unsigned char>(label[0]))));
                    draw_text_clipped(gdl, logo, letter, 9.0f, col::zinc200, Face::Bold, 0.5f);
                }
                float x = gmax.x - 10;
                if (summary.values.empty()) {
                    const char* t = summary.unavailable ? "unavailable" : "\xE2\x80\x94";
                    const ImVec2 sz = text_size(t, 11.0f);
                    x -= sz.x;
                    draw_text(gdl, ImVec2(x, cy - sz.y / 2), t, 11.0f, col::zinc500);
                }
                for (auto it = summary.values.rbegin(); it != summary.values.rend(); ++it) {
                    const Color c = it->tone == RowTone::Warn ? col::amber300
                                    : it->tone == RowTone::Danger ? hex(0xF87171)
                                    : it->tone == RowTone::Money ? col::blue300
                                                                 : col::zinc100;
                    const ImVec2 vs = text_size(it->text, 12.0f, Face::Mono);
                    x -= vs.x;
                    draw_text(gdl, ImVec2(x, cy - vs.y / 2), it->text, 12.0f, c, Face::Mono);
                    if (!it->tag.empty()) {
                        const ImVec2 ts = text_size(it->tag, 10.0f, Face::Mono);
                        x -= 2 + ts.x;
                        draw_text(gdl, ImVec2(x, cy - ts.y / 2 + 1), it->tag, 10.0f, col::zinc500, Face::Mono);
                    }
                    x -= 8;
                }
                const float name_left = logo.Max.x + 8;
                const ImRect name_clip(ImVec2(name_left, ghost_pos.y), ImVec2(std::max(x - 8, name_left), gmax.y));
                gdl->PushClipRect(name_clip.Min, name_clip.Max, true);
                const ImVec2 ls = text_size(label, 12.0f);
                draw_text(gdl, ImVec2(name_left, cy - ls.y / 2), label, 12.0f, col::zinc200);
                float nx = name_left + ls.x;
                const auto alias = d->pulse_settings ? d->pulse_settings->settings.alias(g.provider, g.account) : std::nullopt;
                if (alias || (g.account && !g.account->empty())) {
                    const std::string acct = " \xC2\xB7 " + (alias ? *alias : *g.account);
                    draw_text(gdl, ImVec2(nx, cy - ls.y / 2), acct, 12.0f, alias ? col::zinc300 : col::zinc500);
                    nx += text_size(acct, 12.0f).x;
                }
                if (std::ranges::any_of(g.all_buckets, [&](const Bucket& b) { return is_next_pick(b, top); }))
                    draw_text(gdl, ImVec2(nx + 4, cy - text_size("\xE2\x98\x85", 10.0f).y / 2), "\xE2\x98\x85", 10.0f, col::amber300);
                gdl->PopClipRect();
                ImGui::PopStyleVar();
            }
            ImGui::End();
            ImGui::PopStyleColor();
            ImGui::PopStyleVar(2);
        }
    }
    if (drop) {
        c_.move_card(drop->first, drop->second);
        hover_.reset();
        overlay_.reset();
        return;
    }

    // Hover card: open on a row's name, stay while the pointer is on the card (its
    // own window) or a pane it opened, close shortly after leaving both.
    const bool on_card = overlay_ && overlay_hovered_;
    const bool menu_open = ImGui::IsPopupOpen("", ImGuiPopupFlags_AnyPopupId | ImGuiPopupFlags_AnyPopupLevel);
    if (active_drag) {
        hover_.reset();
        hover_left_at_.reset();
    } else if (row_hit) {
        if (!hover_ || hover_->first != row_hit->first) overlay_extent_ = ImVec2(0, 0);
        hover_ = row_hit;
        hover_left_at_.reset();
    } else if (over_spark || (!on_card && !overlay_menu_open_ && !menu_open)) {
        if (hover_) {
            if (!hover_left_at_) hover_left_at_ = ImGui::GetTime();
            if (over_spark || ImGui::GetTime() - *hover_left_at_ > 0.25) {
                hover_.reset();
                hover_left_at_.reset();
            }
            request_frame_after(0.05);
        }
    } else {
        hover_left_at_.reset();
    }
    if (ImGui::IsKeyPressed(ImGuiKey_Escape)) hover_.reset();

    overlay_.reset();
    if (!hover_ || std::ranges::find_if(groups, [&](const CardGroup& g) { return g.key == hover_->first; }) == groups.end()) {
        hover_.reset();
        return;
    }
    constexpr float kCardW = 264.0f;
    auto nh = natural_heights_.find(hover_->first);
    const ImVec2 card(kCardW, nh == natural_heights_.end() ? 300.0f : nh->second);
    overlay_ = OverlayRequest{hover_->second.Min.y - ImGui::GetMainViewport()->WorkPos.y, ImVec2(std::max(card.x, overlay_extent_.x), std::max(card.y, overlay_extent_.y))};
}

void App::draw_overlay() {
    const DashboardResponse* d = c_.snapshot();
    if (!hover_ || !d) return;
    const auto& groups = c_.groups();
    const auto git = std::ranges::find_if(groups, [&](const CardGroup& g) { return g.key == hover_->first; });
    if (git == groups.end()) return;
    apply_theme();
    set_popups_grow_window(true);
    const CardGroup& g = *git;
    const CardSpec* spec = d->card(g.provider);
    const std::string key = pulse_key(g.provider, g.account);
    const ProviderModels* pm = nullptr;
    for (const auto& m : d->state.provider_models)
        if (pulse_key(m.provider, m.account) == key) pm = &m;
    const UsagePulseProvider* pp = nullptr;
    if (d->state.usage_pulse)
        for (const auto& p : d->state.usage_pulse->providers)
            if (pulse_key(p.provider, p.account) == key) pp = &p;
    const PulseSettingsView& pulse_settings = d->pulse_settings ? *d->pulse_settings : kDefaultPulse;
    const Bucket* top = d->summary.top_recommendation ? &*d->summary.top_recommendation : nullptr;
    static const std::map<std::string, std::string> no_labels;
    const PulseViewNote vn = pulse_view_and_note(g.provider, d->pulse_settings ? &*d->pulse_settings : nullptr);
    const bool busy = c_.card_busy(g.provider) || c_.settings_pending();

    const ImGuiViewport* vp = ImGui::GetMainViewport();
    constexpr float kCardW = 264.0f;
    auto nh = natural_heights_.find(g.key);
    const float card_h = nh == natural_heights_.end() ? 300.0f : nh->second;
    ImGui::SetNextWindowPos(vp->WorkPos);
    ImGui::SetNextWindowSize(ImVec2(kCardW, card_h));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0, 0));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowRounding, 0.0f);
    ImGui::PushStyleColor(ImGuiCol_WindowBg, col::surface950.vec4());
    ImGui::Begin("##hover_card", nullptr,
                 ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoSavedSettings |
                     ImGuiWindowFlags_NoBringToFrontOnFocus | ImGuiWindowFlags_NoNav);
    bool catalog_open = c_.catalog_open.contains(g.key);
    std::optional<CardMenuAction> menu_cmd;
    const CardOutcome out = draw_card(CardView{g, spec, top, pm, true, kCardW, card_h, false, false,
                                               pulse_settings.settings.alias(g.provider, g.account), false},
                                      catalog_open, [&] {
        if (pp) draw_sparkline(select_pulse_view(*pp, vn.view_seconds), vn.note, pm ? pm->catalog_labels : no_labels);
        if (pp && select_pulse_view(*pp, vn.view_seconds).totals.total > 0.0) ImGui::SameLine();
        menu_cmd = card_menu(g.provider, g.account, spec, pulse_settings, busy, c_.read_only());
    });
    ImGui::End();
    ImGui::PopStyleColor();
    ImGui::PopStyleVar(2);
    if (catalog_open)
        c_.catalog_open.insert(g.key);
    else
        c_.catalog_open.erase(g.key);
    if (menu_cmd) card_menu_action(std::move(*menu_cmd));
    if (std::abs(natural_heights_[g.key] - out.natural_height) > 0.5f) {
        natural_heights_[g.key] = out.natural_height;
        request_frame_after(0.0);
    }
    // The window grows to hold the card's ☰ pane and its lists.
    ImVec2 extent(kCardW, card_h);
    for (const ImGuiPopupData& pd : ImGui::GetCurrentContext()->OpenPopupStack)
        if (pd.Window && pd.Window->WasActive)
            extent = ImVec2(std::max(extent.x, pd.Window->Rect().Max.x - vp->WorkPos.x + 4.0f),
                            std::max(extent.y, pd.Window->Rect().Max.y - vp->WorkPos.y + 4.0f));
    if (std::abs(extent.x - overlay_extent_.x) > 0.5f || std::abs(extent.y - overlay_extent_.y) > 0.5f) {
        overlay_extent_ = extent;
        request_frame_after(0.0);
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
}

void App::card_grid(float content_w) {
    vspace(12);
    const DashboardResponse* d = c_.snapshot();
    const auto& groups = c_.groups();
    if (groups.empty()) {
        card_rects_.clear();
        empty_state(content_w);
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

    const bool compact = true;  // the narrow cards; the 4-per-row layout is gone
    const bool dials = c_.prefs().dials();
    const std::size_t cols = dials ? dial::card_columns(content_w) : grid_column_count(content_w, compact);
    const float gap = 12.0f;
    const float min_w = dials ? dial::kCardMinW : 210.0f;
    const float card_w = std::max((content_w - gap * static_cast<float>(cols - 1)) / static_cast<float>(cols), min_w);
    const float max_h = 640.0f;  // taller cards scroll inside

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
            std::optional<CardMenuAction> menu_cmd;
            const CardOutcome out = draw_card(
                CardView{g, spec, top, pm, compact, card_w, row_h, dragging == g.key, hover_target == g.key,
                         pulse_settings.settings.alias(g.provider, g.account), true, false, c_.prefs().dials(),
                         alert_mark(pulse_settings, g.provider)},
                catalog_open,
                [&] {
                    if (pi != pulses.end())
                        draw_sparkline(select_pulse_view(*pi->second, vn.view_seconds), vn.note, pm ? pm->catalog_labels : no_labels);
                    if (pi != pulses.end() && select_pulse_view(*pi->second, vn.view_seconds).totals.total > 0.0) ImGui::SameLine();
                    menu_cmd = card_menu(g.provider, g.account, spec, pulse_settings, busy, c_.read_only());
                });
            if (catalog_open)
                c_.catalog_open.insert(g.key);
            else
                c_.catalog_open.erase(g.key);
            if (menu_cmd) card_menu_action(std::move(*menu_cmd));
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
    std::optional<std::string> active_drag;
    if (const ImGuiPayload* p = ImGui::GetDragDropPayload(); p && p->IsDataType(kCardPayload))
        active_drag = std::string(static_cast<const char*>(p->Data), static_cast<std::size_t>(p->DataSize));
    if (active_drag && !dragging) request_frame_after(0.0);
    if (!active_drag) {
        drag_key_.reset();
    } else if (drag_key_ != active_drag) {
        drag_key_ = active_drag;
        const auto it = card_rects_.find(*active_drag);
        if (it != card_rects_.end()) {
            const ImVec2 click = ImGui::GetIO().MouseClickedPos[0];
            drag_offset_.x = std::clamp(click.x - it->second.Min.x, 0.0f, it->second.GetWidth());
            drag_offset_.y = std::clamp(click.y - it->second.Min.y, 0.0f, it->second.GetHeight());
        } else {
            drag_offset_ = ImVec2(card_w * 0.5f, 24.0f);
        }
    }
    if (active_drag && !drop) {
        const auto git = std::ranges::find_if(groups, [&](const CardGroup& cg) { return cg.key == *active_drag; });
        const auto rit = card_rects_.find(*active_drag);
        if (git != groups.end() && rit != card_rects_.end()) {
            const CardGroup& g = *git;
            const float ghost_w = rit->second.GetWidth();
            const float ghost_h = rit->second.GetHeight();
            const ImVec2 mouse = ImGui::GetMousePos();
            const ImVec2 ghost_pos(mouse.x - drag_offset_.x, mouse.y - drag_offset_.y);
            const std::string pkey = pulse_key(g.provider, g.account);
            const CardSpec* spec = d->card(g.provider);
            const auto mi = models.find(pkey);
            const ProviderModels* pm = mi == models.end() ? nullptr : mi->second;
            const auto pi = pulses.find(pkey);
            const PulseViewNote vn = pulse_view_and_note(g.provider, d->pulse_settings ? &*d->pulse_settings : nullptr);
            constexpr float kPad = 14.0f;
            ImGui::SetNextWindowPos(ImVec2(ghost_pos.x - kPad, ghost_pos.y - kPad), ImGuiCond_Always);
            ImGui::SetNextWindowSize(ImVec2(ghost_w + kPad * 2.0f, ghost_h + kPad * 2.0f), ImGuiCond_Always);
            ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0.0f, 0.0f));
            ImGui::PushStyleVar(ImGuiStyleVar_WindowBorderSize, 0.0f);
            ImGui::PushStyleColor(ImGuiCol_WindowBg, ImVec4(0, 0, 0, 0));
            constexpr ImGuiWindowFlags kGhostFlags =
                ImGuiWindowFlags_Tooltip | ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoInputs |
                ImGuiWindowFlags_NoNav | ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoSavedSettings |
                ImGuiWindowFlags_NoFocusOnAppearing | ImGuiWindowFlags_NoBackground;
            if (ImGui::Begin("##card_drag_ghost", nullptr, kGhostFlags)) {
                ImDrawList* gdl = ImGui::GetWindowDrawList();
                const ImVec2 gmax(ghost_pos.x + ghost_w, ghost_pos.y + ghost_h);
                // Soft 3-layer drop shadow (raw black alpha so it stays dark in both themes).
                gdl->AddRectFilled(ImVec2(ghost_pos.x - 8.0f, ghost_pos.y - 2.0f), ImVec2(gmax.x + 8.0f, gmax.y + 12.0f), IM_COL32(0, 0, 0, 18), 18.0f);
                gdl->AddRectFilled(ImVec2(ghost_pos.x - 4.0f, ghost_pos.y), ImVec2(gmax.x + 4.0f, gmax.y + 8.0f), IM_COL32(0, 0, 0, 28), 15.0f);
                gdl->AddRectFilled(ImVec2(ghost_pos.x - 1.0f, ghost_pos.y + 1.0f), ImVec2(gmax.x + 1.0f, gmax.y + 4.0f), IM_COL32(0, 0, 0, 38), 13.0f);
                ImGui::PushStyleVar(ImGuiStyleVar_Alpha, 0.78f);
                ImGui::PushID("drag_ghost");
                ImGui::SetCursorScreenPos(ghost_pos);
                bool ghost_cat = c_.catalog_open.contains(g.key);
                draw_card(CardView{g, spec, top, pm, compact, ghost_w, ghost_h, false, false,
                                   pulse_settings.settings.alias(g.provider, g.account), true, true, c_.prefs().dials(),
                                   alert_mark(pulse_settings, g.provider)},
                          ghost_cat,
                          [&] {
                              if (pi != pulses.end())
                                  draw_sparkline(select_pulse_view(*pi->second, vn.view_seconds), vn.note,
                                                 pm ? pm->catalog_labels : no_labels);
                              if (pi != pulses.end() && select_pulse_view(*pi->second, vn.view_seconds).totals.total > 0.0)
                                  ImGui::SameLine();
                              (void)card_menu(g.provider, g.account, spec, pulse_settings, false, false);
                          });
                ImGui::PopID();
                ImGui::PopStyleVar();
            }
            ImGui::End();
            ImGui::PopStyleColor();
            ImGui::PopStyleVar(2);
        }
    }
    ImGui::SetCursorScreenPos(ImVec2(start.x, y - gap));
    ImGui::Dummy(ImVec2(content_w, 0));
    if (drop) c_.move_card(drop->first, drop->second);
}

void App::seed_picker_selection(bool onboarding) {
    picker_selected_.clear();
    const DiscoverResponse* disc = c_.discover();
    if (onboarding && disc) {
        for (const auto& d : disc->detected)
            if (d.confidence == "high" && d.has_scraper) picker_selected_.insert(d.id);
        if (!picker_selected_.empty()) return;
    }
    if (const DashboardResponse* snap = c_.snapshot())
        for (const auto& c : snap->cards)
            if (c.shown) picker_selected_.insert(c.id);
}

void App::provider_picker() {
    const bool on_local = !c_.prefs().active() && c_.has_local();
    const DiscoverResponse* disc = on_local ? c_.discover() : nullptr;
    if (c_.onboarding_prompt) {
        c_.onboarding_prompt = false;
        if (!picker_open_ && on_local) {
            picker_onboarding_ = true;
            picker_open_ = true;
            picker_opened_modal_ = false;
            picker_filter_.clear();
            c_.clear_picker_error();
            seed_picker_selection(true);
        }
    }
    if (picker_waiting_close_ && !c_.picker_busy()) {
        picker_waiting_close_ = false;
        if (!c_.picker_error()) {
            picker_open_ = false;
            picker_opened_modal_ = false;
        }
    }
    if (!picker_open_) return;
    const DashboardResponse* d = c_.snapshot();
    if (!d) return;

    if (!picker_opened_modal_) {
        ImGui::OpenPopup("Pick your providers");
        picker_opened_modal_ = true;
    }
    const ImGuiViewport* vp = ImGui::GetMainViewport();
    ImGui::SetNextWindowPos(vp->GetCenter(), ImGuiCond_Appearing, ImVec2(0.5f, 0.5f));
    ImGui::SetNextWindowSize(ImVec2(520.0f, 480.0f), ImGuiCond_Appearing);
    bool open = true;
    if (!ImGui::BeginPopupModal("Pick your providers", &open, ImGuiWindowFlags_NoResize)) {
        if (!open) {
            picker_open_ = false;
            picker_opened_modal_ = false;
        }
        return;
    }

    std::unordered_map<std::string_view, const DetectedProvider*> det_map;
    if (disc)
        for (const auto& dp : disc->detected) det_map[dp.id] = &dp;
    auto lower = [](std::string_view s) {
        std::string out(s);
        std::ranges::transform(out, out.begin(), [](unsigned char ch) { return static_cast<char>(std::tolower(ch)); });
        return out;
    };
    const std::string q = lower(picker_filter_);
    auto matches = [&](const CardSpec& c) {
        if (q.empty()) return true;
        if (lower(c.id).find(q) != std::string::npos || lower(c.label).find(q) != std::string::npos) return true;
        if (c.company && lower(*c.company).find(q) != std::string::npos) return true;
        if (auto it = det_map.find(c.id); it != det_map.end() && lower(it->second->reason).find(q) != std::string::npos) return true;
        return false;
    };
    auto data_method_of = [](const CardSpec& c) -> std::optional<std::string> {
        if (c.raw.is_object() && c.raw.contains("data_method") && c.raw["data_method"].is_string())
            return c.raw["data_method"].get<std::string>();
        return std::nullopt;
    };
    auto has_scraper = [&](const CardSpec& c) { return data_method_of(c).has_value(); };

    std::vector<const CardSpec*> det_cards, sup_cards, tpl_cards;
    for (const auto& c : d->cards) {
        if (!matches(c)) continue;
        if (det_map.contains(c.id)) det_cards.push_back(&c);
        else if (has_scraper(c)) sup_cards.push_back(&c);
        else tpl_cards.push_back(&c);
    }
    std::ranges::sort(det_cards, [&](const CardSpec* a, const CardSpec* b) {
        const bool ha = det_map[a->id]->confidence == "high";
        const bool hb = det_map[b->id]->confidence == "high";
        if (ha != hb) return ha > hb;
        return a->label < b->label;
    });
    std::ranges::sort(sup_cards, [](const CardSpec* a, const CardSpec* b) { return a->label < b->label; });
    std::ranges::sort(tpl_cards, [](const CardSpec* a, const CardSpec* b) { return a->label < b->label; });

    {
        FontScope f(Face::Regular, 11.0f);
        text_wrapped("Checked locally for sign-ins, keys, logs, and local servers. No secret values leave this machine.", 11.0f, col::zinc400);
        vspace(6);
        ImGui::SetNextItemWidth(220);
        ImGui::InputTextWithHint("##picker_filter", "Filter providers\xE2\x80\xA6", &picker_filter_);
        ImGui::SameLine(0, 8);
        ImGui::BeginDisabled(c_.discovering() || c_.picker_busy());
        if (ImGui::Button(c_.discovering() ? "Scanning\xE2\x80\xA6" : "Re-scan")) c_.rediscover();
        ImGui::EndDisabled();
        ImGui::SameLine(0, 6);
        ImGui::BeginDisabled(c_.picker_busy() || !disc || disc->detected.empty());
        if (ImGui::Button("Select detected"))
            for (const auto& dp : disc->detected)
                if (dp.confidence == "high" && dp.has_scraper) picker_selected_.insert(dp.id);
        ImGui::EndDisabled();
        ImGui::SameLine(0, 6);
        ImGui::BeginDisabled(c_.picker_busy() || picker_selected_.empty());
        if (ImGui::Button("Clear all")) picker_selected_.clear();
        ImGui::EndDisabled();
    }
    if (auto err = c_.picker_error()) {
        vspace(4);
        text_wrapped(*err, 11.0f, col::red300);
    }
    vspace(6);
    ImGui::Separator();

    auto render_row = [&](const CardSpec& c) {
        ImGui::PushID(c.id.c_str());
        bool checked = picker_selected_.contains(c.id);
        if (ImGui::Checkbox("##sel", &checked)) {
            if (checked) picker_selected_.insert(c.id);
            else picker_selected_.erase(c.id);
        }
        ImGui::SameLine(0, 8);
        provider_chip("chip", c.label.empty() ? c.id : c.label, c.palette.empty() ? "zinc" : c.palette, std::nullopt, std::nullopt, true);
        ImGui::SameLine(0, 8);
        if (auto it = det_map.find(c.id); it != det_map.end())
            text("detected \xC2\xB7 " + it->second->reason, 10.5f, col::emerald300);
        else
            text(data_method_of(c).value_or("No quota API yet"), 10.5f, col::zinc500);
        ImGui::PopID();
    };

    ImGui::BeginChild("##picker_scroll", ImVec2(0, -40), ImGuiChildFlags_None);
    text(std::format("DETECTED ON THIS MACHINE ({})", det_cards.size()), 10.0f, col::emerald300);
    vspace(4);
    if (det_cards.empty())
        text("No matching providers detected locally.", 11.0f, col::zinc500);
    else
        for (const CardSpec* c : det_cards) render_row(*c);

    if (!sup_cards.empty()) {
        vspace(10);
        text(std::format("SUPPORTED \xE2\x80\x94 READY TO CONNECT ({})", sup_cards.size()), 10.0f, col::zinc400);
        vspace(4);
        for (const CardSpec* c : sup_cards) render_row(*c);
    }

    if (!tpl_cards.empty()) {
        vspace(10);
        const std::string tlbl = std::format("{} {} template cards (no quota API yet)", picker_show_templates_ ? "Hide" : "Show", tpl_cards.size());
        if (ImGui::SmallButton(tlbl.c_str())) picker_show_templates_ = !picker_show_templates_;
        if (picker_show_templates_) {
            vspace(4);
            for (const CardSpec* c : tpl_cards) render_row(*c);
        }
    }
    ImGui::EndChild();

    ImGui::Separator();
    vspace(6);
    text(std::format("{} selected", picker_selected_.size()), 11.0f, col::zinc400);
    ImGui::SameLine(ImGui::GetContentRegionAvail().x - 170.0f);
    ImGui::BeginDisabled(c_.picker_busy());
    if (ImGui::Button(picker_onboarding_ ? "Skip" : "Cancel")) {
        if (picker_onboarding_) {
            c_.select_cards({}, true);
            picker_waiting_close_ = true;
        } else {
            picker_open_ = false;
            picker_opened_modal_ = false;
            ImGui::CloseCurrentPopup();
        }
    }
    ImGui::SameLine(0, 8);
    if (ImGui::Button(c_.picker_busy() ? "Applying\xE2\x80\xA6" : "Apply selection")) {
        std::vector<std::string> shown(picker_selected_.begin(), picker_selected_.end());
        c_.select_cards(std::move(shown), false);
        picker_waiting_close_ = true;
    }
    ImGui::EndDisabled();

    if (!picker_open_) ImGui::CloseCurrentPopup();
    ImGui::EndPopup();
}

void App::cards_view(float content_w) {
    vspace(20);
    const DashboardResponse* d = c_.snapshot();
    if (!d) {
        Panel p = panel(content_w);
        text("Waiting for quota state before listing cards...", 12.0f, col::zinc400);
        return;
    }
    const bool on_local = !c_.prefs().active() && c_.has_local();
    const DiscoverResponse* disc = on_local ? c_.discover() : nullptr;
    std::unordered_map<std::string_view, const DetectedProvider*> det_map;
    if (disc)
        for (const auto& dp : disc->detected) det_map[dp.id] = &dp;
    std::unordered_map<std::string_view, std::vector<const Bucket*>> by_provider;
    for (const Bucket& b : d->state.buckets) by_provider[b.provider].push_back(&b);
    const auto with_data = std::ranges::count_if(d->cards, [&](const CardSpec& c) { return by_provider.contains(c.id); });
    const auto shown = std::ranges::count_if(d->cards, &CardSpec::shown);
    const std::size_t waiting = d->cards.size() - static_cast<std::size_t>(with_data);
    const std::string summary = std::format("{} \xC2\xB7 {} shown \xC2\xB7 {} with data \xC2\xB7 {} waiting",
                                            plural_word(d->cards.size(), "card"), shown, with_data, waiting);
    split_row(ImVec2(std::max(text_size("Cards", 18.0f, Face::Bold).x, text_size(summary, 11.0f).x), 40.0f),
              ImVec2(on_local ? 360.0f : 240.0f, 26),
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
                  if (on_local) {
                      ImGui::SameLine(0, 8);
                      if (text_button("detect_providers", "Detect providers", false, true, 6, ImVec2(8, 4),
                                      "Scan this machine for installed tools, keys, and local servers")) {
                          picker_onboarding_ = false;
                          picker_open_ = true;
                          picker_opened_modal_ = false;
                          picker_filter_.clear();
                          c_.clear_picker_error();
                          seed_picker_selection(false);
                          c_.rediscover();
                      }
                  }
              });
    vspace(8);
    {
        auto pill_btn = [&](CardsPill p, const std::string& lbl) {
            if (text_button(lbl.c_str(), lbl, card_pill_ == p, true, 12, ImVec2(9, 3), "")) card_pill_ = p;
        };
        pill_btn(CardsPill::All, "All");
        ImGui::SameLine(0, 6);
        pill_btn(CardsPill::Shown, "Shown");
        if (!det_map.empty()) {
            ImGui::SameLine(0, 6);
            pill_btn(CardsPill::Detected, std::format("Detected ({})", det_map.size()));
        }
        ImGui::SameLine(0, 6);
        pill_btn(CardsPill::HasScraper, "Has scraper");
        ImGui::SameLine(0, 6);
        pill_btn(CardsPill::NoScraper, "No scraper");
    }
    vspace(10);

    std::optional<std::pair<std::string, Json>> toggle;
    {
        Panel p = panel(content_w);
        std::vector<const CardSpec*> visible;
        for (const CardSpec& c : d->cards) {
            const bool has_sc = c.raw.is_object() && c.raw.contains("data_method") && c.raw["data_method"].is_string();
            const bool pill_ok = card_pill_ == CardsPill::All ||
                                 (card_pill_ == CardsPill::Shown && c.shown) ||
                                 (card_pill_ == CardsPill::Detected && det_map.contains(c.id)) ||
                                 (card_pill_ == CardsPill::HasScraper && has_sc) ||
                                 (card_pill_ == CardsPill::NoScraper && !has_sc);
            if (pill_ok && card_matches_filter(c, c_.card_filter)) visible.push_back(&c);
        }
        if (d->cards.empty()) {
            text("No cards loaded. Check the card directories, or create one.", 11.0f, col::zinc500);
        } else if (visible.empty()) {
            text(std::format("No card matches \"{}\".", c_.card_filter), 11.0f, col::zinc500);
        } else if (ImGui::BeginTable("registry", 5, ImGuiTableFlags_SizingStretchProp | ImGuiTableFlags_PadOuterX,
                                     ImVec2(p.inner_width(), 0))) {
            ImGui::TableSetupColumn("CARD", ImGuiTableColumnFlags_WidthStretch, 2.4f);
            ImGui::TableSetupColumn("ID", ImGuiTableColumnFlags_WidthStretch, 1.4f);
            ImGui::TableSetupColumn("DATA", ImGuiTableColumnFlags_WidthStretch, 2.2f);
            ImGui::TableSetupColumn("UPDATED", ImGuiTableColumnFlags_WidthStretch, 0.8f);
            ImGui::TableSetupColumn("ACTION", ImGuiTableColumnFlags_WidthFixed, 56.0f);
            ImGui::TableNextRow();
            for (const char* h : {"CARD", "ID", "DATA", "UPDATED", "ACTION"}) {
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
                    if (card->source == "user") {
                        ImGui::SameLine(0, 6);
                        text("EDITED", 9.0f, col::amber300);
                        tooltip("Your own copy of this card, in your data folder");
                    }
                    if (card->company && !card->company->empty()) {
                        ImGui::SameLine(0, 6);
                        text_truncated(*card->company, 11.0f, col::zinc500);
                    }
                }
                ImGui::TableNextColumn();
                text(card->id, 11.0f, col::zinc400, Face::Mono);
                ImGui::TableNextColumn();
                {
                    const auto bi = by_provider.find(card->id);
                    const std::vector<const Bucket*> none;
                    const auto& bs = bi == by_provider.end() ? none : bi->second;
                    const CardData data = card_data_cell(*card, bs);
                    RightEdge edge(ImGui::GetCursorScreenPos().x + ImGui::GetContentRegionAvail().x);
                    text_truncated(data.method, 11.0f, data.known ? col::zinc300 : col::zinc500);
                    if (auto it = det_map.find(card->id); it != det_map.end()) {
                        const std::string dtxt = "detected \xC2\xB7 " + it->second->reason;
                        text_truncated(dtxt, 10.5f, col::emerald300);
                        tooltip(dtxt);
                    }
                    if (data.problem) {
                        text_truncated(*data.problem, 10.5f, *data.problem == "hidden" ? col::zinc500 : col::amber300);
                        tooltip(*data.problem);
                    }
                    ImGui::TableNextColumn();
                    text(card_updated_cell(bs, now_epoch()), 11.0f, col::zinc400);
                }
                ImGui::TableNextColumn();
                auto body = build_card_shown_body(card->id, *card, !card->shown);
                const bool busy = c_.card_busy(card->id) || !body || c_.read_only();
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
                if (c_.read_only()) {
                    if (ImGui::IsItemHovered(ImGuiHoveredFlags_AllowWhenDisabled)) ImGui::SetTooltip("%s", kReadOnlyNote);
                } else {
                    tooltip(show ? "Show this card on the dashboard" : "Hide this card from the dashboard (stays in this list)");
                }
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
