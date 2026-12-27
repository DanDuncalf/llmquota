#include "ui/menus.hpp"

#include <format>
#include <string>

#include "core/layout.hpp"
#include "core/pulse.hpp"
#include "core/settings.hpp"
#include "ui/widgets.hpp"

namespace lq::ui {

namespace {
constexpr float kTickColumnPad = 28.0f;
constexpr float kTextRightPad = 12.0f;

// The trigger button: 30x28 (gear) in the toolbar, 24x22 (☰) on a card.
bool trigger(ImVec2 size, bool busy, bool open, bool framed, std::string_view tip, ImRect& rect, bool gear = false) {
    const ImVec2 p = ImGui::GetCursorScreenPos();
    ImGui::BeginDisabled(busy);
    const bool clicked = ImGui::InvisibleButton("##trigger", size);
    ImGui::EndDisabled();
    const bool hovered = !busy && ImGui::IsItemHovered();
    rect = ImRect(p, ImVec2(p.x + size.x, p.y + size.y));
    ImDrawList* dl = ImGui::GetWindowDrawList();
    const Color bg = hovered || open ? col::surface700 : (framed ? col::surface800 : Color{0, 0, 0, 0});
    const Color border = busy ? col::surface700.with_alpha(100) : col::surface700;
    Color fg = hovered || open ? (framed ? col::zinc100 : col::zinc200) : (framed ? col::zinc300 : col::zinc500);
    if (busy) fg = col::zinc500.with_alpha(100);
    const float rounding = framed ? 6.0f : 4.0f;
    dl->AddRectFilled(rect.Min, rect.Max, bg.u32(), rounding);
    dl->AddRect(rect.Min, rect.Max, border.u32(), rounding);
    const ImVec2 c = rect.GetCenter();
    if (gear)
        draw_gear_icon(dl, ImRect(ImVec2(c.x - 7, c.y - 7), ImVec2(c.x + 7, c.y + 7)), fg.u32());
    else if (busy)
        draw_text_clipped(dl, rect, "\xE2\x80\xA6", 14.0f, fg, Face::Regular, 0.5f);
    else
        draw_menu_icon(dl, ImRect(ImVec2(c.x - 6, c.y - 6), ImVec2(c.x + 6, c.y + 6)), fg.u32());
    if (hovered) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
    tooltip(tip);
    return clicked && !busy;
}

// Opens the popup right-aligned to the trigger, flipping above it when
// there is more room there.
bool begin_menu_popup(const char* id, ImRect trigger_rect) {
    const ImGuiViewport* vp = ImGui::GetMainViewport();
    const Rect screen{vp->WorkPos.x, vp->WorkPos.y, vp->WorkPos.x + vp->WorkSize.x, vp->WorkPos.y + vp->WorkSize.y};
    const Rect trig{trigger_rect.Min.x, trigger_rect.Min.y, trigger_rect.Max.x, trigger_rect.Max.y};
    const PopupPlacement p = compute_popup_placement(trig, screen, std::nullopt);
    const ImVec2 anchor(trigger_rect.Max.x, p.open_up ? trigger_rect.Min.y - kTriggerGap : trigger_rect.Max.y + kTriggerGap);
    ImGui::SetNextWindowPos(anchor, ImGuiCond_Always, ImVec2(1.0f, p.open_up ? 1.0f : 0.0f));
    ImGui::SetNextWindowSizeConstraints(ImVec2(p.width, 0), ImVec2(p.width, p.max_scroll_height + kMenuFrameMarginY));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0, 4));
    ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(0, 0));
    const bool open = ImGui::BeginPopup(id, ImGuiWindowFlags_NoSavedSettings);
    if (!open) ImGui::PopStyleVar(2);
    return open;
}

void end_menu_popup() {
    ImGui::EndPopup();
    ImGui::PopStyleVar(2);
}

void row_text(ImRect row, std::string_view s, float size, Color color, float right_pad) {
    const ImRect box(ImVec2(row.Min.x + 12.0f, row.Min.y), ImVec2(std::max(row.Min.x + 12.0f, row.Max.x - right_pad), row.Max.y));
    if (box.GetWidth() > 0) draw_text_clipped(ImGui::GetWindowDrawList(), box, s, size, color, Face::Regular);
}

ImRect full_row(float h) {
    const ImVec2 p = ImGui::GetCursorScreenPos();
    return ImRect(p, ImVec2(p.x + ImGui::GetContentRegionAvail().x, p.y + h));
}

