#include "ui/menus.hpp"

#include <algorithm>
#include <array>
#include <cctype>
#include <cstdio>
#include <format>
#include <string>
#include <unordered_map>

#include "core/layout.hpp"
#include "core/pulse.hpp"
#include "core/servers.hpp"
#include "core/settings.hpp"
#include "ui/fonts.hpp"
#include "ui/widgets.hpp"

namespace lq::ui {

namespace {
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
        draw_settings_icon(dl, ImRect(ImVec2(c.x - 7, c.y - 7), ImVec2(c.x + 7, c.y + 7)), fg.u32(), bg.a ? bg.u32() : col::surface800.u32());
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
bool g_popups_grow_window = false;

bool begin_menu_popup(const char* id, ImRect trigger_rect, float width = 0.0f) {
    const ImGuiViewport* vp = ImGui::GetMainViewport();
    // A window that grows to fit its panes lets them open downward at full height.
    const float room = g_popups_grow_window ? 4000.0f : 0.0f;
    const Rect screen{vp->WorkPos.x, vp->WorkPos.y, vp->WorkPos.x + vp->WorkSize.x, vp->WorkPos.y + vp->WorkSize.y + room};
    const Rect trig{trigger_rect.Min.x, trigger_rect.Min.y, trigger_rect.Max.x, trigger_rect.Max.y};
    PopupPlacement p = compute_popup_placement(trig, screen, std::nullopt);
    if (width > 0.0f) p.width = std::min(width, screen.width() - kViewportMargin * 2.0f);
    const ImVec2 anchor(trigger_rect.Max.x, p.open_up ? trigger_rect.Min.y - kTriggerGap : trigger_rect.Max.y + kTriggerGap);
    ImGui::SetNextWindowPos(anchor, ImGuiCond_Always, ImVec2(1.0f, p.open_up ? 1.0f : 0.0f));
    ImGui::SetNextWindowSizeConstraints(ImVec2(p.width, 0), ImVec2(p.width, g_popups_grow_window ? 4000.0f : p.max_scroll_height + kMenuFrameMarginY));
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

std::string pct_label(std::int64_t v) { return std::format("{}%", v); }
}  // namespace

namespace {
// What a pane keeps between frames while it is open.
struct PaneState {
    bool alias_loaded = false;
    std::array<char, 64> alias{};
    std::array<bool, 5> custom_open{};
    std::array<bool, 5> focus_custom{};  // a box just opened takes the keyboard
    std::array<std::array<char, 12>, 5> custom{};
};
std::unordered_map<ImGuiID, PaneState> g_panes;

// A field's label beside its list or box: "Refresh rate   [1 min  v]".
// Leaves the cursor and the next item's width set for the control.
constexpr float kLabelW = 92.0f;
void row_label(const char* s) {
    vspace(4.0f);
    const float x0 = ImGui::GetCursorPosX();
    ImGui::AlignTextToFramePadding();
    text(s, 12.0f, col::zinc300);
    ImGui::SameLine(0.0f, 0.0f);
    ImGui::SetCursorPosX(x0 + kLabelW);  // window-relative, like x0
    ImGui::SetNextItemWidth(kPaneWidth - 24.0f - kLabelW);
}

// OK at the right of a pane's last row: changes are already saved, so it
// only closes the pane.
bool ok_button(float right) {
    const float w = 56.0f;
    ImGui::SameLine(std::max(ImGui::GetCursorPosX(), right - w));
    ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0.06f, 0.73f, 0.51f, 0.30f));
    ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImVec4(0.06f, 0.73f, 0.51f, 0.45f));
    const bool hit = ImGui::Button("OK", ImVec2(w, 0));
    ImGui::PopStyleColor(2);
    tooltip("Close (changes are saved as you make them)");
    return hit;
}

// A group in Settings: a thin rule (not above the first), then its heading.
void group(const char* heading, bool first = false) {
    if (!first) {
        vspace(8.0f);
        const ImVec2 p = ImGui::GetCursorScreenPos();
        ImGui::GetWindowDrawList()->AddLine(p, ImVec2(p.x + kPaneWidth - 24.0f, p.y), col::surface700.u32());
        ImGui::Dummy(ImVec2(kPaneWidth - 24.0f, 1.0f));
    }
    if (*heading) {
        vspace(6.0f);
        text(heading, 10.0f, col::zinc500);
        vspace(1.0f);
    } else {
        vspace(8.0f);
    }
}

