#include "ui/widgets.hpp"

#include <algorithm>
#include <cmath>
#include <numbers>
#include <vector>

#include "core/service.hpp"

namespace lq::ui {

namespace {
std::vector<float> g_right_edges;

struct TextColor {
    explicit TextColor(Color c) { ImGui::PushStyleColor(ImGuiCol_Text, c.vec4()); }
    ~TextColor() { ImGui::PopStyleColor(); }
};
}  // namespace

ImVec2 text_size(std::string_view s, float size, Face face) {
    FontScope f(face, size);
    return ImGui::CalcTextSize(s.data(), s.data() + s.size());
}

void text(std::string_view s, float size, Color color, Face face) {
    FontScope f(face, size);
    TextColor c(color);
    ImGui::TextUnformatted(s.data(), s.data() + s.size());
}

float right_edge() {
    if (!g_right_edges.empty()) return g_right_edges.back();
    return ImGui::GetCursorScreenPos().x + ImGui::GetContentRegionAvail().x;
}

float avail_width() { return std::max(0.0f, right_edge() - ImGui::GetCursorScreenPos().x); }

RightEdge::RightEdge(float screen_x) { g_right_edges.push_back(screen_x); }
RightEdge::~RightEdge() { g_right_edges.pop_back(); }

void text_wrapped(std::string_view s, float size, Color color, Face face) {
    FontScope f(face, size);
    TextColor c(color);
    const float local = right_edge() - ImGui::GetWindowPos().x + ImGui::GetScrollX();
    ImGui::PushTextWrapPos(local);
    ImGui::TextUnformatted(s.data(), s.data() + s.size());
    ImGui::PopTextWrapPos();
}

void text_truncated(std::string_view s, float size, Color color, float max_w, Face face) {
    const float avail = max_w > 0.0f ? std::min(max_w, avail_width()) : avail_width();
    FontScope f(face, size);
    TextColor c(color);
    const ImVec2 sz = ImGui::CalcTextSize(s.data(), s.data() + s.size());
    if (sz.x <= avail) {
        ImGui::TextUnformatted(s.data(), s.data() + s.size());
        return;
    }
    const ImVec2 p = ImGui::GetCursorScreenPos();
    const ImRect bb(p, ImVec2(p.x + std::max(avail, 1.0f), p.y + sz.y));
    ImGui::ItemSize(bb.GetSize());
    if (!ImGui::ItemAdd(bb, 0)) return;
    ImGui::RenderTextEllipsis(ImGui::GetWindowDrawList(), bb.Min, bb.Max, bb.Max.x, s.data(), s.data() + s.size(), &sz);
}

void draw_text(ImDrawList* dl, ImVec2 pos, std::string_view s, float size, Color color, Face face) {
    dl->AddText(font(face), font_size(face, size), pos, color.u32(), s.data(), s.data() + s.size());
}

void draw_text_clipped(ImDrawList* dl, ImRect box, std::string_view s, float size, Color color, Face face, float align_x) {
    const ImVec2 sz = text_size(s, size, face);
    const float x = box.Min.x + std::max(0.0f, (box.GetWidth() - sz.x) * align_x);
    const ImVec2 pos(x, box.Min.y + (box.GetHeight() - sz.y) * 0.5f);
    if (sz.x <= box.GetWidth() + 0.5f) {
        draw_text(dl, pos, s, size, color, face);
        return;
    }
    FontScope f(face, size);
    TextColor c(color);
    ImGui::RenderTextEllipsis(dl, ImVec2(box.Min.x, pos.y), ImVec2(box.Max.x, pos.y + sz.y), box.Max.x, s.data(),
                              s.data() + s.size(), &sz);
}

void tooltip(std::string_view s) {
    if (s.empty() || !ImGui::IsItemHovered(ImGuiHoveredFlags_ForTooltip)) return;
    FontScope f(Face::Regular, 12.0f);
    if (ImGui::BeginTooltip()) {
        ImGui::PushTextWrapPos(ImGui::GetFontSize() * 30.0f);
        ImGui::TextUnformatted(s.data(), s.data() + s.size());
        ImGui::PopTextWrapPos();
        ImGui::EndTooltip();
    }
}

void hand_cursor() {
    if (ImGui::IsItemHovered()) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
}

ImVec2 segs_size(std::initializer_list<Seg> list, float gap) {
    ImVec2 total(0, 0);
    bool first = true;
    for (const Seg& s : list) {
        const ImVec2 sz = text_size(s.text, s.size, s.face);
        total.x += sz.x + (first ? 0.0f : gap);
        total.y = std::max(total.y, sz.y);
        first = false;
    }
    return total;
}

void segs(std::initializer_list<Seg> list, VAlign align, float gap) {
    const float h = segs_size(list, gap).y;
    const float y0 = ImGui::GetCursorPosY();
    bool first = true;
    for (const Seg& s : list) {
        if (s.text.empty()) continue;
        if (!first) ImGui::SameLine(0.0f, gap);
        const float sh = text_size(s.text, s.size, s.face).y;
        const float off = align == VAlign::Top ? 0.0f : align == VAlign::Center ? (h - sh) * 0.5f : h - sh;
        ImGui::SetCursorPosY(y0 + std::floor(off));
        text(s.text, s.size, s.color, s.face);
        if (!s.tip.empty()) tooltip(s.tip);
        first = false;
    }
}

void split_row(ImVec2 left_size, ImVec2 right_size, VAlign align, const std::function<void()>& left,
               const std::function<void(bool wrapped)>& right) {
    if (left_size.x + 8.0f + right_size.x <= avail_width()) {
        const float h = std::max(left_size.y, right_size.y);
        auto off = [&](float sh) {
            return align == VAlign::Top ? 0.0f : align == VAlign::Center ? (h - sh) * 0.5f : h - sh;
        };
        const ImVec2 start = ImGui::GetCursorScreenPos();
        const float edge = right_edge();
        ImGui::SetCursorScreenPos(ImVec2(start.x, start.y + std::floor(off(left_size.y))));
        ImGui::BeginGroup();
        left();
        ImGui::EndGroup();
        ImGui::SameLine(0.0f, 0.0f);
        ImGui::SetCursorScreenPos(ImVec2(edge - right_size.x, start.y + std::floor(off(right_size.y))));
        ImGui::BeginGroup();
        right(false);
        ImGui::EndGroup();
    } else {
        ImGui::BeginGroup();
        left();
        ImGui::EndGroup();
        ImGui::BeginGroup();
        right(true);
        ImGui::EndGroup();
    }
}

void Flow::next(float width) {
    if (!first_) {
        ImGui::SameLine(0.0f, gap_);
        if (ImGui::GetCursorScreenPos().x + width > right_edge() + 0.5f) ImGui::NewLine();
    }
    first_ = false;
}

bool chip(const char* id, Color bg, Color border, ImVec2 pad, const std::function<void()>& body, bool clickable) {
    ImDrawList* dl = ImGui::GetWindowDrawList();
    ImDrawListSplitter splitter;
    splitter.Split(dl, 2);
    splitter.SetCurrentChannel(dl, 1);
    const ImVec2 p0 = ImGui::GetCursorScreenPos();
    ImGui::PushID(id);
    ImGui::BeginGroup();
    ImGui::SetCursorScreenPos(ImVec2(p0.x + pad.x, p0.y + pad.y));
    ImGui::BeginGroup();
    {
        const ImVec2 spacing = ImGui::GetStyle().ItemSpacing;
        ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(4.0f, spacing.y));
        body();
        ImGui::PopStyleVar();
    }
    ImGui::EndGroup();
    const ImVec2 inner_max = ImGui::GetItemRectMax();
    const ImRect r(p0, ImVec2(inner_max.x + pad.x, inner_max.y + pad.y));
    ImGui::SetCursorScreenPos(p0);
    bool clicked = false;
    bool hovered = false;
    if (clickable) {
        clicked = ImGui::InvisibleButton("##chip", r.GetSize());
        hovered = ImGui::IsItemHovered();
        if (hovered) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
    } else {
        ImGui::Dummy(r.GetSize());
    }
    ImGui::EndGroup();
    ImGui::PopID();
    splitter.SetCurrentChannel(dl, 0);
    const float k = hovered ? 1.25f : 1.0f;
    dl->AddRectFilled(r.Min, r.Max, brighten(bg, k).u32(), 6.0f);
    dl->AddRect(r.Min, r.Max, brighten(border, k).u32(), 6.0f);
    splitter.Merge(dl);
    return clicked;
}

