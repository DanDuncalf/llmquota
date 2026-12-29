#include <fstream>
#include <doctest.h>

#include <set>

#include "core/service.hpp"

using namespace lq;

TEST_CASE("base URL accepts only loopback http") {
    auto ok = [](const char* raw) { return validate_base_url(raw).value.value_or(BaseUrl{"<invalid>"}).url; };
    CHECK(ok("http://127.0.0.1:8787") == "http://127.0.0.1:8787");
    CHECK(ok(" http://127.0.0.1:8787/ ") == "http://127.0.0.1:8787");
    CHECK(ok("http://localhost") == "http://localhost:8787");
    CHECK(ok("http://LOCALHOST:9000") == "http://localhost:9000");
    CHECK(ok("http://[::1]:8787") == "http://[::1]:8787");
    CHECK(validate_base_url("http://[::1]:8787").value->host == "::1");
    for (const char* bad : {"https://127.0.0.1:8787", "http://evil.example:8787", "http://user:pw@127.0.0.1:8787",
                            "http://127.0.0.1:8787/api", "http://127.0.0.1:8787/?x=1", "http://127.0.0.1:0",
                            "http://127.0.0.1:99999", "127.0.0.1:8787", "http://127.0.0.1:87a"}) {
        INFO(bad);
        CHECK_FALSE(validate_base_url(bad).value);
        CHECK_FALSE(validate_base_url(bad).error.empty());
    }
}

TEST_CASE("daemon from the flag or beside the exe") {
    const std::set<std::filesystem::path> files = {"/custom/d"};
    const IsFile is_file = [&](const std::filesystem::path& p) { return files.contains(p); };
    const std::filesystem::path beside = "/apps/llmquotad";
    CHECK(find_daemon(std::nullopt, beside, is_file) == beside);
    CHECK(find_daemon("/custom/d", beside, is_file) == std::filesystem::path("/custom/d"));
    CHECK(find_daemon("  ", beside, is_file) == beside);
    CHECK_FALSE(find_daemon("/missing", beside, is_file));
    CHECK_FALSE(find_daemon(std::nullopt, std::nullopt, is_file));
}

TEST_CASE("spawn throttle") {
    CHECK_FALSE(should_spawn(true, std::nullopt, 100'000));
    CHECK(should_spawn(false, std::nullopt, 0));
    CHECK_FALSE(should_spawn(false, 1'000, 15'999));
    CHECK(should_spawn(false, 1'000, 16'000));
}

TEST_CASE("browser command blocks anything but http(s) URLs") {
    CHECK_FALSE(browser_command("linux", "javascript:alert(1)"));
    CHECK_FALSE(browser_command("windows", "file:///C:/Windows/win.ini"));
    CHECK_FALSE(browser_command("linux", "not a url"));
    CHECK_FALSE(browser_command("linux", "https://"));
    CHECK_FALSE(browser_command("linux", "https://a.example/x y"));
    CHECK(*browser_command("windows", "https://claude.ai") ==
          std::vector<std::string>{"rundll32", "url.dll,FileProtocolHandler", "https://claude.ai"});
    CHECK(*browser_command("macos", "https://claude.ai") == std::vector<std::string>{"open", "https://claude.ai"});
    CHECK(*browser_command("linux", "https://claude.ai") == std::vector<std::string>{"xdg-open", "https://claude.ai"});
}

TEST_CASE("shutdown notice port parsing") {
    CHECK(shutdown_notice_port("8787\n") == 8787);
    CHECK(shutdown_notice_port("  8790 \r\n") == 8790);
    CHECK_FALSE(shutdown_notice_port(""));
    CHECK_FALSE(shutdown_notice_port("0"));
    CHECK_FALSE(shutdown_notice_port("65536"));
    CHECK_FALSE(shutdown_notice_port("abc"));
    CHECK_FALSE(shutdown_notice_port("8787 extra"));
}

TEST_CASE("current exe is known") {
    CHECK_FALSE(current_exe().empty());
    CHECK_FALSE(sibling_exe("definitely-not-here-llmquota"));
}

TEST_CASE("endpoint.json gives the local daemon's port; with_port swaps it") {
    const auto dir = std::filesystem::temp_directory_path() / "lq-endpoint-test";
    std::filesystem::create_directories(dir);
    CHECK_FALSE(lq::endpoint_port(dir / "missing").has_value());
    {
        std::ofstream(dir / "endpoint.json") << "{\n  \"port\": 8788,\n  \"pid\": 42\n}\n";
    }
    CHECK(lq::endpoint_port(dir) == std::optional<std::uint16_t>{8788});
    {
        std::ofstream(dir / "endpoint.json") << "{\"port\": 0}";
    }
    CHECK_FALSE(lq::endpoint_port(dir).has_value());
    std::filesystem::remove_all(dir);

    const auto b = lq::validate_base_url("http://127.0.0.1:8787").value;
    REQUIRE(b);
    const auto m = lq::with_port(*b, 8790);
    CHECK(m.url == "http://127.0.0.1:8790");
    CHECK(m.port == 8790);
    const auto v6 = lq::validate_base_url("http://[::1]:8787").value;
    REQUIRE(v6);
    CHECK(lq::with_port(*v6, 8791).url == "http://[::1]:8791");
}