// One drop-down list: Default, the presets, Custom…. A pick returns the new
// override (nullopt = Default). Custom… opens a small pop-up under the list
// that says which values are valid; the list then reads "Custom (value)".
template <std::size_t N, class Fmt>
std::optional<std::optional<std::int64_t>> choice(const char* id, const char* title, PaneState& st, std::size_t idx,
                                                  const std::string& default_label, const std::array<std::int64_t, N>& presets,
                                                  Fmt fmt, std::optional<std::int64_t> current, const CustomLimits& limits,
                                                  bool busy) {
    std::optional<std::optional<std::int64_t>> pick;
    const bool is_custom = current && std::ranges::find(presets, *current) == presets.end();
    const std::string shown = !current ? default_label : is_custom ? "Custom (" + fmt(*current) + ")" : fmt(*current);
    ImGui::PushID(id);
    row_label(title);
    ImGui::BeginDisabled(busy);
    if (ImGui::BeginCombo("##list", shown.c_str())) {
        if (!default_label.empty() && ImGui::Selectable(default_label.c_str(), false)) pick = std::optional<std::int64_t>{};
        for (std::int64_t v : presets)
            if (ImGui::Selectable(fmt(v).c_str(), false)) pick = std::optional<std::int64_t>{v};
        if (ImGui::Selectable("Custom\xE2\x80\xA6", false)) {
            if (current) std::snprintf(st.custom[idx].data(), st.custom[idx].size(), "%lld", static_cast<long long>(*current / limits.per_unit));
            else st.custom[idx][0] = '\0';
            st.custom_open[idx] = true;  // opened below, once the list has closed
        }
        ImGui::EndCombo();
    }
    const ImVec2 under(ImGui::GetItemRectMin().x, ImGui::GetItemRectMax().y + 4.0f);
    ImGui::EndDisabled();
    if (st.custom_open[idx]) {
        ImGui::OpenPopup("custom");
        st.custom_open[idx] = false;
        st.focus_custom[idx] = true;
    }
    ImGui::SetNextWindowPos(under, ImGuiCond_Appearing);
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(10, 10));
    ImGui::PushStyleVar(ImGuiStyleVar_PopupRounding, 6.0f);
    ImGui::PushStyleVar(ImGuiStyleVar_PopupBorderSize, 1.0f);
    if (ImGui::BeginPopup("custom")) {
        std::string heading = std::string("Custom ") + title;
        std::ranges::transform(heading, heading.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
        heading[0] = 'C';
        text(heading, 12.5f, col::zinc100);
        text(std::format("A whole number of {}, {} to {}.", limits.unit, limits.min, limits.max), 11.0f, col::zinc400);
        vspace(4.0f);
        const auto parsed = parse_custom(st.custom[idx].data(), limits);
        const bool red = st.custom[idx][0] != '\0' && !parsed;
        if (red) ImGui::PushStyleColor(ImGuiCol_Text, col::red500.vec4());
        ImGui::SetNextItemWidth(70.0f);
        if (st.focus_custom[idx]) {
            ImGui::SetKeyboardFocusHere();
            st.focus_custom[idx] = false;
        }
        bool set = ImGui::InputText("##custom", st.custom[idx].data(), st.custom[idx].size(),
                                    ImGuiInputTextFlags_CharsDecimal | ImGuiInputTextFlags_EnterReturnsTrue);
        if (red) ImGui::PopStyleColor();
        ImGui::SameLine(0, 6);
        text(limits.unit, 11.0f, col::zinc500);
        vspace(4.0f);
        if (ImGui::Button("Cancel") || ImGui::IsKeyPressed(ImGuiKey_Escape, false)) ImGui::CloseCurrentPopup();
        ImGui::SameLine(0, 6);
        ImGui::BeginDisabled(!parsed || busy);
        set |= ImGui::Button("Set");
        ImGui::EndDisabled();
        if (set && parsed) {
            if (parsed != current) pick = std::optional<std::int64_t>{*parsed};
            ImGui::CloseCurrentPopup();
        }
        ImGui::EndPopup();
    }
    ImGui::PopStyleVar(3);
    ImGui::PopID();
    return pick;
}

// The panes' look: framed list boxes on the menu surface.
void push_pane_style() {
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
    ImGui::PushStyleColor(ImGuiCol_CheckMark, col::emerald300.vec4());
    ImGui::Indent(12.0f);
    ImGui::BeginGroup();
}

}  // namespace

// Dialogs share the panes' font and colors, with a quiet title bar.
void push_dialog_style() {
    ImGui::PushFont(font(Face::Regular), font_size(Face::Regular, 12.0f));
    ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2(8, 4));
    ImGui::PushStyleVar(ImGuiStyleVar_FrameRounding, 4.0f);
    ImGui::PushStyleVar(ImGuiStyleVar_WindowRounding, 6.0f);
    ImGui::PushStyleColor(ImGuiCol_PopupBg, col::surface800.vec4());
    ImGui::PushStyleColor(ImGuiCol_TitleBg, col::surface800.vec4());
    ImGui::PushStyleColor(ImGuiCol_TitleBgActive, col::surface800.vec4());
    ImGui::PushStyleColor(ImGuiCol_FrameBg, col::surface850.vec4());
    ImGui::PushStyleColor(ImGuiCol_FrameBgHovered, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_Button, col::surface850.vec4());
    ImGui::PushStyleColor(ImGuiCol_ButtonHovered, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_CheckMark, col::emerald300.vec4());
    ImGui::PushStyleColor(ImGuiCol_Border, col::surface600.vec4());
}