bool text_chip(const char* id, std::string_view label, float size, Color bg, Color border, Color fg, Face face,
               ImVec2 pad, bool clickable) {
    return chip(id, bg, border, pad, [&] { text(label, size, fg, face); }, clickable);
}

void provider_chip(const char* id, std::string_view label, std::string_view palette,
                   const std::optional<std::string>& url, const std::optional<std::string>& notes, bool small) {
    const PaletteChipStyle st = palette_chip_style(palette);
    const bool link = url && !url->empty();
    const bool clicked = text_chip(id, label, small ? 10.0f : 12.0f, from(st.bg), from(st.border), from(st.text),
                                   Face::Bold, small ? ImVec2(6, 1) : ImVec2(8, 2), link);
    if (link) {
        const std::string host = host_of(url);
        tooltip(host.empty() ? std::string("Open ") + std::string(label) + " console in a new tab"
                             : std::string("Open ") + std::string(label) + " \xE2\x80\x94 " + host);
        if (clicked) open_url_detached(*url);
    } else if (notes && notes->find_first_not_of(" \t\r\n") != std::string::npos) {
        tooltip(*notes);
    }
}

bool text_button(const char* id, std::string_view label, bool active, bool enabled, float rounding, ImVec2 pad,
                 std::string_view tip, float size) {
    const Color bg = active ? col::surface700 : col::surface800;
    const Color fg = active ? col::zinc100 : col::zinc400;
    ImGui::PushStyleColor(ImGuiCol_Button, bg.vec4());
    ImGui::PushStyleColor(ImGuiCol_ButtonHovered, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_ButtonActive, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_Border, col::surface700.vec4());
    ImGui::PushStyleColor(ImGuiCol_Text, fg.vec4());
    ImGui::PushStyleVar(ImGuiStyleVar_FrameRounding, rounding);
    ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, pad);
    ImGui::PushStyleVar(ImGuiStyleVar_FrameBorderSize, 1.0f);
    ImGui::BeginDisabled(!enabled);
    bool clicked;
    {
        FontScope f(Face::Regular, size);
        ImGui::PushID(id);
        clicked = ImGui::Button(std::string(label).c_str());
        ImGui::PopID();
    }
    ImGui::EndDisabled();
    ImGui::PopStyleVar(3);
    ImGui::PopStyleColor(5);
    if (enabled) hand_cursor();
    tooltip(tip);
    return clicked;
}

