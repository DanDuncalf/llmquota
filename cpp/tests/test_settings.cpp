#include <doctest.h>

#include "core/pulse.hpp"
#include "core/settings.hpp"

using namespace lq;

TEST_CASE("per-card patches match the API shape") {
    CHECK(card_alert_patch("claude", 75) == Json::parse(R"({"alerts":{"cards":{"claude":75}}})"));
    CHECK(card_alert_patch("claude", std::nullopt) == Json::parse(R"({"alerts":{"cards":{"claude":null}}})"));
    CHECK(card_refresh_patch("openai", 60) == Json::parse(R"({"cards":{"openai":60}})"));
    CHECK(card_refresh_patch("openai", std::nullopt) == Json::parse(R"({"cards":{"openai":null}})"));
    CHECK(card_view_patch("kimi", 3600) == Json::parse(R"({"card_views":{"kimi":3600}})"));
    CHECK(card_view_patch("kimi", std::nullopt) == Json::parse(R"({"card_views":{"kimi":null}})"));
}

TEST_CASE("card refresh state: override, explicit null and quiet schedule") {
    PulseSettingsView pulse;
    pulse.settings.refresh_seconds = 20;
    pulse.settings.cards["claude"] = 45;
    pulse.settings.cards["openai"] = std::nullopt;
    pulse.schedule["claude"] = PulseCardSchedule{45, 300, true};
    CHECK(card_refresh_state("claude", pulse) == CardRefreshState{20, 45, 300, true});
    CHECK(card_refresh_state("openai", pulse) == CardRefreshState{20, std::nullopt, 20, false});
    CHECK(card_refresh_state("missing", pulse) == CardRefreshState{20, std::nullopt, 20, false});
    CHECK(custom_option(45, kPulseRefreshOptions) == 45);
    CHECK_FALSE(custom_option(60, kPulseRefreshOptions));
}

TEST_CASE("popup placement: right-anchored, flips up, stays in the viewport") {
    const Rect screen{0, 0, 1360, 900};
    const Rect top{1308, 40, 1336, 68};
    auto p = compute_popup_placement(top, screen, 400.0f);
    CHECK_FALSE(p.open_up);
    CHECK(p.x + p.width == top.x1);
    CHECK(p.y == top.y1 + kTriggerGap);

    const Rect bottom{1290, 820, 1314, 842};
    p = compute_popup_placement(bottom, screen, 300.0f);
    CHECK(p.open_up);
    CHECK(p.x + p.width == bottom.x1);
    CHECK(p.y + p.used_height == bottom.y0 - kTriggerGap);

    p = compute_popup_placement(Rect{20, 100, 44, 122}, screen, std::nullopt);
    CHECK(p.x == kViewportMargin);

    p = compute_popup_placement(Rect{700, 180, 724, 202}, Rect{0, 0, 800, 300}, std::nullopt);
    CHECK(p.open_up);
    CHECK(p.y >= kViewportMargin);
    CHECK(p.max_scroll_height + kMenuFrameMarginY <= 168.0f);
}

TEST_CASE("alias patches and custom values") {
    CHECK(card_alias_patch("gemini", std::string("you@example.com"), std::string("Work")) ==
          Json::parse(R"({"account_aliases":{"gemini":{"you@example.com":"Work"}}})"));
    CHECK(card_alias_patch("deepseek", std::nullopt, std::string("  ")) ==
          Json::parse(R"({"account_aliases":{"deepseek":{"":null}}})"));
    CHECK(parse_custom("45", kRefreshCustom) == 45);
    CHECK(parse_custom("100", kLogKeepCustom) == 100);
    CHECK_FALSE(parse_custom("101", kLogKeepCustom));
    CHECK_FALSE(parse_custom("0", kLogHoursCustom));
    CHECK(parse_custom("720", kLogHoursCustom) == 720);
    CHECK_FALSE(parse_custom("721", kLogHoursCustom));
    CHECK(format_log_hours(1) == "1 hour");
    CHECK(format_log_hours(24) == "24 hours");
    CHECK(format_log_hours(168) == "7 days");
    CHECK(format_log_keep(3) == "3 files");
    CHECK_FALSE(parse_custom("9", kRefreshCustom));
    CHECK_FALSE(parse_custom("301", kRefreshCustom));
    CHECK(parse_custom(" 90 ", kViewCustom) == 5400);
    CHECK(parse_custom("1440", kViewCustom) == 86'400);
    CHECK_FALSE(parse_custom("4", kViewCustom));
    CHECK(parse_custom("100", kAlertCustom) == 100);
    CHECK_FALSE(parse_custom("0", kAlertCustom));
    CHECK_FALSE(parse_custom("7.5", kAlertCustom));
}