void pop_dialog_style() {
    ImGui::PopStyleColor(9);
    ImGui::PopStyleVar(3);
    ImGui::PopFont();
}

namespace {
void pop_pane_style() {
    ImGui::EndGroup();
    ImGui::Unindent(12.0f);
    ImGui::PopStyleColor(13);
    ImGui::PopStyleVar(4);
    ImGui::PopFont();
}

bool pane_check(const char* name, bool on, bool busy, std::string_view tip) {
    ImGui::BeginDisabled(busy);
    bool v = on;
    const bool changed = ImGui::Checkbox(name, &v);
    ImGui::EndDisabled();
    tooltip(tip);
    return changed;
}

// The theme row: its icon, then System, Light and Dark as icon buttons.
std::optional<std::string> theme_row(std::string_view current) {
    vspace(10.0f);
    std::optional<std::string> pick;
    ImDrawList* dl = ImGui::GetWindowDrawList();
    const ImVec2 p = ImGui::GetCursorScreenPos();
    ImGui::Dummy(ImVec2(22, 26));
    draw_theme_icon(dl, ImRect(ImVec2(p.x + 2, p.y + 6), ImVec2(p.x + 16, p.y + 20)), col::zinc400.u32());
    tooltip("Theme");
    using IconFn = void (*)(ImDrawList*, ImRect, ImU32);
    const std::tuple<const char*, const char*, IconFn> opts[] = {
        {"system", "System: follow the computer's light or dark setting", draw_monitor_icon},
        {"light", "Light", draw_sun_icon},
        {"dark", "Dark", draw_moon_icon}};
    for (const auto& [value, tip, icon] : opts) {
        ImGui::SameLine(0, 6);
        const bool active = current == value;
        const ImVec2 bp = ImGui::GetCursorScreenPos();
        ImGui::PushID(value);
        const bool clicked = ImGui::InvisibleButton("##theme", ImVec2(34, 26));
        ImGui::PopID();
        const bool hovered = ImGui::IsItemHovered();
        const ImRect r(bp, ImVec2(bp.x + 34, bp.y + 26));
        dl->AddRectFilled(r.Min, r.Max, (active ? col::emerald500.with_alpha(40) : hovered ? col::surface700 : col::surface850).u32(), 5.0f);
        dl->AddRect(r.Min, r.Max, (active ? col::emerald400.with_alpha(150) : col::surface600).u32(), 5.0f);
        const ImVec2 c = r.GetCenter();
        icon(dl, ImRect(ImVec2(c.x - 7, c.y - 7), ImVec2(c.x + 7, c.y + 7)), (active ? col::emerald300 : hovered ? col::zinc100 : col::zinc400).u32());
        if (hovered) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
        tooltip(tip);
        if (clicked && !active) pick = value;
    }
    return pick;
}

// "Card style  [Bars][Dials]": how the full cards show each window.
std::optional<std::string> card_style_row(std::string_view current) {
    std::optional<std::string> pick;
    vspace(4.0f);
    const float x0 = ImGui::GetCursorPosX();
    ImGui::AlignTextToFramePadding();
    text("Card style", 12.0f, col::zinc300);
    ImGui::SameLine(0.0f, 0.0f);
    ImGui::SetCursorPosX(x0 + kLabelW);
    ImDrawList* dl = ImGui::GetWindowDrawList();
    const std::tuple<const char*, const char*, const char*> opts[] = {
        {"bars", "Bars", "Each window as a bar with % used, on the full cards"},
        {"dials", "Dials", "Each window as a dial with % used, on the full cards"}};
    bool first = true;
    for (const auto& [value, label, tip] : opts) {
        if (!first) ImGui::SameLine(0, 6);
        first = false;
        const bool active = current == value || (std::string_view(value) == "bars" && current != "dials");
        const ImVec2 bp = ImGui::GetCursorScreenPos();
        ImGui::PushID(value);
        const bool clicked = ImGui::InvisibleButton("##style", ImVec2(52, 24));
        ImGui::PopID();
        const bool hovered = ImGui::IsItemHovered();
        const ImRect r(bp, ImVec2(bp.x + 52, bp.y + 24));
        dl->AddRectFilled(r.Min, r.Max, (active ? col::emerald500.with_alpha(40) : hovered ? col::surface700 : col::surface850).u32(), 5.0f);
        dl->AddRect(r.Min, r.Max, (active ? col::emerald400.with_alpha(150) : col::surface600).u32(), 5.0f);
        draw_text_clipped(dl, r, label, 12.0f, active ? col::emerald300 : hovered ? col::zinc100 : col::zinc400, Face::Regular, 0.5f);
        if (hovered) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
        tooltip(tip);
        if (clicked && !active) pick = value;
    }
    return pick;
}
}  // namespace