bool option(const std::string& label, bool active, bool show_check, bool disabled, std::string_view tip = {}) {
    const ImRect r = full_row(22.0f);
    ImGui::PushID(label.c_str());
    ImGui::BeginDisabled(disabled);
    const bool clicked = ImGui::InvisibleButton("##opt", r.GetSize());
    ImGui::EndDisabled();
    ImGui::PopID();
    const bool hovered = !disabled && ImGui::IsItemHovered();
    ImDrawList* dl = ImGui::GetWindowDrawList();
    if (hovered) dl->AddRectFilled(r.Min, r.Max, col::surface700.u32());
    Color fg = active ? col::emerald300 : hovered ? col::zinc100 : col::zinc300;
    if (disabled) fg = fg.with_alpha(100);
    row_text(r, label, 11.0f, fg, show_check ? kTickColumnPad : kTextRightPad);
    if (active && show_check) {
        const ImVec2 sz = text_size("\xE2\x9C\x93", 11.0f);
        draw_text(dl, ImVec2(r.Max.x - kTextRightPad - sz.x, r.Min.y + (r.GetHeight() - sz.y) * 0.5f), "\xE2\x9C\x93",
                  11.0f, disabled ? col::emerald300.with_alpha(100) : col::emerald300);
    }
    if (hovered) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
    tooltip(tip);
    return clicked && !disabled;
}

void section(std::string_view title) {
    const ImRect r = full_row(20.0f);
    ImGui::Dummy(r.GetSize());
    row_text(r, title, 10.0f, col::zinc500, kTextRightPad);
}

void footer(std::string_view s) {
    const ImRect r = full_row(18.0f);
    ImGui::Dummy(r.GetSize());
    row_text(r, s, 10.0f, col::zinc600, kTextRightPad);
}

void divider() {
    vspace(4.0f);
    const ImRect r = full_row(1.0f);
    ImGui::Dummy(r.GetSize());
    ImGui::GetWindowDrawList()->AddLine(ImVec2(r.Min.x, r.Min.y + 0.5f), ImVec2(r.Max.x, r.Min.y + 0.5f),
                                        col::surface700.with_alpha(153).u32());
    vspace(4.0f);
}

std::string settings_json_label(const std::string& value) { return value + " (settings.json)"; }

// The options of one numeric setting: a value only settings.json holds, then the presets.
template <std::size_t N, class Fmt, class Patch>
void numeric_options(std::optional<Command>& cmd, std::int64_t current, bool has_current,
                     const std::array<std::int64_t, N>& options, bool busy, Fmt fmt, Patch patch,
                     std::string_view custom_tip) {
    if (has_current)
        if (auto custom = custom_option(current, options))
            if (option(settings_json_label(fmt(*custom)), true, true, busy, custom_tip)) cmd = cmd::PutSettings{patch(*custom)};
    for (std::int64_t v : options)
        if (option(fmt(v), has_current && current == v, true, busy)) cmd = cmd::PutSettings{patch(v)};
}

std::string pct_label(std::int64_t v) { return std::format("{}%", v); }
}  // namespace

std::optional<SettingsAction> settings_menu(const PulseSettingsView& pulse, bool busy, const LocalSettings& local) {
    ImGui::PushID("settings_menu");
    const bool open = ImGui::IsPopupOpen("menu");
    ImRect r;
    // The local choices stay usable while a settings write is in flight.
    if (trigger(ImVec2(30, 28), false, open, true, "Settings: order, theme, refresh, graph view and alerts", r, true))
        ImGui::OpenPopup("menu");
    std::optional<Command> cmd;
    std::optional<SettingsAction> action;
    if (begin_menu_popup("menu", r)) {
        const PulseSettings& s = pulse.settings;
        const AlertSettings& a = s.alerts;
        section("ORDER");
        for (SortMode m : available_sort_modes(local.has_custom_order))
            if (option(sort_mode_label(m), local.sort_mode == sort_mode_str(m), true, false, sort_mode_title(m)))
                action = act::Sort{std::string(sort_mode_str(m))};
        if (option("Hide unavailable cards", local.hide_unavailable, true, false,
                   "Leave out cards with no usable window at all (otherwise they sit at the bottom, greyed out)"))
            action = act::HideUnavailable{!local.hide_unavailable};
        divider();
        section("THEME");
        for (const auto& [value, label] : {std::pair{"system", "System"}, std::pair{"light", "Light"}, std::pair{"dark", "Dark"}})
            if (option(label, local.theme == value, true, false)) action = act::Theme{value};
        divider();
        section("GLOBAL REFRESH");
        numeric_options(cmd, s.refresh_seconds, true, kPulseRefreshOptions, busy, format_pulse_refresh,
                        [](std::int64_t v) { return Json{{"refresh_seconds", v}}; }, "Refresh rate set in data/settings.json");
        divider();
        section("GLOBAL GRAPH VIEW");
        numeric_options(cmd, s.view_seconds, true, kPulseViewOptions, busy, format_pulse_view,
                        [](std::int64_t v) { return Json{{"view_seconds", v}}; }, "Graph view set in data/settings.json");
        divider();
        if (option("Smart quiet (5 min when idle)", s.smart_quiet, true, busy,
                   "Slow a card to 5-minute checks after 5 minutes without token movement, until movement or a manual "
                   "Refresh."))
            cmd = cmd::PutSettings{Json{{"smart_quiet", !s.smart_quiet}}};
        divider();
        if (option("Alerts enabled", a.enabled, true, busy,
                   "Compute alerts at all. Off silences notifications; the active set still rides in /api/quota-state "
                   "and the CLI JSON."))
            cmd = cmd::PutSettings{Json{{"alerts", {{"enabled", !a.enabled}}}}};
        section("ALERT AT USED %");
        numeric_options(cmd, a.used_pct_threshold, true, kAlertThresholdOptions, busy, pct_label,
                        [](std::int64_t v) { return Json{{"alerts", {{"used_pct_threshold", v}}}}; },
                        "Alert threshold set in data/settings.json");
        if (option("Alert when provider unavailable", a.notify_unavailable, true, busy,
                   "Alert when a shown provider has no usable window at all."))
            cmd = cmd::PutSettings{Json{{"alerts", {{"notify_unavailable", !a.notify_unavailable}}}}};
        if (option("System notification", a.toast, true, busy,
                   "Toggle alerts.toast for new alerts (shown by the web dashboard tab via Web Notification API when "
                   "open)."))
            cmd = cmd::PutSettings{Json{{"alerts", {{"toast", !a.toast}}}}};
        divider();
        if (option("Reload data", false, false, false,
                   "Reload quota state from the daemon \xE2\x80\x94 use a card's menu \xE2\x86\x92 Refresh to re-poll a provider"))
            action = act::Reload{};
        for (const std::string& line : local.footer) footer(line);
        if (cmd && !action) action = std::move(*cmd);
        if (action) ImGui::CloseCurrentPopup();
        end_menu_popup();
    }
    ImGui::PopID();
    return action;
}

