#include <doctest.h>

#include <chrono>
#include <filesystem>
#include <fstream>

#include "core/prefs.hpp"
#include "core/model.hpp"

using namespace lq;

TEST_CASE("prefs: missing or corrupt files give defaults, saves round-trip") {
    namespace fs = std::filesystem;
    const auto stamp = std::chrono::steady_clock::now().time_since_epoch().count();
    const fs::path dir = fs::temp_directory_path() / ("llmquota-imgui-prefs-" + std::to_string(stamp));
    const fs::path path = dir / "nested" / kPrefsFileName;

    CHECK(load_prefs(path) == UiPrefs{});
    const UiPrefs saved{{"claude:", "openai:"}, "custom", true, "cards", "light", true, "dials", "always"};
    save_prefs(path, saved);
    CHECK(load_prefs(path) == saved);

    std::ofstream(path) << "{not-json";
    CHECK(load_prefs(path) == UiPrefs{});

    save_prefs(path, UiPrefs{{}, "custom", false});
    CHECK(load_prefs(path).sort_mode == "alpha");
    save_prefs(path, UiPrefs{{}, "bogus", false});
    CHECK(load_prefs(path).sort_mode == "alpha");

    // The old density flag and unknown values load as the defaults.
    std::ofstream(path) << R"({"compact": true, "layout": "wide", "theme": "blue"})";
    CHECK(load_prefs(path) == UiPrefs{});
    std::ofstream(path) << R"({"on_top": "sometimes"})";
    CHECK(load_prefs(path).on_top == "list");
    fs::remove_all(dir);
}

TEST_CASE("prefs: window position and graph ranges are kept on this device") {
    namespace fs = std::filesystem;
    const auto stamp = std::chrono::steady_clock::now().time_since_epoch().count();
    const fs::path path = fs::temp_directory_path() / ("llmquota-imgui-views-" + std::to_string(stamp)) / kPrefsFileName;
    // The server's until the first change here, which copies the server's in.
    PulseSettings server;
    server.view_seconds = 21600;
    server.card_views["claude"] = 3600;
    UiPrefs p;
    PulseSettings shown = server;
    p.apply_views(shown);
    CHECK(shown.view_seconds == 21600);
    p.set_view(server, std::string("kimi"), 86400);
    CHECK(p.views_local);
    CHECK(p.view_seconds == 21600);
    CHECK(p.card_views.at("claude") == 3600);
    CHECK(p.card_views.at("kimi") == 86400);
    p.set_view(server, std::string("claude"), std::nullopt);
    p.set_view(server, std::nullopt, 900);
    shown = server;
    p.apply_views(shown);
    CHECK(shown.view_seconds == 900);
    CHECK(shown.card_views.count("claude") == 0);
    p.window_pos = std::pair{120, -8};
    save_prefs(path, p);
    CHECK(load_prefs(path) == p);
    fs::remove_all(path.parent_path());
}

TEST_CASE("prefs: always on top is on in the small list by default") {
    CHECK(UiPrefs{}.on_top_now());
    UiPrefs cards;
    cards.layout = "cards";
    CHECK_FALSE(cards.on_top_now());
    cards.on_top = "always";
    CHECK(cards.on_top_now());
    UiPrefs off;
    off.on_top = "off";
    CHECK_FALSE(off.on_top_now());
}

TEST_CASE("prefs: servers round-trip; order and alerts follow the active server") {
    namespace fs = std::filesystem;
    const auto stamp = std::chrono::steady_clock::now().time_since_epoch().count();
    const fs::path path = fs::temp_directory_path() / ("llmquota-imgui-servers-" + std::to_string(stamp)) / kPrefsFileName;
    UiPrefs p;
    p.custom_order = {"a"};
    p.servers.push_back(Server{"s-1", "Office", "http://192.168.0.99:8787", "3QZ7K9M2D4X8V1R6T0N5B2C7HF", std::nullopt, "read", {}, {}, ""});
    CHECK(p.active_alias() == "This computer");
    p.active_server = "s-1";
    CHECK(p.active_alias() == "Office");
    CHECK(p.order().empty());
    p.set_order({"b"});
    CHECK(p.custom_order == std::vector<std::string>{"a"});
    CHECK(p.take_new_alerts({"x", "y"}) == std::vector<std::string>{"x", "y"});
    CHECK(p.take_new_alerts({"y", "z"}) == std::vector<std::string>{"z"});
    CHECK(p.servers[0].alerts_seen == std::vector<std::string>{"y", "z"});
    save_prefs(path, p);
    CHECK(load_prefs(path) == p);
#ifndef _WIN32
    CHECK((fs::status(path).permissions() & fs::perms::group_all) == fs::perms::none);
#endif
    p.active_server = "gone";
    save_prefs(path, p);
    CHECK(load_prefs(path).active_server.empty());
    fs::remove_all(path.parent_path());
}