void set_popups_grow_window(bool grow) { g_popups_grow_window = grow; }

Color server_dot(ServerRow::State s) {
    switch (s) {
        case ServerRow::State::Connected: return col::emerald400;
        case ServerRow::State::Connecting: return col::amber400;
        case ServerRow::State::KeyProblem: return col::red500;
        case ServerRow::State::Idle: break;
    }
    return col::zinc600;
}

namespace {

// SERVERS: this computer and each added server; a click shows that server.
}  // namespace

std::optional<SettingsAction> servers_list(const std::vector<ServerRow>& rows, float width) {
    std::optional<SettingsAction> out;
    const float x0 = ImGui::GetCursorPosX();
    for (const ServerRow& row : rows) {
        ImGui::PushID(row.id.empty() ? "local" : row.id.c_str());
        const ImVec2 p = ImGui::GetCursorScreenPos();
        ImGui::Dummy(ImVec2(10, 20));
        ImGui::GetWindowDrawList()->AddCircleFilled(ImVec2(p.x + 4, p.y + 10), 3.5f, server_dot(row.state).u32());
        ImGui::SameLine(0, 4);
        const float right = row.id.empty() ? 0.0f : 26.0f;
        const float badge_w = row.badge.empty() ? 0.0f : text_size(row.badge, 10.0f).x + 8.0f;
        const float w = std::max(width - 14.0f - right - badge_w, 40.0f);
        ImGui::PushStyleColor(ImGuiCol_Text, (row.active ? col::zinc100 : col::zinc300).vec4());
        if (ImGui::Selectable(row.alias.c_str(), row.active, 0, ImVec2(w, 20)) && !row.active)
            out = act::SwitchServer{row.id};
        ImGui::PopStyleColor();
        tooltip(row.address.empty() ? std::string("This computer's llmquota") : row.address);
        if (!row.badge.empty()) {
            ImGui::SameLine(0, 6);
            ImGui::SetCursorPosY(ImGui::GetCursorPosY() + 4);
            text(row.badge, 10.0f, row.badge == "Admin" ? col::amber400 : col::zinc500);
        }
        if (!row.id.empty()) {
            ImGui::SameLine(x0 + width - 22.0f);
            if (ImGui::SmallButton("\xE2\x80\xA6")) ImGui::OpenPopup("server_menu");
            tooltip("Edit, copy the link or remove");
            if (ImGui::BeginPopup("server_menu")) {
                if (ImGui::MenuItem("Edit alias or link\xE2\x80\xA6")) out = act::EditServer{row.id};
                if (ImGui::MenuItem("Copy link")) out = act::CopyServerLink{row.id};
                if (ImGui::MenuItem("Remove\xE2\x80\xA6")) out = act::RemoveServer{row.id};
                ImGui::EndPopup();
            }
        }
        ImGui::PopID();
    }
    vspace(3.0f);
    if (ImGui::SmallButton("Add server\xE2\x80\xA6")) out = act::AddServer{};
    tooltip("Add another llmquota server from the link it gives you");
    return out;
}

