// The shared dashboard fixture (same payload as the egui client's tests).
#pragma once

#include "core/model.hpp"

namespace lq::test {

inline const char* kFixture = R"JSON({
  "state": {
    "generated_at": "2026-01-02T03:00:00Z",
    "source": "real",
    "buckets": [
      {"model_id":"claude-5h","provider":"claude","display_name":"Claude 5h","window_label":"scraper label","tier_type":"periodic_fixed","waste_risk":"MODERATE","routing_priority":10,"capacity":{"used_pct":20,"reset_in_seconds":3600}},
      {"model_id":"claude-weekly","provider":"claude","display_name":"Claude weekly","tier_type":"periodic_fixed","waste_risk":"LOW","routing_priority":20,"capacity":{"used_pct":50,"reset_in_seconds":86400}},
      {"model_id":"claude-backup","provider":"claude","display_name":"Claude extra","tier_type":"metered","waste_risk":"NONE","routing_priority":99,"capacity":{"used_pct":0,"reset_in_seconds":0,"balance_usd":12.34,"backup_enabled":true}},
      {"model_id":"gemini-5h","provider":"gemini","account":"a@example.com","display_name":"Gemini 5h","tier_type":"rolling_window","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":0,"reset_in_seconds":100}},
      {"model_id":"gemini-weekly","provider":"gemini","account":"a@example.com","display_name":"Gemini weekly","tier_type":"periodic_fixed","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":100,"reset_in_seconds":5000}},
      {"model_id":"hidden-1","provider":"hidden-tool","display_name":"Hidden row","tier_type":"metered","waste_risk":"NONE","routing_priority":99,"capacity":{"used_pct":0,"reset_in_seconds":0}},
      {"model_id":"orphan-1","provider":"orphan","display_name":"Orphan win","tier_type":"metered","unavailable":true,"unavailable_reason":"no credential","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":0,"reset_in_seconds":0}}
    ]
  },
  "cards": [
    {"id":"claude","label":"Claude","palette":"orange","order":10,"url":"https://claude.ai","windows":[{"id":"claude-5h","label":"5h session","kind":"five_hour","hours":5},{"id":"claude-weekly","label":"Weekly","kind":"weekly","hours":168},{"id":"claude-backup","label":"Extra usage","kind":"metered","hours":0,"display":"currency"}]},
    {"id":"gemini","label":"Gemini","palette":"blue","order":20,"url":"https://gemini.google.com","windows":[{"id":"gemini-5h","label":"5h","kind":"five_hour","hours":5},{"id":"gemini-weekly","label":"Weekly","kind":"weekly","hours":168}]},
    {"id":"hidden-tool","label":"Hidden","palette":"zinc","shown":false,"windows":[]}
  ],
  "summary": {
    "available":{"count":1,"providers":["claude"]},
    "critical":{"count":0,"providers":[]},
    "unavailable":{"count":0,"providers":[]},
    "top_recommendation":{"model_id":"claude-5h","provider":"claude","display_name":"Claude 5h","tier_type":"periodic_fixed","waste_risk":"MODERATE","routing_priority":10,"capacity":{"used_pct":20,"reset_in_seconds":3600}}
  },
  "alerts": [{"id":"threshold:claude-weekly","kind":"threshold","provider":"claude","message":"Claude weekly at 50%"}]
})JSON";

inline Bucket mk_bucket(const std::string& model_id, const std::string& provider) {
    Bucket b;
    b.model_id = model_id;
    b.provider = provider;
    b.display_name = model_id;
    b.tier_type = "periodic_fixed";
    b.waste_risk = "MODERATE";
    b.routing_priority = 10;
    return b;
}

inline CardSpec card_from(const char* json) { return parse_card(Json::parse(json)); }

}  // namespace lq::test