bool icon_button(const char* id, bool active, bool enabled, std::string_view tip,
                 const std::function<void(ImDrawList*, ImRect, ImU32)>& icon) {
    ImGui::PushID(id);
    const ImVec2 p = ImGui::GetCursorScreenPos();
    ImGui::BeginDisabled(!enabled);
    const bool clicked = ImGui::InvisibleButton("##icon", ImVec2(28, 28));
    ImGui::EndDisabled();
    const bool hovered = enabled && ImGui::IsItemHovered();
    ImGui::PopID();
    const ImRect r(p, ImVec2(p.x + 28, p.y + 28));
    Color bg = active ? col::sky400.with_alpha(26) : col::surface800;
    const Color border = active ? col::sky400.with_alpha(128) : col::surface700;
    Color fg = active ? col::sky200 : col::zinc300;
    if (!enabled) {
        bg = bg.with_alpha(static_cast<std::uint8_t>(bg.a / 2));
        fg = fg.with_alpha(128);
    } else if (hovered) {
        bg = active ? col::sky400.with_alpha(51) : col::surface700;
        if (!active) fg = col::zinc100;
    }
    ImDrawList* dl = ImGui::GetWindowDrawList();
    dl->AddRectFilled(r.Min, r.Max, bg.u32(), 6.0f);
    dl->AddRect(r.Min, r.Max, border.u32(), 6.0f);
    const ImVec2 c = r.GetCenter();
    icon(dl, ImRect(ImVec2(c.x - 7, c.y - 7), ImVec2(c.x + 7, c.y + 7)), fg.u32());
    if (hovered) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
    tooltip(tip);
    return clicked && enabled;
}

