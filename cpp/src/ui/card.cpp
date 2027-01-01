#include "ui/card.hpp"

#include <algorithm>
#include <cmath>
#include <format>
#include <set>
#include <unordered_map>

#include "core/dates.hpp"
#include "core/dial.hpp"
#include "core/layout.hpp"
#include "core/pulse.hpp"
#include "core/service.hpp"
#include "ui/widgets.hpp"

namespace lq::ui {

namespace {
constexpr float kFooterHeight = 26.0f;
constexpr float kHeaderHeight = 24.0f;

std::optional<std::string_view> non_empty(const std::optional<std::string>& s) {
    if (s && !s->empty()) return std::string_view(*s);
    return std::nullopt;
}

std::optional<std::string_view> caption_of(const CardSpec* spec, const Bucket& b) {
    if (auto c = non_empty(b.capacity.limit_label)) return c;
    if (const CardWindow* w = spec ? spec->window(b.model_id) : nullptr) return non_empty(w->limit_label);
    return std::nullopt;
}

std::optional<double> finite(const std::optional<double>& v) {
    return v && std::isfinite(*v) ? v : std::nullopt;
}

void section_divider() {
    vspace(6);
    hline(col::surface700.with_alpha(128));
    vspace(6);
}

void status_chip(const StatusMeta& st, std::optional<std::string_view> detail) {
    chip("status", from(st.bg), from(st.border), ImVec2(8, 2), [&] {
        const ImVec2 p = ImGui::GetCursorScreenPos();
        const float line_h = text_size("A", 11.5f).y;
        ImGui::Dummy(ImVec2(12, line_h));
        draw_status_icon(ImGui::GetWindowDrawList(), st.icon, ImVec2(p.x + 6, p.y + line_h / 2), 12.0f, from(st.accent));
        ImGui::SameLine();
        text(st.label, 11.5f, from(st.text));
    });
    tooltip(detail ? std::string(st.description) + " \xC2\xB7 " + std::string(*detail) : std::string(st.description));
}

void next_chip() {
    text_chip("next", "\xE2\x98\x85 NEXT", 10.5f, col::amber400.with_alpha(51), col::amber400.with_alpha(128),
              col::amber200, Face::Regular, ImVec2(6, 1));
    tooltip("Next pick: the window to use next");
}

void provider_header_chip(const CardView& v) {
    const PaletteChipStyle st = palette_chip_style(v.group.palette);
    const std::string label = v.spec && !v.spec->label.empty() ? v.spec->label : v.group.sort_label;
    std::optional<std::string> url;
    if (v.spec) {
        if (auto u = non_empty(v.spec->url)) url = std::string(*u);
    } else if (auto u = non_empty(v.group.console_url)) {
        url = std::string(*u);
    }
    const float max_w = avail_width();
    const bool clicked = chip("provider", from(st.bg), from(st.border), ImVec2(8, 2), [&] {
        if (url) {
            const float arrow_w = text_size("\xE2\x86\x97", 11.0f).x;
            text_truncated(label, 12.0f, from(st.text), std::max(6.0f, max_w - 16.0f - arrow_w - 4.0f));
            ImGui::SameLine();
            text("\xE2\x86\x97", 11.0f, from(st.text, 153));
        } else {
            text_truncated(label, 12.0f, from(st.text), std::max(6.0f, max_w - 16.0f));
        }
    }, url.has_value());
    if (url) {
        const std::string host = host_of(url);
        tooltip(host.empty() ? "Open " + label + " console in a new tab" : "Open " + label + " \xE2\x80\x94 " + host);
        if (clicked) open_url_detached(*url);
    } else if (v.spec) {
        if (auto n = non_empty(v.spec->notes)) tooltip(*n);
    }
}

void renewal_line(const ResolvedRenewal& r, Date today) {
    const std::int64_t days = days_between(today, r.date);
    const bool urgent = days >= 0 && days <= 3;
    const bool ends = r.auto_renew == false;
    const std::string rel = days > 0 ? std::format("in {}d", days) : days == 0 ? "today" : "past due";
    const std::string date = (r.source == "derived" ? "~" : "") + short_date(r.date, today);
    ImGui::BeginGroup();
    segs({{"\xE2\x9F\xB3", 10, urgent ? col::amber300 : col::zinc600},
          {ends ? "ends" : "renews", 10, col::zinc500},
          {date, 10, urgent ? col::amber200 : col::zinc300},
          {r.cycle && !r.cycle->empty() ? "\xC2\xB7 " + *r.cycle : "", 10, col::zinc600},
          {"\xC2\xB7 " + rel, 10, urgent ? col::amber300.with_alpha(204) : col::zinc600}},
         VAlign::Center, 3.0f);
    ImGui::EndGroup();
    std::string tip = std::string(ends ? "Ends " : "Renews ") + full_date(r.date);
    for (const auto& part : {r.cycle, r.plan, r.note})
        if (part && !part->empty()) tip += " \xC2\xB7 " + *part;
    tip += r.source == "provider_api" ? " \xC2\xB7 reported by the provider"
           : r.source == "declared"   ? " \xC2\xB7 set on the card"
                                      : " \xC2\xB7 estimated";
    tooltip(tip);
}

void capacity_bar(double used_pct, std::optional<double> elapsed_pct, const std::string& detail,
                  const std::pair<Rgb, Rgb>& stops) {
    const double pct = std::clamp(used_pct, 0.0, 100.0);
    const float w = std::max(avail_width(), 20.0f);
    const ImVec2 p = ImGui::GetCursorScreenPos();
    ImGui::InvisibleButton("##bar", ImVec2(w, 10.0f));
    const bool bar_hovered = ImGui::IsItemHovered(ImGuiHoveredFlags_ForTooltip);
    const ImRect track(p, ImVec2(p.x + w, p.y + 10.0f));
    ImDrawList* dl = ImGui::GetWindowDrawList();
    dl->AddRectFilled(track.Min, track.Max, col::surface700.with_alpha(153).u32(), 5.0f);

    const float fill_w = std::min(track.GetWidth() * static_cast<float>(pct / 100.0), track.GetWidth());
    if (fill_w > 0.5f) {
        // CSS brightness(0.8) on the band's gradient.
        const auto& [s0, s1] = stops;
        const Color c0 = scale(s0, 0.8f), c1 = scale(s1, 0.8f);
        const float right = track.Min.x + fill_w;
        const float cap = std::min(fill_w, 5.0f);
        dl->AddRectFilled(track.Min, ImVec2(track.Min.x + cap, track.Max.y), c0.u32(), 5.0f, ImDrawFlags_RoundLeft);
        if (fill_w > 5.0f) {
            const float right_trim = pct >= 99.5 ? std::min(fill_w - 5.0f, 5.0f) : 0.0f;
            const float mid_l = track.Min.x + 5.0f, mid_r = std::max(right - right_trim, mid_l);
            const Color lc = lerp(c0, c1, std::clamp(5.0f / fill_w, 0.0f, 1.0f));
            const Color rc = lerp(c0, c1, std::clamp((fill_w - right_trim) / fill_w, 0.0f, 1.0f));
            if (mid_r > mid_l)
                dl->AddRectFilledMultiColor(ImVec2(mid_l, track.Min.y), ImVec2(mid_r, track.Max.y), lc.u32(), rc.u32(),
                                            rc.u32(), lc.u32());
            if (right_trim > 0.0f)
                dl->AddRectFilled(ImVec2(right - right_trim, track.Min.y), ImVec2(right, track.Max.y), c1.u32(), 5.0f,
                                  ImDrawFlags_RoundRight);
        }
    }
    dl->AddLine(ImVec2(track.Max.x - 0.5f, track.Min.y), ImVec2(track.Max.x - 0.5f, track.Max.y),
                col::zinc600.with_alpha(204).u32());

    bool marker_hovered = false;
    if (elapsed_pct) {
        const double el = std::clamp(*elapsed_pct, 0.0, 100.0);
        const float mx = std::clamp(track.Min.x + track.GetWidth() * static_cast<float>(el / 100.0), track.Min.x, track.Max.x);
        const Color mc = from(marker_color_for(stops));
        const ImU32 shadow = IM_COL32(0, 0, 0, static_cast<int>(200 * ImGui::GetStyle().Alpha));
        dl->AddLine(ImVec2(mx, track.Min.y), ImVec2(mx, track.Max.y), shadow, 3.0f);
        dl->AddTriangleFilled(ImVec2(mx - 4, track.Min.y - 5), ImVec2(mx + 4, track.Min.y - 5), ImVec2(mx, track.Min.y + 1), shadow);
        dl->AddLine(ImVec2(mx, track.Min.y), ImVec2(mx, track.Max.y), mc.u32(), 1.0f);
        dl->AddTriangleFilled(ImVec2(mx - 3, track.Min.y - 4), ImVec2(mx + 3, track.Min.y - 4), ImVec2(mx, track.Min.y), mc.u32());
        const ImRect hit(ImVec2(mx - 5, track.Min.y - 6), ImVec2(mx + 5, track.Max.y + 2));
        marker_hovered = bar_hovered && hit.Contains(ImGui::GetMousePos());
        if (marker_hovered) {
            const char* rel = pct > el ? "ahead of" : pct < el ? "behind" : "on";
            ImGui::SetTooltip("%s", std::format("{} of the window has elapsed \xC2\xB7 {} used \xE2\x80\x94 {} the clock",
                                                fmt_pct(el, 0), fmt_pct(pct, 0), rel).c_str());
        }
    }
    if (!marker_hovered)
        tooltip(detail.empty() ? fmt_pct(pct, 1) + " of this window's allowance is used"
                               : fmt_pct(pct, 1) + " of this window's allowance is used \xE2\x80\x94 " + detail);
}

void caption_line(std::optional<std::string_view> caption, bool compact) {
    if (!caption) return;
    vspace(2);
    if (compact)
        text_wrapped(*caption, 10.0f, col::zinc500);
    else
        text_truncated(*caption, 10.0f, col::zinc500);
    tooltip(*caption);
}

void big_value_row(const std::string& value, const char* tag, bool compact) {
    const float size = compact ? 16.0f : 18.0f;
    split_row(text_size(value, size, Face::MonoBold), text_size(tag, 10.0f), VAlign::Bottom,
              [&] { text(value, size, col::blue300, Face::MonoBold); }, [&](bool) { text(tag, 10.0f, col::zinc500); });
}

void currency_body(const Bucket& b, std::optional<std::string_view> caption, bool compact) {
    const auto bal = finite(b.capacity.balance_usd), spend = finite(b.capacity.spend_usd);
    if (bal && spend) {
        big_value_row(format_usd(*bal), "BALANCE", compact);
        vspace(4);
        const std::string period = b.capacity.spend_period_label && !b.capacity.spend_period_label->empty()
                                       ? "spent " + *b.capacity.spend_period_label
                                       : "spent";
        ImGui::BeginGroup();
        segs({{period, 11, col::zinc500},
              {" \xC2\xB7 " + format_usd(*spend), 11, col::zinc300, Face::Mono},
              {caption ? " \xC2\xB7 " + std::string(*caption) : "", 11, col::zinc600}});
        ImGui::EndGroup();
        if (caption) tooltip(*caption);
        return;
    }
    const MeteredHeadline h = metered_headline(b.capacity);
    switch (h.kind) {
        case MeteredHeadline::Kind::Credits:
            big_value_row(format_credits(h.value), "CREDITS", compact);
            caption_line(caption, compact);
            break;
        case MeteredHeadline::Kind::BalanceUsd:
        case MeteredHeadline::Kind::SpendUsd:
            big_value_row(format_usd(h.value), bal ? "BALANCE" : "SPENT", compact);
            caption_line(caption, compact);
            break;
        case MeteredHeadline::Kind::None:
            text_wrapped(caption ? *caption : non_empty(b.notes).value_or("\xE2\x80\x94"), 11.0f, col::zinc400);
            break;
    }
}

void percent_body(const CardSpec* spec, const Bucket& b, std::optional<std::string_view> caption, bool compact,
                  const std::string& detail, std::int64_t now) {
    const StatusKind kind = status_kind(b);
    std::string word(status_meta(kind).label);
    std::ranges::transform(word, word.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    capacity_bar(b.capacity.used_pct, bar_elapsed_pct(spec, b, now), word + " \xC2\xB7 " + detail, status_bar_stops(kind));
    vspace(compact ? 3.0f : 4.0f);
    const float num = compact ? 20.0f : 24.0f;
    const std::string pct = std::format("{:.1f}", b.capacity.used_pct);
    const bool unknown = b.capacity.is_reset_unknown();
    std::string hms, tip;
    Color timer = col::zinc500;
    if (!unknown) {
        const std::int64_t rem = reset_seconds(b.capacity, now);
        timer = countdown_kind(rem) == CountdownKind::Expired  ? col::zinc500
                : countdown_kind(rem) == CountdownKind::Urgent ? col::amber300
                                                               : col::zinc300;
        hms = format_hms(rem);
        if (b.capacity.resets_at)
            if (auto t = parse_rfc3339(*b.capacity.resets_at)) tip = "Resets at " + Zone::local().datetime_of(*t);
    }
    const ImVec2 left = segs_size({{pct, num, {}, Face::MonoBold}, {" % used", 11}});
    const ImVec2 right = unknown ? text_size("reset unknown", 11.0f) : segs_size({{"resets", 11}, {hms, 11, {}, Face::Mono}}, 3);
    split_row(left, right, VAlign::Bottom,
              [&] { segs({{pct, num, col::zinc100, Face::MonoBold}, {" % used", 11, col::zinc500}}); },
              [&](bool wrapped) {
                  if (unknown)
                      text("reset unknown", 11.0f, col::zinc500);
                  else if (wrapped)
                      segs({{"resets", 11, col::zinc500}, {hms, 11, timer, Face::Mono, tip}}, VAlign::Bottom, 3);
                  else
                      segs({{hms, 11, timer, Face::Mono, tip}, {"resets", 11, col::zinc500}}, VAlign::Bottom, 3);
              });
    caption_line(caption, compact);
}

// One gauge: the window's name, the arc of what's used with its tick ring and
// the alert mark, "22% used" inside, the time to the reset in the arc's opening.
void dial_gauge(ImVec2 cell, const CardSpec* spec, const Bucket& b, const std::string& label, bool is_next,
                std::optional<double> alert_used_pct, std::int64_t now) {
    ImDrawList* dl = ImGui::GetWindowDrawList();
    const StatusKind kind = status_kind(b);
    const Color fill = from(status_bar_stops(kind).second);
    const float cx = cell.x + dial::kCellW / 2.0f;
    auto centred = [&](float y, std::string_view s, float size, Color c, Face face = Face::Regular) {
        draw_text_clipped(dl, ImRect(ImVec2(cell.x, y - size), ImVec2(cell.x + dial::kCellW, y + size)), s, size, c, face, 0.5f);
    };
    // The window's name, amber with a star when it's the next pick.
    centred(cell.y + 8.0f, is_next ? "\xE2\x98\x85 " + label : label, 12.0f, is_next ? col::amber200 : col::zinc200);

    const ImVec2 c(cx, cell.y + dial::kTitleH + dial::kSize / 2.0f);
    auto pt = [&](float deg, float r) {
        const float a = deg * 3.14159265f / 180.0f;
        return ImVec2(c.x + r * std::cos(a), c.y + r * std::sin(a));
    };
    auto arc = [&](float from_deg, float to_deg, Color col) {
        const int steps = std::max(2, static_cast<int>(std::ceil(std::abs(to_deg - from_deg) / 4.0f)));
        std::vector<ImVec2> pts;
        pts.reserve(static_cast<std::size_t>(steps) + 1);
        for (int i = 0; i <= steps; ++i) pts.push_back(pt(from_deg + (to_deg - from_deg) * static_cast<float>(i) / static_cast<float>(steps), dial::kRadius));
        dl->AddPolyline(pts.data(), static_cast<int>(pts.size()), col.u32(), dial::kStroke);
    };
    for (std::size_t i = 0; i < dial::kTicks; ++i) {
        const float deg = dial::angle_at(static_cast<double>(i) / static_cast<double>(dial::kTicks - 1));
        dl->AddLine(pt(deg, dial::kTickIn), pt(deg, dial::kTickOut), col::zinc600.u32(), 1.0f);
    }
    arc(dial::kStartDeg, dial::kStartDeg + dial::kSweepDeg, col::surface700.with_alpha(128));
    const double used = dial::used_pct(b.capacity.used_pct);
    if (used > 0.0) arc(dial::kStartDeg, dial::angle_at(used / 100.0), fill);
    if (alert_used_pct) {
        const float deg = dial::angle_at(dial::used_pct(*alert_used_pct) / 100.0);
        const float half = dial::kStroke / 2.0f + 2.0f;
        // Drawn before the digits so they sit on top of it.
        dl->AddLine(pt(deg, dial::kMarkIn), pt(deg, dial::kRadius + half), hex(0xF59E0B).u32(), 2.0f);
    }
    centred(c.y - 4.0f, std::format("{:.0f}%", used), 22.0f, col::zinc100, Face::MonoBold);
    centred(c.y + 14.0f, "used", 11.0f, col::zinc400);
    const std::string reset = b.capacity.is_reset_unknown() ? std::string("reset unknown")
                                                            : "reset in " + format_short_duration(reset_seconds(b.capacity, now));
    centred(c.y + dial::kResetDy, reset, 11.0f, col::zinc500);

    ImGui::SetCursorScreenPos(cell);
    ImGui::PushID(b.model_id.c_str());
    ImGui::InvisibleButton("##dial", ImVec2(dial::kCellW, dial::kCellH));
    ImGui::PopID();
    std::string word(status_meta(kind).label);
    std::ranges::transform(word, word.begin(), [](unsigned char ch) { return static_cast<char>(std::tolower(ch)); });
    tooltip(std::format("{}: {:.1f}% used, {:.0f}% left \xE2\x80\x94 {}\n{}", label, b.capacity.used_pct, 100.0 - used, word, describe_window(spec, b)));
}

// A run of percent windows as dials, as many to a line as fit, each line centred.
void dial_grid(const CardSpec* spec, const std::vector<const CardRow*>& rows, const Bucket* top,
               std::optional<double> alert_used_pct, std::int64_t now) {
    const float body_w = avail_width();
    const std::size_t cols = dial::columns(body_w);
    for (std::size_t i = 0; i < rows.size(); i += cols) {
        const std::size_t n = std::min(cols, rows.size() - i);
        const ImVec2 start = ImGui::GetCursorScreenPos();
        const float x0 = start.x + std::max(0.0f, (body_w - static_cast<float>(n) * dial::kCellW) / 2.0f);
        for (std::size_t k = 0; k < n; ++k) {
            const CardRow& r = *rows[i + k];
            dial_gauge(ImVec2(x0 + static_cast<float>(k) * dial::kCellW, start.y), spec, r.bucket, r.label,
                       is_next_pick(r.bucket, top), alert_used_pct, now);
        }
        ImGui::SetCursorScreenPos(start);
        ImGui::Dummy(ImVec2(body_w, dial::kCellH));
    }
}

void row_separator(float before, float after) {
    vspace(before);
    hline(col::surface700.with_alpha(128));
    vspace(after);
}

// Status is said once, under the card name: a window shows its own status as
// its bar color and in the hover text. A card's only balance row needs no
// heading (`hide_label`).
void window_row(const CardSpec* spec, const Bucket& b, const std::string& label, bool is_next, bool compact,
                std::int64_t now, bool first, bool hide_label) {
    if (!first) row_separator(3, 5);
    const std::string detail = describe_window(spec, b);
    const auto caption = caption_of(spec, b);
    ImGui::PushID(b.model_id.c_str());
    std::string status_word(status_meta(status_kind(b)).label);
    std::ranges::transform(status_word, status_word.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    if (!hide_label) {
        const ImVec2 left_sz = text_size(label, 12.0f);
        const float right_w = is_next ? text_size("\xE2\x98\x85 NEXT", 10.5f).x + 12 : 0.0f;
        const float chip_h = text_size("A", 11.5f).y + 4;
        split_row(ImVec2(std::min(left_sz.x, std::max(avail_width() - right_w - 8, 40.0f)), left_sz.y), ImVec2(right_w, chip_h),
                  VAlign::Center,
                  [&] {
                      text_truncated(label, 12.0f, col::zinc200, std::max(avail_width() - right_w - 8, 40.0f));
                      tooltip(label + " \xE2\x80\x94 " + status_word + " \xE2\x80\x94 " + detail);
                  },
                  [&](bool) {
                      if (is_next) next_chip();
                  });
    } else if (is_next) {
        next_chip();
    }
    if (!hide_label || is_next) vspace(4);
    if (b.unavailable) {
        text_wrapped(unavailable_reason(b), 11.0f, col::zinc500);
    } else if (b.info_only) {
        std::string t;
        if (auto n = finite(b.capacity.balance_count))
            t = trim_num(*n) + " " + std::string(non_empty(b.capacity.balance_unit_label).value_or("remaining"));
        else
            t = std::string(non_empty(b.notes).value_or(caption.value_or("\xE2\x80\x94")));
        text_wrapped(t, 11.0f, col::zinc300);
    } else {
        const std::string_view display = display_of(spec, b);
        if (display == "currency")
            currency_body(b, caption, compact);
        else if (display == "note")
            text_wrapped(non_empty(b.notes).value_or(caption.value_or("\xE2\x80\x94")), 11.0f, col::zinc400);
        else
            percent_body(spec, b, caption, compact, detail, now);
    }
    vspace(2);
    ImGui::PopID();
}

// A pay-as-you-go line under the plan windows: label, balance and unit.
void metered_line(const CardSpec* spec, const Bucket& b, const std::string& label, bool compact, bool first) {
    if (!first) row_separator(2, compact ? 4.0f : 5.0f);
    const std::string detail = describe_window(spec, b);
    const auto caption = caption_of(spec, b);
    ImGui::PushID(b.model_id.c_str());
    Flow flow(6.0f);
    flow.next(text_size(label, 12.0f).x);
    text(label, 12.0f, col::zinc200);
    tooltip(label + " \xE2\x80\x94 " + detail);
    if (b.unavailable) {
        const std::string_view reason = unavailable_reason(b);
        flow.next(std::min(text_size(reason, 11.0f).x, 80.0f));
        text_truncated(reason, 11.0f, col::zinc500);
        tooltip(reason);
    } else {
        const MeteredHeadline h = metered_headline(b.capacity);
        const float stat_size = compact ? 16.0f : 18.0f;
        if (h.kind != MeteredHeadline::Kind::None) {
            const std::string value = h.kind == MeteredHeadline::Kind::Credits ? format_credits(h.value) : format_usd(h.value);
            const char* unit = h.kind == MeteredHeadline::Kind::Credits ? "CREDITS"
                               : h.kind == MeteredHeadline::Kind::SpendUsd ? "SPENT"
                                                                           : "";
            const ImVec2 sz = segs_size({{value, stat_size, {}, Face::MonoBold}, {*unit ? std::string(" ") + unit : "", 9}});
            flow.next(sz.x);
            ImGui::BeginGroup();
            segs({{value, stat_size, col::blue300, Face::MonoBold}, {*unit ? std::string(" ") + unit : "", 9, col::zinc500}});
            ImGui::EndGroup();
            if (caption) {
                const std::string c = "\xC2\xB7 " + std::string(*caption);
                flow.next(std::min(text_size(c, 10.0f).x, 80.0f));
                text_truncated(c, 10.0f, col::zinc500);
                tooltip(*caption);
            }
        } else {
            const std::string_view t = caption ? *caption : non_empty(b.notes).value_or("\xE2\x80\x94");
            flow.next(std::min(text_size(t, 11.0f).x, 80.0f));
            text_truncated(t, 11.0f, col::zinc400);
        }
    }
    vspace(compact ? 2.0f : 3.0f);
    ImGui::PopID();
}

void reset_credits_section(const std::vector<const UsageResetCredit*>& credits, Date today, std::int64_t now) {
    section_divider();
    const std::string chip_txt = std::format("\xE2\x86\xBA {} available", credits.size());
    split_row(text_size("USAGE LIMIT RESETS", 10.0f), text_size(chip_txt, 10.0f) + ImVec2(12, 2), VAlign::Center,
              [] { text("USAGE LIMIT RESETS", 10.0f, col::zinc500); },
              [&](bool) {
                  text_chip("resets", chip_txt, 10.0f, col::amber400.with_alpha(26), col::amber400.with_alpha(77),
                            col::amber200, Face::Regular, ImVec2(6, 1));
                  tooltip("Banked usage-limit resets available to redeem");
              });
    vspace(6);
    for (const UsageResetCredit* c : credits) {
        ImGui::PushID(c->id.c_str());
        const std::string title(non_empty(c->title).value_or("Rate-limit reset"));
        const std::string desc(non_empty(c->description).value_or(title));
        std::string date_str, rem_str, tip, raw;
        bool urgent = false, parsed = false;
        if (auto iso = non_empty(c->expires_at)) {
            if (auto t = parse_rfc3339(*iso)) {
                parsed = true;
                const std::int64_t secs = *t - now;
                urgent = secs >= 0 && secs < 3 * 86'400;
                date_str = short_date(Zone::local().date_of(*t), today);
                rem_str = " \xC2\xB7 " + (secs > 0 ? "in " + format_short_duration(secs) : std::string("expired"));
                tip = "Expires " + Zone::local().datetime_of(*t);
            } else {
                raw = "expires " + std::string(*iso);
            }
        }
        const ImVec2 right = parsed ? segs_size({{"expires ", 11}, {date_str, 11}, {rem_str, 11}})
                             : raw.empty() ? text_size("expires no expiry", 11.0f)
                                           : text_size(raw, 11.0f);
        const float left_w = std::min(text_size(title, 11.0f).x, std::max(avail_width() - right.x - 8, 40.0f));
        split_row(ImVec2(left_w, right.y), right, VAlign::Center,
                  [&] {
                      text_truncated(title, 11.0f, col::zinc300, left_w);
                      tooltip(desc);
                  },
                  [&](bool) {
                      if (parsed) {
                          ImGui::BeginGroup();
                          segs({{"expires ", 11, col::zinc500}, {date_str, 11, col::zinc300},
                                {rem_str, 11, urgent ? col::amber300 : col::zinc500}});
                          ImGui::EndGroup();
                          tooltip(tip);
                      } else if (raw.empty()) {
                          text("expires no expiry", 11.0f, col::zinc500);
                          tooltip("No expiry reported");
                      } else {
                          text(raw, 11.0f, col::zinc500);
                      }
                  });
        ImGui::PopID();
    }
}

void usage_table(const ProviderModels& m, bool compact) {
    // Nothing used in 24h and no monthly total: the section would only say so.
    if (m.usage.empty() && !m.monthly) return;
    section_divider();
    const std::string sub = std::format("{} \xC2\xB7 {}", m.catalog.size() == 1 ? std::string("1 model") : std::format("{} models", m.catalog.size()),
                                        catalog_source_label(m.catalog_source));
    split_row(text_size("TOKEN USAGE", 10.0f), text_size(sub, 10.0f), VAlign::Center,
              [] { text("TOKEN USAGE", 10.0f, col::zinc500); },
              [&](bool wrapped) {
                  if (wrapped)
                      text_truncated(sub, 10.0f, col::zinc600);
                  else
                      text(sub, 10.0f, col::zinc600);
              });
    vspace(6);
    if (m.usage.empty()) {
    } else {
        const TableColumns cols = table_col_widths(avail_width(), compact);
        const float num_size = compact ? 10.0f : 11.0f;
        auto row = [&](const std::string& model, const std::string& model_tip, Color model_col,
                       std::array<std::pair<std::string, std::string>, 3> cells, std::array<Color, 3> colors,
                       bool header) {
            const float h = header ? 16.0f : 20.0f;
            const ImVec2 p = ImGui::GetCursorScreenPos();
            ImDrawList* dl = ImGui::GetWindowDrawList();
            if (!header) dl->AddLine(p, ImVec2(p.x + cols.total, p.y), col::surface700.with_alpha(102).u32());
            const float size = header ? 10.0f : 11.0f;
            const ImRect model_box(p, ImVec2(p.x + std::max(cols.model - 6.0f, 0.0f), p.y + h));
            ImGui::ItemSize(ImVec2(cols.model, h));
            ImGui::ItemAdd(model_box, ImGui::GetID((model + "##m").c_str()));
            draw_text_clipped(dl, model_box, model, size, model_col, Face::Regular);
            if (!model_tip.empty()) tooltip(model_tip);
            float x = p.x + cols.model;
            const std::array<float, 3> widths = {cols.h1, cols.h5, cols.h24};
            for (std::size_t i = 0; i < 3; ++i) {
                const ImRect box(ImVec2(x, p.y), ImVec2(x + widths[i], p.y + h));
                ImGui::SetCursorScreenPos(box.Min);
                ImGui::ItemSize(box.GetSize());
                ImGui::ItemAdd(box, ImGui::GetID((model + "##" + std::to_string(i)).c_str()));
                draw_text_clipped(dl, box, cells[i].first, header ? 10.0f : num_size, colors[i],
                                  header ? Face::Regular : Face::Mono, 1.0f);
                if (!cells[i].second.empty()) tooltip(cells[i].second);
                x += widths[i];
            }
            ImGui::SetCursorScreenPos(ImVec2(p.x, p.y + h));
            ImGui::Dummy(ImVec2(0, 0));
        };
        ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(0, 0));
        row("MODEL", "", col::zinc500,
            {{{"1H", "Tokens used in the last hour"}, {"5H", "Tokens used in the last 5 hours"}, {"24H", "Tokens used in the last 24 hours"}}},
            {col::zinc500, col::zinc500, col::zinc500}, true);
        for (const ModelUsage& u : m.usage)
            row(catalog_label_for(m.catalog_labels, u.model), u.model, col::zinc300,
                {{{fmt_tokens_short(u.h1.total), tally_title(u.h1)}, {fmt_tokens_short(u.h5.total), tally_title(u.h5)},
                  {fmt_tokens_short(u.h24.total), tally_title(u.h24)}}},
                {col::zinc400, col::zinc300, col::zinc200}, false);
        ImGui::PopStyleVar();
    }
    if (m.monthly) {
        vspace(6);
        std::string top;
        for (std::size_t i = 0; i < std::min<std::size_t>(2, m.monthly->models.size()); ++i) {
            if (i) top += ", ";
            top += std::string(short_model_id(m.monthly->models[i].model)) + " " + fmt_tokens(m.monthly->models[i].tokens);
        }
        ImGui::BeginGroup();
        segs({{"monthly " + m.monthly->period + ": ", 11, col::zinc500},
              {fmt_tokens(m.monthly->total_tokens), 11, col::zinc200, Face::Mono},
              {top.empty() ? "" : " \xC2\xB7 " + top, 11, col::zinc500}});
        ImGui::EndGroup();
        tooltip("Total tokens recorded in " + m.monthly->period);
    }

    if (!m.usage.empty())
        if (auto note = non_empty(m.note)) {
            vspace(6);
            text_wrapped(*note, 10.0f, col::zinc600);
        }
}

void footer(const CardView& v, ImRect r) {
    ImDrawList* dl = ImGui::GetWindowDrawList();
    dl->AddLine(r.Min, ImVec2(r.Max.x, r.Min.y), col::surface700.with_alpha(128).u32());
    const ImRect content(ImVec2(r.Min.x, r.Min.y + 8), r.Max);
    std::optional<std::string> console;
    if (v.spec) {
        if (auto u = non_empty(v.spec->url)) console = std::string(*u);
    } else if (auto u = non_empty(v.group.console_url)) {
        console = std::string(*u);
    }
    std::optional<std::string> company_href;
    if (v.spec) {
        if (auto w = non_empty(v.spec->website)) company_href = std::string(*w);
        else if (auto u = non_empty(v.spec->url)) company_href = std::string(*u);
    }
    if (!company_href)
        if (auto u = non_empty(v.group.console_url)) company_href = std::string(*u);
    const std::string host = host_of(console);
    const std::string label = v.spec && !v.spec->label.empty() ? v.spec->label : v.group.sort_label;
    std::string company;
    if (v.spec && non_empty(v.spec->company)) company = *v.spec->company;
    else if (v.spec && !v.spec->label.empty()) company = v.spec->label;
    else company = host.empty() ? v.group.provider : host;

    const float right_w = console ? 92.0f : 86.0f;
    const float left_max = std::max(content.Max.x - right_w, content.Min.x + 40.0f);
    const float cy = (content.Min.y + content.Max.y) * 0.5f;

    // Badge with the company's initial.
    const PaletteChipStyle st = palette_chip_style(v.group.palette);
    const ImRect badge(ImVec2(content.Min.x, cy - 6.5f), ImVec2(content.Min.x + 13, cy + 6.5f));
    dl->AddRectFilled(badge.Min, badge.Max, from(st.bg).u32(), 3.0f);
    const std::string initial = company.empty() ? "" : std::string(1, static_cast<char>(std::toupper(static_cast<unsigned char>(company[0]))));
    draw_text_clipped(dl, badge, initial, 8.5f, from(st.text), Face::Regular, 0.5f);

    const ImVec2 company_sz = text_size(company, 10.0f);
    const float company_w = std::min(company_sz.x, left_max - badge.Max.x - 4.0f);
    ImGui::SetCursorScreenPos(ImVec2(badge.Max.x + 4, cy - company_sz.y / 2));
    if (company_href) {
        const ImVec2 p = ImGui::GetCursorScreenPos();
        const bool clicked = ImGui::InvisibleButton("##company", ImVec2(std::max(company_w, 1.0f), company_sz.y));
        const bool hov = ImGui::IsItemHovered();
        draw_text_clipped(dl, ImRect(p, ImVec2(p.x + company_w, p.y + company_sz.y)), company, 10.0f,
                          hov ? col::zinc300 : col::zinc600, Face::Regular);
        hand_cursor();
        tooltip("Open " + company + " \xE2\x80\x94 " + host_of(company_href));
        if (clicked) open_url_detached(*company_href);
    } else {
        text_truncated(company, 10.0f, col::zinc600, company_w);
        if (v.spec)
            if (auto n = non_empty(v.spec->notes)) tooltip(*n);
    }

    const char* right_text = console ? "open console \xE2\x86\x97" : "no console url";
    const ImVec2 rsz = text_size(right_text, 10.0f);
    ImGui::SetCursorScreenPos(ImVec2(content.Max.x - rsz.x, cy - rsz.y / 2));
    if (console) {
        const ImVec2 p = ImGui::GetCursorScreenPos();
        const bool clicked = ImGui::InvisibleButton("##console", rsz);
        const bool hov = ImGui::IsItemHovered();
        draw_text(dl, p, right_text, 10.0f, hov ? col::zinc100 : col::zinc400);
        hand_cursor();
        tooltip("Open the " + label + " console (" + host + ") in a new tab");
        if (clicked) open_url_detached(*console);
    } else {
        text(right_text, 10.0f, col::zinc700);
    }
}

void drag_source(const CardView& v) {
    if (ImGui::IsItemHovered()) ImGui::SetMouseCursor(ImGuiMouseCursor_Hand);
    if (ImGui::BeginDragDropSource(ImGuiDragDropFlags_SourceNoPreviewTooltip)) {
        ImGui::SetDragDropPayload(kCardPayload, v.group.key.data(), v.group.key.size());
        ImGui::EndDragDropSource();
    }
}

std::unordered_map<ImGuiID, float> g_body_heights;  // last frame's body content height per card
}  // namespace

CardOutcome draw_card(const CardView& v, bool& /*catalog_open*/, const std::function<void()>& header_controls) {
    CardOutcome out;
    const ImVec2 size(std::max(v.width, 1.0f), std::max(v.height, 1.0f));
    const float pad = v.compact ? 12.0f : 16.0f;
    ImGui::PushID(v.group.key.c_str());
    const ImVec2 origin = ImGui::GetCursorScreenPos();
    const ImRect card(origin, ImVec2(origin.x + size.x, origin.y + size.y));

    ImGuiWindowFlags card_flags = ImGuiWindowFlags_NoScrollbar | ImGuiWindowFlags_NoScrollWithMouse;
    if (v.ghost) card_flags |= ImGuiWindowFlags_NoInputs | ImGuiWindowFlags_NoNav;
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0, 0));
    ImGui::BeginChild("card", size, ImGuiChildFlags_None, card_flags);
    ImGui::PopStyleVar();
    if (v.dragging) ImGui::PushStyleVar(ImGuiStyleVar_Alpha, 0.4f);

