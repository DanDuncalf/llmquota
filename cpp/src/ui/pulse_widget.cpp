#include "ui/pulse_widget.hpp"

#include <cmath>
#include <format>
#include <unordered_map>

#include "core/layout.hpp"
#include "ui/widgets.hpp"

namespace lq::ui {

namespace {
constexpr float kSparkW = 72.0f, kSparkH = 20.0f;
constexpr float kPad = 12.0f;
constexpr float kSvgW = 262.0f, kSvgH = 112.0f;
constexpr float kChartTop = 4.0f, kChartH = 90.0f, kAxisLeft = 32.0f;
constexpr float kChartW = kSvgW - kAxisLeft - 2.0f;
constexpr float kChartBottom = kChartTop + kChartH;

struct PopupState {
    HoverState hover;
    std::optional<ImRect> rect;
};
// One pointer, one active graph popup. States are per ImGui context so the
// main window and the hover-card window never share hover/rect state.
std::unordered_map<ImGuiContext*, std::unordered_map<ImGuiID, PopupState>> g_states;
std::pair<ImGuiContext*, ImGuiID> g_active{nullptr, 0};
bool g_has_active = false;

void close_other_popups(ImGuiContext* keep_ctx, ImGuiID keep_id) {
    for (auto& [ctx, map] : g_states) {
        for (auto& [id, ps] : map) {
            if (ctx == keep_ctx && id == keep_id) continue;
            ps.hover.open = false;
            ps.hover.close_at.reset();
            ps.rect.reset();
        }
    }
}

void close_all_popups() {
    close_other_popups(nullptr, 0);
    g_has_active = false;
}

void paint_stacked_bars(ImDrawList* dl, ImRect r, const PulseView& view, float gap_ratio) {
    const float n = static_cast<float>(std::max<std::size_t>(view.buckets.size(), 1));
    const float unit = r.GetWidth() / n;
    const float bar_w = std::max(unit * (1.0f - gap_ratio), 0.35f);
    const float h = r.GetHeight();
    const float scale = view.peak > 0.0 ? h / static_cast<float>(view.peak) : 0.0f;
    const float min_segment = h < 30.0f ? 1.5f : 2.5f;
    for (std::size_t i = 0; i < view.buckets.size(); ++i) {
        const PulseBucketStat& b = view.buckets[i];
        if (!std::isfinite(b.total) || b.total <= 0.0) continue;
        const float x = r.Min.x + static_cast<float>(i) * unit + (unit - bar_w) / 2.0f;
        const float bar_h = std::min(h, static_cast<float>(b.total) * scale);
        const auto hs = bar_segment_heights(b.output, b.uncached, b.cached, bar_h, min_segment);
        float y = r.Max.y;
        for (std::size_t k = 0; k < kPulseStackSpecs.size(); ++k) {
            if (hs[k] <= 0.0f) continue;
            dl->AddRectFilled(ImVec2(x, y - hs[k]), ImVec2(x + bar_w, y), from(kPulseStackSpecs[k].rgb).u32());
            y -= hs[k];
        }
    }
}

void draw_chart(const PulseView& view, std::int64_t range_seconds) {
    const ImVec2 o = ImGui::GetCursorScreenPos();
    ImGui::Dummy(ImVec2(kSvgW, kSvgH));
    ImDrawList* dl = ImGui::GetWindowDrawList();
    const ImRect chart(ImVec2(o.x + kAxisLeft, o.y + kChartTop), ImVec2(o.x + kAxisLeft + kChartW, o.y + kChartBottom));
    dl->AddRectFilled(chart.Min, chart.Max, col::surface900.u32(), 2.0f);
    if (view.peak > 0.0) {
        for (float frac : {0.0f, 0.25f, 0.5f, 0.75f, 1.0f}) {
            const float y = o.y + kChartBottom - frac * kChartH;
            if (frac > 0.0f) dl->AddLine(ImVec2(chart.Min.x, y), ImVec2(chart.Max.x, y), col::grid800.u32(), 0.75f);
            dl->AddLine(ImVec2(chart.Min.x - 3, y), ImVec2(chart.Min.x, y), col::zinc600.u32(), 0.75f);
            const std::string label = fmt_axis_tick(view.peak_tok_per_sec * frac, view.peak_tok_per_sec);
            const ImVec2 sz = text_size(label, 7.5f);
            draw_text(dl, ImVec2(chart.Min.x - 5 - sz.x, y - sz.y / 2), label, 7.5f, col::zinc400);
        }
        const ImVec2 sz = text_size("tok/s", 7.0f);
        draw_text(dl, ImVec2(o.x + 1, o.y + kChartBottom - sz.y / 2), "tok/s", 7.0f, col::zinc500);
    }
    for (const AxisTick& t : x_axis_ticks(range_seconds)) {
        const float x = chart.Min.x + t.frac * kChartW;
        if (t.frac > 0.0f && t.frac < 1.0f) dl->AddLine(ImVec2(x, chart.Min.y), ImVec2(x, chart.Max.y), col::grid800.u32(), 0.75f);
        dl->AddLine(ImVec2(x, chart.Max.y), ImVec2(x, chart.Max.y + 2), col::zinc600.u32(), 0.75f);
        const ImVec2 sz = text_size(t.label, 8.0f);
        const float lx = t.anchor == TickAnchor::Start ? x : t.anchor == TickAnchor::End ? x - sz.x : x - sz.x / 2;
        draw_text(dl, ImVec2(lx, o.y + kSvgH - 1 - sz.y), t.label, 8.0f, col::zinc500);
    }
    paint_stacked_bars(dl, chart, view, 0.18f);
    dl->AddRect(chart.Min, chart.Max, col::surface700.u32(), 2.0f, 1.0f);
    dl->AddLine(ImVec2(chart.Min.x, chart.Max.y), ImVec2(chart.Max.x, chart.Max.y), col::zinc700.u32(), 0.75f);
}

void popup_contents(const PulseView& view, std::int64_t range_seconds, const std::string& note,
                    const std::map<std::string, std::string>& labels) {
    const std::string span_label = format_pulse_view(range_seconds);
    const std::string span_short = format_pulse_span(range_seconds);
    const std::string head_left = "Tokens / s \xC2\xB7 last " + span_label;
    const std::string peak = fmt_rate(view.peak_tok_per_sec);
    split_row(text_size(head_left, 10.0f), segs_size({{"peak ", 10}, {peak, 10, {}, Face::Mono}, {" \xC2\xB7 \xE2\x88\x9A split", 10}}),
              VAlign::Center, [&] { text(head_left, 10.0f, col::zinc400); },
              [&](bool) {
                  segs({{"peak ", 10, col::zinc500}, {peak, 10, col::zinc300, Face::Mono},
                        {" \xC2\xB7 \xE2\x88\x9A split", 10, col::zinc600}});
              });
    vspace(6);
    draw_chart(view, range_seconds);
    vspace(8);

    const float col_w = (kSvgW - 12.0f) / 3.0f;
    const ImVec2 legend_start = ImGui::GetCursorScreenPos();
    float bottom = legend_start.y;
    for (std::size_t i = 0; i < kPulseStackSpecs.size(); ++i) {
        const auto& spec = kPulseStackSpecs[i];
        const double part = i == 0 ? view.totals.output : i == 1 ? view.totals.uncached : view.totals.cached;
        const long long pct = view.totals.total > 0.0 ? std::llround(part / view.totals.total * 100.0) : 0;
        const float x = legend_start.x + static_cast<float>(i) * (col_w + 6.0f);
        ImGui::SetCursorScreenPos(ImVec2(x, legend_start.y));
        ImGui::BeginGroup();
        const ImVec2 p = ImGui::GetCursorScreenPos();
        ImGui::GetWindowDrawList()->AddRectFilled(ImVec2(p.x, p.y + 3), ImVec2(p.x + 8, p.y + 11), from(spec.rgb).u32(), 2.0f);
        ImGui::SetCursorScreenPos(ImVec2(p.x + 12, p.y));
        text_truncated(spec.label, 10.0f, col::zinc400, col_w - 12.0f);
        ImGui::SetCursorScreenPos(ImVec2(p.x + 12, ImGui::GetCursorScreenPos().y));
        segs({{fmt_tokens(part), 10, col::zinc200, Face::Mono}, {std::format(" {}%", pct), 10, col::zinc600}});
        ImGui::EndGroup();
        bottom = std::max(bottom, ImGui::GetItemRectMax().y);
    }
    ImGui::SetCursorScreenPos(ImVec2(legend_start.x, bottom));
    vspace(6);

    const std::string now_rate = fmt_rate(view.now_tok_per_sec);
    const std::string total = fmt_tokens(view.totals.total);
    split_row(segs_size({{"now ", 10}, {now_rate, 10, {}, Face::Mono}, {" tok/s", 10}}),
              segs_size({{span_short + " total ", 10}, {total, 10, {}, Face::Mono}}), VAlign::Center,
              [&] { segs({{"now ", 10, col::zinc500}, {now_rate, 10, col::zinc300, Face::Mono}, {" tok/s", 10, col::zinc500}}); },
              [&](bool) { segs({{span_short + " total ", 10, col::zinc500}, {total, 10, col::zinc300, Face::Mono}}); });
    if (!note.empty()) {
        vspace(4);
        text(note, 10.0f, col::zinc600);
    }

    const auto models = top_models(view);
    if (!models.empty()) {
        vspace(8);
        hline(col::surface700.with_alpha(153));
        vspace(8);
        const double per_sec = static_cast<double>(std::max<std::uint64_t>(view.bucket_ms, 1)) / 1000.0;
        for (const PulseModelStat* m : models) {
            const std::string rate = fmt_tokens(m->total) + " \xC2\xB7 " + fmt_rate(m->peak / per_sec) + "/s";
            const float rate_w = text_size(rate, 10.0f, Face::Mono).x;
            const ImVec2 p = ImGui::GetCursorScreenPos();
            text_truncated(catalog_label_for(labels, m->model), 10.0f, col::zinc400, avail_width() - rate_w - 8.0f);
            ImGui::SameLine(0, 0);
            ImGui::SetCursorScreenPos(ImVec2(right_edge() - rate_w, p.y));
            text(rate, 10.0f, col::zinc300, Face::Mono);
            vspace(2);
        }
    }
}
}  // namespace

void draw_sparkline(const PulseView& view, const std::string& refresh_note,
                    const std::map<std::string, std::string>& labels) {
    ImGuiContext* ctx = ImGui::GetCurrentContext();
    const ImGuiID id = ImGui::GetID("pulse");
    auto& states = g_states[ctx];
    if (!std::isfinite(view.totals.total) || view.totals.total <= 0.0) {
        states.erase(id);
        if (g_has_active && g_active.first == ctx && g_active.second == id) g_has_active = false;
        return;
    }
    const std::int64_t range_seconds = effective_range_seconds(view);
    const ImVec2 p = ImGui::GetCursorScreenPos();
    ImGui::InvisibleButton("##pulse", ImVec2(kSparkW, kSparkH));
    const bool hovered = ImGui::IsItemHovered();
    const bool focused = ImGui::IsItemFocused();
    const ImRect r(p, ImVec2(p.x + kSparkW, p.y + kSparkH));
    ImDrawList* dl = ImGui::GetWindowDrawList();
    dl->AddRectFilled(r.Min, r.Max, col::surface900.u32(), 2.0f);
    paint_stacked_bars(dl, r, view, 0.22f);
    dl->AddRect(r.Min, r.Max, col::surface700.u32(), 2.0f, 1.0f);
    if (focused) dl->AddRect(ImVec2(r.Min.x - 1, r.Min.y - 1), ImVec2(r.Max.x + 1, r.Max.y + 1), col::zinc500.with_alpha(153).u32(), 2.0f);

    PopupState& st = states[id];
    if (ImGui::IsPopupOpen("", ImGuiPopupFlags_AnyPopupId) || ImGui::GetDragDropPayload()) {
        close_all_popups();
        st = PopupState{};
    } else {
        const ImVec2 mouse = ImGui::GetMousePos();
        const bool over_popup = st.rect && st.rect->Contains(mouse);
        // Direct hover on this spark claims the single active rollover and
        // immediately closes every other chart popup before it can stack.
        if (hovered && (!g_has_active || g_active.first != ctx || g_active.second != id)) {
            close_other_popups(ctx, id);
            g_active = {ctx, id};
            g_has_active = true;
        }
        st.hover.step(ImGui::GetTime(), hovered || over_popup, focused, ImGui::IsKeyPressed(ImGuiKey_Escape));
        if (st.hover.open && (!g_has_active || g_active.first != ctx || g_active.second != id)) {
            st.hover.open = false;
            st.hover.close_at.reset();
            st.rect.reset();
        }
        if (!st.hover.open && g_has_active && g_active.first == ctx && g_active.second == id) g_has_active = false;
    }
    if (!st.hover.open) {
        st.rect.reset();
        return;
    }
    if (st.hover.close_at) request_frame_after(std::max(0.01, *st.hover.close_at - ImGui::GetTime()));

    const ImGuiViewport* vp = ImGui::GetMainViewport();
    const Point pos = clamp_pulse_popup_pos(Rect{r.Min.x, r.Min.y, r.Max.x, r.Max.y},
                                            Rect{vp->WorkPos.x, vp->WorkPos.y, vp->WorkPos.x + vp->WorkSize.x,
                                                 vp->WorkPos.y + vp->WorkSize.y});
    ImGui::SetNextWindowPos(ImVec2(pos.x, pos.y));
    ImGui::SetNextWindowSizeConstraints(ImVec2(kPulsePopupWidth, 0), ImVec2(kPulsePopupWidth, FLT_MAX));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(kPad, kPad));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowRounding, 8.0f);
    ImGui::PushStyleVar(ImGuiStyleVar_WindowBorderSize, 1.0f);
    ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(0, 0));
    ImGui::PushStyleColor(ImGuiCol_WindowBg, col::surface800.vec4());
    ImGui::PushStyleColor(ImGuiCol_Border, col::surface600.vec4());
    const std::string name = "##pulse_popup" + std::to_string(id);
    constexpr ImGuiWindowFlags flags = ImGuiWindowFlags_Tooltip | ImGuiWindowFlags_NoDecoration |
                                       ImGuiWindowFlags_NoInputs | ImGuiWindowFlags_AlwaysAutoResize |
                                       ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoFocusOnAppearing |
                                       ImGuiWindowFlags_NoNav;
    if (ImGui::Begin(name.c_str(), nullptr, flags)) {
        RightEdge edge(ImGui::GetWindowPos().x + kPulsePopupWidth - kPad);
        popup_contents(view, range_seconds, refresh_note, labels);
        st.rect = ImRect(ImGui::GetWindowPos(), ImVec2(ImGui::GetWindowPos().x + ImGui::GetWindowSize().x,
                                                       ImGui::GetWindowPos().y + ImGui::GetWindowSize().y));
    }
    ImGui::End();
    ImGui::PopStyleColor(2);
    ImGui::PopStyleVar(4);
}

}  // namespace lq::ui