// REMOTE ACCESS (this computer only): the LAN switch, both links, both resets.
std::optional<SettingsAction> remote_access_body(const Json& access, bool show, float width) {
    std::optional<SettingsAction> out;
    const float x0 = ImGui::GetCursorPosX();
    const auto caption = [](const char* t) {
        vspace(10.0f);
        text(t, 10.0f, col::zinc500);
        vspace(3.0f);
    };
    caption("CONNECTIONS");
    const bool lan = access.value("lan", false);
    if (pane_check("Allow LAN connections", lan, false, "Let other devices on your network use this computer's links"))
        out = act::SetLan{!lan};
    const bool tls = access.value("tls", false);
    if (pane_check("Use HTTPS", tls, false,
                   "Encrypt other devices' connections. This computer stays on plain HTTP; the links change, the keys don't"))
        out = act::SetTls{!tls};
    if (!lan) text_wrapped("Other devices can't connect until LAN connections are on.", 10.5f, col::zinc500);
    const auto link_of = [&](const char* role) -> std::string {
        if (!access.contains(role) || !access[role].is_object()) return {};
        const Json& links = access[role].value("links", Json::array());
        return links.is_array() && !links.empty() && links[0].is_string() ? links[0].get<std::string>() : std::string();
    };
    struct LinkRow {
        const char* role;
        const char* caption;
        const char* what;
    };
    for (const LinkRow& row : {LinkRow{"read", "READ-ONLY LINK", "Sees quotas, changes nothing."},
                               LinkRow{"admin", "ADMIN LINK", "Can also change settings."}}) {
        ImGui::PushID(row.role);
        const std::string link = link_of(row.role);
        caption(row.caption);
        text(row.what, 10.5f, col::zinc400);
        vspace(4.0f);
        // The link in a box: its address only, until Show links.
        std::string shown = "No network address found";
        if (!link.empty()) shown = show ? link : link.substr(0, link.find("/#")) + "/#key=\xE2\x80\xA2\xE2\x80\xA2\xE2\x80\xA2\xE2\x80\xA2\xE2\x80\xA2\xE2\x80\xA2";
        ImGui::PushStyleColor(ImGuiCol_ChildBg, col::surface850.vec4());
        ImGui::PushStyleColor(ImGuiCol_Border, col::surface600.vec4());
        ImGui::PushStyleVar(ImGuiStyleVar_ChildRounding, 4.0f);
        ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(8, 5));
        ImGui::BeginChild("link", ImVec2(width, 0), ImGuiChildFlags_Borders | ImGuiChildFlags_AutoResizeY | ImGuiChildFlags_AlwaysUseWindowPadding);
        if (show && !link.empty())
            text_wrapped(shown, 10.5f, col::zinc300, Face::Mono);
        else
            text_truncated(shown, 10.5f, link.empty() ? col::zinc500 : col::zinc300, 0.0f, Face::Mono);
        ImGui::EndChild();
        ImGui::PopStyleVar(2);
        ImGui::PopStyleColor(2);
        vspace(5.0f);
        ImGui::SetCursorPosX(x0);
        if (!link.empty()) {
            if (ImGui::SmallButton("Copy link")) out = act::CopyText{link};
            tooltip("Copy the link to paste into another device");
            ImGui::SameLine(0, 6);
            if (ImGui::SmallButton(show ? "Hide links" : "Show links")) out = act::ToggleShowLinks{};
            tooltip("Show or hide the full links, keys included");
            ImGui::SameLine(0, 6);
        }
        const bool env = access.contains(row.role) && access[row.role].is_object() && access[row.role].value("env", false);
        ImGui::BeginDisabled(env);
        ImGui::PushStyleColor(ImGuiCol_Text, col::red300.vec4());
        if (ImGui::SmallButton("Reset key\xE2\x80\xA6")) out = act::ResetKey{row.role};
        ImGui::PopStyleColor();
        ImGui::EndDisabled();
        if (ImGui::IsItemHovered(ImGuiHoveredFlags_AllowWhenDisabled))
            ImGui::SetTooltip("%s", env ? "Set by the environment on this computer, so it can't be reset here"
                                        : "Make a new key: devices using the old link are disconnected");
        if (std::string_view(row.role) == "admin") {
            vspace(6.0f);
            text_wrapped(kAdminWarning, 10.5f, col::amber400);
        }
        ImGui::PopID();
    }
    vspace(6.0f);
    return out;
}


namespace {
const char* sort_btn_label(SortMode mode, bool /*reversed*/, bool /*compact*/) {
    return sort_mode_label(mode);
}
}  // namespace

float sort_controls_width(SortMode mode, bool reversed, bool compact) {
    const ImVec2 ts = text_size(sort_btn_label(mode, reversed, compact), 11.5f);
    const float mode_w = std::ceil(ts.x + 26.0f);
    return mode_w + 4.0f + 28.0f;
}