void draw_status_icon(ImDrawList* dl, StatusMeta::Icon icon, ImVec2 c, float size, Color accent) {
    const float r = size * 0.42f;
    switch (icon) {
        case StatusMeta::Icon::Dot:
            dl->AddCircleFilled(c, r, accent.u32());
            break;
        case StatusMeta::Icon::Square:
            dl->AddRectFilled(ImVec2(c.x - r, c.y - r), ImVec2(c.x + r, c.y + r), accent.u32(), 1.0f);
            break;
        case StatusMeta::Icon::Coin:
            dl->AddCircleFilled(c, r, accent.with_alpha(110).u32());
            dl->AddCircle(c, r, accent.u32(), 0, 1.2f);
            dl->AddCircle(c, r * 0.5f, accent.u32(), 0, 1.0f);
            break;
        case StatusMeta::Icon::Warning: {
            const ImVec2 a(c.x, c.y - r), b(c.x + r, c.y + r * 0.8f), d(c.x - r, c.y + r * 0.8f);
            dl->AddTriangleFilled(a, b, d, accent.u32());
            dl->AddLine(ImVec2(c.x, c.y - r * 0.35f), ImVec2(c.x, c.y + r * 0.25f), col::surface900.u32(), 1.4f);
            dl->AddCircleFilled(ImVec2(c.x, c.y + r * 0.52f), 0.9f, col::surface900.u32());
            break;
        }
        case StatusMeta::Icon::Info:
            dl->AddCircleFilled(c, r, accent.u32());
            dl->AddLine(ImVec2(c.x, c.y - r * 0.1f), ImVec2(c.x, c.y + r * 0.55f), col::surface900.u32(), 1.4f);
            dl->AddCircleFilled(ImVec2(c.x, c.y - r * 0.45f), 0.9f, col::surface900.u32());
            break;
        case StatusMeta::Icon::Bolt: {
            const ImVec2 pts[] = {{c.x + r * 0.25f, c.y - r},        {c.x - r * 0.6f, c.y + r * 0.15f},
                                  {c.x - r * 0.05f, c.y + r * 0.15f}, {c.x - r * 0.25f, c.y + r},
                                  {c.x + r * 0.6f, c.y - r * 0.15f},  {c.x + r * 0.05f, c.y - r * 0.15f}};
            dl->AddConcavePolyFilled(pts, 6, accent.u32());
            break;
        }
    }
}

namespace {
ImVec2 cubic(ImVec2 p0, ImVec2 p1, ImVec2 p2, ImVec2 p3, float t) {
    const float u = 1.0f - t;
    return {u * u * u * p0.x + 3 * u * u * t * p1.x + 3 * u * t * t * p2.x + t * t * t * p3.x,
            u * u * u * p0.y + 3 * u * u * t * p1.y + 3 * u * t * t * p2.y + t * t * t * p3.y};
}
}  // namespace

void draw_threadbull_logo(ImDrawList* dl, ImRect r) {
    const float s = r.GetWidth() / 24.0f;
    auto map = [&](float x, float y) { return ImVec2(r.Min.x + x * s, r.Min.y + y * s); };
    const float w = 2.2f * s;
    const ImU32 mid = col::accent400.with_alpha(140).u32();
    dl->AddLine(map(3, 12), map(21, 12), mid, w);
    dl->AddCircleFilled(map(3, 12), w * 0.5f, mid);
    dl->AddCircleFilled(map(21, 12), w * 0.5f, mid);
    std::vector<ImVec2> pts;
    for (int i = 0; i <= 20; ++i) pts.push_back(cubic(map(3, 7), map(8, 7), map(9, 17), map(14, 17), i / 20.0f));
    for (int i = 1; i <= 12; ++i) pts.push_back(cubic(map(14, 17), map(17, 17), map(18, 14), map(21, 14), i / 12.0f));
    const ImU32 c = col::accent400.u32();
    dl->AddPolyline(pts.data(), static_cast<int>(pts.size()), c, w);
    dl->AddCircleFilled(pts.front(), w * 0.5f, c);
    dl->AddCircleFilled(pts.back(), w * 0.5f, c);
}

void draw_layout_icon(ImDrawList* dl, ImRect r, bool expand, ImU32 color) {
    const float s = r.GetWidth() / 24.0f;
    auto p = [&](float x, float y) { return ImVec2(r.Min.x + x * s, r.Min.y + y * s); };
    const float t = 2.0f * s;
    if (expand) {
        const ImVec2 a[] = {p(15, 3), p(21, 3), p(21, 9)}, b[] = {p(9, 21), p(3, 21), p(3, 15)};
        for (const ImVec2* q : {a, b}) {
            dl->AddLine(q[0], q[1], color, t);
            dl->AddLine(q[1], q[2], color, t);
        }
        dl->AddLine(p(21, 3), p(14, 10), color, t);
        dl->AddLine(p(3, 21), p(10, 14), color, t);
    } else {
        const ImVec2 a[] = {p(14, 4), p(14, 10), p(20, 10)}, b[] = {p(4, 14), p(10, 14), p(10, 20)};
        for (const ImVec2* q : {a, b}) {
            dl->AddLine(q[0], q[1], color, t);
            dl->AddLine(q[1], q[2], color, t);
        }
        dl->AddLine(p(14, 10), p(21, 3), color, t);
        dl->AddLine(p(10, 14), p(3, 21), color, t);
    }
}