    const Bucket* lead = lead_bucket(v.group.all_buckets);
    const bool any_next = std::ranges::any_of(v.group.all_buckets, [&](const Bucket& b) { return is_next_pick(b, v.top); });
    ImDrawList* dl = ImGui::GetWindowDrawList();
    dl->AddRectFilled(card.Min, card.Max, col::surface850.u32(), 12.0f);
    dl->PushClipRect(card.Min, ImVec2(card.Min.x + 2.0f, card.Max.y), true);
    dl->AddRectFilled(card.Min, card.Max, from(lead ? status_meta(status_kind(*lead)).accent : Rgb{0x52, 0x52, 0x5B}).u32(), 12.0f);
    dl->PopClipRect();

    // The whole card is a drag handle wherever no control sits on top.
    bool drag_hovered = false;
    if (!v.ghost) {
        ImGui::SetNextItemAllowOverlap();
        ImGui::InvisibleButton("##drag", size);
        drag_hovered = ImGui::IsItemHovered();
        drag_source(v);
    }

    const ImRect inner(ImVec2(card.Min.x + pad, card.Min.y + pad), ImVec2(card.Max.x - pad, card.Max.y - pad));
    const float foot_h = v.footer ? kFooterHeight : 0.0f;
    const ImRect foot(ImVec2(inner.Min.x, std::max(inner.Max.y - foot_h, inner.Min.y)), inner.Max);