SortControlResult sort_controls(SortMode mode, bool reversed, bool has_custom_order, bool compact) {
    SortControlResult out;
    ImGui::PushID("sort_controls");
    const ImVec2 start = ImGui::GetCursorScreenPos();
    ImDrawList* dl = ImGui::GetWindowDrawList();

    // 1. Mode dropdown button.
    const char* label = sort_btn_label(mode, reversed, compact);
    const ImVec2 ts = text_size(label, 11.5f);
    const float mode_w = std::ceil(ts.x + 26.0f);
    const bool open = ImGui::IsPopupOpen("sort_popup");
    const bool clicked = ImGui::InvisibleButton("##mode", ImVec2(mode_w, 28.0f));
    const bool hovered = ImGui::IsItemHovered();
    const ImRect r(start, ImVec2(start.x + mode_w, start.y + 28.0f));
    const Color bg = hovered || open ? col::surface700 : col::surface800;
    const Color fg = hovered || open ? col::zinc100 : col::zinc300;
    dl->AddRectFilled(r.Min, r.Max, bg.u32(), 6.0f);
    dl->AddRect(r.Min, r.Max, col::surface700.u32(), 6.0f);
    draw_text(dl, ImVec2(r.Min.x + 8.0f, r.GetCenter().y - ts.y / 2.0f), label, 11.5f, fg);
    // Tiny downward caret on the right.
    const float cx = r.Max.x - 10.0f;
    const float cy = r.GetCenter().y;
    const ImVec2 caret_mid(cx, cy + 1.5f);
    dl->AddLine(ImVec2(cx - 3.0f, cy - 1.5f), caret_mid, col::zinc500.u32(), 1.3f);
    dl->AddLine(caret_mid, ImVec2(cx + 3.0f, cy - 1.5f), col::zinc500.u32(), 1.3f);
    if (hovered) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
    std::string mode_tip = sort_mode_title(mode);
    if (reversed) mode_tip += " (reversed)";
    if (!open) tooltip(mode_tip);
    if (clicked) ImGui::OpenPopup("sort_popup");

    constexpr float kSortPopupW = 224.0f;
    if (begin_menu_popup("sort_popup", r, kSortPopupW)) {
        push_pane_style();
        const float inner_w = kSortPopupW - 24.0f;
        const char* hovered_desc = nullptr;
        vspace(4.0f);
        const auto modes = available_sort_modes(has_custom_order);
        for (SortMode m : modes) {
            if (ImGui::Selectable(std::string(sort_mode_label(m)).c_str(), false, 0, ImVec2(inner_w, 0.0f))) {
                out.mode = m;
                ImGui::CloseCurrentPopup();
            }
            if (ImGui::IsItemHovered()) {
                hovered_desc = sort_mode_title(m);
                ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
            }
        }
        vspace(6.0f);
        const ImVec2 div_p = ImGui::GetCursorScreenPos();
        ImGui::GetWindowDrawList()->AddLine(div_p, ImVec2(div_p.x + inner_w, div_p.y), col::surface700.u32());
        ImGui::Dummy(ImVec2(inner_w, 1.0f));
        vspace(6.0f);
        const char* desc = hovered_desc ? hovered_desc : sort_mode_title(mode);
        const float desc_top = ImGui::GetCursorPosY();
        ImGui::PushTextWrapPos(ImGui::GetCursorPosX() + inner_w);
        text(desc, 11.0f, col::zinc400);
        ImGui::PopTextWrapPos();
        const float used_h = ImGui::GetCursorPosY() - desc_top;
        if (used_h < 44.0f) ImGui::Dummy(ImVec2(inner_w, 44.0f - used_h));
        vspace(4.0f);
        pop_pane_style();
        end_menu_popup();
    }

    // 2. Dual-arrow reverse button (right next to mode button).
    const ImVec2 ap(r.Max.x + 4.0f, start.y);
    ImGui::SetCursorScreenPos(ap);
    const bool arrow_clicked = ImGui::InvisibleButton("##reverse", ImVec2(28.0f, 28.0f));
    const bool arrow_hovered = ImGui::IsItemHovered();
    const ImRect ar(ap, ImVec2(ap.x + 28.0f, ap.y + 28.0f));
    const Color abg = arrow_hovered ? col::surface700 : col::surface800;
    const Color active_col = arrow_hovered ? col::zinc100 : col::zinc200;
    const Color inactive_col = col::zinc500;
    dl->AddRectFilled(ar.Min, ar.Max, abg.u32(), 6.0f);
    dl->AddRect(ar.Min, ar.Max, col::surface700.u32(), 6.0f);
    const float ax = ar.GetCenter().x;
    const float ay = ar.GetCenter().y;
    constexpr float kHw = 4.0f;
    constexpr float kGap = 1.5f;
    constexpr float kH = 4.5f;
    const ImVec2 up0(ax, ay - kGap - kH);
    const ImVec2 up1(ax + kHw, ay - kGap);
    const ImVec2 up2(ax - kHw, ay - kGap);
    const ImVec2 dn0(ax, ay + kGap + kH);
    const ImVec2 dn1(ax + kHw, ay + kGap);
    const ImVec2 dn2(ax - kHw, ay + kGap);
    if (reversed) {
        dl->AddTriangleFilled(up0, up1, up2, active_col.u32());
        dl->AddTriangle(dn0, dn1, dn2, inactive_col.u32(), 1.2f);
    } else {
        dl->AddTriangle(up0, up1, up2, inactive_col.u32(), 1.2f);
        dl->AddTriangleFilled(dn0, dn1, dn2, active_col.u32());
    }
    if (arrow_hovered) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
    tooltip(reversed ? "Order: reversed \xE2\x80\x94 click for normal order" : "Order: normal \xE2\x80\x94 click to reverse");
    if (arrow_clicked) out.toggle_reversed = true;

    ImGui::PopID();
    return out;
}