void draw_gear_icon(ImDrawList* dl, ImRect r, ImU32 color) {
    const ImVec2 c = r.GetCenter();
    const float k = r.GetWidth() / 14.0f;
    dl->AddCircle(c, 3.2f * k, color, 0, 1.6f * k);
    for (int i = 0; i < 8; ++i) {
        const float a = static_cast<float>(i) * 0.7853982f;
        const ImVec2 d(std::cos(a), std::sin(a));
        dl->AddLine(ImVec2(c.x + d.x * 4.8f * k, c.y + d.y * 4.8f * k), ImVec2(c.x + d.x * 6.6f * k, c.y + d.y * 6.6f * k), color,
                    2.0f * k);
    }
}

void draw_menu_icon(ImDrawList* dl, ImRect r, ImU32 color) {
    const float w = r.GetWidth();
    for (int i = 0; i < 3; ++i) {
        const float y = std::round(r.Min.y + r.GetHeight() * (0.25f + 0.25f * i)) + 0.5f;
        dl->AddLine(ImVec2(r.Min.x + w * 0.15f, y), ImVec2(r.Max.x - w * 0.15f, y), color, 1.5f);
    }
}

namespace {
double g_frame_request = -1.0;
}  // namespace

void request_frame_after(double seconds) {
    if (g_frame_request < 0.0 || seconds < g_frame_request) g_frame_request = std::max(0.0, seconds);
}

double take_frame_request(double default_seconds) {
    const double s = g_frame_request < 0.0 ? default_seconds : std::min(default_seconds, g_frame_request);
    g_frame_request = -1.0;
    return s;
}

void hline(Color color, float thickness) {
    const ImVec2 p = ImGui::GetCursorScreenPos();
    const float x1 = right_edge();
    ImGui::GetWindowDrawList()->AddLine(ImVec2(p.x, p.y), ImVec2(x1, p.y), color.u32(), thickness);
    ImGui::Dummy(ImVec2(std::max(1.0f, x1 - p.x), thickness));
}

void vspace(float h) {
    if (h > 0) ImGui::Dummy(ImVec2(0.0f, h));
}

Panel::Panel(float width, Color fill, Color border, float rounding, ImVec2 padding, float min_height)
    : start_(ImGui::GetCursorScreenPos()),
      width_(width),
      inner_w_(std::max(1.0f, width - 2.0f * padding.x)),
      rounding_(rounding),
      min_h_(min_height),
      pad_(padding),
      fill_(fill),
      border_(border) {
    ImDrawList* dl = ImGui::GetWindowDrawList();
    splitter_.Split(dl, 2);
    splitter_.SetCurrentChannel(dl, 1);
    ImGui::BeginGroup();
    ImGui::SetCursorScreenPos(ImVec2(start_.x + pad_.x, start_.y + pad_.y));
    ImGui::BeginGroup();
    g_right_edges.push_back(start_.x + width_ - pad_.x);
}

Panel::~Panel() {
    g_right_edges.pop_back();
    ImGui::EndGroup();
    const float inner_h = std::max(ImGui::GetItemRectSize().y, min_h_);
    const ImVec2 size(width_, inner_h + 2.0f * pad_.y);
    ImGui::SetCursorScreenPos(start_);
    ImGui::Dummy(size);
    ImGui::EndGroup();
    ImDrawList* dl = ImGui::GetWindowDrawList();
    splitter_.SetCurrentChannel(dl, 0);
    const ImVec2 end(start_.x + size.x, start_.y + size.y);
    dl->AddRectFilled(start_, end, fill_.u32(), rounding_);
    if (border_.a > 0) dl->AddRect(start_, end, border_.u32(), rounding_);
    splitter_.Merge(dl);
}

}  // namespace lq::ui