    // Header: grip, provider chip, then the controls on the right.
    const ImRect header(inner.Min, ImVec2(inner.Max.x, inner.Min.y + kHeaderHeight));
    const ImU32 grip = (drag_hovered || v.dragging || v.ghost ? col::zinc300 : col::zinc600).u32();
    const ImVec2 gc(header.Min.x + 7.0f, header.GetCenter().y);
    for (float x : {-2.0f, 2.0f})
        for (float y : {-4.0f, 0.0f, 4.0f}) dl->AddCircleFilled(ImVec2(gc.x + x, gc.y + y), 1.15f, grip);

    static std::unordered_map<std::string, float> controls_w;  // last frame's header controls width per card key
    const auto cwit = controls_w.find(v.group.key);
    const float ctrl_w = cwit != controls_w.end() ? cwit->second : 102.0f;
    const float left_start = header.Min.x + 18.0f;
    const float ctrl_left = std::max(header.Max.x - ctrl_w, left_start);
    ImGui::SetCursorScreenPos(ImVec2(ctrl_left, header.Min.y + 1));
    ImGui::BeginGroup();
    ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(6, 4));
    header_controls();
    ImGui::PopStyleVar();
    ImGui::EndGroup();
    const float actual_w = ImGui::GetItemRectSize().x;
    if (!v.ghost && std::abs(actual_w - ctrl_w) > 0.5f) {
        controls_w[v.group.key] = actual_w;
        request_frame_after(0.0);
    }
    {
        RightEdge edge(ctrl_left - 6.0f);
        const float chip_h = text_size("A", 12.0f).y + 4.0f;
        ImGui::SetCursorScreenPos(ImVec2(left_start, header.GetCenter().y - chip_h / 2));
        if (avail_width() >= 22.0f) provider_header_chip(v);
    }

    // Body: scrolls inside the card when it is taller than the row.
    const float body_top = header.Max.y;
    const float body_h = std::max(foot.Min.y - 6.0f - body_top, 1.0f);
    ImGui::SetCursorScreenPos(ImVec2(inner.Min.x, body_top));
    ImGuiWindowFlags body_flags = ImGuiWindowFlags_NoBackground;
    if (v.ghost) {
        body_flags |= ImGuiWindowFlags_NoScrollbar | ImGuiWindowFlags_NoScrollWithMouse |
                      ImGuiWindowFlags_NoInputs | ImGuiWindowFlags_NoNav;
    }
    ImGui::BeginChild("body", ImVec2(inner.GetWidth(), body_h), ImGuiChildFlags_None, body_flags);
    {
        const ImGuiID bid = ImGui::GetID("content");
        const float content_w = ImGui::GetContentRegionAvail().x;
        if (!v.ghost) {
            ImGui::SetNextItemAllowOverlap();
            ImGui::InvisibleButton("##drag_body", ImVec2(content_w, std::max(body_h, g_body_heights[bid])));
            drag_source(v);
        }
        ImGui::SetCursorPos(ImVec2(0, 0));
        RightEdge edge(ImGui::GetCursorScreenPos().x + content_w);
        ImGui::BeginGroup();

        const Date today = today_local();
        const std::int64_t now = now_epoch();
        // One status chip, directly under the name (metered cards too), with
        // the age of the oldest reading when it is stale.
        if (lead) {
            vspace(4);
            status_chip(status_meta(status_kind(*lead)), std::nullopt);
            if (auto age = stale_age(v.group.all_buckets, now)) {
                ImGui::SameLine(0, 8);
                text(*age, 10.0f, col::amber300);
                tooltip("The newest reading on this card is this old");
            }
        }
        const auto acct = non_empty(v.group.account);
        if (v.alias) {
            vspace(4);
            text_truncated(*v.alias, 10.0f, col::zinc200, avail_width(), Face::Bold);
            if (acct) tooltip(*acct);
        } else if (acct) {
            vspace(4);
            text_truncated(*acct, 10.0f, col::zinc400);
            tooltip(*acct);
        }
        if (auto r = resolve_renewal(v.group.all_buckets, v.spec && v.spec->billing ? &*v.spec->billing : nullptr, today)) {
            vspace(4);
            renewal_line(*r, today);
        }
        vspace(8);
        if (v.group.rows.empty()) {
            text_wrapped(v.group.all_buckets.empty() ? "waiting for the scraper to report this card\xE2\x80\xA6" : "no windows reported",
                         11.0f, col::zinc500);
        } else {
            const bool has_non_currency = std::ranges::any_of(v.group.all_buckets, [&](const Bucket& b) {
                return b.info_only || display_of(v.spec, b) != "currency";
            });
            // Dials: each run of percent windows is a grid of gauges.
            std::vector<const CardRow*> dial_run;
            auto flush = [&] {
                if (dial_run.empty()) return;
                dial_grid(v.spec, dial_run, v.top, v.alert_used_pct, now);
                dial_run.clear();
            };
            for (std::size_t i = 0; i < v.group.rows.size(); ++i) {
                const Bucket& b = v.group.rows[i].bucket;
                if (v.dials && is_dial_window(v.spec, b)) {
                    dial_run.push_back(&v.group.rows[i]);
                    continue;
                }
                flush();
                if (!b.info_only && has_non_currency && display_of(v.spec, b) == "currency")
                    metered_line(v.spec, b, v.group.rows[i].label, v.compact, i == 0);
                else
                    window_row(v.spec, b, v.group.rows[i].label, is_next_pick(b, v.top), v.compact, now, i == 0,
                               !has_non_currency && v.group.rows.size() == 1);
            }
            flush();
        }
        if (auto credits = reset_credits_of(v.group.all_buckets); !credits.empty()) reset_credits_section(credits, today, now);
        if (v.models) usage_table(*v.models, v.compact);
        ImGui::EndGroup();
        const float content_h = ImGui::GetItemRectSize().y;
        if (!v.ghost) g_body_heights[bid] = content_h;
        out.natural_height = pad + kHeaderHeight + content_h + 6.0f + foot_h + pad;
    }
    ImGui::EndChild();

    if (v.footer) footer(v, foot);

    // Border: lifted edge on the ghost, emerald while another card hovers here, amber around the next pick.
    const Color border = v.ghost       ? (any_next ? col::amber400.with_alpha(204) : col::zinc400.with_alpha(128))
                         : v.drop_target ? col::emerald400.with_alpha(179)
                         : any_next      ? col::amber400.with_alpha(179)
                                         : col::surface700.with_alpha(153);
    const float border_w = (v.drop_target || any_next) ? 2.0f : (v.ghost ? 1.5f : 1.0f);
    dl->AddRect(card.Min, card.Max, border.u32(), 12.0f, border_w);

    if (v.dragging) ImGui::PopStyleVar();
    ImGui::EndChild();

    if (!v.ghost && ImGui::BeginDragDropTargetCustom(card, ImGui::GetID("drop"))) {
        if (const ImGuiPayload* p = ImGui::AcceptDragDropPayload(kCardPayload, ImGuiDragDropFlags_AcceptNoDrawDefaultRect)) {
            std::string key(static_cast<const char*>(p->Data), static_cast<std::size_t>(p->DataSize));
            if (key != v.group.key) out.dropped_key = std::move(key);
        }
        ImGui::EndDragDropTarget();
    }
    ImGui::PopID();
    return out;
}

}  // namespace lq::ui