std::optional<SettingsAction> settings_menu(const PulseSettingsView& pulse, bool busy, const LocalSettings& local) {
    ImGui::PushID("settings_menu");
    const bool open = ImGui::IsPopupOpen("menu");
    ImRect r;
    const ImGuiID pane_id = ImGui::GetID("pane");
    // The local choices stay usable while a settings write is in flight.
    if (trigger(ImVec2(30, 28), false, open, true, "Settings: theme, refresh, graph view and alerts", r, true)) {
        ImGui::OpenPopup("menu");
        g_panes.erase(pane_id);
    }
    std::optional<Command> cmd;
    std::optional<SettingsAction> action;
    if (begin_menu_popup("menu", r, kPaneWidth)) {
        PaneState& st = g_panes[pane_id];
        const PulseSettings& s = pulse.settings;
        const AlertSettings& a = s.alerts;
        push_pane_style();

        // Reload on top; then the lists, most used first; every checkbox
        // together; servers and remote access open dialogs, last.
        vspace(6.0f);
        if (ImGui::SmallButton("\xE2\x86\xBB Reload data")) action = act::Reload{};
        tooltip("Reload quota state from the daemon \xE2\x80\x94 use a card's menu \xE2\x86\x92 Refresh to re-poll a provider");

        // This window's own settings first (saved on this device, any link
        // may change them), then the server's (shared by every device;
        // greyed out under a read-only link).
        group("THIS DEVICE");
        if (auto t = theme_row(local.theme)) action = act::Theme{*t};
        if (auto style = card_style_row(local.card_style)) action = act::CardStyle{*style};
        if (auto v = choice("view", "Graph view", st, 1, "", kPulseViewOptions, format_pulse_view,
                            std::optional<std::int64_t>{s.view_seconds}, kViewCustom, false); v && *v)
            action = act::GraphView{**v};
        vspace(4.0f);
        if (const bool on_top = local.on_top != "off"; pane_check("Always on top", on_top, false, "Keep the window above other windows"))
            action = act::OnTop{on_top ? "off" : "always"};
        if (pane_check("Hide unavailable cards", local.hide_unavailable, false,
                       "Leave out cards with no usable window at all (otherwise they sit at the bottom, greyed out)"))
            action = act::HideUnavailable{!local.hide_unavailable};

        std::string server_heading = "SERVER \xC2\xB7 " + local.server_name;
        std::transform(server_heading.begin(), server_heading.end(), server_heading.begin(),
                       [](unsigned char ch) { return ch < 0x80 ? static_cast<char>(std::toupper(ch)) : static_cast<char>(ch); });
        group(server_heading.c_str());
        text_wrapped(local.read_only ? kReadOnlyNote : "Shared by every device that uses this server.", 10.0f,
                     local.read_only ? col::amber200 : col::zinc500);
        busy = busy || local.read_only;
        if (auto v = choice("refresh", "Refresh rate", st, 0, "", kPulseRefreshOptions, format_pulse_refresh,
                            std::optional<std::int64_t>{s.refresh_seconds}, kRefreshCustom, busy); v && *v)
            cmd = cmd::PutSettings{Json{{"refresh_seconds", **v}}};
        if (auto v = choice("alert", "Alert at", st, 2, "", kAlertThresholdOptions, pct_label,
                            std::optional<std::int64_t>{a.used_pct_threshold}, kAlertCustom, busy); v && *v)
            cmd = cmd::PutSettings{Json{{"alerts", {{"used_pct_threshold", **v}}}}};
        vspace(4.0f);
        if (pane_check("Smart quiet (5 min when idle)", s.smart_quiet, busy,
                       "Slow a card to 5-minute checks after 5 minutes without token movement, until movement or a manual Refresh."))
            cmd = cmd::PutSettings{Json{{"smart_quiet", !s.smart_quiet}}};
        if (pane_check("Alerts enabled", a.enabled, busy,
                       "Compute alerts at all. Off silences notifications; the active set still rides in /api/quota-state and the CLI JSON."))
            cmd = cmd::PutSettings{Json{{"alerts", {{"enabled", !a.enabled}}}}};
        if (pane_check("Alert when provider unavailable", a.notify_unavailable, busy,
                       "Alert when a shown provider has no usable window at all."))
            cmd = cmd::PutSettings{Json{{"alerts", {{"notify_unavailable", !a.notify_unavailable}}}}};
        if (pane_check("System notification", a.toast, busy, "Show a system notification for each new alert, on every connected device."))
            cmd = cmd::PutSettings{Json{{"alerts", {{"toast", !a.toast}}}}};

        vspace(6.0f);
        text("SERVER LOGS", 10.0f, col::zinc500);
        vspace(1.0f);
        const LogSettings& l = s.logs;
        if (pane_check("Keep a log", l.enabled, busy, "Write what the server does to dated log files in its data folder."))
            cmd = cmd::PutSettings{Json{{"logs", {{"enabled", !l.enabled}}}}};
        if (auto v = choice("logkeep", "Keep", st, 3, "", kLogKeepOptions, format_log_keep, std::optional<std::int64_t>{l.keep},
                            kLogKeepCustom, busy || !l.enabled); v && *v)
            cmd = cmd::PutSettings{Json{{"logs", {{"keep", **v}}}}};
        if (auto v = choice("loghours", "Each log", st, 4, "", kLogHoursOptions, format_log_hours, std::optional<std::int64_t>{l.hours},
                            kLogHoursCustom, busy || !l.enabled); v && *v)
            cmd = cmd::PutSettings{Json{{"logs", {{"hours", **v}}}}};

        group("");
        const std::string servers =
            local.servers.size() > 1 ? std::format("Servers ({})\xE2\x80\xA6", local.servers.size()) : std::string("Servers\xE2\x80\xA6");
        if (ImGui::SmallButton(servers.c_str())) action = act::OpenServers{};
        tooltip("Add, switch, rename or remove llmquota servers");
        if (local.access) {
            ImGui::SameLine(0, 6);
            if (ImGui::SmallButton("Remote access\xE2\x80\xA6")) action = act::OpenRemoteAccess{};
            tooltip("Let other devices use this computer: LAN, HTTPS, links and keys");
        }
        vspace(6.0f);
        for (const std::string& line : local.footer) text(line, 10.0f, col::zinc600);
        vspace(4.0f);
        ImGui::Dummy(ImVec2(0, 0));
        const bool ok = ok_button(kPaneWidth - 24.0f);
        vspace(8.0f);
        pop_pane_style();
        if (ok) ImGui::CloseCurrentPopup();
        if (cmd && !action) action = std::move(*cmd);
        // Picks apply at once and keep the pane open, like the card's ☰.
        end_menu_popup();
    }
    ImGui::PopID();
    return action;
}

