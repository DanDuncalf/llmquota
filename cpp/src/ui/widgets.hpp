// Drawing helpers shared by the dashboard: text runs, chips, panels and the
// hand-drawn icons. Each draws at the ImGui cursor and adds an item, so
// IsItemHovered()/tooltip() work on it afterwards.
#pragma once

#include <functional>
#include <initializer_list>
#include <optional>
#include <string>
#include <string_view>

#include <imgui.h>
#include <imgui_internal.h>

#include "core/model.hpp"
#include "ui/fonts.hpp"
#include "ui/theme.hpp"

namespace lq::ui {

ImVec2 text_size(std::string_view s, float size, Face face = Face::Regular);
void text(std::string_view s, float size, Color color, Face face = Face::Regular);
void text_wrapped(std::string_view s, float size, Color color, Face face = Face::Regular);
// One line, cut with an ellipsis at max_w (the remaining width when <= 0).
void text_truncated(std::string_view s, float size, Color color, float max_w = 0.0f, Face face = Face::Regular);
// Text drawn into the window's draw list without adding an item.
void draw_text(ImDrawList* dl, ImVec2 pos, std::string_view s, float size, Color color, Face face = Face::Regular);
void draw_text_clipped(ImDrawList* dl, ImRect box, std::string_view s, float size, Color color, Face face,
                       float align_x = 0.0f);

void tooltip(std::string_view s);  // for the last item, after the hover delay
void hand_cursor();                // when the last item is hovered

struct Seg {
    std::string text;
    float size = 12.0f;
    Color color = col::zinc300;
    Face face = Face::Regular;
    std::string tip = {};
};
enum class VAlign { Top, Center, Bottom };
ImVec2 segs_size(std::initializer_list<Seg> segs, float gap = 0.0f);
// Draw segments on one line, aligned to the tallest.
void segs(std::initializer_list<Seg> segs, VAlign align = VAlign::Bottom, float gap = 0.0f);

// Layout width: a Panel narrows it; otherwise the window's content region.
float right_edge();
float avail_width();
class RightEdge {
public:
    explicit RightEdge(float screen_x);
    ~RightEdge();
};

// A row with a left part and a right-aligned right part, wrapped onto two
// lines when both do not fit (egui's draw_split_row).
void split_row(ImVec2 left_size, ImVec2 right_size, VAlign align, const std::function<void()>& left,
               const std::function<void(bool wrapped)>& right);

// Left-to-right flow that wraps to a new line when the next item does not fit.
class Flow {
public:
    explicit Flow(float gap) : gap_(gap) {}
    void next(float width);  // call before drawing an item `width` wide
private:
    float gap_;
    bool first_ = true;
};

// Rounded chip around content drawn by `body`; returns true when clicked.
bool chip(const char* id, Color bg, Color border, ImVec2 pad, const std::function<void()>& body, bool clickable = false);
// Simple text chip.
bool text_chip(const char* id, std::string_view label, float size, Color bg, Color border, Color fg,
               Face face = Face::Regular, ImVec2 pad = {8, 2}, bool clickable = false);
// A provider's palette chip; clicking opens its console URL.
void provider_chip(const char* id, std::string_view label, std::string_view palette,
                   const std::optional<std::string>& url, const std::optional<std::string>& notes, bool small);

bool text_button(const char* id, std::string_view label, bool active, bool enabled, float rounding, ImVec2 pad,
                 std::string_view tip, float size = 12.0f);
// 28x28 square button with a drawn icon.
bool icon_button(const char* id, bool active, bool enabled, std::string_view tip,
                 const std::function<void(ImDrawList*, ImRect, ImU32)>& icon);

void draw_status_icon(ImDrawList* dl, StatusMeta::Icon icon, ImVec2 center, float size, Color accent);
void draw_threadbull_logo(ImDrawList* dl, ImRect r, float loop = 0.0f, float wave = 0.0f);
// Expand (list -> cards: arrows out) or collapse (cards -> list: arrows in).
void draw_layout_icon(ImDrawList* dl, ImRect r, bool expand, ImU32 color);
void draw_settings_icon(ImDrawList* dl, ImRect r, ImU32 color, ImU32 knob_fill);
void draw_theme_icon(ImDrawList* dl, ImRect r, ImU32 color);
void draw_monitor_icon(ImDrawList* dl, ImRect r, ImU32 color);
void draw_sun_icon(ImDrawList* dl, ImRect r, ImU32 color);
void draw_moon_icon(ImDrawList* dl, ImRect r, ImU32 color);
void draw_menu_icon(ImDrawList* dl, ImRect r, ImU32 color);

// Ask the main loop for another frame within `seconds` (animations, timers).
void request_frame_after(double seconds);
double take_frame_request(double default_seconds);

void hline(Color color, float thickness = 1.0f);
void vspace(float h);

// A filled, rounded frame around its content (egui::Frame). Content width is
// fixed; height follows the content.
class Panel {
public:
    Panel(float width, Color fill, Color border, float rounding, ImVec2 padding, float min_height = 0.0f);
    ~Panel();
    Panel(const Panel&) = delete;
    Panel& operator=(const Panel&) = delete;
    float inner_width() const { return inner_w_; }

private:
    ImDrawListSplitter splitter_;
    ImVec2 start_;
    float width_, inner_w_, rounding_, min_h_;
    ImVec2 pad_;
    Color fill_, border_;
};

}  // namespace lq::ui
