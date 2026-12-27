#include <doctest.h>

#include <chrono>
#include <filesystem>
#include <fstream>

#include "core/prefs.hpp"

using namespace lq;

TEST_CASE("prefs: missing or corrupt files give defaults, saves round-trip") {
    namespace fs = std::filesystem;
    const auto stamp = std::chrono::steady_clock::now().time_since_epoch().count();
    const fs::path dir = fs::temp_directory_path() / ("llmquota-imgui-prefs-" + std::to_string(stamp));
    const fs::path path = dir / "nested" / kPrefsFileName;

    CHECK(load_prefs(path) == UiPrefs{});
    const UiPrefs saved{{"claude:", "openai:"}, "custom", "cards", "light", true};
    save_prefs(path, saved);
    CHECK(load_prefs(path) == saved);

    std::ofstream(path) << "{not-json";
    CHECK(load_prefs(path) == UiPrefs{});

    save_prefs(path, UiPrefs{{}, "custom"});
    CHECK(load_prefs(path).sort_mode == "alpha");
    save_prefs(path, UiPrefs{{}, "bogus"});
    CHECK(load_prefs(path).sort_mode == "alpha");

    // The old density flag and unknown values load as the defaults.
    std::ofstream(path) << R"({"compact": true, "layout": "wide", "theme": "blue"})";
    CHECK(load_prefs(path) == UiPrefs{});
    fs::remove_all(dir);
}