std::optional<CardMenuAction> card_menu(std::string_view provider, const std::optional<std::string>& account,
                                        const CardSpec* card, const PulseSettingsView& pulse, bool busy, bool read_only) {
    const bool open = ImGui::IsPopupOpen("menu");
    ImRect r;
    const ImGuiID pane_id = ImGui::GetID("pane");
    if (trigger(ImVec2(24, 22), busy, open, false, "Card options", r)) {
        ImGui::OpenPopup("menu");
        g_panes.erase(pane_id);
    }
    std::optional<Command> cmd;
    std::optional<act::CardView> view;
    if (!begin_menu_popup("menu", r, kPaneWidth)) return std::nullopt;
    const bool server_busy = busy || read_only;
    PaneState& st = g_panes[pane_id];

    const std::string id(provider);
    const CardRefreshState refresh = card_refresh_state(provider, pulse);
    const auto view_override = card_override(pulse.settings.card_views, provider);
    const auto alert_override = card_override(pulse.settings.alerts.cards, provider);
    const std::string alias_now = pulse.settings.alias(provider, account).value_or("");
    bool close = false;

    push_pane_style();
    ImGui::PushItemWidth(-12.0f);
    {
        if (!st.alias_loaded) {
            std::snprintf(st.alias.data(), st.alias.size(), "%s", alias_now.substr(0, 40).c_str());
            st.alias_loaded = true;
        }
        const std::string hint = account ? *account : (card ? card->label : id);
        row_label("Name");
        ImGui::BeginDisabled(server_busy);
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
        if (auto v = choice("refresh", "Refresh rate", st, 0,
                            std::format("Default ({})", format_pulse_refresh(refresh.global)), kPulseRefreshOptions,
                            format_pulse_refresh, refresh.override_seconds, kRefreshCustom, server_busy))
            cmd = cmd::PutSettings{card_refresh_patch(provider, *v)};
        if (refresh.quiet) {
            vspace(2.0f);
            ImGui::SetCursorPosX(ImGui::GetCursorPosX() + kLabelW);
            text("Quiet: every " + format_pulse_refresh(refresh.effective) + " for now", 10.0f, col::zinc500);
        }
        if (auto v = choice("view", "Graph view", st, 1, std::format("Default ({})", format_pulse_view(pulse.settings.view_seconds)),
                            kPulseViewOptions, format_pulse_view, view_override, kViewCustom, false))
            view = act::CardView{id, *v};
        if (auto v = choice("alert", "Alert at", st, 2, std::format("Default ({}%)", pulse.settings.alerts.used_pct_threshold),
                            kAlertThresholdOptions, pct_label, alert_override, kAlertCustom, server_busy))
            cmd = cmd::PutSettings{card_alert_patch(provider, *v)};
        ImGui::PopItemWidth();

        if (read_only) {
            vspace(6.0f);
            text_wrapped("Read-only link: only Graph view, which is this device's, can change here.", 10.0f, col::amber200);
        }
        vspace(10.0f);
        ImGui::BeginDisabled(server_busy);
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
        if (ok_button(kPaneWidth - 24.0f)) close = true;
        vspace(8.0f);
    }
    ImGui::PopItemWidth();
    pop_pane_style();

    if (close) {
        ImGui::CloseCurrentPopup();
        g_panes.erase(pane_id);
    }
    end_menu_popup();
    if (cmd) return CardMenuAction{std::move(*cmd)};
    if (view) return CardMenuAction{std::move(*view)};
    return std::nullopt;
}

}  // namespace lq::ui
