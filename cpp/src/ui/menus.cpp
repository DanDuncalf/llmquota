#include "ui/menus.hpp"

#include <array>
#include <cstdio>
#include <format>
#include <string>
#include <unordered_map>

#include "core/layout.hpp"
#include "core/pulse.hpp"
#include "core/settings.hpp"
#include "ui/fonts.hpp"
#include "ui/widgets.hpp"

namespace lq::ui {

namespace {
constexpr float kTickColumnPad = 28.0f;
constexpr float kTextRightPad = 12.0f;
constexpr float kPaneWidth = 248.0f;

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
bool begin_menu_popup(const char* id, ImRect trigger_rect, float width = 0.0f) {
    const ImGuiViewport* vp = ImGui::GetMainViewport();
    const Rect screen{vp->WorkPos.x, vp->WorkPos.y, vp->WorkPos.x + vp->WorkSize.x, vp->WorkPos.y + vp->WorkSize.y};
    const Rect trig{trigger_rect.Min.x, trigger_rect.Min.y, trigger_rect.Max.x, trigger_rect.Max.y};
    PopupPlacement p = compute_popup_placement(trig, screen, std::nullopt);
    if (width > 0.0f) p.width = std::min(width, screen.width() - kViewportMargin * 2.0f);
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

// The presets of one numeric setting.
template <std::size_t N, class Fmt, class Patch>
void preset_options(std::optional<Command>& cmd, std::int64_t current, const std::array<std::int64_t, N>& options, bool busy,
                    Fmt fmt, Patch patch) {
    for (std::int64_t v : options)
        if (option(fmt(v), current == v, true, busy)) cmd = cmd::PutSettings{patch(v)};
}

// Custom… in the Settings menu: checked when the value is none of the presets;
// pressing it opens a number box under it, applied on Enter or when it loses
// focus.
struct CustomRowState {
    bool open = false, focus = false;
    std::array<char, 12> text{};
};
std::unordered_map<ImGuiID, CustomRowState> g_custom_rows;

template <std::size_t N, class Fmt>
std::optional<std::int64_t> custom_menu_row(const char* id, std::int64_t value, const std::array<std::int64_t, N>& presets,
                                            Fmt fmt, const CustomLimits& limits, bool busy) {
    const bool active = std::ranges::find(presets, value) == presets.end();
    CustomRowState& st = g_custom_rows[ImGui::GetID(id)];
    std::optional<std::int64_t> pick;
    ImGui::PushID(id);
    if (option(active ? "Custom (" + fmt(value) + ")" : std::string("Custom\xE2\x80\xA6"), active, true, busy,
               std::format("Type any value from {} to {} {}", limits.min, limits.max, limits.unit))) {
        st.open = !st.open;
        st.focus = st.open;
        std::snprintf(st.text.data(), st.text.size(), "%lld", static_cast<long long>(value / limits.per_unit));
    }
    if (st.open) {
        ImGui::PushFont(font(Face::Regular), font_size(Face::Regular, 12.0f));
        ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2(6, 3));
        ImGui::PushStyleVar(ImGuiStyleVar_FrameBorderSize, 1.0f);
        ImGui::PushStyleColor(ImGuiCol_FrameBg, col::surface850.vec4());
        ImGui::PushStyleColor(ImGuiCol_Border, col::surface600.vec4());
        ImGui::SetCursorScreenPos(ImVec2(ImGui::GetCursorScreenPos().x + 12, ImGui::GetCursorScreenPos().y + 2));
        const bool ok = st.text[0] == '\0' || parse_custom(st.text.data(), limits).has_value();
        if (!ok) ImGui::PushStyleColor(ImGuiCol_Text, col::red500.vec4());
        ImGui::SetNextItemWidth(64.0f);
        if (st.focus) {
            ImGui::SetKeyboardFocusHere();
            st.focus = false;
        }
        ImGui::BeginDisabled(busy);
        const bool enter = ImGui::InputText("##v", st.text.data(), st.text.size(),
                                            ImGuiInputTextFlags_CharsDecimal | ImGuiInputTextFlags_EnterReturnsTrue |
                                                ImGuiInputTextFlags_AutoSelectAll);
        const bool done = enter || ImGui::IsItemDeactivatedAfterEdit();
        ImGui::EndDisabled();
        if (!ok) ImGui::PopStyleColor();
        ImGui::SameLine(0, 6);
        text(std::format("{} ({}\xE2\x80\x93{})", limits.unit, limits.min, limits.max), 10.5f, col::zinc500);
        ImGui::PopStyleColor(2);
        ImGui::PopStyleVar(2);
        ImGui::PopFont();
        vspace(4.0f);
        if (done)
            if (auto v = parse_custom(st.text.data(), limits); v && *v != value) {
                pick = *v;
                st.open = false;
            }
    }
    ImGui::PopID();
    return pick;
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
        section("ALWAYS ON TOP");
        for (const auto& [value, label, tip] :
             {std::tuple{"list", "In the small list", "Keep the window above others while it shows the compact list"},
              std::tuple{"always", "Always", "Keep the window above others in every view"},
              std::tuple{"off", "Off", "A normal window"}})
            if (option(label, local.on_top == value, true, false, tip)) action = act::OnTop{value};
        divider();
        section("GLOBAL REFRESH");
        preset_options(cmd, s.refresh_seconds, kPulseRefreshOptions, busy, format_pulse_refresh,
                       [](std::int64_t v) { return Json{{"refresh_seconds", v}}; });
        if (auto v = custom_menu_row("custom_refresh", s.refresh_seconds, kPulseRefreshOptions, format_pulse_refresh, kRefreshCustom, busy))
            cmd = cmd::PutSettings{Json{{"refresh_seconds", *v}}};
        divider();
        section("GLOBAL GRAPH VIEW");
        preset_options(cmd, s.view_seconds, kPulseViewOptions, busy, format_pulse_view,
                       [](std::int64_t v) { return Json{{"view_seconds", v}}; });
        if (auto v = custom_menu_row("custom_view", s.view_seconds, kPulseViewOptions, format_pulse_view, kViewCustom, busy))
            cmd = cmd::PutSettings{Json{{"view_seconds", *v}}};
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
        preset_options(cmd, a.used_pct_threshold, kAlertThresholdOptions, busy, pct_label,
                       [](std::int64_t v) { return Json{{"alerts", {{"used_pct_threshold", v}}}}; });
        if (auto v = custom_menu_row("custom_alert", a.used_pct_threshold, kAlertThresholdOptions, pct_label, kAlertCustom, busy))
            cmd = cmd::PutSettings{Json{{"alerts", {{"used_pct_threshold", *v}}}}};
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

namespace {
// What a pane keeps between frames while it is open.
struct PaneState {
    bool alias_loaded = false;
    std::array<char, 64> alias{};
    std::array<bool, 3> custom_open{};
    std::array<bool, 3> focus_custom{};  // a box just opened takes the keyboard
    std::array<std::array<char, 12>, 3> custom{};
};
std::unordered_map<ImGuiID, PaneState> g_panes;

void label(const char* s) {
    vspace(8.0f);
    text(s, 10.0f, col::zinc500);
    vspace(2.0f);
}

// One drop-down list: Default, the presets, Custom. A pick returns the new
// override (nullopt = Default); Custom opens a number box that applies on
// Enter or when it loses focus.
template <std::size_t N, class Fmt>
std::optional<std::optional<std::int64_t>> choice(const char* id, const char* title, PaneState& st, std::size_t idx,
                                                  const std::string& default_label, const std::array<std::int64_t, N>& presets,
                                                  Fmt fmt, std::optional<std::int64_t> current, const CustomLimits& limits,
                                                  bool busy) {
    std::optional<std::optional<std::int64_t>> pick;
    const bool is_custom = current && std::ranges::find(presets, *current) == presets.end();
    if (is_custom && !st.custom_open[idx]) {
        st.custom_open[idx] = true;
        std::snprintf(st.custom[idx].data(), st.custom[idx].size(), "%lld", static_cast<long long>(*current / limits.per_unit));
    }
    const std::string shown = !current ? default_label : is_custom ? "Custom (" + fmt(*current) + ")" : fmt(*current);
    label(title);
    ImGui::PushID(id);
    ImGui::SetNextItemWidth(kPaneWidth - 24.0f);
    ImGui::BeginDisabled(busy);
    if (ImGui::BeginCombo("##list", shown.c_str())) {
        if (ImGui::Selectable(default_label.c_str(), !current)) pick = std::optional<std::int64_t>{};
        for (std::int64_t v : presets)
            if (ImGui::Selectable(fmt(v).c_str(), current == v)) pick = std::optional<std::int64_t>{v};
        if (ImGui::Selectable("Custom\xE2\x80\xA6", is_custom)) {
            st.custom_open[idx] = true;
            if (current) std::snprintf(st.custom[idx].data(), st.custom[idx].size(), "%lld", static_cast<long long>(*current / limits.per_unit));
            else st.custom[idx][0] = '\0';
            st.focus_custom[idx] = true;
        }
        ImGui::EndCombo();
    }
    if (pick) st.custom_open[idx] = false;
    if (st.custom_open[idx]) {
        vspace(4.0f);
        const bool ok = st.custom[idx][0] == '\0' || parse_custom(st.custom[idx].data(), limits).has_value();
        if (!ok) ImGui::PushStyleColor(ImGuiCol_Text, col::red500.vec4());
        ImGui::SetNextItemWidth(64.0f);
        if (st.focus_custom[idx]) {
            ImGui::SetKeyboardFocusHere();
            st.focus_custom[idx] = false;
        }
        const bool enter = ImGui::InputText("##custom", st.custom[idx].data(), st.custom[idx].size(),
                                            ImGuiInputTextFlags_CharsDecimal | ImGuiInputTextFlags_EnterReturnsTrue);
        const bool done = enter || ImGui::IsItemDeactivatedAfterEdit();
        if (!ok) ImGui::PopStyleColor();
        ImGui::SameLine(0, 6);
        text(std::format("{} ({}\xE2\x80\x93{})", limits.unit, limits.min, limits.max), 10.5f, col::zinc500);
        if (done)
            if (auto v = parse_custom(st.custom[idx].data(), limits); v && v != current) pick = std::optional<std::int64_t>{*v};
    }
    ImGui::EndDisabled();
    ImGui::PopID();
    return pick;
}
}  // namespace

std::optional<Command> card_menu(std::string_view provider, const std::optional<std::string>& account,
                                 const CardSpec* card, const PulseSettingsView& pulse, bool busy) {
    const bool open = ImGui::IsPopupOpen("menu");
    ImRect r;
    const ImGuiID pane_id = ImGui::GetID("pane");
    if (trigger(ImVec2(24, 22), busy, open, false, "Card options", r)) {
        ImGui::OpenPopup("menu");
        g_panes.erase(pane_id);
    }
    std::optional<Command> cmd;
    if (!begin_menu_popup("menu", r, kPaneWidth)) return cmd;
    PaneState& st = g_panes[pane_id];

    const std::string id(provider);
    const CardRefreshState refresh = card_refresh_state(provider, pulse);
    const auto view_override = card_override(pulse.settings.card_views, provider);
    const auto alert_override = card_override(pulse.settings.alerts.cards, provider);
    const std::string alias_now = pulse.settings.alias(provider, account).value_or("");
    bool close = false;

    ImGui::PushFont(font(Face::Regular), font_size(Face::Regular, 12.0f));
    ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2(8, 4));
    ImGui::PushStyleVar(ImGuiStyleVar_FrameBorderSize, 1.0f);
    ImGui::PushStyleVar(ImGuiStyleVar_FrameRounding, 4.0f);
    ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(6, 4));
    ImGui::PushStyleColor(ImGuiCol_FrameBg, col::surface850.vec4());
    ImGui::PushStyleColor(ImGuiCol_FrameBgHovered, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_FrameBgActive, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_Border, col::surface600.vec4());
    ImGui::PushStyleColor(ImGuiCol_Button, col::surface850.vec4());
    ImGui::PushStyleColor(ImGuiCol_ButtonHovered, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_ButtonActive, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_PopupBg, col::surface800.vec4());
    ImGui::PushStyleColor(ImGuiCol_Header, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_HeaderHovered, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_Text, col::zinc100.vec4());
    ImGui::PushStyleColor(ImGuiCol_TextDisabled, col::zinc500.vec4());
    ImGui::Indent(12.0f);
    ImGui::PushItemWidth(-12.0f);
    ImGui::BeginGroup();
    {
        label("NAME");
        if (!st.alias_loaded) {
            std::snprintf(st.alias.data(), st.alias.size(), "%s", alias_now.substr(0, 40).c_str());
            st.alias_loaded = true;
        }
        const std::string hint = account ? *account : (card ? card->label : id);
        ImGui::SetNextItemWidth(kPaneWidth - 24.0f);
        ImGui::BeginDisabled(busy);
        const bool enter = ImGui::InputTextWithHint("##alias", hint.c_str(), st.alias.data(), 41, ImGuiInputTextFlags_EnterReturnsTrue);
        if (enter || ImGui::IsItemDeactivatedAfterEdit()) {
            std::string next(st.alias.data());
            while (!next.empty() && next.back() == ' ') next.pop_back();
            while (!next.empty() && next.front() == ' ') next.erase(next.begin());
            if (next != alias_now)
                cmd = cmd::PutSettings{card_alias_patch(provider, account, next.empty() ? std::nullopt : std::optional<std::string>(next))};
        }
        ImGui::EndDisabled();
        tooltip("A short name shown in place of the account, like Work or Personal");

        ImGui::PushItemWidth(kPaneWidth - 24.0f);
        if (auto v = choice("refresh", refresh.quiet ? "REFRESH RATE \xC2\xB7 QUIET" : "REFRESH RATE", st, 0,
                            std::format("Default ({})", format_pulse_refresh(refresh.global)), kPulseRefreshOptions,
                            format_pulse_refresh, refresh.override_seconds, kRefreshCustom, busy))
            cmd = cmd::PutSettings{card_refresh_patch(provider, *v)};
        if (refresh.quiet) {
            vspace(2.0f);
            text("Quiet, so every " + format_pulse_refresh(refresh.effective) + " for now", 10.0f, col::zinc600);
        }
        if (auto v = choice("view", "GRAPH VIEW", st, 1, std::format("Default ({})", format_pulse_view(pulse.settings.view_seconds)),
                            kPulseViewOptions, format_pulse_view, view_override, kViewCustom, busy))
            cmd = cmd::PutSettings{card_view_patch(provider, *v)};
        if (auto v = choice("alert", "ALERT AT", st, 2, std::format("Default ({}%)", pulse.settings.alerts.used_pct_threshold),
                            kAlertThresholdOptions, pct_label, alert_override, kAlertCustom, busy))
            cmd = cmd::PutSettings{card_alert_patch(provider, *v)};
        ImGui::PopItemWidth();

        vspace(10.0f);
        ImGui::BeginDisabled(busy);
        if (ImGui::Button("\xE2\x86\xBB Refresh")) {
            cmd = cmd::RefreshCard{id};
            close = true;
        }
        tooltip("Re-scrape this provider now");
        ImGui::SameLine(0, 6);
        auto hide_body = card ? build_card_shown_body(provider, *card, false) : std::nullopt;
        ImGui::BeginDisabled(!hide_body);
        if (ImGui::Button("Hide") && hide_body) {
            cmd = cmd::SetCardShown{id, std::move(*hide_body)};
            close = true;
        }
        ImGui::EndDisabled();
        tooltip(hide_body ? "Hide this card from the dashboard (re-enable in the Cards tab)" : "No valid card spec available to hide");
        ImGui::EndDisabled();
        vspace(8.0f);
    }
    ImGui::EndGroup();
    ImGui::PopItemWidth();
    ImGui::Unindent(12.0f);
    ImGui::PopStyleColor(12);
    ImGui::PopStyleVar(4);
    ImGui::PopFont();

    if (close) {
        ImGui::CloseCurrentPopup();
        g_panes.erase(pane_id);
    }
    end_menu_popup();
    return cmd;
}

}  // namespace lq::ui