std::optional<Command> card_menu(std::string_view provider, const CardSpec* card, const PulseSettingsView& pulse,
                                 bool busy) {
    const bool open = ImGui::IsPopupOpen("menu");
    ImRect r;
    if (trigger(ImVec2(24, 22), busy, open, false, "Card actions", r)) ImGui::OpenPopup("menu");
    std::optional<Command> cmd;
    if (!begin_menu_popup("menu", r)) return cmd;

    const std::string id(provider);
    const CardRefreshState refresh = card_refresh_state(provider, pulse);
    const auto view_override = card_override(pulse.settings.card_views, provider);
    const auto alert_override = card_override(pulse.settings.alerts.cards, provider);

    if (option("\xE2\x86\xBB Refresh", false, false, busy, "Re-scrape this provider now")) cmd = cmd::RefreshCard{id};
    auto hide_body = card ? build_card_shown_body(provider, *card, false) : std::nullopt;
    if (option("Hide", false, false, busy || !hide_body,
               hide_body ? "Hide this card from the dashboard (re-enable in the Cards tab)"
                         : "No valid card spec available to hide"))
        cmd = cmd::SetCardShown{id, std::move(*hide_body)};

    divider();
    section(refresh.quiet ? "REFRESH RATE \xC2\xB7 QUIET" : "REFRESH RATE");
    if (option(std::format("Default ({})", format_pulse_refresh(refresh.global)), !refresh.override_seconds, true, busy,
               "Use the global default refresh rate"))
        cmd = cmd::PutSettings{card_refresh_patch(provider, std::nullopt)};
    numeric_options(cmd, refresh.override_seconds.value_or(0), refresh.override_seconds.has_value(), kPulseRefreshOptions,
                    busy, format_pulse_refresh, [&](std::int64_t v) { return card_refresh_patch(provider, v); },
                    "Refresh rate set in data/settings.json");
    footer(refresh.quiet ? "Quiet \xE2\x86\x92 every " + format_pulse_refresh(refresh.effective)
                         : "Every " + format_pulse_refresh(refresh.effective));

    divider();
    section("GRAPH VIEW");
    if (option(std::format("Default ({})", format_pulse_view(pulse.settings.view_seconds)), !view_override, true, busy,
               "Use the global default graph range"))
        cmd = cmd::PutSettings{card_view_patch(provider, std::nullopt)};
    numeric_options(cmd, view_override.value_or(0), view_override.has_value(), kPulseViewOptions, busy, format_pulse_view,
                    [&](std::int64_t v) { return card_view_patch(provider, v); }, "Graph view set in data/settings.json");

    divider();
    section("ALERT AT");
    if (option(std::format("Default ({}%)", pulse.settings.alerts.used_pct_threshold), !alert_override, true, busy,
               "Use the global alert threshold"))
        cmd = cmd::PutSettings{card_alert_patch(provider, std::nullopt)};
    numeric_options(cmd, alert_override.value_or(0), alert_override.has_value(), kAlertThresholdOptions, busy, pct_label,
                    [&](std::int64_t v) { return card_alert_patch(provider, v); },
                    "Alert threshold set in data/settings.json");

    if (cmd) ImGui::CloseCurrentPopup();
    end_menu_popup();
    return cmd;
}

}  // namespace lq::ui
