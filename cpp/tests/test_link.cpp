#include <doctest.h>

#include <cstdlib>
#include <fstream>
#include <nlohmann/json.hpp>

#include "core/link.hpp"
#include "core/https.hpp"
#include "core/servers.hpp"

using namespace lq;

TEST_CASE("links: the table shared with rust/core") {
    std::ifstream in(std::string(LQ_VECTORS_DIR) + "/links.json");
    REQUIRE(in.good());
    const auto v = nlohmann::json::parse(in);
    REQUIRE(v["cases"].size() >= 20);
    for (const auto& c : v["cases"]) {
        const std::string input = c["link"];
        CAPTURE(input);
        const auto r = parse_link(input);
        if (c.contains("ok")) {
            REQUIRE(r.link.has_value());
            const auto& ok = c["ok"];
            CHECK(r.link->https == ok["https"].get<bool>());
            CHECK(r.link->host == ok["host"].get<std::string>());
            CHECK(r.link->port == ok["port"].get<int>());
            CHECK(r.link->key == ok["key"].get<std::string>());
            CHECK(r.link->fp == (ok.contains("fp") ? std::optional<std::string>(ok["fp"].get<std::string>()) : std::nullopt));
            CHECK(r.link->name == (ok.contains("name") ? std::optional<std::string>(ok["name"].get<std::string>()) : std::nullopt));
            if (ok.contains("format")) CHECK(r.link->format() == ok["format"].get<std::string>());
            const auto again = parse_link(r.link->format());
            REQUIRE(again.link.has_value());
            CHECK(*again.link == *r.link);
        } else {
            CHECK_FALSE(r.link.has_value());
            CHECK(std::string(link_error_code(r.error)) == c["error"].get<std::string>());
        }
    }
}

TEST_CASE("keys: forgiving like Crockford, exactly 128 bits") {
    CHECK(normalize_key("3qz7-k9m2-d4x8-v1r6-t0n5-b2c7-hf") == "3QZ7K9M2D4X8V1R6T0N5B2C7HF");
    CHECK(normalize_key("3QZ7K9M2D4X8VIR6TON5B2C7HF") == "3QZ7K9M2D4X8V1R6T0N5B2C7HF");
    CHECK_FALSE(normalize_key("8QZ7K9M2D4X8V1R6T0N5B2C7HF"));
    CHECK_FALSE(normalize_key("3QZ7K9M2D4X8V1R6T0N5B2C7HU"));
    CHECK(key_problem_message("key_invalid", "Office") == "Office rejected this computer's key. It may have been reset.");
}

TEST_CASE("public and local hosts for the unencrypted warning") {
    CHECK_FALSE(lq::is_public_host("192.168.0.99"));
    CHECK_FALSE(lq::is_public_host("10.1.2.3"));
    CHECK_FALSE(lq::is_public_host("172.20.0.1"));
    CHECK_FALSE(lq::is_public_host("100.64.1.2"));  // CGNAT, as Tailscale uses
    CHECK_FALSE(lq::is_public_host("office.local"));
    CHECK_FALSE(lq::is_public_host("[fd00::1]"));
    CHECK_FALSE(lq::is_public_host("[fe80::1]"));
    CHECK(lq::is_public_host("8.8.8.8"));
    CHECK(lq::is_public_host("172.32.0.1"));
    CHECK(lq::is_public_host("[2001:db8::1]"));
    CHECK(lq::is_this_computer("[::1]"));
    CHECK_FALSE(lq::is_this_computer("192.168.0.99"));
}

TEST_CASE("a saved server keeps its id and alias when its link changes") {
    lq::UiPrefs p;
    p.servers.push_back(lq::Server{"s-1", "Office", "http://192.168.0.99:8787", "3QZ7K9M2D4X8V1R6T0N5B2C7HF", std::nullopt, "read", {"a"}, {}, "x"});
    const auto l = lq::parse_link("http://192.168.0.99:8787/#key=7QZ7K9M2D4X8V1R6T0N5B2C7HF&name=Den").link;
    REQUIRE(l);
    const lq::Server same = lq::server_from_link(p, std::nullopt, "  ", *l, "admin");
    CHECK(same.id == "s-1");
    CHECK(same.alias == "Office");
    CHECK(same.key == "7QZ7K9M2D4X8V1R6T0N5B2C7HF");
    CHECK(same.role == "admin");
    CHECK(same.custom_order == std::vector<std::string>{"a"});
    const auto other = lq::parse_link("http://192.168.0.7:8787/#key=7QZ7K9M2D4X8V1R6T0N5B2C7HF&name=Den").link;
    const lq::Server fresh = lq::server_from_link(p, std::nullopt, "", *other, "read");
    CHECK(fresh.id != "s-1");
    CHECK(fresh.id.starts_with("s-"));
    CHECK(fresh.alias == "Den");
    CHECK_FALSE(fresh.added_at.empty());
}

// Against a running llmquotad with HTTPS on (LQ_HTTPS_TEST_LINK = its
// read-only https:// link), in a build with -DLLMQUOTA_HTTPS=ON.
TEST_CASE("https links: the pinned certificate is accepted and any other refused") {
    const char* raw = std::getenv("LQ_HTTPS_TEST_LINK");
    if (!lq::https_supported() || !raw) return;
    auto l = lq::parse_link(raw).link;
    REQUIRE(l);
    REQUIRE(l->https);
    const lq::LinkCheck ok = lq::check_link(*l);
    CHECK(ok.kind == lq::LinkCheck::Kind::Ok);
    CHECK(ok.text == "read");
    lq::Link wrong = *l;
    wrong.fp = std::string(lq::kFpLen, 'A');
    const lq::LinkCheck bad = lq::check_link(wrong);
    CHECK(bad.kind == lq::LinkCheck::Kind::Refused);
    CHECK(bad.text.find("certificate") != std::string::npos);
}
